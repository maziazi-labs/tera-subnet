//! The round of the validator, from the answers of the miners to the weights of the
//! subnet (Dokumentasi.md sections 3.1, 6.10, and 7.5).
//!
//! The miners answer over a real TCP socket and the chain is read from memory; the
//! evaluation in the sandbox stands in for a fake, so the round runs without a
//! container.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use http::HeaderMap;
use tera_core::types::{EvalResult, Measurement, MinerIdentity, TaskSpec, Tier};
use tera_core::wire::{OptimizeRequest, OptimizeResponse, ResultOrder, SchemaVersion, Solution};
use tera_sandbox::SandboxFailure;
use tera_sidecar_client::{
    AuthError, ChainSnapshot, Hyperparameters, Neuron, Ping, SetWeightsOk, Sidecar, SidecarError,
    SyncRequest,
};
use tera_validator::evaluator::{AnchorRows, ParamSets};
use tera_validator::miner_client::MinerClient;
use tera_validator::round::{ChainReader, RoundEvaluator, RoundRunner};
use tera_validator::store::{EmaState, Store};
use tera_validator::tasks::{TaskError, TaskRegistry};
use tera_validator::weights::WeightSetter;

/// The hotkey of the validator.
const VALIDATOR: &str = "5ValidatorHotkey1111111111111111111111111";

/// The hotkey of the owner of the subnet.
const OWNER: &str = "5OwnerHotkey1111111111111111111111111111111";

/// The hotkey of the owner of the subnet, as the metagraph spells it: an SS58 address
/// of the Bittensor network (prefix 42).
const OWNER_ADDRESS: &str = "5GrwvaEF5zXb26Fz9rcQpDWS57CtERHpNehXCPcNoHGKutQY";

/// The same hotkey in the spelling of another network (prefix 0 of Polkadot): the
/// address carries the same 32 bytes of the public key.
const OWNER_ADDRESS_OF_ANOTHER_NETWORK: &str = "15oF4uVJwmo4TdGW7VfQxNLavjCXviqxT9S1MgbjMNHr6Sp5";

/// The task of the first round.
const TASK: &str = "tpch_q09_profit_measure";

/// The subnet of the test.
const NETUID: u16 = 1;

/// The weights the chain took: the subnet, the uids, and the weights.
type SubmittedWeights = (u16, Vec<u16>, Vec<f64>);

/// The sidecar of the test: it signs the requests, it holds the metagraph, and it takes
/// the weights.
struct TestSidecar {
    hotkey: String,
    neurons: Vec<Neuron>,
    block: u64,
    finalized_block: u64,
    weights: Mutex<Vec<SubmittedWeights>>,
}

impl TestSidecar {
    fn new(neurons: Vec<Neuron>, block: u64, finalized_block: u64) -> Self {
        Self {
            hotkey: VALIDATOR.to_string(),
            neurons,
            block,
            finalized_block,
            weights: Mutex::new(Vec::new()),
        }
    }

