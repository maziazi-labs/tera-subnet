//! The tests of the HTTP surface of the miner (Dokumentasi.md sections 5.1 and 5.2).
//!
//! The sidecar is replaced by a fake that speaks the same trait, so no Python and no
//! chain are needed.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http::Method;
use serde_json::{Value, json};
use tera_miner::service::{MinerState, REQUEST_ID_HEADER, router};
use tera_miner::strategy::{EchoStrategy, OptimizerStrategy};
use tera_sidecar_client::{
    AuthError, ChainSnapshot, Hyperparameters, Neuron, Ping, SetWeightsOk, Sidecar, SidecarError,
    SyncRequest,
};
use tower::ServiceExt;

/// The hotkey the fake sidecar accepts.
const CALLER: &str = "5FingerHotkey1111111111111111111111111111";

/// A sidecar that answers from memory.
struct TestSidecar {
    caller: String,
    permit: bool,
    auth_failure: Option<AuthError>,
    verified: Mutex<Vec<String>>,
    /// Whether the trusted sender schemes of the metagraph are loaded.
    trust_loaded: AtomicBool,
    /// Whether the sidecar refuses a signature before the snapshot is read.
    require_trust: bool,
}

impl TestSidecar {
    fn new(caller: &str, permit: bool) -> Self {
        Self {
            caller: caller.to_string(),
            permit,
            auth_failure: None,
            verified: Mutex::new(Vec::new()),
            trust_loaded: AtomicBool::new(false),
            require_trust: false,
        }
    }

    /// A sidecar that refuses every signature until the metagraph is read, the way
    /// the sidecar of the SDK behaves when no sender scheme is trusted yet.
    fn with_required_trust() -> Self {
        Self {
            require_trust: true,
            ..Self::new(CALLER, true)
        }
    }

    fn with_auth_failure(mut self, error: AuthError) -> Self {
        self.auth_failure = Some(error);
        self
    }

    fn snapshot(&self) -> ChainSnapshot {
        ChainSnapshot {
            block: 1_042,
            finalized_block: 1_040,
            block_hashes: BTreeMap::new(),
            neurons: vec![Neuron {
                uid: 7,
                hotkey: self.caller.clone(),
                coldkey: "5Coldkey11111111111111111111111111111111".to_string(),
                axon: Some("127.0.0.1:8091".to_string()),
                validator_permit: self.permit,
                total_stake: 1_000,
            }],
            hyperparameters: Hyperparameters {
                weights_version: 1,
                min_allowed_weights: 0,
                commit_reveal_weights_enabled: true,
                tempo: 360,
                weights_rate_limit: 100,
            },
            blocks_since_last_weights: BTreeMap::new(),
        }
    }
}

#[async_trait]
impl Sidecar for TestSidecar {
    async fn ping(&self) -> Result<Ping, SidecarError> {
        Ok(Ping {
            sdk_version: "11.3.11".to_string(),
            network: "test".to_string(),
            hotkey_ss58: self.caller.clone(),
        })
    }

    async fn sign_request(
        &self,
        _method: &str,
        _target: &str,
        _body: &[u8],
        _receiver_ss58: &str,
    ) -> Result<HeaderMap, SidecarError> {
        Ok(HeaderMap::new())
    }

    async fn verify_request(
        &self,
        _method: &str,
        _target: &str,
        _headers: &HeaderMap,
        _body: &[u8],
    ) -> Result<String, AuthError> {
        self.verified
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push("verify".to_string());
        if self.require_trust && !self.trust_loaded.load(Ordering::SeqCst) {
            return Err(AuthError::BadSignature);
        }
        match &self.auth_failure {
            Some(error) => Err(error.clone()),
            None => Ok(self.caller.clone()),
        }
    }

    async fn sync_chain(&self, _req: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        self.trust_loaded.store(true, Ordering::SeqCst);
        Ok(self.snapshot())
    }

    async fn set_weights(
        &self,
        _netuid: u16,
        _uids: &[u16],
        _weights: &[f64],
        _version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        Ok(SetWeightsOk {
            ok: true,
            block: Some(1_043),
        })
    }
}

