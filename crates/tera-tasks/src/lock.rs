//! The lock file of the tasks (Dokumentasi.md sections 8.5 and 8.8).
//!
//! The lock records what the anchor of a task measured: the buffers it read, its cost, its
//! length, the image it ran on, and the architecture it ran on. A validator refuses to start when
//! the image or the architecture of the lock differs from its own.
//!
//! The generator of the lock checks the rules of section 8.5 before it writes anything.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tera_core::types::TaskSpec;
use tera_scoring::constants::{MAX_COMPARE_ROWS, MIN_R0, STABILITY_TOL};

/// The version of the lock file.
pub const LOCK_SCHEMA_VERSION: u32 = 1;

/// The longest plain execution of the anchor, in milliseconds (section 8.5).
pub const MAX_BASELINE_WALL_MS: u64 = 2_000;

/// The most rows a table of a dataset may hold (section 8.5).
pub const MAX_TABLE_ROWS: u64 = 2_000_000;

/// The least statement timeout of a task, in milliseconds (section 8.2).
pub const MIN_STATEMENT_TIMEOUT_MS: u32 = 5_000;

/// The largest statement timeout of a task, in milliseconds (section 8.2).
pub const MAX_STATEMENT_TIMEOUT_MS: u32 = 20_000;

/// How many times the anchor runs before its buffers are read (section 8.5).
pub const ANCHOR_RUNS: usize = 3;

/// How many parameter sets the anchor runs on before the lock is written (section 8.5).
pub const ANCHOR_SAMPLE_SETS: usize = 200;

/// The error of the lock file.
#[derive(Debug)]
pub enum LockError {
    /// The file could not be read or written.
    Io(std::io::Error),
    /// The file is not a lock file.
    Parse(serde_json::Error),
    /// The measurements do not meet the rules of section 8.5.
    Rule {
        /// The rule that failed.
        rule: &'static str,
        /// What the measurements hold.
        detail: String,
    },
}

impl std::fmt::Display for LockError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "the lock file: {error}"),
            Self::Parse(error) => write!(formatter, "the lock file is not valid JSON: {error}"),
            Self::Rule { rule, detail } => write!(formatter, "the rule {rule} failed: {detail}"),
        }
    }
}

impl std::error::Error for LockError {}

impl From<std::io::Error> for LockError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for LockError {
    fn from(error: serde_json::Error) -> Self {
        Self::Parse(error)
    }
}

/// What the lock records about one task (section 8.8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockedTask {
    /// The family of the image of the task.
    pub family: String,
    /// The digest of the image of the task.
    pub image_digest: String,
    /// The version of PostgreSQL of the image.
    pub postgres_version: u16,
    /// The architecture the task was measured on.
    pub arch: String,
    /// The buffers the anchor read.
    pub r0: u64,
    /// The cost the planner estimated for the anchor.
    pub c0: f64,
    /// The rows the anchor returned.
    pub l0: u64,
    /// The wall time of the anchor, in milliseconds.
    pub baseline_wall_ms: u64,
    /// The time budget of one statement, in milliseconds.
    pub statement_timeout_ms: u32,
    /// The tenants of the task, when the task asks for one of them.
    #[serde(default)]
    pub allowed_tenants: Option<Vec<i64>>,
}

/// The lock of every task (section 8.8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskLock {
    /// The version of the lock file.
    pub schema_version: u32,
    /// The lock of every task, by the identifier of the task.
    pub tasks: BTreeMap<String, LockedTask>,
}

impl TaskLock {
    /// The lock of every task.
    #[must_use]
    pub fn new() -> Self {
        Self {
            schema_version: LOCK_SCHEMA_VERSION,
            tasks: BTreeMap::new(),
        }
    }
}

impl Default for TaskLock {
    fn default() -> Self {
        Self::new()
    }
}

