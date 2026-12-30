//! The service loop of the validator (issue #128, Dokumentasi.md sections 3.1 and 3.2).
//!
//! One process plays round after round: it reads the block of the chain, runs the round
//! when the store holds no record of it, and waits for the next round. The chain and the
//! evaluation stand in for fakes, so no sidecar, no chain, and no container are needed.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use http::HeaderMap;
use tera_core::config::{TASK_ORDER, task_for_round};
use tera_core::types::{EvalResult, Measurement, MinerIdentity, TaskSpec, Tier};
use tera_core::wire::{ResultOrder, Solution};
use tera_sandbox::SandboxFailure;
use tera_sidecar_client::{
    AuthError, ChainSnapshot, Hyperparameters, Ping, SetWeightsOk, Sidecar, SidecarError,
    SyncRequest,
};
use tera_validator::evaluator::{AnchorRows, ParamSets};
use tera_validator::miner_client::MinerClient;
use tera_validator::round::{ChainReader, RoundEvaluator, RoundRunner};
use tera_validator::service::{
    ROUND_POLL, RoundBuilder, Scheduler, Service, Shutdown, ShutdownTrigger,
};
use tera_validator::store::Store;
use tera_validator::tasks::{TaskError, TaskRegistry};
use tera_validator::weights::WeightSetter;
use tokio::sync::Notify;

/// The subnet of the test.
const NETUID: u16 = 1;

/// The hotkey of the validator.
const VALIDATOR: &str = "5ValidatorHotkey1111111111111111111111111";

/// The anchor of every round of the test: it always holds the same.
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

/// The sidecar of the test: the validator signs through it and reads nothing from the chain.
struct TestSidecar;

#[async_trait]
impl Sidecar for TestSidecar {
    async fn ping(&self) -> Result<Ping, SidecarError> {
        Ok(Ping {
            sdk_version: "11.3.11".to_string(),
            network: "test".to_string(),
            hotkey_ss58: VALIDATOR.to_string(),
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
        Ok(VALIDATOR.to_string())
    }

    async fn sync_chain(&self, _req: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        Ok(snapshot_of(0, Vec::new()))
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
            block: Some(1),
        })
    }
}