/// A valid request of the wire type.
fn valid_request() -> Value {
    json!({
        "schema_version": "1",
        "request_id": "00000000-0000-4000-8000-000000000001",
        "task_id": "tpch_q09_profit_measure",
        "round_id": 12,
        "deadline_unix_ms": 1_767_225_600_000_u64,
        "dataset_id": "skeleton",
        "ddl": ["CREATE TABLE t (a int8);"],
        "param_specs": [{"name": "limit", "pg_type": "int8"}],
        "public_params": [{"limit": 10}],
        "result_order": "ordered",
        "baseline": {"rewritten_sql": "SELECT 1 AS anchor LIMIT $1"},
        "limits": {"max_new_indexes": 3, "max_sql_bytes": 200_000, "statement_timeout_ms": 5000}
    })
}

fn app(sidecar: Arc<TestSidecar>) -> axum::Router {
    let strategy: Arc<dyn OptimizerStrategy> = Arc::new(EchoStrategy);
    let state = MinerState::new(sidecar, strategy, 1, 0);
    router(state)
}

/// An app whose strategy counts how many times it was asked, and answers with its own note.
fn app_with(strategy: Arc<dyn OptimizerStrategy>, sidecar: Arc<TestSidecar>) -> axum::Router {
    let state = MinerState::new(sidecar, strategy, 1, 0);
    router(state)
}

/// A strategy that counts the calls and answers with a solution of its own.
struct CountingStrategy {
    calls: AtomicUsize,
}

#[async_trait]
impl OptimizerStrategy for CountingStrategy {
    async fn propose(
        &self,
        _request: &tera_core::wire::OptimizeRequest,
    ) -> Result<tera_core::wire::Solution, tera_miner::strategy::StrategyError> {
        let number = self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(tera_core::wire::Solution {
            rewritten_sql: format!("SELECT 'answer {number}'"),
            new_indexes: Vec::new(),
        })
    }

    fn note(
        &self,
        _request: &tera_core::wire::OptimizeRequest,
        _solution: &tera_core::wire::Solution,
    ) -> Option<String> {
        Some("counting strategy: the answer is counted".to_string())
    }
}

fn post(body: &Value) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri("/v1/optimize")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("the request builds")
}

async fn body_of(response: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("the body reads");
    serde_json::from_slice(&bytes).expect("the body is JSON")
}

#[tokio::test]
async fn healthz_answers_without_a_signature() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let response = app(sidecar)
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .expect("the request builds"),
        )
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(REQUEST_ID_HEADER).is_some());
    let body = body_of(response).await;
    assert_eq!(body["status"], "ok");
    assert!(body["version"].is_string());
    assert!(body["git_sha"].is_string());
}

#[tokio::test]
async fn a_signed_request_gets_the_baseline_back() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let response = app(sidecar)
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::OK);
    let body = body_of(response).await;
    assert_eq!(body["schema_version"], "1");
    assert_eq!(body["request_id"], "00000000-0000-4000-8000-000000000001");
    assert_eq!(body["task_id"], "tpch_q09_profit_measure");
    assert_eq!(body["round_id"], 12);
    assert_eq!(
        body["solution"]["rewritten_sql"],
        "SELECT 1 AS anchor LIMIT $1"
    );
    assert_eq!(
        body["solution"]["new_indexes"].as_array().map(Vec::len),
        Some(0)
    );
}

#[tokio::test]
async fn the_chain_is_read_before_the_signature_is_checked() {
    // The sidecar trusts the sender schemes of the metagraph only after the chain
    // has been read (section 2.4, rule 2). A verifier without them refuses every
    // request, so the miner reads the chain before it checks the signature.
    let sidecar = Arc::new(TestSidecar::with_required_trust());
    let response = app(sidecar)
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::OK);
    let body = body_of(response).await;
    assert_eq!(
        body["solution"]["rewritten_sql"],
        "SELECT 1 AS anchor LIMIT $1"
    );
}

#[tokio::test]
async fn a_request_without_a_valid_signature_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true).with_auth_failure(AuthError::Malformed));
    let response = app(sidecar)
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "AUTH_MALFORMED");
    assert_eq!(body["error"]["retryable"], false);
    assert!(body["error"]["request_id"].is_string());
}

#[tokio::test]
async fn a_caller_without_a_permit_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, false));
    let response = app(sidecar)
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "CALLER_NOT_PERMITTED");
}

#[tokio::test]
async fn a_body_over_the_cap_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let mut request = valid_request();
    request["ddl"] = json!(["-- ".to_string() + &"x".repeat(300 * 1024)]);
    let response = app(sidecar)
        .oneshot(post(&request))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "PAYLOAD_TOO_LARGE");
}