    /// The state of the subnet, with the hash of the blocks that are asked for.
    fn chain_snapshot(&self, block_hashes: &[u64]) -> ChainSnapshot {
        let mut hashes = BTreeMap::new();
        for block in block_hashes {
            hashes.insert(block.to_string(), format!("0x{block:064x}"));
        }
        ChainSnapshot {
            block: self.block,
            finalized_block: self.finalized_block,
            block_hashes: hashes,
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
        _method: &str,
        _target: &str,
        _body: &[u8],
        _receiver_ss58: &str,
    ) -> Result<HeaderMap, SidecarError> {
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

    async fn sync_chain(&self, request: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        Ok(self.chain_snapshot(&request.block_hashes))
    }

    async fn set_weights(
        &self,
        netuid: u16,
        uids: &[u16],
        weights: &[f64],
        _version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        self.weights
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push((netuid, uids.to_vec(), weights.to_vec()));
        Ok(SetWeightsOk {
            ok: true,
            block: Some(1_043),
        })
    }
}

#[async_trait]
impl ChainReader for TestSidecar {
    async fn snapshot(
        &self,
        _netuid: u16,
        block_hashes: &[u64],
    ) -> Result<ChainSnapshot, SidecarError> {
        Ok(self.chain_snapshot(block_hashes))
    }
}

/// The evaluation of the test: the anchor always holds the same, and every miner holds
/// the rows the test gives it.
struct FakeEvaluator {
    rows: BTreeMap<String, u64>,
}

impl FakeEvaluator {
    fn anchor() -> Measurement {
        Measurement {
            r: 10_000,
            c: 1_000.0,
            per_set: Vec::new(),
            plan_shape_hash: "anchor".to_string(),
            new_index_bytes: 0,
            base_table_bytes: 0,
            index_ratio: 0.5,
            wall_ms: 1.0,
        }
    }
}

#[async_trait]
impl RoundEvaluator for FakeEvaluator {
    async fn measure_anchor(
        &self,
        _task: &TaskSpec,
        _sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        Ok((Self::anchor(), AnchorRows::new()))
    }

    async fn evaluate_candidate(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        miner: &MinerIdentity,
        _sets: &ParamSets,
        _anchor: &Measurement,
        _rows: &AnchorRows,
    ) -> EvalResult {
        let r = self.rows.get(&miner.hotkey).copied().unwrap_or(6_000);
        let node_count =
            tera_sql::check_query(&task.query, task, tera_sql::MAX_SQL_BYTES).node_count;
        EvalResult {
            miner: miner.clone(),
            reject_reason: None,
            solution: Some(solution.clone()),
            canonical_hash: tera_sql::canonical_hash(&solution.rewritten_sql).ok(),
            node_count: Some(node_count),
            measurement: Some(Measurement {
                r,
                c: 900.0,
                per_set: Vec::new(),
                plan_shape_hash: format!("shape-{}", miner.hotkey),
                new_index_bytes: 0,
                base_table_bytes: 0,
                index_ratio: 0.5,
                wall_ms: 1.0,
            }),
        }
    }

    async fn verify_champion(
        &self,
        _task: &TaskSpec,
        _solution: &Solution,
        _verify_sets: &[tera_tasks::ParamSet],
        _rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure> {
        Ok(true)
    }
}

/// The task of the test.
fn task_of_the_test() -> TaskSpec {
    TaskSpec {
        task_id: TASK.to_string(),
        tier: Tier::Analytical,
        dataset_id: "test".to_string(),
        ddl: vec!["CREATE TABLE t (a integer)".to_string()],
        query: "SELECT a FROM t".to_string(),
        param_specs: Vec::new(),
        param_domains: Vec::new(),
        result_order: ResultOrder::Ordered,
        columns: Vec::new(),
        min_result_rows: 0,
        statement_timeout_ms: 5_000,
        allowed_functions: BTreeSet::new(),
    }
}

/// The tasks of the test.
struct TestTasks;

impl TaskRegistry for TestTasks {
    fn task(&self, task_id: &str) -> Result<TaskSpec, TaskError> {
        if task_id == TASK {
            Ok(task_of_the_test())
        } else {
            Err(TaskError::Unknown(task_id.to_string()))
        }
    }
}

/// The neuron of the validator.
fn validator_neuron() -> Neuron {
    Neuron {
        uid: 1,
        hotkey: VALIDATOR.to_string(),
        coldkey: "5ColdkeyOfTheValidator1111111111111111111".to_string(),
        axon: None,
        validator_permit: true,
        total_stake: 1_000,
    }
}

/// The neuron of a miner that serves on the address.
fn miner_neuron(uid: u16, hotkey: &str, address: SocketAddr) -> Neuron {
    Neuron {
        uid,
        hotkey: hotkey.to_string(),
        coldkey: format!("5ColdkeyOfTheMiner{uid:07}11111111111111111"),
        axon: Some(address.to_string()),
        validator_permit: false,
        total_stake: 0,
    }
}

/// Start a miner that answers with the statement, and return the address it serves on.
async fn start_miner(statement: &'static str) -> SocketAddr {
    let app = axum::Router::new().route(
        "/v1/optimize",
        axum::routing::post(move |request: axum::Json<OptimizeRequest>| async move {
            axum::Json(OptimizeResponse {
                schema_version: SchemaVersion::current(),
                request_id: request.request_id,
                task_id: request.task_id.clone(),
                round_id: request.round_id,
                solution: Solution {
                    rewritten_sql: statement.to_string(),
                    new_indexes: Vec::new(),
                },
                notes: None,
            })
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the listener binds");
    let address = listener.local_addr().expect("the listener has an address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    address
}

/// A store of a directory that does not exist yet.
fn store_of_a_new_directory(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tera-round-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// The runner of the test.
fn runner_of(
    sidecar: &Arc<TestSidecar>,
    root: &Path,
    rows: BTreeMap<String, u64>,
    owner: Option<String>,
) -> RoundRunner {
    runner_with_chain(
        sidecar,
        Arc::clone(sidecar) as Arc<dyn ChainReader>,
        root,
        rows,
        owner,
    )
}

/// The runner of the test, with a chain of its own.
fn runner_with_chain(
    sidecar: &Arc<TestSidecar>,
    chain: Arc<dyn ChainReader>,
    root: &Path,
    rows: BTreeMap<String, u64>,
    owner: Option<String>,
) -> RoundRunner {
    runner_with_chain_and_evaluator(
        sidecar,
        chain,
        root,
        Arc::new(FakeEvaluator { rows }),
        owner,
    )
}

/// The runner of the test, with an evaluator of its own.
fn runner_with_evaluator(
    sidecar: &Arc<TestSidecar>,
    root: &Path,
    evaluator: Arc<dyn RoundEvaluator>,
) -> RoundRunner {
    runner_with_chain_and_evaluator(
        sidecar,
        Arc::clone(sidecar) as Arc<dyn ChainReader>,
        root,
        evaluator,
        None,
    )
}

/// The runner of the test, with a chain and an evaluator of its own.
fn runner_with_chain_and_evaluator(
    sidecar: &Arc<TestSidecar>,
    chain: Arc<dyn ChainReader>,
    root: &Path,
    evaluator: Arc<dyn RoundEvaluator>,
    owner: Option<String>,
) -> RoundRunner {
    let client = Arc::new(MinerClient::new(
        Arc::clone(sidecar) as Arc<dyn Sidecar>,
        true,
        Duration::from_secs(10),
    ));
    let setter = Arc::new(WeightSetter::new(
        Arc::clone(sidecar) as Arc<dyn Sidecar>,
        NETUID,
    ));
    RoundRunner::new(
        chain,
        client,
        evaluator,
        setter,
        Store::new(root),
        Arc::new(TestTasks),
        NETUID,
    )
    .with_owner_hotkey(owner)
}

/// An evaluator that counts how many candidates are measured at once and holds each one
/// for a while, so a test can see the concurrency and the window of the round.
struct CountingEvaluator {
    inner: FakeEvaluator,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    delay: Duration,
}

impl CountingEvaluator {
    fn new(delay: Duration) -> Self {
        Self {
            inner: FakeEvaluator {
                rows: BTreeMap::new(),
            },
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
            delay,
        }
    }
}

#[async_trait]
impl RoundEvaluator for CountingEvaluator {
    async fn measure_anchor(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        self.inner.measure_anchor(task, sets).await
    }

    async fn evaluate_candidate(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        miner: &MinerIdentity,
        sets: &ParamSets,
        anchor: &Measurement,
        rows: &AnchorRows,
    ) -> EvalResult {
        let current = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(current, Ordering::SeqCst);
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        let result = self
            .inner
            .evaluate_candidate(task, solution, miner, sets, anchor, rows)
            .await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        result
    }

    async fn verify_champion(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[tera_tasks::ParamSet],
        rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure> {
        self.inner
            .verify_champion(task, solution, verify_sets, rows)
            .await
    }
}

/// A chain whose finality lags behind and arrives after a number of reads.
struct LaggingChain {
    inner: Arc<TestSidecar>,
    reads: Mutex<u32>,
    finalize_after: u32,
}

#[async_trait]
impl ChainReader for LaggingChain {
    async fn snapshot(
        &self,
        _netuid: u16,
        block_hashes: &[u64],
    ) -> Result<ChainSnapshot, SidecarError> {
        let mut snapshot = self.inner.chain_snapshot(block_hashes);
        let mut reads = self
            .reads
            .lock()
            .expect("the lock of the fake is not poisoned");
        *reads += 1;
        if *reads >= self.finalize_after {
            // The deadline block is final now.
            snapshot.finalized_block = 60;
        } else {
            snapshot.finalized_block = 40;
        }
        Ok(snapshot)
    }
}

#[tokio::test]
async fn a_round_scores_the_miners_and_ratchets_the_champion() {
    let first = start_miner("SELECT a FROM t WHERE a = 1").await;
    let second = start_miner("SELECT a FROM t WHERE a = 2").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", first),
            miner_neuron(12, "5MinerTwo111111111111111111111111111111111", second),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("scores");
    let mut rows = BTreeMap::new();
    rows.insert(
        "5MinerOne111111111111111111111111111111111".to_string(),
        6_000,
    );
    rows.insert(
        "5MinerTwo111111111111111111111111111111111".to_string(),
        7_000,
    );
    let runner = runner_of(&sidecar, &root, rows, None);

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(record.round_id, 0);
    assert_eq!(record.task_id, TASK);
    assert_eq!(record.entries.len(), 2);
    assert!(!record.late_start);
    assert!(record.ema_cold_start, "the store holds no average yet");
    assert_eq!(record.public_seed_hex.len(), 32);
    assert_eq!(record.result_seed_hex.len(), 32);
    for entry in &record.entries {
        assert!(entry.gate_ok, "the miner passed the gate");
        assert!(entry.i > 0.0, "the miner holds a score");
        assert_eq!(entry.d, 1.0, "the miners hold different statements");
        assert_eq!(entry.e, entry.i);
    }

    // The champion of the task holds the name of the task (F-18).
    let champion = record
        .champion_after
        .as_ref()
        .expect("the round holds a champion");
    assert_eq!(champion.task_id, TASK);
    assert_eq!(champion.round_id, 0);

    // The chain took the weights of the round.
    let submitted = record
        .submitted
        .as_ref()
        .expect("the weights are submitted");
    assert!(submitted.ok, "the chain took the weights");
    let recorded = sidecar.weights.lock().expect("the lock is not poisoned");
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, NETUID);
    assert_eq!(
        recorded[0].1.len(),
        1,
        "the winner of the tier holds the weight"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_without_an_eligible_miner_leaves_the_average_alone() {
    // The only miner of the round is slower than the anchor, so every score is at or below
    // THETA and no miner is eligible (section 7.6, step 5): the tier update is skipped.
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("no-eligible");
    let store = Store::new(&root);
    let mut state = EmaState::new();
    state
        .tiers
        .entry("analytical".to_string())
        .or_default()
        .insert(
            "5MinerOne111111111111111111111111111111111".to_string(),
            0.9,
        );
    store.save_ema(&state).expect("the average is written");

    let mut rows = BTreeMap::new();
    rows.insert(
        "5MinerOne111111111111111111111111111111111".to_string(),
        20_000,
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let runner = runner_of(&sidecar, &root, rows, None).with_event_sink(move |event| {
        sink.lock()
            .expect("the lock is not poisoned")
            .push(event.to_string());
    });

    let record = runner.run(0).await.expect("the round happens");

    assert!(
        record
            .entries
            .iter()
            .all(|entry| entry.i <= tera_scoring::constants::THETA),
        "no miner of the round is eligible"
    );
    assert!(
        events
            .lock()
            .expect("the lock is not poisoned")
            .iter()
            .any(|event| event.starts_with("NO_ELIGIBLE")),
        "the round logs NO_ELIGIBLE"
    );
    let after = store.load_ema().expect("the average is read");
    assert_eq!(
        after
            .tier("analytical")
            .get("5MinerOne111111111111111111111111111111111"),
        Some(&0.9),
        "a round without an eligible miner skips the tier update"
    );
    assert!(
        !after.last_update_round.contains_key("analytical"),
        "a skipped round is no update of the tier"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_deduplicates_the_miners_that_hold_the_same_statement() {
    let first = start_miner("SELECT a FROM t WHERE a = 1").await;
    let second = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", first),
            miner_neuron(12, "5MinerTwo111111111111111111111111111111111", second),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("dedup");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(record.entries.len(), 2, "the two miners answered");
    let mut factors: Vec<f64> = record.entries.iter().map(|entry| entry.d).collect();
    factors.sort_by(|left, right| right.partial_cmp(left).expect("the factors are numbers"));
    assert_eq!(
        factors[0], 1.0,
        "the first of the cluster holds every point"
    );
    assert_eq!(
        factors[1], 0.05,
        "the second of the cluster holds a fifth of the points (DUP_BASE / 2)"
    );
    for entry in &record.entries {
        assert_eq!(
            entry.e,
            entry.i * entry.d,
            "the score is the raw score times the factor"
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_leaves_the_owner_of_the_subnet_out() {
    let miner = start_miner("SELECT a FROM t").await;
    let owner = start_miner("SELECT a FROM t WHERE a = 3").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
            miner_neuron(12, OWNER, owner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("owner");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), Some(OWNER.to_string()));

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(record.entries.len(), 1, "the owner is no candidate");
    assert_eq!(
        record.entries[0].result.miner.hotkey,
        "5MinerOne111111111111111111111111111111111"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_leaves_the_owner_out_in_another_spelling() {
    let miner = start_miner("SELECT a FROM t").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![validator_neuron(), miner_neuron(11, OWNER_ADDRESS, miner)],
        10,
        60,
    ));
    let root = store_of_a_new_directory("owner-spelling");
    // The owner is named with the address of the same key in the spelling of another
    // network, so the exact comparison of the strings would keep it as a candidate.
    let runner = runner_of(
        &sidecar,
        &root,
        BTreeMap::new(),
        Some(OWNER_ADDRESS_OF_ANOTHER_NETWORK.to_string()),
    );

    let record = runner.run(0).await.expect("the round happens");

    assert!(
        record.entries.is_empty(),
        "the owner is no candidate in any spelling of its hotkey"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_repairs_a_corrupt_average_and_records_the_cold_start() {
    let miner = start_miner("SELECT a FROM t").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("corrupt-ema");
    std::fs::create_dir_all(&root).expect("the directory is made");
    std::fs::write(root.join("ema.json"), b"{ this is not the state")
        .expect("the corrupt average is written");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let record = runner
        .run(0)
        .await
        .expect("a corrupt average does not stop the round for good");

    assert!(
        record.ema_cold_start,
        "the average that was repaired is a cold start"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_records_the_digests_of_the_lock_and_the_image() {
    let miner = start_miner("SELECT a FROM t").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("digests");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None).with_digests(
        "digest-of-the-lock-of-the-test",
        "sha256:digest-of-the-image-of-the-test",
    );

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(record.task_lock_digest, "digest-of-the-lock-of-the-test");
    assert_eq!(
        record.sandbox_image_digest,
        "sha256:digest-of-the-image-of-the-test"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_writes_the_record_the_champion_and_the_average() {
    let miner = start_miner("SELECT a FROM t").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("store");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let record = runner.run(0).await.expect("the round happens");

    let store = Store::new(&root);
    assert_eq!(
        store
            .load_round(0)
            .expect("the record is read")
            .expect("the record exists"),
        record
    );
    let champion = store
        .load_champion(TASK)
        .expect("the champion is read")
        .expect("the champion is written");
    assert_eq!(champion.task_id, TASK);
    assert!(store.ema_path().exists(), "the average is written");

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_that_runs_twice_returns_the_stored_record() {
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("twice");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let first = runner.run(0).await.expect("the round happens");
    let second = runner
        .run(0)
        .await
        .expect("the repeated round returns the stored record");

    assert_eq!(second, first, "the second run returns the stored record");
    assert_eq!(
        sidecar
            .weights
            .lock()
            .expect("the lock is not poisoned")
            .len(),
        1,
        "the repeated round submits no weights again"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_repeated_round_finishes_the_champion_of_its_record() {
    // The run wrote the record and stopped before the champion: the repeated round
    // returns the record and finishes the champion save without counting the hold again.
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("champion-after-record");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let first = runner.run(0).await.expect("the round happens");
    let store = Store::new(&root);
    let champion = first
        .champion_after
        .clone()
        .expect("the round holds a champion");
    std::fs::remove_file(store.champion_path(TASK).expect("the path is valid"))
        .expect("the champion file is removed");

    let second = runner
        .run(0)
        .await
        .expect("the repeated round returns the stored record");

    assert_eq!(
        second, first,
        "the repeated round returns the stored record"
    );
    assert_eq!(
        store.load_champion(TASK).expect("the champion is read"),
        Some(champion),
        "the repeated round saves the champion of its record"
    );
    assert_eq!(
        sidecar
            .weights
            .lock()
            .expect("the lock is not poisoned")
            .len(),
        1,
        "the repeated round submits no weights again"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_repeated_old_round_does_not_overwrite_a_newer_champion() {
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("old-round");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let first = runner.run(0).await.expect("the round happens");
    let mut newer = first
        .champion_after
        .clone()
        .expect("the round holds a champion");
    newer.rounds_unchanged = 5;
    let store = Store::new(&root);
    store
        .save_champion(&newer)
        .expect("the champion of a later round is written");

    let second = runner
        .run(0)
        .await
        .expect("the repeated round returns the stored record");

    assert_eq!(
        second, first,
        "the repeated round returns the stored record"
    );
    assert_eq!(
        store.load_champion(TASK).expect("the champion is read"),
        Some(newer),
        "the repeated round leaves the newer champion alone"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_repeated_round_does_not_move_the_average_twice() {
    // The validated round wrote the average and stopped before the record: the
    // repeated round finds `last_update_round` on this round and skips the update.
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("ema-once");
    let store = Store::new(&root);
    let mut state = EmaState::new();
    state
        .tiers
        .entry("analytical".to_string())
        .or_default()
        .insert(
            "5MinerOne111111111111111111111111111111111".to_string(),
            0.5,
        );
    state.last_update_round.insert("analytical".to_string(), 0);
    store.save_ema(&state).expect("the average is written");

    let mut rows = BTreeMap::new();
    rows.insert(
        "5MinerOne111111111111111111111111111111111".to_string(),
        6_000,
    );
    let runner = runner_of(&sidecar, &root, rows, None);

    let record = runner.run(0).await.expect("the round happens");

    let after = store.load_ema().expect("the average is read");
    assert_eq!(after, state, "the average does not take the round twice");
    assert_eq!(
        record
            .tier_weights
            .get("5MinerOne111111111111111111111111111111111"),
        Some(&0.5),
        "the record holds the average of the round it repeats"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_waits_for_the_finality_of_its_deadline_block() {
    // The round 0 opens at the block 10 and its deadline block is the block 50. The chain
    // finalizes the deadline block only after more reads than the old wait of thirty
    // covers: the wait of the runner is the time that is left until the deadline block
    // (section 3.1, steps 3 and 4).
    let miner = start_miner("SELECT a FROM t").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let chain = Arc::new(LaggingChain {
        inner: Arc::clone(&sidecar),
        reads: Mutex::new(0),
        finalize_after: 40,
    });
    let root = store_of_a_new_directory("finality");
    let runner = runner_with_chain(
        &sidecar,
        Arc::clone(&chain) as Arc<dyn ChainReader>,
        &root,
        BTreeMap::new(),
        None,
    )
    .with_finality_wait(Duration::from_millis(1));

    let record = runner.run(0).await.expect("the round happens");

    assert!(
        !record.late_start,
        "the round started before its deadline block"
    );
    assert_eq!(record.result_seed_hex.len(), 32);
    assert!(
        *chain
            .reads
            .lock()
            .expect("the lock of the fake is not poisoned")
            >= 40,
        "the runner waited for the finality of the deadline block"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_without_a_champion_ratchets_against_the_anchor() {
    // The section 7.7 asks for `r_current_now = R0` when the task holds no champion, so
    // a candidate that beats the anchor by less than the two percent of the ratchet does
    // not become the champion.
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("ratchet");
    let mut rows = BTreeMap::new();
    // The anchor holds 10_000 buffers; the miner holds 9_900, one percent less.
    rows.insert(
        "5MinerOne111111111111111111111111111111111".to_string(),
        9_900,
    );
    let runner = runner_of(&sidecar, &root, rows, None);

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(record.entries.len(), 1, "the miner answered");
    assert!(
        record.champion_after.is_none(),
        "a candidate that beats the anchor by one percent is no champion"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_that_starts_late_submits_no_weights() {
    let miner = start_miner("SELECT a FROM t").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        60,
        90,
    ));
    let root = store_of_a_new_directory("late");
    let runner = runner_of(&sidecar, &root, BTreeMap::new(), None);

    let record = runner.run(0).await.expect("the round happens");

    assert!(
        record.late_start,
        "the round started after the deadline block"
    );
    assert!(record.submitted.is_none(), "no weights are submitted");
    assert!(
        sidecar
            .weights
            .lock()
            .expect("the lock is not poisoned")
            .is_empty()
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A miner that answers with the identifier of another request.
async fn start_miner_with_a_foreign_request_id(statement: &'static str) -> SocketAddr {
    let app = axum::Router::new().route(
        "/v1/optimize",
        axum::routing::post(move |request: axum::Json<OptimizeRequest>| async move {
            axum::Json(OptimizeResponse {
                schema_version: SchemaVersion::current(),
                request_id: uuid::Uuid::new_v4(),
                task_id: request.task_id.clone(),
                round_id: request.round_id,
                solution: Solution {
                    rewritten_sql: statement.to_string(),
                    new_indexes: Vec::new(),
                },
                notes: None,
            })
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the listener binds");
    let address = listener.local_addr().expect("the listener has an address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    address
}

#[tokio::test]
async fn an_answer_of_another_request_is_refused() {
    // The answer of the miner repeats the identifier of the request it answers, so an
    // answer of another request of the same round is not the answer of this one.
    let honest = start_miner("SELECT a FROM t WHERE a = 1").await;
    let confused = start_miner_with_a_foreign_request_id("SELECT a FROM t WHERE a = 2").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", honest),
            miner_neuron(12, "5MinerTwo111111111111111111111111111111111", confused),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("foreign-request");
    let mut rows = BTreeMap::new();
    rows.insert(
        "5MinerOne111111111111111111111111111111111".to_string(),
        6_000,
    );
    rows.insert(
        "5MinerTwo111111111111111111111111111111111".to_string(),
        7_000,
    );
    let runner = runner_of(&sidecar, &root, rows, None);

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(
        record.entries.len(),
        1,
        "the answer of another request is refused, the honest one is kept"
    );
    assert_eq!(
        record.entries[0].result.miner.hotkey, "5MinerOne111111111111111111111111111111111",
        "the miner that answered this request is the one that is scored"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_measures_at_most_max_concurrent_sandboxes() {
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let mut neurons = vec![validator_neuron()];
    for uid in 11..17 {
        neurons.push(miner_neuron(
            uid,
            &format!("5Miner{uid:02}111111111111111111111111111111111"),
            miner,
        ));
    }
    let sidecar = Arc::new(TestSidecar::new(neurons, 10, 60));
    let root = store_of_a_new_directory("concurrency");
    let evaluator = Arc::new(CountingEvaluator::new(Duration::from_millis(50)));
    let runner = runner_with_evaluator(
        &sidecar,
        &root,
        Arc::clone(&evaluator) as Arc<dyn RoundEvaluator>,
    );

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(record.entries.len(), 6, "every candidate is measured");
    assert_eq!(
        evaluator.max_in_flight.load(Ordering::SeqCst),
        2,
        "the candidates are measured at most MAX_CONCURRENT_SANDBOXES at once"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_round_skips_the_candidates_after_the_evaluation_window_is_over() {
    let miner = start_miner("SELECT a FROM t WHERE a = 1").await;
    let sidecar = Arc::new(TestSidecar::new(
        vec![
            validator_neuron(),
            miner_neuron(11, "5MinerOne111111111111111111111111111111111", miner),
        ],
        10,
        60,
    ));
    let root = store_of_a_new_directory("window");
    let evaluator = Arc::new(CountingEvaluator::new(Duration::ZERO));
    let runner = runner_with_evaluator(
        &sidecar,
        &root,
        Arc::clone(&evaluator) as Arc<dyn RoundEvaluator>,
    )
    .with_eval_window(Duration::ZERO);

    let record = runner.run(0).await.expect("the round happens");

    assert_eq!(
        evaluator.max_in_flight.load(Ordering::SeqCst),
        0,
        "no candidate is measured once the window is over"
    );
    assert!(
        record.entries.is_empty(),
        "a candidate the window did not reach is skipped"
    );
    assert!(
        record.tier_weights.is_empty(),
        "a skipped candidate leaves the tier average alone"
    );

    let _ = std::fs::remove_dir_all(&root);
}