/// The state of the chain at the block of the test, with the given neurons.
fn snapshot_of(block: u64, neurons: Vec<tera_sidecar_client::Neuron>) -> ChainSnapshot {
    ChainSnapshot {
        block,
        finalized_block: block,
        block_hashes: BTreeMap::new(),
        neurons,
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

/// The chain the round of the test reads: the block of its round and the hash of every
/// block it asks for.
struct RoundChain {
    /// The block the chain is in when the round runs.
    block: u64,
}

#[async_trait]
impl ChainReader for RoundChain {
    async fn snapshot(
        &self,
        _netuid: u16,
        block_hashes: &[u64],
    ) -> Result<ChainSnapshot, SidecarError> {
        let mut hashes = BTreeMap::new();
        for block in block_hashes {
            hashes.insert(block.to_string(), format!("0x{block:016x}"));
        }
        let mut snapshot = snapshot_of(self.block, Vec::new());
        snapshot.block_hashes = hashes;
        // The deadline block of the round is finalized when the round reads its seed.
        snapshot.finalized_block = self.block + 1_000;
        Ok(snapshot)
    }
}

/// One step of the script of the chain of the service.
enum Step {
    /// The chain answers with this block.
    Block(u64),
    /// The chain does not answer.
    Fail,
}

/// The chain of the service in the test.
///
/// It answers from a script and remembers the last block it answered. When the script is
/// spent, it asks the service to stop and keeps answering with the last block, so a test
/// ends without a clock.
struct ScriptChain {
    steps: Mutex<VecDeque<Step>>,
    last: Mutex<u64>,
    shutdown: ShutdownTrigger,
}

impl ScriptChain {
    fn new(steps: Vec<Step>, shutdown: ShutdownTrigger) -> Self {
        Self {
            steps: Mutex::new(steps.into()),
            last: Mutex::new(0),
            shutdown,
        }
    }

    /// The steps the service did not read.
    fn remaining(&self) -> usize {
        self.steps.lock().expect("the lock is not poisoned").len()
    }
}

#[async_trait]
impl ChainReader for ScriptChain {
    async fn snapshot(
        &self,
        _netuid: u16,
        _block_hashes: &[u64],
    ) -> Result<ChainSnapshot, SidecarError> {
        let step = self
            .steps
            .lock()
            .expect("the lock is not poisoned")
            .pop_front();
        match step {
            Some(Step::Block(block)) => {
                *self.last.lock().expect("the lock is not poisoned") = block;
                Ok(snapshot_of(block, Vec::new()))
            }
            Some(Step::Fail) => Err(SidecarError::Transport(
                "the chain did not answer".to_string(),
            )),
            None => {
                self.shutdown.trigger();
                let block = *self.last.lock().expect("the lock is not poisoned");
                Ok(snapshot_of(block, Vec::new()))
            }
        }
    }
}

/// The scheduler of the test: it records the delays and never waits.
#[derive(Default)]
struct FakeScheduler {
    sleeps: Mutex<Vec<Duration>>,
}

impl FakeScheduler {
    fn sleeps(&self) -> Vec<Duration> {
        self.sleeps
            .lock()
            .expect("the lock is not poisoned")
            .clone()
    }
}

#[async_trait]
impl Scheduler for FakeScheduler {
    async fn sleep(&self, duration: Duration) {
        self.sleeps
            .lock()
            .expect("the lock is not poisoned")
            .push(duration);
    }
}

/// The evaluation that always holds: the anchor is measured and no miner answers.
struct FakeEvaluator;

#[async_trait]
impl RoundEvaluator for FakeEvaluator {
    async fn measure_anchor(
        &self,
        _task: &TaskSpec,
        _sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        Ok((anchor(), AnchorRows::new()))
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
        let node_count =
            tera_sql::check_query(&task.query, task, tera_sql::MAX_SQL_BYTES).node_count;
        EvalResult {
            miner: miner.clone(),
            reject_reason: None,
            solution: Some(solution.clone()),
            canonical_hash: tera_sql::canonical_hash(&solution.rewritten_sql).ok(),
            node_count: Some(node_count),
            measurement: Some(Measurement {
                r: 6_000,
                c: 900.0,
                per_set: Vec::new(),
                plan_shape_hash: "shape".to_string(),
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

/// The evaluation that fails the first round it sees: the sandbox does not open.
struct FailingOnceEvaluator {
    calls: AtomicUsize,
}

#[async_trait]
impl RoundEvaluator for FailingOnceEvaluator {
    async fn measure_anchor(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(SandboxFailure::Sandbox(
                "the image of the round is missing".to_string(),
            ));
        }
        FakeEvaluator.measure_anchor(task, sets).await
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
        FakeEvaluator
            .evaluate_candidate(task, solution, miner, sets, anchor, rows)
            .await
    }

    async fn verify_champion(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[tera_tasks::ParamSet],
        rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure> {
        FakeEvaluator
            .verify_champion(task, solution, verify_sets, rows)
            .await
    }
}

/// The evaluation that holds the round until the test lets it finish.
struct BlockingEvaluator {
    entered: Arc<Notify>,
    release: Arc<Notify>,
}

#[async_trait]
impl RoundEvaluator for BlockingEvaluator {
    async fn measure_anchor(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        self.entered.notify_one();
        self.release.notified().await;
        FakeEvaluator.measure_anchor(task, sets).await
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
        FakeEvaluator
            .evaluate_candidate(task, solution, miner, sets, anchor, rows)
            .await
    }

    async fn verify_champion(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[tera_tasks::ParamSet],
        rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure> {
        FakeEvaluator
            .verify_champion(task, solution, verify_sets, rows)
            .await
    }
}

/// The tasks of the test: the five tasks of the subnet, with the query of the test.
struct TestTasks;

impl TaskRegistry for TestTasks {
    fn task(&self, task_id: &str) -> Result<TaskSpec, TaskError> {
        if !TASK_ORDER.contains(&task_id) {
            return Err(TaskError::Unknown(task_id.to_string()));
        }
        Ok(TaskSpec {
            task_id: task_id.to_string(),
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
        })
    }
}

/// The blocks and the rounds the builder of the test was called for.
type Built = Arc<Mutex<Vec<(u64, u64)>>>;

/// The store, the sidecar, the evaluation, and the record of the builds of one test.
struct Rig {
    root: PathBuf,
    store: Store,
    built: Built,
    evaluator: Arc<dyn RoundEvaluator>,
}

impl Rig {
    fn new(name: &str, evaluator: Arc<dyn RoundEvaluator>) -> Self {
        let root = std::env::temp_dir().join(format!("tera-service-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Self {
            store: Store::new(&root),
            root,
            built: Arc::new(Mutex::new(Vec::new())),
            evaluator,
        }
    }

    /// The builder of the runner of one round.
    ///
    /// Like the builder of the binary, it resolves the chain of the block and the
    /// evaluation again for every round, and it records the block and the round it was
    /// called for.
    fn builder(&self) -> Arc<RoundBuilder> {
        let built = Arc::clone(&self.built);
        let store = self.store.clone();
        let evaluator = Arc::clone(&self.evaluator);
        Arc::new(
            move |block: u64, round_id: u64| -> Result<RoundRunner, String> {
                built
                    .lock()
                    .expect("the lock is not poisoned")
                    .push((block, round_id));
                let sidecar: Arc<dyn Sidecar> = Arc::new(TestSidecar);
                let client = Arc::new(MinerClient::new(
                    Arc::clone(&sidecar),
                    true,
                    Duration::from_secs(5),
                ));
                let setter = Arc::new(WeightSetter::new(sidecar, NETUID));
                let chain: Arc<dyn ChainReader> = Arc::new(RoundChain { block });
                Ok(RoundRunner::new(
                    chain,
                    client,
                    Arc::clone(&evaluator),
                    setter,
                    store.clone(),
                    Arc::new(TestTasks),
                    NETUID,
                )
                .with_finality_wait(Duration::from_millis(1)))
            },
        )
    }

    /// The builder, the chain, and the schedule of a service of the test.
    fn service(&self, chain: &Arc<ScriptChain>, scheduler: &Arc<FakeScheduler>) -> Service {
        Service::new(
            Arc::clone(chain) as Arc<dyn ChainReader>,
            self.store.clone(),
            NETUID,
            self.builder(),
        )
        .with_scheduler(Arc::clone(scheduler) as Arc<dyn Scheduler>)
    }

    fn built(&self) -> Vec<(u64, u64)> {
        self.built.lock().expect("the lock is not poisoned").clone()
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The service of the test, with the script of the chain and its scheduler.
fn service_of(
    steps: Vec<Step>,
) -> (
    Arc<ScriptChain>,
    Arc<FakeScheduler>,
    ShutdownTrigger,
    Shutdown,
) {
    let (trigger, shutdown) = Shutdown::new();
    let chain = Arc::new(ScriptChain::new(steps, trigger.clone()));
    let scheduler = Arc::new(FakeScheduler::default());
    (chain, scheduler, trigger, shutdown)
}

#[tokio::test]
async fn three_rounds_in_a_row_are_recorded_by_one_process() {
    let rig = Rig::new("three-rounds", Arc::new(FakeEvaluator));
    let (chain, scheduler, _trigger, shutdown) = service_of(vec![
        // The round 0 opens at block 120, the round 1 at block 240, the round 2 at
        // block 360; the chain stays in round 0 and in round 1 for one more read, so
        // the service waits for the next round.
        Step::Block(10),
        Step::Block(10),
        Step::Block(130),
        Step::Block(130),
        Step::Block(250),
    ]);
    let service = rig.service(&chain, &scheduler);

    service.run(shutdown).await;

    assert_eq!(
        rig.built(),
        vec![(10, 0), (130, 1), (250, 2)],
        "the runner is built again for every round, with the block of the round"
    );
    for (round_id, block) in [(0_u64, 10_u64), (1, 130), (2, 250)] {
        let record = rig
            .store
            .load_round(round_id)
            .expect("the store is read")
            .unwrap_or_else(|| panic!("the round {round_id} has its record"));
        assert_eq!(record.round_id, round_id);
        assert_eq!(record.task_id, task_for_round(round_id));
        assert!(
            !record.late_start,
            "the round {round_id} starts at block {block}, before its deadline"
        );
    }
    let first = rig.store.load_round(0).unwrap().unwrap();
    let second = rig.store.load_round(1).unwrap().unwrap();
    assert_ne!(first.public_seed_hex, second.public_seed_hex);
    assert_ne!(first.result_seed_hex, second.result_seed_hex);
    assert_eq!(
        scheduler.sleeps(),
        vec![ROUND_POLL, ROUND_POLL],
        "the service waits for the start of the next round"
    );
    rig.cleanup();
}

#[tokio::test]
async fn a_failed_round_is_logged_and_the_next_round_runs() {
    let rig = Rig::new(
        "failed-then-good",
        Arc::new(FailingOnceEvaluator {
            calls: AtomicUsize::new(0),
        }),
    );
    let (chain, scheduler, _trigger, shutdown) =
        service_of(vec![Step::Block(10), Step::Block(130)]);
    let service = rig.service(&chain, &scheduler);

    service.run(shutdown).await;

    assert_eq!(
        rig.built(),
        vec![(10, 0), (130, 1)],
        "the service goes on to the next round after the failed one"
    );
    assert!(
        rig.store
            .load_round(0)
            .expect("the store is read")
            .is_none(),
        "the failed round leaves no record"
    );
    assert!(
        rig.store
            .load_round(1)
            .expect("the store is read")
            .is_some(),
        "the round after the failed one is recorded"
    );
    rig.cleanup();
}

#[tokio::test]
async fn a_restart_inside_a_recorded_round_waits_for_the_next_round() {
    let rig = Rig::new("restart-recorded", Arc::new(FakeEvaluator));
    // The run before the restart played the round 0 and wrote its record.
    let record = rig.builder()(10, 0)
        .expect("the runner of the round 0 builds")
        .run(0)
        .await
        .expect("the round 0 happens");
    assert_eq!(rig.built(), vec![(10, 0)]);

    let (chain, scheduler, _trigger, shutdown) =
        service_of(vec![Step::Block(10), Step::Block(130)]);
    let service = rig.service(&chain, &scheduler);

    service.run(shutdown).await;

    assert_eq!(
        rig.built(),
        vec![(10, 0), (130, 1)],
        "the restart does not run the round 0 again; it runs the round 1"
    );
    assert_eq!(
        rig.store.load_round(0).expect("the store is read"),
        Some(record),
        "the record of the round 0 is left alone"
    );
    assert!(
        rig.store
            .load_round(1)
            .expect("the store is read")
            .is_some(),
        "the round 1 is recorded after the restart"
    );
    rig.cleanup();
}

#[tokio::test]
async fn sigterm_finishes_the_write_of_the_round_in_flight_and_stops() {
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let rig = Rig::new(
        "sigterm",
        Arc::new(BlockingEvaluator {
            entered: Arc::clone(&entered),
            release: Arc::clone(&release),
        }),
    );
    let (chain, scheduler, trigger, shutdown) = service_of(vec![Step::Block(10), Step::Block(130)]);
    let service = rig.service(&chain, &scheduler);
    let running = tokio::spawn(async move { service.run(shutdown).await });

    // The round 0 is in flight: the evaluation waits inside the sandbox.
    entered.notified().await;
    trigger.trigger();
    tokio::task::yield_now().await;
    assert!(
        !running.is_finished(),
        "the round in flight is finished before the service stops"
    );

    release.notify_one();
    running.await.expect("the service stops cleanly");

    assert!(
        rig.store
            .load_round(0)
            .expect("the store is read")
            .is_some(),
        "the record of the round in flight is written before the exit"
    );
    assert!(
        rig.store
            .load_round(1)
            .expect("the store is read")
            .is_none(),
        "the round after the SIGTERM is not started"
    );
    assert_eq!(
        rig.built(),
        vec![(10, 0)],
        "no runner is built for a new round"
    );
    assert_eq!(
        chain.remaining(),
        1,
        "the chain is not read again after the round in flight"
    );
    rig.cleanup();
}

#[tokio::test]
async fn a_chain_that_does_not_answer_is_retried_with_a_growing_delay() {
    let rig = Rig::new("backoff", Arc::new(FakeEvaluator));
    let mut steps: Vec<Step> = (0..8).map(|_| Step::Fail).collect();
    steps.push(Step::Block(10));
    let (chain, scheduler, _trigger, shutdown) = service_of(steps);
    let service = rig.service(&chain, &scheduler);

    service.run(shutdown).await;

    assert_eq!(
        scheduler.sleeps(),
        vec![
            Duration::from_secs(1),
            Duration::from_secs(2),
            Duration::from_secs(4),
            Duration::from_secs(8),
            Duration::from_secs(16),
            Duration::from_secs(32),
            Duration::from_secs(60),
            Duration::from_secs(60),
        ],
        "the delay grows and stops at the upper limit of the chain retry"
    );
    assert!(
        rig.store
            .load_round(0)
            .expect("the store is read")
            .is_some(),
        "the round runs once the chain answers"
    );
    rig.cleanup();
}

#[tokio::test]
async fn the_delay_of_the_chain_starts_over_after_the_chain_answers() {
    let rig = Rig::new("backoff-reset", Arc::new(FakeEvaluator));
    let (chain, scheduler, _trigger, shutdown) = service_of(vec![
        Step::Fail,
        Step::Block(10),
        Step::Fail,
        Step::Fail,
        Step::Block(130),
    ]);
    let service = rig.service(&chain, &scheduler);

    service.run(shutdown).await;

    assert_eq!(
        scheduler.sleeps(),
        vec![
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::from_secs(2),
        ],
        "the first delay starts over after the chain answered"
    );
    rig.cleanup();
}
