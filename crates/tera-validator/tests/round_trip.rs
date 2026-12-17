//! The tests of the round of the validator (Dokumentasi.md section 6.6).
//!
//! The miner and the validator talk over a real TCP socket; only the two sidecars
//! are replaced by fakes that speak the same trait, so no Python and no chain are
//! needed.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use http::HeaderMap;
use tera_core::wire::{Limits, OptimizeRequest, ResultOrder, SchemaVersion, Solution};
use tera_miner::service::{MinerState, router};
use tera_miner::strategy::{EchoStrategy, OptimizerStrategy};
use tera_sidecar_client::{
    AuthError, ChainSnapshot, Hyperparameters, Neuron, Ping, SetWeightsOk, Sidecar, SidecarError,
    SyncRequest,
};
use tera_validator::miner_client::{MAX_RESPONSE_BYTES, MinerClient, MinerEndpoint};
use tera_validator::skeleton::SkeletonRunner;
use tera_validator::weights::WeightSetter;

/// The hotkey of the validator.
const VALIDATOR: &str = "5ValidatorHotkey1111111111111111111111111";

/// The hotkey of the miner.
const MINER: &str = "5MinerHotkey111111111111111111111111111111";

/// The calls the sidecar recorded.
#[derive(Debug, Clone, PartialEq)]
enum Recorded {
    /// The validator signed a request.
    Sign {
        /// The method of the request.
        method: String,
        /// The target of the request.
        target: String,
        /// The body of the request.
        body: Vec<u8>,
        /// The hotkey the request was signed for.
        receiver: String,
    },
    /// The validator set the weights.
    SetWeights {
        /// The subnet of the weights.
        netuid: u16,
        /// The UIDs of the weights.
        uids: Vec<u16>,
        /// The weights themselves.
        weights: Vec<f64>,
        /// The version key of the round.
        version_key: u64,
    },
}

/// A sidecar that answers from memory.
struct TestSidecar {
    hotkey: String,
    neurons: Vec<Neuron>,
    recorded: Mutex<Vec<Recorded>>,
}

impl TestSidecar {
    fn new(hotkey: &str, neurons: Vec<Neuron>) -> Self {
        Self {
            hotkey: hotkey.to_string(),
            neurons,
            recorded: Mutex::new(Vec::new()),
        }
    }

    fn recorded(&self) -> Vec<Recorded> {
        self.recorded
            .lock()
            .expect("the lock of the fake is not poisoned")
            .clone()
    }

    fn snapshot(&self) -> ChainSnapshot {
        ChainSnapshot {
            block: 1_042,
            finalized_block: 1_040,
            block_hashes: BTreeMap::new(),
            neurons: self.neurons.clone(),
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
            hotkey_ss58: self.hotkey.clone(),
        })
    }

    async fn sign_request(
        &self,
        method: &str,
        target: &str,
        body: &[u8],
        receiver_ss58: &str,
    ) -> Result<HeaderMap, SidecarError> {
        self.recorded
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Recorded::Sign {
                method: method.to_string(),
                target: target.to_string(),
                body: body.to_vec(),
                receiver: receiver_ss58.to_string(),
            });
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-bittensor-hotkey",
            self.hotkey.parse().map_err(|_| {
                SidecarError::Protocol("the hotkey is not a header value".to_string())
            })?,
        );
        Ok(headers)
    }

    async fn verify_request(
        &self,
        _method: &str,
        _target: &str,
        _headers: &HeaderMap,
        _body: &[u8],
    ) -> Result<String, AuthError> {
        Ok(VALIDATOR.to_string())
    }

    async fn sync_chain(&self, _req: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        Ok(self.snapshot())
    }

    async fn set_weights(
        &self,
        netuid: u16,
        uids: &[u16],
        weights: &[f64],
        version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        self.recorded
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Recorded::SetWeights {
                netuid,
                uids: uids.to_vec(),
                weights: weights.to_vec(),
                version_key,
            });
        Ok(SetWeightsOk {
            ok: true,
            block: Some(1_043),
        })
    }
}

/// The neuron of the validator, as the miner sees it.
fn validator_neuron() -> Neuron {
    Neuron {
        uid: 7,
        hotkey: VALIDATOR.to_string(),
        coldkey: "5Coldkey11111111111111111111111111111111".to_string(),
        axon: None,
        validator_permit: true,
        total_stake: 1_000,
    }
}

/// The neuron of the miner, as the validator sees it.
fn miner_neuron(axon: SocketAddr) -> Neuron {
    Neuron {
        uid: 11,
        hotkey: MINER.to_string(),
        coldkey: "5Coldkey22222222222222222222222222222222".to_string(),
        axon: Some(axon.to_string()),
        validator_permit: false,
        total_stake: 0,
    }
}

/// Start the miner of the test and return the address it serves on.
async fn start_miner() -> SocketAddr {
    let sidecar: Arc<dyn Sidecar> = Arc::new(TestSidecar::new(MINER, vec![validator_neuron()]));
    let strategy: Arc<dyn OptimizerStrategy> = Arc::new(EchoStrategy);
    let state = MinerState::new(sidecar, strategy, 1, 0);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the listener binds");
    let address = listener.local_addr().expect("the listener has an address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router(state)).await;
    });
    address
}

