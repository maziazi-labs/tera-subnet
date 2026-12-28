//! The client of the sidecar (Dokumentasi.md sections 5.6 and 6.2).
//!
//! The fake speaks the protocol without Python, and a small server in this file answers
//! over a real Unix socket, so the transport is covered as well.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tera_sidecar_client::{
    AuthError, Call, ChainSnapshot, FakeSidecar, Hyperparameters, Neuron, Sidecar, SidecarError,
    SyncRequest, UdsSidecar, allow_caller,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

fn snapshot() -> ChainSnapshot {
    ChainSnapshot {
        block: 1_042,
        finalized_block: 1_040,
        block_hashes: BTreeMap::from([("120".to_string(), "0xabc".to_string())]),
        neurons: vec![Neuron {
            uid: 7,
            hotkey: "validator-of-uid-7".to_string(),
            coldkey: "owner-of-uid-7".to_string(),
            axon: Some("1.2.3.4:8091".to_string()),
            validator_permit: true,
            total_stake: 12_345,
        }],
        hyperparameters: Hyperparameters {
            weights_version: 1,
            min_allowed_weights: 3,
            commit_reveal_weights_enabled: true,
            tempo: 360,
            weights_rate_limit: 100,
        },
        blocks_since_last_weights: BTreeMap::from([("7".to_string(), 12)]),
    }
}

#[tokio::test]
async fn the_fake_answers_ping() {
    let fake = FakeSidecar::new();
    let ping = fake.ping().await.expect("the fake answers");
    assert_eq!(ping.sdk_version, "11.3.11");
    assert_eq!(ping.network, "test");
    assert_eq!(fake.calls(), vec![Call::Ping]);
}

#[tokio::test]
async fn the_fake_records_what_it_was_asked() {
    let fake = FakeSidecar::new();
    fake.sign_request("POST", "/v1/optimize", b"{}", "5FHne")
        .await
        .expect("the fake signs");
    fake.verify_request("POST", "/v1/optimize", &http::HeaderMap::new(), b"{}")
        .await
        .expect("the fake verifies");
    let calls = fake.calls();
    assert_eq!(
        calls[0],
        Call::SignRequest {
            method: "POST".to_string(),
            target: "/v1/optimize".to_string(),
            body: b"{}".to_vec(),
            receiver_ss58: "5FHne".to_string(),
        }
    );
    assert_eq!(
        calls[1],
        Call::VerifyRequest {
            method: "POST".to_string(),
            target: "/v1/optimize".to_string(),
            body: b"{}".to_vec(),
        }
    );
}

#[tokio::test]
async fn the_fake_fails_the_verification_with_the_code_of_the_failure() {
    let mut fake = FakeSidecar::new();
    fake.fail_auth(AuthError::Replayed);
    let error = fake
        .verify_request("POST", "/v1/optimize", &http::HeaderMap::new(), b"")
        .await
        .expect_err("the fake refuses");
    assert_eq!(error.code(), "AUTH_REPLAYED");
}

#[tokio::test]
async fn the_fake_fails_the_weights() {
    let mut fake = FakeSidecar::new();
    fake.fail_weights("WEIGHTS_REJECTED");
    let error = fake
        .set_weights(1, &[3], &[1.0], 5)
        .await
        .expect_err("the fake refuses");
    assert_eq!(
        error,
        SidecarError::Failed(
            "WEIGHTS_REJECTED".to_string(),
            "the fake refuses".to_string()
        )
    );
}

#[test]
fn a_caller_needs_a_permit_and_the_stake() {
    let snapshot = snapshot();
    let hotkey = "validator-of-uid-7";
    assert!(allow_caller(&snapshot, hotkey, 12_345));
    assert!(!allow_caller(&snapshot, hotkey, 12_346));
    assert!(!allow_caller(&snapshot, "5unknown", 0));
    let mut without_permit = snapshot.clone();
    without_permit.neurons[0].validator_permit = false;
    assert!(!allow_caller(&without_permit, hotkey, 0));
}