#[tokio::test]
async fn a_wrong_media_type_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let request = Request::builder()
        .method(Method::POST)
        .uri("/v1/optimize")
        .header("content-type", "text/plain")
        .body(Body::from(valid_request().to_string()))
        .expect("the request builds");
    let response = app(sidecar)
        .oneshot(request)
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "UNSUPPORTED_MEDIA_TYPE");
}

#[tokio::test]
async fn an_unparsable_body_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let request = Request::builder()
        .method(Method::POST)
        .uri("/v1/optimize")
        .header("content-type", "application/json")
        .body(Body::from("{not json"))
        .expect("the request builds");
    let response = app(sidecar)
        .oneshot(request)
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "BAD_REQUEST");
}

#[tokio::test]
async fn an_unknown_schema_version_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let mut request = valid_request();
    request["schema_version"] = json!("2");
    let response = app(sidecar)
        .oneshot(post(&request))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "SCHEMA_VERSION_UNSUPPORTED");
}

#[tokio::test]
async fn a_request_that_breaks_the_schema_is_refused() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let mut request = valid_request();
    request["public_params"] = json!([]);
    let response = app(sidecar)
        .oneshot(post(&request))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "SCHEMA_INVALID");
    assert!(
        body["error"]["details"]["errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty())
    );
}

#[tokio::test]
async fn the_rate_limit_stops_the_caller() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let app = app(sidecar);
    for _ in 0..20 {
        let response = app
            .clone()
            .oneshot(post(&valid_request()))
            .await
            .expect("the router answers");
        assert_eq!(response.status(), StatusCode::OK);
    }
    let response = app
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "RATE_LIMITED");
    assert_eq!(body["error"]["retryable"], true);
}

#[tokio::test]
async fn the_notes_come_from_the_strategy() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let strategy = Arc::new(CountingStrategy {
        calls: AtomicUsize::new(0),
    });
    let app = app_with(strategy, sidecar);

    let response = app
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::OK);
    let body = body_of(response).await;
    assert_eq!(body["notes"], "counting strategy: the answer is counted");
    assert_eq!(body["solution"]["rewritten_sql"], "SELECT 'answer 0'");
}

#[tokio::test]
async fn the_validators_of_a_round_get_the_same_answer() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let strategy = Arc::new(CountingStrategy {
        calls: AtomicUsize::new(0),
    });
    let app = app_with(Arc::clone(&strategy) as Arc<dyn OptimizerStrategy>, sidecar);

    let first = app
        .clone()
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");
    let second = app
        .oneshot(post(&valid_request()))
        .await
        .expect("the router answers");

    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(second.status(), StatusCode::OK);
    let first = body_of(first).await;
    let second = body_of(second).await;
    assert_eq!(first["solution"], second["solution"]);
    assert_eq!(strategy.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_unparsable_body_carries_the_request_id_of_the_header() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let request = Request::builder()
        .method(Method::POST)
        .uri("/v1/optimize")
        .header("content-type", "application/json")
        .body(Body::from("{not json"))
        .expect("the request builds");
    let response = app(sidecar)
        .oneshot(request)
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let identifier = response
        .headers()
        .get(REQUEST_ID_HEADER)
        .expect("the response carries the identifier")
        .to_str()
        .expect("the identifier is text")
        .to_string();
    let body = body_of(response).await;
    assert_eq!(body["error"]["request_id"], identifier);
}

#[tokio::test]
async fn the_schema_version_is_checked_before_the_schema() {
    // The body carries a schema version the miner does not accept, and it breaks the
    // schema as well: the schema version is the first refusal (section 5.1).
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let mut request = valid_request();
    request["schema_version"] = json!("2");
    request["public_params"] = json!([]);
    let response = app(sidecar)
        .oneshot(post(&request))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "SCHEMA_VERSION_UNSUPPORTED");
}

#[tokio::test]
async fn the_envelope_of_a_broken_schema_carries_the_identifier_of_the_body() {
    let sidecar = Arc::new(TestSidecar::new(CALLER, true));
    let mut request = valid_request();
    request["public_params"] = json!([]);
    let response = app(sidecar)
        .oneshot(post(&request))
        .await
        .expect("the router answers");

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = body_of(response).await;
    assert_eq!(body["error"]["code"], "SCHEMA_INVALID");
    assert_eq!(
        body["error"]["request_id"],
        "00000000-0000-4000-8000-000000000001"
    );
}
