//! The types the scoring, the validator, and the miner crates share
//! (Dokumentasi.md section 6.1 and section 6.10).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::RejectReason;
use crate::wire::{ParamSpec, ResultOrder, Solution};

/// The buffer counters of one measured run (section 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BufferCounts {
    /// The blocks read from the buffer cache.
    pub shared_hit: u64,
    /// The blocks read from the operating system.
    pub shared_read: u64,
    /// The blocks read from a temporary file.
    pub temp_read: u64,
    /// The blocks written to a temporary file.
    pub temp_written: u64,
}

impl BufferCounts {
    /// Every block the run touched (section 6.1).
    #[must_use]
    pub fn total(&self) -> u64 {
        self.shared_hit + self.shared_read + self.temp_read + self.temp_written
    }
}

/// One measured run of one parameter set (section 6.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetMeasurement {
    /// The buffer counters of the run.
    pub buffers: BufferCounts,
    /// The cost the planner estimated.
    pub planner_total_cost: f64,
    /// The plan of the run, in the JSON format of `EXPLAIN`.
    pub plan_json: Value,
    /// Whether the run repeated within the tolerance.
    pub stable: bool,
}

/// The measurement of a candidate over the three measured sets (section 6.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measurement {
    /// The median buffer count over the measured sets.
    pub r: u64,
    /// The median planner cost over the measured sets.
    pub c: f64,
    /// The measurement of every measured set.
    pub per_set: Vec<SetMeasurement>,
    /// The hash of the shape of the plan.
    pub plan_shape_hash: String,
    /// The bytes the new indexes take.
    pub new_index_bytes: u64,
    /// The bytes of the base table.
    pub base_table_bytes: u64,
    /// The size of the new indexes over the size of the base table; zero without a new index.
    pub index_ratio: f64,
    /// The wall clock time of the measurement; it is never scored.
    pub wall_ms: f64,
}

/// The kind of a parameter domain (section 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainKind {
    /// One value out of a list.
    Choice,
    /// An integer in a range.
    IntRange,
    /// A date in a range.
    DateRange,
    /// A window of dates.
    DateWindow,
    /// A text built from a template.
    TextTemplate,
}

/// The values a parameter may take (section 6.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamDomain {
    /// The name of the parameter.
    pub name: String,
    /// The kind of the domain.
    pub kind: DomainKind,
    /// The parameters of the domain, as the task spec writes them.
    pub spec: toml::Table,
}

/// The kind of a result column (section 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    /// An integer.
    Int,
    /// An exact number.
    Numeric,
    /// Text.
    Text,
    /// A date.
    Date,
    /// A timestamp.
    Timestamp,
    /// A boolean.
    Bool,
}

/// One column of the result of a task (section 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnSpec {
    /// The kind of the column.
    pub kind: ColumnKind,
    /// The digits a numeric column is rounded to.
    pub round_digits: Option<u8>,
}

/// The tier of a task (section 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// A query over the TPC-H data.
    Analytical,
    /// A query with many joins.
    JoinOrder,
    /// A query whose cost is in the indexes.
    IndexTuning,
}

/// The specification of a task (section 6.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSpec {
    /// The identifier of the task.
    pub task_id: String,
    /// The tier of the task.
    pub tier: Tier,
    /// The dataset image, pinned by digest.
    pub dataset_id: String,
    /// The DDL of the schema of the dataset.
    pub ddl: Vec<String>,
    /// The anchor query of the task.
    pub query: String,
    /// The parameters of the task.
    pub param_specs: Vec<ParamSpec>,
    /// The values the parameters may take.
    pub param_domains: Vec<ParamDomain>,
    /// Whether the rows of the result have an order.
    pub result_order: ResultOrder,
    /// The columns of the result.
    pub columns: Vec<ColumnSpec>,
    /// The least rows the result must have.
    pub min_result_rows: u32,
    /// The time budget of one statement, in milliseconds.
    pub statement_timeout_ms: u32,
    /// The functions the task allows.
    pub allowed_functions: BTreeSet<String>,
}

/// The identity of a miner on the chain (section 6.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinerIdentity {
    /// The identifier of the neuron.
    pub uid: u16,
    /// The hotkey of the miner.
    pub hotkey: String,
    /// The coldkey of the miner.
    pub coldkey: String,
}

/// The result of the evaluation of one answer (section 6.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvalResult {
    /// The miner that answered.
    pub miner: MinerIdentity,
    /// Why the answer was rejected; `None` when it was accepted.
    pub reject_reason: Option<RejectReason>,
    /// The answer of the miner.
    pub solution: Option<Solution>,
    /// The canonical hash of the statement.
    pub canonical_hash: Option<String>,
    /// The number of nodes of the plan.
    pub node_count: Option<u32>,
    /// The measurement of the answer.
    pub measurement: Option<Measurement>,
}

/// One scored answer of a round (section 6.1 and section 6.10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoredEntry {
    /// The result of the evaluation.
    pub result: EvalResult,
    /// Whether the answer passed the gate.
    pub gate_ok: bool,
    /// The improvement of the answer.
    pub i: f64,
    /// The deduplication factor of the answer.
    pub d: f64,
    /// The exponential factor of the answer.
    pub e: f64,
    /// Whether the answer is equivalent to the anchor on the verify sets (section 6.10).
    pub verified: bool,
}

/// The champion of a task (section 6.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Champion {
    /// The task the champion belongs to.
    pub task_id: String,
    /// The statement of the champion.
    pub solution: Solution,
    /// The buffer count of the champion.
    pub r: u64,
    /// The round the champion was found in.
    pub round_id: u64,
    /// The rounds the champion held without a better answer.
    pub rounds_unchanged: u32,
}

/// What the chain answered when the validator submitted the weights (section 6.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeightSubmitResult {
    /// Whether the chain accepted the weights.
    pub ok: bool,
    /// The block the weights landed in.
    pub block: Option<u64>,
    /// The error code of the chain.
    pub error_code: Option<String>,
}

/// The record of one round (section 6.1 and section 6.10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundRecord {
    /// The round the record belongs to.
    pub round_id: u64,
    /// The task of the round.
    pub task_id: String,
    /// The public seed of the round, in hex.
    pub public_seed_hex: String,
    /// The result seed of the round, in hex.
    pub result_seed_hex: String,
    /// The digest of the task lock the round used: BLAKE2b-256 of the lock file, in 64
    /// lowercase hex characters.
    pub task_lock_digest: String,
    /// The digest of the sandbox image the round used: `sha256:` and 64 hex characters when
    /// the image reference is pinned by digest, the empty string otherwise.
    pub sandbox_image_digest: String,
    /// The architecture of the sandbox.
    pub arch: String,
    /// The measurement of the anchor.
    pub anchor: Measurement,
    /// The champion before the round.
    pub champion_before: Option<Champion>,
    /// The champion after the round.
    pub champion_after: Option<Champion>,
    /// The scored answers of the round.
    pub entries: Vec<ScoredEntry>,
    /// The weight of every tier.
    pub tier_weights: BTreeMap<String, f64>,
    /// What the chain answered when the weights were submitted.
    pub submitted: Option<WeightSubmitResult>,
    /// Whether the validator started after the deadline block (section 6.10).
    pub late_start: bool,
    /// Whether the validator started without an exponential moving average file (section 6.10).
    pub ema_cold_start: bool,
}

/// The failure of one miner (section 6.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinerFailure {
    /// Why the miner failed.
    pub reason: RejectReason,
    /// What happened, in words.
    pub detail: String,
}