/// The measurements the anchor of a task produced (section 8.5).
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorMeasurement {
    /// The task the anchor belongs to.
    pub task_id: String,
    /// The family of the image of the task.
    pub family: String,
    /// The digest of the image of the task.
    pub image_digest: String,
    /// The version of PostgreSQL of the image.
    pub postgres_version: u16,
    /// The architecture the task was measured on.
    pub arch: String,
    /// The buffers the anchor read.
    pub r0: u64,
    /// The cost the planner estimated for the anchor.
    pub c0: f64,
    /// The rows the anchor returned.
    pub l0: u64,
    /// The wall time of the anchor, in milliseconds.
    pub baseline_wall_ms: u64,
    /// The buffers the anchor read over its runs.
    pub buffer_totals: Vec<u64>,
    /// The most rows a table of the dataset holds.
    pub max_table_rows: u64,
    /// The rows the anchor returned over the sampled parameter sets.
    pub anchor_rows: Vec<u64>,
    /// The mean size of the result of the anchor, in bytes.
    pub average_result_bytes: u64,
    /// The size of the domain of the task.
    pub domain_size: u64,
    /// The largest statement the guard allows, in bytes.
    pub max_sql_bytes: u64,
    /// The tenants of the task, when the task asks for one of them.
    pub allowed_tenants: Option<Vec<i64>>,
}

/// The lock of a task, built from the measurements of its anchor (section 8.5).
///
/// The rules of section 8.5 hold before the lock is written: the anchor read at least `MIN_R0`
/// buffers, it ran in at most two seconds, its buffers agreed over its runs, every table of the
/// dataset holds at most two million rows, the anchor returned enough rows over the sampled
/// parameter sets, and a table of all answers does not fit into a solution.
///
/// # Errors
///
/// Returns [`LockError::Rule`] when a rule of section 8.5 fails.
pub fn lock_task(
    spec: &TaskSpec,
    measurement: &AnchorMeasurement,
) -> Result<LockedTask, LockError> {
    check_anchor(spec, measurement)?;
    check_samples(spec, measurement)?;
    Ok(LockedTask {
        family: measurement.family.clone(),
        image_digest: measurement.image_digest.clone(),
        postgres_version: measurement.postgres_version,
        arch: measurement.arch.clone(),
        r0: measurement.r0,
        c0: measurement.c0,
        l0: measurement.l0,
        baseline_wall_ms: measurement.baseline_wall_ms,
        statement_timeout_ms: statement_timeout_ms(measurement.baseline_wall_ms),
        allowed_tenants: measurement.allowed_tenants.clone(),
    })
}

/// The rules of section 8.5 that hold on the run of the anchor itself.
///
/// # Errors
///
/// Returns [`LockError::Rule`] when a rule of section 8.5 fails.
fn check_anchor(spec: &TaskSpec, measurement: &AnchorMeasurement) -> Result<(), LockError> {
    let fail = |rule: &'static str, detail: String| LockError::Rule { rule, detail };
    if measurement.task_id != spec.task_id {
        return Err(fail(
            "the task of the measurement",
            format!(
                "the measurement holds {}, the spec holds {}",
                measurement.task_id, spec.task_id
            ),
        ));
    }
    if measurement.r0 < MIN_R0 {
        return Err(fail(
            "the buffers of the anchor",
            format!(
                "the anchor read {}, at least {MIN_R0} are needed",
                measurement.r0
            ),
        ));
    }
    if measurement.baseline_wall_ms > MAX_BASELINE_WALL_MS {
        return Err(fail(
            "the wall time of the anchor",
            format!(
                "the anchor ran {} ms, at most {MAX_BASELINE_WALL_MS} ms are allowed",
                measurement.baseline_wall_ms
            ),
        ));
    }
    if measurement.buffer_totals.len() != ANCHOR_RUNS {
        return Err(fail(
            "the runs of the anchor",
            format!(
                "the measurement holds {} runs, {ANCHOR_RUNS} are needed",
                measurement.buffer_totals.len()
            ),
        ));
    }
    let lowest = measurement
        .buffer_totals
        .iter()
        .copied()
        .min()
        .unwrap_or_default();
    let highest = measurement
        .buffer_totals
        .iter()
        .copied()
        .max()
        .unwrap_or_default();
    let spread = spread_of(lowest, highest);
    if spread > STABILITY_TOL {
        return Err(fail(
            "the stability of the anchor",
            format!("the buffers went from {lowest} to {highest}, more than {STABILITY_TOL} apart"),
        ));
    }
    if measurement.max_table_rows > MAX_TABLE_ROWS {
        return Err(fail(
            "the size of the tables",
            format!(
                "the largest table holds {} rows, at most {MAX_TABLE_ROWS} are allowed",
                measurement.max_table_rows
            ),
        ));
    }
    Ok(())
}

