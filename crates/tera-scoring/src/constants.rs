//! The constants of the scoring engine (Dokumentasi.md section 7.8).
//!
//! `exp` and `pow` reach the engine only through `libm`, so that every platform agrees on the
//! result; the gate, the penalties, and the raw score are built by CM-09, the deduplication by
//! CM-10, and the tiering, the moving average, and the weight vector by CM-11.

/// The weight of the buffer count in the raw score.
pub const W_R: f64 = 0.75;

/// The weight of the planner cost in the raw score.
pub const W_C: f64 = 0.25;

/// The scale factor of the improvement term.
pub const X_K: f64 = 0.5;

/// The improvement below which the deduplication does not apply.
pub const X_THRESHOLD: f64 = 0.25;

/// The hard cap of the size of the new indexes over the size of the base table.
pub const INDEX_RATIO_HARD: f64 = 1.0;

/// The scale factor of the penalty term.
pub const P_K: f64 = 0.25;

/// The penalty above which the penalty term is one.
pub const P_THRESHOLD: f64 = 3.0;

/// The most new indexes one answer may add.
pub const MAX_NEW_INDEXES: usize = 3;

/// The base of the deduplication factor.
pub const DUP_BASE: f64 = 0.1;

/// The share of the answers that the top fraction holds.
pub const THETA: f64 = 0.05;

/// The share of the best answers the top fraction holds.
pub const TOP_FRACTION: f64 = 0.15;

/// The factor of the exponential term.
pub const GAMMA: f64 = 2.0;

/// The weight of the previous round in the exponential moving average.
pub const ETA: f64 = 0.2;

/// The weight of every tier.
pub const TIER_WEIGHT: f64 = 1.0 / 3.0;

/// The gain a new champion must reach to replace the old one.
pub const RATCHET_MIN_GAIN: f64 = 0.02;

/// The rounds a champion may hold without a gain before the plateau starts.
pub const PLATEAU_TASK_ROUNDS: u32 = 6;

/// The least buffer count a task may have; below it the task is not scored.
pub const MIN_R0: u64 = 5000;

/// The relative difference two measured runs may have.
pub const STABILITY_TOL: f64 = 0.005;

/// The least weight a hotkey may have.
pub const W_FLOOR: f64 = 1e-3;

/// The most entries the weight vector may hold.
pub const MAX_WEIGHT_ENTRIES: usize = 64;

/// The most rows two results may be compared on.
pub const MAX_COMPARE_ROWS: usize = 10_000;

/// The budget of one candidate, in seconds.
pub const CANDIDATE_BUDGET_S: u64 = 60;

/// The most sandboxes that run at once.
pub const MAX_CONCURRENT_SANDBOXES: usize = 2;

/// The most candidates one round evaluates.
pub const MAX_EVAL_PER_ROUND: usize = 16;

/// The version of the scoring; it equals the on-chain `weights_version`.
///
/// CM-09 raised it to two with the gate, the penalties, and the raw score, so that the change
/// of the formula reaches the validators and the owners of the subnet through the version key.
/// CM-15 raised it to three with the sandbox and its measurement, which rule V-7 keeps as a
/// path of the consensus.
/// CM-17 raised it to four with the canonical hash of a query, which erases the location of
/// every nested message of the parse tree, so that the hash of a query no longer follows
/// the whitespace of its nested parts.
/// CM-16 raised it to five with the evaluator of the validator, which rule V-7 keeps as a
/// path of the consensus.
pub const SCORING_VERSION: u64 = 5;