#[tokio::test]
async fn the_validator_signs_one_request_and_the_miner_answers() {
    let address = start_miner().await;
    let sidecar = Arc::new(TestSidecar::new(
        VALIDATOR,
        vec![validator_neuron(), miner_neuron(address)],
    ));

    let client = Arc::new(MinerClient::new(
        Arc::clone(&sidecar) as Arc<dyn Sidecar>,
        true,
        Duration::from_secs(10),
    ));
    let runner = SkeletonRunner::new(
        Arc::clone(&sidecar) as Arc<dyn Sidecar>,
        client,
        1,
        Some(address.to_string()),
    );

    let outcome = runner.run().await.expect("the round happens");

    assert_eq!(outcome.endpoint.hotkey, MINER);
    assert_eq!(outcome.endpoint.address, address);
    assert_eq!(
        outcome.task_id,
        tera_core::config::task_for_round(outcome.round_id)
    );
    assert_eq!(
        outcome.response.solution.rewritten_sql,
        "SELECT 1 AS anchor LIMIT $1"
    );
    assert_eq!(outcome.response.request_id, outcome.request_id);
    assert_eq!(outcome.response.task_id, outcome.task_id);

    let recorded = sidecar.recorded();
    let Some(Recorded::Sign {
        method,
        target,
        body,
        receiver,
    }) = recorded.first()
    else {
        panic!("the validator signed one request");
    };
    assert_eq!(method, "POST");
    assert_eq!(target, "/v1/optimize");
    assert_eq!(receiver, MINER);
    let request: OptimizeRequest =
        serde_json::from_slice(body).expect("the body of the request is a request");
    assert_eq!(request.schema_version.as_str(), "1");
    assert_eq!(request.request_id, outcome.request_id);
}

/// The request of the test.
fn request_of_the_test() -> OptimizeRequest {
    OptimizeRequest {
        schema_version: SchemaVersion::current(),
        request_id: uuid::Uuid::new_v4(),
        task_id: "tpch_q09_profit_measure".to_string(),
        round_id: 0,
        deadline_unix_ms: 0,
        dataset_id: "test".to_string(),
        ddl: vec!["CREATE TABLE t (a integer)".to_string()],
        param_specs: Vec::new(),
        public_params: vec![serde_json::Map::new()],
        result_order: ResultOrder::Ordered,
        baseline: Solution {
            rewritten_sql: "SELECT a FROM t".to_string(),
            new_indexes: Vec::new(),
        },
        baseline_plan: None,
        champion: None,
        champion_buffers: None,
        limits: Limits {
            max_new_indexes: 3,
            max_sql_bytes: 100_000,
            statement_timeout_ms: 5_000,
        },
    }
}

/// Start a miner that announces an answer of the given size and never sends it.
fn start_announcing_miner(length: u64) -> SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("the listener binds");
    let address = listener.local_addr().expect("the listener has an address");
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0_u8; 4_096];
            let _ = stream.read(&mut request);
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {length}\r\n\r\n"
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.flush();
            // The body never comes: a client that reads it waits for the timeout.
            std::thread::sleep(Duration::from_secs(30));
        }
    });
    address
}

#[tokio::test]
async fn an_answer_that_announces_more_than_256_kib_is_refused_before_its_body() {
    let address = start_announcing_miner(MAX_RESPONSE_BYTES as u64 + 1);
    let sidecar = Arc::new(TestSidecar::new(VALIDATOR, Vec::new()));
    let client = MinerClient::new(
        Arc::clone(&sidecar) as Arc<dyn Sidecar>,
        true,
        Duration::from_secs(5),
    );
    let endpoint = MinerEndpoint {
        hotkey: MINER.to_string(),
        address,
    };

    let started = std::time::Instant::now();
    let failure = client
        .optimize(&endpoint, &request_of_the_test())
        .await
        .expect_err("the announced answer is too large");

    assert_eq!(
        failure.reason,
        tera_core::error::RejectReason::ResponseInvalid
    );
    assert!(
        failure.detail.contains(&MAX_RESPONSE_BYTES.to_string()),
        "the failure names the limit: {}",
        failure.detail
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the body is not read: {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn the_validator_submits_the_weights_of_the_round() {
    let sidecar = Arc::new(TestSidecar::new(
        VALIDATOR,
        vec![
            validator_neuron(),
            miner_neuron("127.0.0.1:8091".parse().unwrap()),
        ],
    ));
    let setter = WeightSetter::new(Arc::clone(&sidecar) as Arc<dyn Sidecar>, 1);

    setter
        .assert_ready()
        .await
        .expect("the validator may set weights");

    let mut weights = BTreeMap::new();
    weights.insert(MINER.to_string(), 1.0_f64);
    let result = setter.submit(&weights).await;

    assert!(result.ok, "the chain took the weights");
    assert_eq!(result.block, Some(1_043));
    assert_eq!(result.error_code, None);

    let recorded = sidecar.recorded();
    let Some(Recorded::SetWeights {
        netuid,
        uids,
        weights: values,
        version_key,
    }) = recorded.first()
    else {
        panic!("the validator set the weights");
    };
    assert_eq!(*netuid, 1);
    assert_eq!(uids, &[11]);
    assert_eq!(values, &[1.0]);
    assert_eq!(*version_key, tera_scoring::constants::SCORING_VERSION);
}

#[tokio::test]
async fn a_validator_without_a_permit_may_not_set_weights() {
    let sidecar = Arc::new(TestSidecar::new(VALIDATOR, Vec::new()));
    let setter = WeightSetter::new(Arc::clone(&sidecar) as Arc<dyn Sidecar>, 1);

    let error = setter
        .assert_ready()
        .await
        .expect_err("the validator may not set weights");

    assert_eq!(
        error,
        tera_validator::weights::ReadyError::NoValidatorPermit(VALIDATOR.to_string())
    );
}
