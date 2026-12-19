//! The round runner of the validator (Dokumentasi.md sections 3.1, 6.10, and 8.4).
//!
//! One round of the validator (section 3.1):
//!
//! 1. the round and its task are known, and the public seed is the hash of the block
//!    that opens the round;
//! 2. the metagraph is read through the sidecar, and every miner with a served axon is
//!    asked, except the subnet owner;
//! 3. the round waits for the finality of the deadline block, and the result seed is
//!    the hash of that block;
//! 4. the hidden and the verify sets are drawn from the result seed, the anchor is
//!    measured, and every candidate is measured in the sandbox;
//! 5. the scores of the section 7 are computed, the champion of the task is ratcheted,
//!    and the weights of the round are submitted;
//! 6. the record of the round, the champion, and the average of the tiers are written
//!    atomically under the store of the validator.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde_json::{Map, Value};
use tera_core::config::{
    EVAL_END_MARGIN_BLOCKS, deadline_block, round_id as round_of_block, round_start_block,
    task_for_round,
};
use tera_core::types::{
    Champion, EvalResult, Measurement, MinerIdentity, RoundRecord, ScoredEntry, TaskSpec, Tier,
};
use tera_core::wire::{Limits, OptimizeRequest, SchemaVersion, Solution};
use tera_sandbox::SandboxFailure;
use tera_scoring::constants::{
    ETA, MAX_CONCURRENT_SANDBOXES, MAX_EVAL_PER_ROUND, MAX_NEW_INDEXES, PLATEAU_TASK_ROUNDS,
};
use tera_scoring::dedup::{ChampionRef, ScoredEntry as ScoringEntry};
use tera_scoring::{
    combine_tiers, dedup, ema_update, lottery_key, next_champion, raw_score, tier_weights,
    weight_vector,
};
use tera_sidecar_client::{ChainSnapshot, Sidecar, SidecarError, SyncRequest};
use tera_tasks::{ParamSet, ParamValue, SeedTag, expand_chain_seed, sample_sets};
use thiserror::Error;
use uuid::Uuid;

use crate::evaluator::{AnchorRows, Evaluator, ParamSets, SetTag};
use crate::miner_client::{MinerClient, MinerEndpoint};
use crate::ss58::{blake2b128, canonical_hotkey, public_key_of};
use crate::store::{EmaState, Store, StoreError};
use crate::tasks::{TaskError, TaskRegistry};
use crate::weights::WeightSetter;

/// The most public sets of a round (section 3.2).
pub const PUBLIC_SETS: u32 = 2;

/// The most hidden sets of a round (section 3.2).
pub const HIDDEN_SETS: u32 = 4;

/// The most verify sets of a round (section 3.2).
pub const VERIFY_SETS: u32 = 4;

/// The wait between two asks for the finality of the deadline block.
pub const FINALITY_WAIT: Duration = Duration::from_secs(4);

/// The slack the finality of the deadline block may need beyond the deadline itself.
///
/// The chain finalizes a block a few blocks after it was mined, so the wait of the
/// finality covers the deadline block and the lag behind it.
pub const FINALITY_SLACK: Duration = Duration::from_secs(120);

/// The seconds one block of the chain lasts (section 3.2).
pub const BLOCK_SECONDS: u64 = 12;

/// The time left until the deadline block of a round (section 3.1).
///
/// The chain mines one block every `BLOCK_SECONDS` seconds, so the blocks that are left
/// before the deadline block are the seconds that are left before the miners must answer.
/// The time left is never negative: a round that starts after its deadline block has no
/// time left.
#[must_use]
pub fn collect_budget(block: u64, deadline: u64) -> Duration {
    let blocks = deadline.saturating_sub(block);
    Duration::from_secs(blocks.saturating_mul(BLOCK_SECONDS))
}

/// The time left until the evaluation of a round must end (section 3.2).
///
/// The evaluation must end [`EVAL_END_MARGIN_BLOCKS`] before the next round starts, so the
/// end block of a round is the start of the next round less the margin. The time left is
/// never negative: a round that reaches the end block has no evaluation window left and
/// skips its remaining candidates.
#[must_use]
pub fn eval_budget(block: u64, round_id: u64) -> Duration {
    let end = round_start_block(round_id.saturating_add(1)).saturating_sub(EVAL_END_MARGIN_BLOCKS);
    let blocks = end.saturating_sub(block);
    Duration::from_secs(blocks.saturating_mul(BLOCK_SECONDS))
}

/// Why the seed of a round is not ready.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SeedNotAvailable {
    /// The deadline block is not finalized yet.
    #[error("the block {block} is not finalized yet")]
    NotFinalized {
        /// The block that waits for its finality.
        block: u64,
    },
    /// The chain holds no hash of the block.
    #[error("the chain holds no hash of the block {block}")]
    NoHash {
        /// The block whose hash is missing.
        block: u64,
    },
    /// The chain did not answer.
    #[error("the chain did not answer: {0}")]
    Chain(String),
}