/// The rules of section 8.5 that hold on the sampled parameter sets.
///
/// # Errors
///
/// Returns [`LockError::Rule`] when a rule of section 8.5 fails.
fn check_samples(spec: &TaskSpec, measurement: &AnchorMeasurement) -> Result<(), LockError> {
    let fail = |rule: &'static str, detail: String| LockError::Rule { rule, detail };
    if measurement.anchor_rows.len() != ANCHOR_SAMPLE_SETS {
        return Err(fail(
            "the sampled parameter sets",
            format!(
                "the measurement holds {} sets, {ANCHOR_SAMPLE_SETS} are needed",
                measurement.anchor_rows.len()
            ),
        ));
    }
    for rows in &measurement.anchor_rows {
        if *rows < u64::from(spec.min_result_rows) || *rows > MAX_COMPARE_ROWS as u64 {
            return Err(fail(
                "the rows of the anchor",
                format!(
                    "one set returned {rows} rows, between {} and {MAX_COMPARE_ROWS} are needed",
                    spec.min_result_rows
                ),
            ));
        }
    }
    if measurement
        .domain_size
        .saturating_mul(measurement.average_result_bytes)
        < 4_u64.saturating_mul(measurement.max_sql_bytes)
    {
        return Err(fail(
            "the size of the domain",
            format!(
                "the domain holds {} values of {} bytes, less than four times the {} bytes of a statement",
                measurement.domain_size,
                measurement.average_result_bytes,
                measurement.max_sql_bytes
            ),
        ));
    }
    Ok(())
}

/// The relative spread of the buffers of two runs of the anchor.
#[allow(clippy::cast_precision_loss)]
fn spread_of(lowest: u64, highest: u64) -> f64 {
    if lowest == 0 {
        0.0
    } else {
        (highest as f64 - lowest as f64) / lowest as f64
    }
}

/// The time budget of one statement of a task (section 8.2): ten times the wall time of the
/// anchor, between five and twenty seconds.
#[must_use]
pub fn statement_timeout_ms(baseline_wall_ms: u64) -> u32 {
    let timeout = baseline_wall_ms.saturating_mul(10);
    let timeout = u64::from(MIN_STATEMENT_TIMEOUT_MS).max(timeout);
    let timeout = timeout.min(u64::from(MAX_STATEMENT_TIMEOUT_MS));
    u32::try_from(timeout).unwrap_or(MAX_STATEMENT_TIMEOUT_MS)
}

/// Read the lock file.
///
/// # Errors
///
/// Returns [`LockError`] when the file cannot be read or is not a lock file.
pub fn read_lock(path: &Path) -> Result<TaskLock, LockError> {
    let text = fs::read_to_string(path)?;
    let lock: TaskLock = serde_json::from_str(&text)?;
    if lock.schema_version != LOCK_SCHEMA_VERSION {
        return Err(LockError::Rule {
            rule: "the version of the lock file",
            detail: format!(
                "the lock file holds the version {}, the current one is {LOCK_SCHEMA_VERSION}",
                lock.schema_version
            ),
        });
    }
    Ok(lock)
}

/// Write the lock file, atomically: the file is written next to the target, flushed, and renamed,
/// so that a torn file is never read.
///
/// # Errors
///
/// Returns [`LockError`] when the file cannot be written.
pub fn write_lock(path: &Path, lock: &TaskLock) -> Result<(), LockError> {
    let mut text = serde_json::to_string_pretty(lock)?;
    text.push('\n');
    let temporary = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&temporary, path)?;
    Ok(())
}