#[tokio::test]
async fn the_client_talks_to_the_sidecar_over_the_socket() {
    let path = socket_path();
    let server = serve(&path, |request| {
        let cmd = request["cmd"].as_str().unwrap_or_default().to_string();
        let id = request["id"].clone();
        match cmd.as_str() {
            "ping" => json!({"v": 1, "id": id, "ok": true, "result": {
                "sdk_version": "11.3.11", "network": "test", "hotkey_ss58": "5abc"}}),
            "sync_chain" => json!({"v": 1, "id": id, "ok": true, "result": {
                "block": 1042, "finalized_block": 1040, "block_hashes": {},
                "neurons": [], "hyperparameters": {
                    "weights_version": 1, "min_allowed_weights": 3,
                    "commit_reveal_weights_enabled": true, "tempo": 360,
                    "weights_rate_limit": 100},
                "blocks_since_last_weights": {}}}),
            "verify_request" => json!({"v": 1, "id": id, "ok": false, "error": {
                "code": "AUTH_STALE", "message": "outside the window"}}),
            _ => json!({"v": 1, "id": id, "ok": true, "result": {}}),
        }
    });

    let client = UdsSidecar::new(path.clone());
    let ping = client.ping().await.expect("the sidecar answers");
    assert_eq!(ping.network, "test");
    let snapshot = client
        .sync_chain(SyncRequest {
            netuid: 1,
            block_hashes: vec![120],
            trust_metagraph_senders: true,
        })
        .await
        .expect("the sidecar answers");
    assert_eq!(snapshot.block, 1_042);
    let error = client
        .verify_request("POST", "/v1/optimize", &http::HeaderMap::new(), b"{}")
        .await
        .expect_err("the sidecar refuses");
    assert_eq!(error.code(), "AUTH_STALE");

    server.abort();
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn the_client_reports_a_sidecar_that_is_not_there() {
    let client = UdsSidecar::new(socket_path());
    let error = client.ping().await.expect_err("there is no sidecar");
    assert!(matches!(error, SidecarError::Transport(_)));
}

#[test]
fn the_frames_of_the_client_match_the_committed_schema() {
    let schema = committed_schema();
    check_object(
        &schema,
        "PingResult",
        &json!({
        "sdk_version": "11.3.11", "network": "test", "hotkey_ss58": "5abc"}),
    );
    check_object(
        &schema,
        "SyncChainResult",
        &serde_json::to_value(snapshot()).unwrap(),
    );
    check_object(
        &schema,
        "SetWeightsResult",
        &json!({"ok": true, "block": 1043}),
    );
}

/// The committed schema of the protocol.
///
/// The schema is embedded when the test binary is built, not read from disk at run time.
/// `CARGO_MANIFEST_DIR` is an absolute path baked into the binary at compile time, so a
/// target directory copied or shared between checkouts would keep the path of the old
/// checkout and the test would fail with `NotFound` while the schema is committed.
fn committed_schema() -> Value {
    serde_json::from_str(include_str!(
        "../../../docs/reference/sidecar-protocol.schema.json"
    ))
    .expect("the schema is json")
}

/// Check that one object carries every key of the definition and no other.
fn check_object(schema: &Value, name: &str, frame: &Value) {
    let definition = &schema["$defs"][name];
    let properties = definition["properties"]
        .as_object()
        .unwrap_or_else(|| panic!("{name} has properties"));
    let required = definition["required"]
        .as_array()
        .unwrap_or_else(|| panic!("{name} has required keys"));
    for key in required {
        let key = key.as_str().expect("the key is text");
        assert!(frame.get(key).is_some(), "{name} needs the key {key}");
    }
    let frame = frame.as_object().expect("the frame is an object");
    for key in frame.keys() {
        assert!(properties.contains_key(key), "{name} has no property {key}");
    }
}

/// A short path for the socket; the path of a Unix socket is short.
fn socket_path() -> PathBuf {
    let directory = std::env::temp_dir().join(format!("tera-sidecar-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("the directory exists");
    directory.join("sidecar.sock")
}

/// A server that answers every request with the given frame.
fn serve(
    path: &Path,
    answer: impl Fn(Value) -> Value + Send + 'static,
) -> tokio::task::JoinHandle<()> {
    let listener = UnixListener::bind(path).expect("the socket binds");
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).await.is_err() {
                continue;
            }
            let request: Value = serde_json::from_str(&line).expect("the request is json");
            let response = answer(request);
            let mut stream = reader.into_inner();
            let _ = stream.write_all(format!("{response}\n").as_bytes()).await;
        }
    })
}