/// Why a round did not happen.
#[derive(Debug, Error)]
pub enum RoundError {
    /// The chain did not answer.
    #[error("the chain did not answer: {0}")]
    Chain(String),
    /// The seed of the round is not ready.
    #[error("the seed of the round is not ready: {0}")]
    Seed(#[from] SeedNotAvailable),
    /// The task of the round is not known.
    #[error("the task of the round cannot be read: {0}")]
    Task(#[from] TaskError),
    /// The evaluation in the sandbox failed.
    #[error("the evaluation of the round failed: {0}")]
    Evaluation(String),
    /// The store of the validator failed.
    #[error("the store of the validator failed: {0}")]
    Store(#[from] StoreError),
}

/// The reader of the chain (section 6.6).
#[async_trait]
pub trait ChainReader: Send + Sync {
    /// Read the state of the subnet and the hashes of the blocks that are asked for.
    ///
    /// # Errors
    ///
    /// Returns [`SidecarError`] when the sidecar does not answer.
    async fn snapshot(
        &self,
        netuid: u16,
        block_hashes: &[u64],
    ) -> Result<ChainSnapshot, SidecarError>;
}

/// The chain of the subnet, read through the sidecar.
#[derive(Clone)]
pub struct SidecarChain {
    sidecar: Arc<dyn Sidecar>,
}

impl SidecarChain {
    /// The chain of the sidecar of the validator.
    #[must_use]
    pub fn new(sidecar: Arc<dyn Sidecar>) -> Self {
        Self { sidecar }
    }
}

#[async_trait]
impl ChainReader for SidecarChain {
    async fn snapshot(
        &self,
        netuid: u16,
        block_hashes: &[u64],
    ) -> Result<ChainSnapshot, SidecarError> {
        self.sidecar
            .sync_chain(SyncRequest {
                netuid,
                block_hashes: block_hashes.to_vec(),
                trust_metagraph_senders: true,
            })
            .await
    }
}

/// The seed of the result of a round (section 6.10).
///
/// The seed is the hash of the deadline block of the round, and the block must be
/// finalized before the seed may be used. The seed holds sixteen bytes; the seeds of
/// the sets and the lottery of the de-duplication use the thirty-two bytes that
/// `expand_chain_seed` derives from it.
///
/// # Errors
///
/// Returns [`SeedNotAvailable`] when the block is not finalized, when the chain holds
/// no hash of it, or when the chain does not answer.
pub async fn derive_result_seed(
    chain: &dyn ChainReader,
    netuid: u16,
    round_id: u64,
) -> Result<[u8; 16], SeedNotAvailable> {
    let block = deadline_block(round_id);
    let snapshot = chain
        .snapshot(netuid, &[block])
        .await
        .map_err(|error| SeedNotAvailable::Chain(error.to_string()))?;
    if snapshot.finalized_block < block {
        return Err(SeedNotAvailable::NotFinalized { block });
    }
    let hash = snapshot
        .block_hashes
        .get(&block.to_string())
        .ok_or(SeedNotAvailable::NoHash { block })?;
    if hash.is_empty() {
        // The chain holds no hash of the block; the seed of an empty hash would be the
        // same in every round, and the hidden sets would be known before the round.
        return Err(SeedNotAvailable::NoHash { block });
    }
    Ok(blake2b128(hash.as_bytes()))
}

/// The seed of the public sets of a round (section 3.1).
///
/// The seed is the hash of the block that opens the round.
fn derive_public_seed(snapshot: &ChainSnapshot, round_id: u64) -> Result<[u8; 16], RoundError> {
    let block = round_start_block(round_id);
    let hash = snapshot
        .block_hashes
        .get(&block.to_string())
        .ok_or(RoundError::Seed(SeedNotAvailable::NoHash { block }))?;
    if hash.is_empty() {
        return Err(RoundError::Seed(SeedNotAvailable::NoHash { block }));
    }
    Ok(blake2b128(hash.as_bytes()))
}

/// The evaluation of a round (section 8.4), behind a seam.
///
/// The trait lets a test of the round run without a container, and it keeps the runner
/// free of the sandbox.
#[async_trait]
pub trait RoundEvaluator: Send + Sync {
    /// Measure the anchor of the task.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxFailure`] when the container does not open or when the anchor
    /// does not repeat.
    async fn measure_anchor(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure>;

    /// Measure one candidate.
    async fn evaluate_candidate(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        miner: &MinerIdentity,
        sets: &ParamSets,
        anchor: &Measurement,
        rows: &AnchorRows,
    ) -> EvalResult;

    /// Check that the champion still holds on the verify sets.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxFailure`] when the container does not open or when a statement
    /// of the champion fails.
    async fn verify_champion(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[ParamSet],
        rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure>;
}

#[async_trait]
impl RoundEvaluator for Evaluator {
    async fn measure_anchor(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        Evaluator::measure_anchor(self, task, sets).await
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
        Evaluator::evaluate_candidate(self, task, solution, miner, sets, anchor, rows).await
    }

    async fn verify_champion(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[ParamSet],
        rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure> {
        Evaluator::verify_champion(self, task, solution, verify_sets, rows).await
    }
}

/// One miner of the metagraph that the validator may ask.
#[derive(Debug, Clone)]
struct Miner {
    /// The address and the hotkey of the miner.
    endpoint: MinerEndpoint,
    /// The identity of the miner in the metagraph.
    identity: MinerIdentity,
}

/// The answer of one miner.
struct Answer {
    /// The miner that answered.
    miner: Miner,
    /// The solution of the miner, if it answered.
    solution: Option<Solution>,
}

/// What the chain and the task give to the round before it asks the miners.
struct RoundSetup {
    /// The task of the round.
    task: TaskSpec,
    /// The state of the subnet at the block that opens the round.
    snapshot: ChainSnapshot,
    /// Whether the round started after its deadline block.
    late_start: bool,
    /// The least number of weights the chain allows.
    min_allowed_weights: u32,
    /// The seed of the public sets, in sixteen bytes.
    public_seed: [u8; 16],
    /// The seed of the public sets, in thirty-two bytes.
    pub public_seed32: [u8; 32],
    /// The public sets of the round.
    pub public_sets: Vec<ParamSet>,
    /// The time left until the deadline block of the round.
    pub time_left: Duration,
    /// The instant the evaluation of the round must end (section 3.2).
    pub eval_deadline: Instant,
}

/// The scores of the candidates of a round.
struct RoundScoring {
    /// The scored candidates of the round.
    entries: Vec<ScoredEntry>,
    /// What the champion of the task holds now, in the sets of this round.
    r_current_now: u64,
}

/// What the round knows about the task when it measures the candidates.
struct RoundContext<'a> {
    /// The task of the round.
    task: &'a TaskSpec,
    /// The sets of the round.
    sets: &'a ParamSets,
    /// The anchor of the task.
    anchor: &'a Measurement,
    /// The rows of the anchor.
    rows: &'a AnchorRows,
    /// The seed of the result of the round, in thirty-two bytes.
    result_seed32: &'a [u8; 32],
    /// The champion of the task, if the task holds one.
    champion_before: Option<&'a Champion>,
    /// The instant the evaluation of the round must end (section 3.2).
    eval_deadline: Instant,
}

/// The average of the tier of the task, after the update of a round.
struct TierUpdate {
    /// The state of the average of every tier.
    state: EmaState,
    /// The weights of the tier of the round: the average after the update of the round
    /// (section 7.6, step 4), left unchanged when the round skips the update. The record
    /// of the round carries this map as its `tier_weights`.
    weights: BTreeMap<String, f64>,
    /// Whether the store held no average before the round.
    cold_start: bool,
}

/// Where the round reports the events of the specification (section 7.6 names `NO_ELIGIBLE`).
type EventSink = Arc<dyn Fn(&str) + Send + Sync>;

/// The runner of a round (section 6.10).
pub struct RoundRunner {
    chain: Arc<dyn ChainReader>,
    client: Arc<MinerClient>,
    evaluator: Arc<dyn RoundEvaluator>,
    weights: Arc<WeightSetter>,
    store: Store,
    tasks: Arc<dyn TaskRegistry>,
    netuid: u16,
    owner_hotkey: Option<String>,
    finality_wait: Duration,
    eval_window: Option<Duration>,
    task_lock_digest: String,
    sandbox_image_digest: String,
    events: EventSink,
}

impl RoundRunner {
    /// Build the runner.
    #[must_use]
    pub fn new(
        chain: Arc<dyn ChainReader>,
        client: Arc<MinerClient>,
        evaluator: Arc<dyn RoundEvaluator>,
        weights: Arc<WeightSetter>,
        store: Store,
        tasks: Arc<dyn TaskRegistry>,
        netuid: u16,
    ) -> Self {
        Self {
            chain,
            client,
            evaluator,
            weights,
            store,
            tasks,
            netuid,
            owner_hotkey: None,
            finality_wait: FINALITY_WAIT,
            eval_window: None,
            task_lock_digest: String::new(),
            sandbox_image_digest: String::new(),
            events: Arc::new(|event| eprintln!("tera-validator: {event}")),
        }
    }

    /// The runner that does not ask the subnet owner.
    ///
    /// The owner of the subnet holds the weights of the subnet itself, so it is no
    /// candidate of a round (section 3.1).
    #[must_use]
    pub fn with_owner_hotkey(mut self, owner_hotkey: Option<String>) -> Self {
        self.owner_hotkey = owner_hotkey;
        self
    }

    /// The runner that records the digests of the lock of the tasks and of the image of
    /// the round (section 6.1).
    #[must_use]
    pub fn with_digests(
        mut self,
        task_lock_digest: impl Into<String>,
        sandbox_image_digest: impl Into<String>,
    ) -> Self {
        self.task_lock_digest = task_lock_digest.into();
        self.sandbox_image_digest = sandbox_image_digest.into();
        self
    }

    /// The runner that reports the events of the round to a sink instead of stderr.
    #[must_use]
    pub fn with_event_sink(mut self, sink: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.events = Arc::new(sink);
        self
    }

    /// The runner that asks the chain for the finality of the deadline block in another
    /// rhythm.
    ///
    /// The wait is the seam of a test that runs a round without the wait of the chain.
    #[must_use]
    pub fn with_finality_wait(mut self, finality_wait: Duration) -> Self {
        self.finality_wait = finality_wait;
        self
    }

    /// The runner that measures the evaluation window from another duration.
    ///
    /// The window is the seam of a test that overruns the evaluation of a round without
    /// waiting for the blocks of the chain to pass.
    #[must_use]
    pub fn with_eval_window(mut self, eval_window: Duration) -> Self {
        self.eval_window = Some(eval_window);
        self
    }

    /// The round the chain is in.
    ///
    /// # Errors
    ///
    /// Returns [`RoundError`] when the chain does not answer.
    pub async fn current_round(&self) -> Result<u64, RoundError> {
        let snapshot = self
            .chain
            .snapshot(self.netuid, &[])
            .await
            .map_err(|error| RoundError::Chain(error.to_string()))?;
        Ok(round_of_block(snapshot.block))
    }

    /// Run one round (section 3.1).
    ///
    /// # Errors
    ///
    /// Returns [`RoundError`] when the chain does not answer, when the seed of the
    /// round is not ready, when the task of the round is not known, when the
    /// evaluation in the sandbox fails, or when the store cannot be written.
    pub async fn run(&self, round_id: u64) -> Result<RoundRecord, RoundError> {
        if let Some(record) = self.store.load_round(round_id)? {
            // The record is the proof that the round happened: a repeated run returns it
            // without submitting weights or moving any state again. The champion is saved
            // after the record; if the run stopped between the two writes, the repeated
            // run finishes the save. A newer champion of a later round is left alone.
            if let Some(champion) = record.champion_after.as_ref() {
                let stored = self.store.load_champion(&record.task_id)?;
                if stored.as_ref() != Some(champion) && stored == record.champion_before {
                    self.store.save_champion(champion)?;
                }
            }
            return Ok(record);
        }
        let setup = self.setup(round_id).await?;
        let task = setup.task;
        let champion_before = self.store.load_champion(&task.task_id)?;

        let miners = self.miners_of(&setup.snapshot);
        let answers = self
            .collect(
                miners,
                &task,
                round_id,
                &setup.public_sets,
                setup.time_left,
                champion_before.as_ref(),
            )
            .await;

        let result_seed = self.result_seed_of(round_id, setup.time_left).await?;
        let result_seed32 = expand_chain_seed(&result_seed);
        let sets = build_sets(&task, &setup.public_seed32, &result_seed32);

        let (anchor, rows) = self
            .evaluator
            .measure_anchor(&task, &sets)
            .await
            .map_err(|failure| RoundError::Evaluation(failure.to_string()))?;

        let context = RoundContext {
            task: &task,
            sets: &sets,
            anchor: &anchor,
            rows: &rows,
            result_seed32: &result_seed32,
            champion_before: champion_before.as_ref(),
            eval_deadline: setup.eval_deadline,
        };
        let mut scoring = self.score(&context, &answers).await?;
        self.verify(&task, &mut scoring.entries, &sets, &rows)
            .await?;

        let champion_after = next_champion(
            champion_before.as_ref(),
            &scoring.entries,
            Some(scoring.r_current_now),
            round_id,
        )
        .map(|mut champion| {
            // The scoring of the section 7.7 leaves the task of the champion empty
            // when the round has no champion yet; the task of the round is the task
            // of the champion (F-18).
            champion.task_id.clone_from(&task.task_id);
            champion
        });

        // The tier of the task holds the average of the miners of the round (section 7.6).
        let tier_update = self.tier_average(&task, &scoring.entries, &answers, round_id)?;
        let state = tier_update.state;
        let updated = tier_update.weights;
        let combined = combine_tiers(&state.tiers);
        let vector = weight_vector(
            &combined,
            usize::try_from(setup.min_allowed_weights).unwrap_or(0),
        );

        // The weights of the round are submitted before the record is written, so that
        // the record carries the answer of the chain (section 6.10).
        let submitted = if setup.late_start || vector.is_empty() {
            None
        } else {
            Some(self.weights.submit(&vector).await)
        };

        let record = RoundRecord {
            round_id,
            task_id: task.task_id.clone(),
            public_seed_hex: hex_of(&setup.public_seed),
            result_seed_hex: hex_of(&result_seed),
            task_lock_digest: self.task_lock_digest.clone(),
            sandbox_image_digest: self.sandbox_image_digest.clone(),
            arch: std::env::consts::ARCH.to_string(),
            anchor,
            champion_before,
            champion_after: champion_after.clone(),
            entries: scoring.entries,
            tier_weights: updated,
            submitted,
            late_start: setup.late_start,
            ema_cold_start: tier_update.cold_start,
        };

        self.store.save_ema(&state)?;
        // The record is written before the champion: the average is already guarded by
        // `last_update_round`, and a run that stops before the record leaves the champion
        // untouched so the repeated round counts the champion once. A run that stops
        // between the record and the champion is finished by the repeated run.
        self.store.save_round(&record)?;
        if let Some(champion) = champion_after.as_ref() {
            self.store.save_champion(champion)?;
        }

        Ok(record)
    }

    /// Read the chain, the task, and the public seed of the round (section 3.1).
    async fn setup(&self, round_id: u64) -> Result<RoundSetup, RoundError> {
        let task_id = task_for_round(round_id).to_string();
        let task = self.tasks.task(&task_id)?;
        let deadline = deadline_block(round_id);

        let snapshot = self
            .chain
            .snapshot(self.netuid, &[round_start_block(round_id)])
            .await
            .map_err(|error| RoundError::Chain(error.to_string()))?;

        let public_seed = derive_public_seed(&snapshot, round_id)?;
        let public_seed32 = expand_chain_seed(&public_seed);
        let public_sets: Vec<ParamSet> = (0..PUBLIC_SETS)
            .map(|index| sample_sets(&task, SeedTag::Public, &public_seed32, index))
            .collect();
        let eval_window = self
            .eval_window
            .unwrap_or_else(|| eval_budget(snapshot.block, round_id));

        Ok(RoundSetup {
            task,
            late_start: snapshot.block > deadline,
            min_allowed_weights: snapshot.hyperparameters.min_allowed_weights,
            public_seed,
            public_seed32,
            public_sets,
            time_left: collect_budget(snapshot.block, deadline),
            eval_deadline: Instant::now() + eval_window,
            snapshot,
        })
    }

    /// Measure the candidates of the round and compute their scores (sections 7.2 to 7.5).
    async fn score(
        &self,
        context: &RoundContext<'_>,
        answers: &[Answer],
    ) -> Result<RoundScoring, RoundError> {
        let RoundContext {
            task,
            sets,
            anchor,
            rows,
            result_seed32,
            champion_before,
            ..
        } = context;
        let l0 = node_count_of(task)?;

        // The champion of the task is measured again on the sets of this round, so that
        // the ratchet of the section 7.7 knows what it holds now (section 6.10).
        let champion_measure = match champion_before {
            Some(champion) => Some(
                self.evaluator
                    .evaluate_candidate(
                        task,
                        &champion.solution,
                        &champion_identity(),
                        sets,
                        anchor,
                        rows,
                    )
                    .await,
            ),
            None => None,
        };
        // The ratchet of the section 7.7 needs what the champion holds now: the champion
        // is measured again on the sets of this round, and a round without a champion
        // takes the anchor of the task as its baseline.
        let r_current_now = champion_measure
            .as_ref()
            .and_then(|result| result.measurement.as_ref())
            .map_or(anchor.r, |measurement| measurement.r);

        // The candidates are evaluated in the order of the lottery of the section 3.2,
        // and at most MAX_EVAL_PER_ROUND of them are evaluated.
        let mut candidates: Vec<&Answer> = answers
            .iter()
            .filter(|answer| answer.solution.is_some())
            .collect();
        candidates.sort_by_key(|answer| {
            lottery_key(result_seed32, &public_key_of(&answer.miner.identity.hotkey))
        });
        candidates.truncate(MAX_EVAL_PER_ROUND);

        let outcomes = self.evaluate_candidates(context, &candidates).await;
        let mut results: Vec<EvalResult> = Vec::with_capacity(candidates.len());
        let mut keys: Vec<[u8; 32]> = Vec::with_capacity(candidates.len());
        for (answer, outcome) in candidates.iter().zip(outcomes) {
            let Some(result) = outcome else {
                // The window ended before the candidate was admitted: the candidate is
                // skipped and its tier average stays unchanged (section 3.2).
                continue;
            };
            results.push(result);
            keys.push(public_key_of(&answer.miner.identity.hotkey));
        }

        let gate: Vec<bool> = results.iter().map(is_gate_ok).collect();
        let scores: Vec<f64> = results
            .iter()
            .zip(gate.iter())
            .map(|(result, gate_ok)| score_of(result, *gate_ok, anchor, l0))
            .collect();

        let factors = dedup_factors(
            &results,
            &keys,
            &gate,
            &scores,
            champion_measure.as_ref(),
            *champion_before,
            result_seed32,
        );

        let entries = results
            .into_iter()
            .enumerate()
            .map(|(index, result)| {
                let (d, e) = factors[index];
                ScoredEntry {
                    result,
                    gate_ok: gate[index],
                    i: scores[index],
                    d,
                    e,
                    verified: false,
                }
            })
            .collect();

        Ok(RoundScoring {
            entries,
            r_current_now,
        })
    }

    /// Measure the candidates of the round, at most `MAX_CONCURRENT_SANDBOXES` at once.
    ///
    /// A candidate is admitted only while the evaluation window is open and a sandbox is
    /// free; the candidates that were not admitted keep the slot at `None` and are skipped.
    async fn evaluate_candidates(
        &self,
        context: &RoundContext<'_>,
        candidates: &[&Answer],
    ) -> Vec<Option<EvalResult>> {
        // The context is shared with every spawned evaluation, so that a candidate clones
        // the pointers and not the rows of the anchor.
        let task = Arc::new(context.task.clone());
        let sets = Arc::new(context.sets.clone());
        let anchor = Arc::new(context.anchor.clone());
        let rows = Arc::new(context.rows.clone());
        let eval_deadline = context.eval_deadline;
        let mut outcomes: Vec<Option<EvalResult>> = candidates.iter().map(|_| None).collect();
        let mut tasks = tokio::task::JoinSet::new();
        let mut next = 0;
        loop {
            while tasks.len() < MAX_CONCURRENT_SANDBOXES
                && next < candidates.len()
                && Instant::now() < eval_deadline
            {
                let Some(answer) = candidates.get(next) else {
                    break;
                };
                let Some(solution) = answer.solution.clone() else {
                    next += 1;
                    continue;
                };
                let index = next;
                next += 1;
                let evaluator = Arc::clone(&self.evaluator);
                let task = Arc::clone(&task);
                let miner = answer.miner.identity.clone();
                let sets = Arc::clone(&sets);
                let anchor = Arc::clone(&anchor);
                let rows = Arc::clone(&rows);
                tasks.spawn(async move {
                    let result = evaluator
                        .evaluate_candidate(&task, &solution, &miner, &sets, &anchor, &rows)
                        .await;
                    (index, result)
                });
            }
            let Some(joined) = tasks.join_next().await else {
                break;
            };
            if let Ok((index, result)) = joined {
                outcomes[index] = Some(result);
            }
        }
        outcomes
    }

    /// Verify the first candidate that holds on the verify sets (section 6.10).
    async fn verify(
        &self,
        task: &TaskSpec,
        entries: &mut [ScoredEntry],
        sets: &ParamSets,
        rows: &AnchorRows,
    ) -> Result<(), RoundError> {
        let mut order: Vec<usize> = (0..entries.len()).collect();
        order.sort_by_key(|index| {
            entries[*index]
                .result
                .measurement
                .as_ref()
                .map_or(u64::MAX, |measurement| measurement.r)
        });
        for index in order {
            if !entries[index].gate_ok {
                continue;
            }
            let Some(solution) = entries[index].result.solution.clone() else {
                continue;
            };
            let holds = self
                .evaluator
                .verify_champion(task, &solution, sets.of(SetTag::Verify), rows)
                .await
                .map_err(|failure| RoundError::Evaluation(failure.to_string()))?;
            if holds {
                entries[index].verified = true;
                break;
            }
        }
        Ok(())
    }

    /// The average of the tier of the task, after the update of the round (section 7.6).
    fn tier_average(
        &self,
        task: &TaskSpec,
        entries: &[ScoredEntry],
        answers: &[Answer],
        round_id: u64,
    ) -> Result<TierUpdate, RoundError> {
        let mut state = self.store.load_ema()?;
        // A missing file and a repaired file both leave the average empty, and both are a
        // cold start (section 6.10).
        let cold_start = state.is_empty();
        let tier = tier_name_of(task.tier);
        let mut tier_scores: BTreeMap<String, f64> = BTreeMap::new();
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for entry in entries {
            let hotkey = entry.result.miner.hotkey.clone();
            if entry
                .result
                .reject_reason
                .is_some_and(|reason| reason == tera_core::error::RejectReason::SandboxFailure)
            {
                // The infrastructure failed; the miner is left out of the update.
                continue;
            }
            tier_scores.insert(hotkey.clone(), entry.e);
            touched.insert(hotkey);
        }
        for answer in answers {
            if answer.solution.is_some() {
                // The miner answered, so it was reached; the miners that the round did
                // not reach are not in the answers.
                continue;
            }
            tier_scores.insert(answer.miner.identity.hotkey.clone(), 0.0);
            touched.insert(answer.miner.identity.hotkey.clone());
        }
        let previous = state.tier(&tier);
        if state.last_update_round.get(&tier) == Some(&round_id) {
            // The average already took this round (a repeated round after a crash
            // between the average and the record): a second update would count the
            // same data twice.
            return Ok(TierUpdate {
                state,
                weights: previous,
                cold_start,
            });
        }
        let n_miners = entries.len().max(1);
        let new_weights = tier_weights(&tier_scores, n_miners);
        // The step 5 of the section 7.6: a round in which no miner is eligible skips the
        // update, so that a round without an improvement never erodes the tier.
        if new_weights.is_empty() {
            (self.events)(&format!(
                "NO_ELIGIBLE: the round {round_id} finds no eligible miner in the tier {tier}; the tier keeps its average"
            ));
            return Ok(TierUpdate {
                state,
                weights: previous,
                cold_start,
            });
        }
        let updated = ema_update(&previous, &new_weights, ETA, &touched);
        state.tiers.insert(tier.clone(), updated.clone());
        state.last_update_round.insert(tier.clone(), round_id);
        Ok(TierUpdate {
            state,
            weights: updated,
            cold_start,
        })
    }

    /// The miners of the metagraph that the round asks, without the subnet owner.
    fn miners_of(&self, snapshot: &ChainSnapshot) -> Vec<Miner> {
        let mut miners = Vec::new();
        for neuron in &snapshot.neurons {
            let Some(axon) = neuron.axon.as_deref() else {
                continue;
            };
            let Ok(address) = axon.parse::<SocketAddr>() else {
                continue;
            };
            if self
                .owner_hotkey
                .as_deref()
                .is_some_and(|owner| canonical_hotkey(owner) == canonical_hotkey(&neuron.hotkey))
            {
                continue;
            }
            miners.push(Miner {
                endpoint: MinerEndpoint {
                    hotkey: neuron.hotkey.clone(),
                    address,
                },
                identity: MinerIdentity {
                    uid: neuron.uid,
                    hotkey: neuron.hotkey.clone(),
                    coldkey: neuron.coldkey.clone(),
                },
            });
        }
        miners
    }

    /// Ask every miner of the round.
    async fn collect(
        &self,
        miners: Vec<Miner>,
        task: &TaskSpec,
        round_id: u64,
        public_sets: &[ParamSet],
        time_left: Duration,
        champion: Option<&Champion>,
    ) -> Vec<Answer> {
        let mut tasks = tokio::task::JoinSet::new();
        for miner in miners {
            let client = Arc::clone(&self.client);
            let request = request_of(task, round_id, public_sets, time_left, champion);
            tasks.spawn(async move {
                let answer = client.optimize(&miner.endpoint, &request).await;
                (miner, answer)
            });
        }
        let mut answers = Vec::new();
        while let Some(joined) = tasks.join_next().await {
            let Ok((miner, answer)) = joined else {
                continue;
            };
            let solution = answer.ok().map(|response| response.solution);
            answers.push(Answer { miner, solution });
        }
        answers
    }

    /// The seed of the result of the round, after the deadline block is finalized.
    ///
    /// The wait covers the time that is left until the deadline block and the lag of the
    /// finality behind it, so a round that starts at the opening of its round waits for
    /// its deadline block instead of giving up (section 3.1, steps 3 and 4).
    async fn result_seed_of(
        &self,
        round_id: u64,
        time_left: Duration,
    ) -> Result<[u8; 16], RoundError> {
        let block = deadline_block(round_id);
        let budget = time_left + FINALITY_SLACK;
        let wait = self.finality_wait.as_millis().max(1);
        let attempts = u32::try_from(budget.as_millis() / wait)
            .unwrap_or(u32::MAX)
            .max(1);
        for attempt in 0..attempts {
            match derive_result_seed(self.chain.as_ref(), self.netuid, round_id).await {
                Ok(seed) => return Ok(seed),
                Err(SeedNotAvailable::NotFinalized { .. }) => {
                    if attempt + 1 < attempts {
                        tokio::time::sleep(self.finality_wait).await;
                    }
                }
                Err(error) => return Err(RoundError::Seed(error)),
            }
        }
        Err(RoundError::Seed(SeedNotAvailable::NotFinalized { block }))
    }
}

/// The request the validator sends to a miner (section 5.3).
///
/// The deadline of the request is the time that is left until the deadline block of the
/// round, so a miner knows how long it has to answer.
fn request_of(
    task: &TaskSpec,
    round_id: u64,
    public_sets: &[ParamSet],
    time_left: Duration,
    champion: Option<&Champion>,
) -> OptimizeRequest {
    OptimizeRequest {
        schema_version: SchemaVersion::current(),
        request_id: Uuid::new_v4(),
        task_id: task.task_id.clone(),
        round_id,
        deadline_unix_ms: deadline_in_ms(time_left),
        dataset_id: task.dataset_id.clone(),
        ddl: task.ddl.clone(),
        param_specs: task.param_specs.clone(),
        public_params: public_sets
            .iter()
            .map(|set| public_params_of(task, set))
            .collect(),
        result_order: task.result_order,
        baseline: Solution {
            rewritten_sql: task.query.clone(),
            new_indexes: Vec::new(),
        },
        baseline_plan: None,
        champion: champion.map(|champion| champion.solution.clone()),
        champion_buffers: None,
        limits: Limits {
            max_new_indexes: u32::try_from(MAX_NEW_INDEXES).unwrap_or(u32::MAX),
            max_sql_bytes: u32::try_from(tera_sql::MAX_SQL_BYTES).unwrap_or(u32::MAX),
            statement_timeout_ms: task.statement_timeout_ms,
        },
    }
}

/// Whether the candidate passed the gate of the section 7.2.
///
/// A candidate that was measured but did not improve the anchor keeps the gate at one: the
/// section 5.5 gives `NO_IMPROVEMENT` the gate `G=1` and the score `I=0`, so the candidate
/// takes part in the round with a score of zero. Only the reasons that set the gate to zero
/// close it.
fn is_gate_ok(result: &EvalResult) -> bool {
    result.measurement.is_some()
        && result
            .reject_reason
            .is_none_or(|reason| !reason.sets_gate_zero())
}

/// The sets of a round: the public, the hidden, and the verify sets (section 3.2).
fn build_sets(task: &TaskSpec, public_seed32: &[u8; 32], result_seed32: &[u8; 32]) -> ParamSets {
    let public_sets: Vec<ParamSet> = (0..PUBLIC_SETS)
        .map(|index| sample_sets(task, SeedTag::Public, public_seed32, index))
        .collect();
    let hidden_sets: Vec<ParamSet> = (0..HIDDEN_SETS)
        .map(|index| sample_sets(task, SeedTag::Hidden, result_seed32, index))
        .collect();
    let verify_sets: Vec<ParamSet> = (HIDDEN_SETS..HIDDEN_SETS + VERIFY_SETS)
        .map(|index| sample_sets(task, SeedTag::Hidden, result_seed32, index))
        .collect();
    ParamSets::new(public_sets, hidden_sets, verify_sets)
}

/// The raw score of one candidate (section 7.2).
fn score_of(result: &EvalResult, gate_ok: bool, anchor: &Measurement, l0: u32) -> f64 {
    let Some(measurement) = result.measurement.as_ref() else {
        return 0.0;
    };
    raw_score(
        gate_ok,
        anchor.r,
        measurement.r,
        anchor.c,
        measurement.c,
        measurement.index_ratio,
        l0,
        result.node_count.unwrap_or(l0),
    )
    .unwrap_or(0.0)
}

/// The factors of the de-duplication of the candidates (section 7.5).
///
/// The de-duplication clusters the candidates, and it gives every candidate its factor `d`
/// and its effective score `e`. The candidates that hold no measurement are left out of the
/// clusters, and they keep the factors of zero.
fn dedup_factors(
    results: &[EvalResult],
    keys: &[[u8; 32]],
    gate: &[bool],
    scores: &[f64],
    champion_measure: Option<&EvalResult>,
    champion_before: Option<&Champion>,
    result_seed32: &[u8; 32],
) -> Vec<(f64, f64)> {
    let mut scoring: Vec<ScoringEntry<'_>> = Vec::new();
    let mut index_of_result: Vec<usize> = Vec::new();
    for (index, result) in results.iter().enumerate() {
        let Some(measurement) = result.measurement.as_ref() else {
            continue;
        };
        scoring.push(ScoringEntry {
            hotkey: &result.miner.hotkey,
            coldkey: &result.miner.coldkey,
            canonical_hash: result.canonical_hash.as_deref(),
            plan_shape_hash: measurement.plan_shape_hash.as_str(),
            gate_ok: gate[index],
            score: scores[index],
            hotkey_public_key: &keys[index],
        });
        index_of_result.push(index);
    }
    let champion_ref = champion_measure.and_then(|result| {
        result.measurement.as_ref().map(|measurement| ChampionRef {
            canonical_hash: result.canonical_hash.as_deref(),
            plan_shape_hash: measurement.plan_shape_hash.as_str(),
        })
    });
    let plateau =
        champion_before.is_some_and(|champion| champion.rounds_unchanged >= PLATEAU_TASK_ROUNDS);
    let deduped = dedup(&scoring, champion_ref, plateau, result_seed32);
    let mut factors = vec![(0.0_f64, 0.0_f64); results.len()];
    for (position, index) in index_of_result.iter().enumerate() {
        factors[*index] = (deduped[position].dedup, deduped[position].score);
    }
    factors
}

/// The identity the measurement of the champion carries.
fn champion_identity() -> MinerIdentity {
    MinerIdentity {
        uid: 0,
        hotkey: String::new(),
        coldkey: String::new(),
    }
}

/// The name of a tier, as the state of the average holds it.
fn tier_name_of(tier: Tier) -> String {
    match tier {
        Tier::Analytical => "analytical".to_string(),
        Tier::JoinOrder => "join_order".to_string(),
        Tier::IndexTuning => "index_tuning".to_string(),
    }
}

/// The number of nodes of the anchor query of the task.
fn node_count_of(task: &TaskSpec) -> Result<u32, RoundError> {
    let guard = tera_sql::check_query(&task.query, task, tera_sql::MAX_SQL_BYTES);
    if guard.node_count == 0 {
        return Err(RoundError::Evaluation(
            "the anchor query of the task holds no node".to_string(),
        ));
    }
    Ok(guard.node_count)
}

/// The public parameters of one set, as the wire of the validator writes them.
fn public_params_of(task: &TaskSpec, set: &ParamSet) -> Map<String, Value> {
    let values = set.ordered(task);
    let mut params = Map::new();
    for (spec, value) in task.param_specs.iter().zip(values) {
        params.insert(spec.name.as_str().to_string(), param_value_of(&value));
    }
    params
}

/// The value of a parameter, as the wire of the validator writes it.
fn param_value_of(value: &ParamValue) -> Value {
    match value {
        ParamValue::Integer(value) => Value::from(*value),
        ParamValue::Text(value) | ParamValue::Date(value) => Value::String(value.clone()),
        ParamValue::DateWindow { start, end } => Value::String(format!("{start}/{end}")),
    }
}

/// The deadline of the request, in milliseconds since the epoch.
fn deadline_in_ms(timeout: Duration) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    let now_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
    let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
    now_ms.saturating_add(timeout_ms)
}

/// The bytes of a seed, in hex.
fn hex_of(seed: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut hex = String::with_capacity(seed.len() * 2);
    for byte in seed {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{
        ChainReader, SeedNotAvailable, collect_budget, derive_result_seed, eval_budget, hex_of,
        is_gate_ok, tier_name_of,
    };
    use tera_core::types::Tier;
    use tera_scoring::constants::{MAX_EVAL_PER_ROUND, PLATEAU_TASK_ROUNDS};
    use tera_sidecar_client::{ChainSnapshot, Hyperparameters, SidecarError};

    /// A chain that answers with a fixed state.
    struct FixedChain {
        snapshot: ChainSnapshot,
    }

    #[async_trait::async_trait]
    impl ChainReader for FixedChain {
        async fn snapshot(
            &self,
            _netuid: u16,
            block_hashes: &[u64],
        ) -> Result<ChainSnapshot, SidecarError> {
            let mut snapshot = self.snapshot.clone();
            let mut hashes = BTreeMap::new();
            for block in block_hashes {
                let hash = snapshot
                    .block_hashes
                    .get(&block.to_string())
                    .cloned()
                    .unwrap_or_default();
                hashes.insert(block.to_string(), hash);
            }
            snapshot.block_hashes = hashes;
            Ok(snapshot)
        }
    }

    /// A chain whose deadline block carries the hash.
    fn chain_with_the_hash(hash: &str) -> FixedChain {
        let mut block_hashes = BTreeMap::new();
        block_hashes.insert("50".to_string(), hash.to_string());
        FixedChain {
            snapshot: ChainSnapshot {
                block: 60,
                finalized_block: 60,
                block_hashes,
                neurons: Vec::new(),
                hyperparameters: Hyperparameters {
                    weights_version: 1,
                    min_allowed_weights: 0,
                    commit_reveal_weights_enabled: true,
                    tempo: 360,
                    weights_rate_limit: 100,
                },
                blocks_since_last_weights: BTreeMap::new(),
            },
        }
    }

    #[tokio::test]
    async fn a_block_without_a_hash_has_no_seed() {
        // The seed of an empty hash would be the same in every round, and the hidden sets
        // would be known before the round starts.
        let chain = chain_with_the_hash("");

        let error = derive_result_seed(&chain, 1, 0)
            .await
            .expect_err("the seed of a block without a hash is not ready");

        assert_eq!(error, SeedNotAvailable::NoHash { block: 50 });
    }

    #[tokio::test]
    async fn the_seed_of_the_deadline_block_is_the_hash_of_the_block() {
        let chain = chain_with_the_hash("0xaa");

        let seed = derive_result_seed(&chain, 1, 0)
            .await
            .expect("the seed of the deadline block is ready");

        assert_eq!(seed.len(), 16);
        assert_ne!(seed, [0_u8; 16]);
    }

    #[test]
    fn the_time_that_is_left_until_the_deadline_block_is_the_window_of_the_round() {
        // The round 0 opens at the block 0 and its deadline block is the block 50.
        assert_eq!(collect_budget(0, 50).as_secs(), 600);
        assert_eq!(collect_budget(10, 50).as_secs(), 480);
        assert_eq!(collect_budget(50, 50).as_secs(), 0);
        assert_eq!(collect_budget(60, 50).as_secs(), 0);
    }

    #[test]
    fn the_evaluation_ends_before_the_next_round_starts() {
        // The round 0 opens at the block 0 and the round 1 opens at the block 120; the
        // evaluation must end ten blocks earlier, at the block 110.
        assert_eq!(eval_budget(0, 0).as_secs(), 110 * 12);
        assert_eq!(eval_budget(50, 0).as_secs(), 60 * 12);
        assert_eq!(eval_budget(10, 0).as_secs(), 100 * 12);
        assert_eq!(eval_budget(110, 0).as_secs(), 0);
        assert_eq!(eval_budget(115, 0).as_secs(), 0);
    }

    #[test]
    fn the_seed_of_a_round_is_the_hash_of_its_deadline_block() {
        let seed = [7_u8; 16];
        assert_eq!(hex_of(&seed), "07".repeat(16));
    }

    #[test]
    fn the_tiers_hold_the_names_of_the_state() {
        assert_eq!(tier_name_of(Tier::Analytical), "analytical");
        assert_eq!(tier_name_of(Tier::JoinOrder), "join_order");
        assert_eq!(tier_name_of(Tier::IndexTuning), "index_tuning");
    }

    #[test]
    fn the_limits_of_the_round_follow_the_scoring() {
        assert_eq!(MAX_EVAL_PER_ROUND, 16);
        assert_eq!(PLATEAU_TASK_ROUNDS, 6);
    }

    #[test]
    fn a_candidate_without_a_measurement_did_not_pass_the_gate() {
        let result = tera_core::types::EvalResult {
            miner: tera_core::types::MinerIdentity {
                uid: 1,
                hotkey: "hotkey".to_string(),
                coldkey: "coldkey".to_string(),
            },
            reject_reason: Some(tera_core::error::RejectReason::ResultMismatch),
            solution: None,
            canonical_hash: None,
            node_count: None,
            measurement: None,
        };
        assert!(!is_gate_ok(&result));
    }

    #[test]
    fn a_candidate_that_did_not_improve_the_anchor_keeps_the_gate() {
        // The section 5.5 gives `NO_IMPROVEMENT` the gate `G=1` and the score `I=0`.
        let result = tera_core::types::EvalResult {
            miner: tera_core::types::MinerIdentity {
                uid: 1,
                hotkey: "hotkey".to_string(),
                coldkey: "coldkey".to_string(),
            },
            reject_reason: Some(tera_core::error::RejectReason::NoImprovement),
            solution: None,
            canonical_hash: None,
            node_count: None,
            measurement: Some(tera_core::types::Measurement {
                r: 10_000,
                c: 1_000.0,
                per_set: Vec::new(),
                plan_shape_hash: "candidate".to_string(),
                new_index_bytes: 0,
                base_table_bytes: 0,
                index_ratio: 0.5,
                wall_ms: 1.0,
            }),
        };
        assert!(is_gate_ok(&result));
    }

    #[test]
    fn the_error_of_a_seed_names_the_block_that_waits() {
        assert_eq!(
            SeedNotAvailable::NotFinalized { block: 7 }.to_string(),
            "the block 7 is not finalized yet"
        );
    }
}
