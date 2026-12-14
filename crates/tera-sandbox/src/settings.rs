//! The settings of PostgreSQL and the roles of the sandbox (Dokumentasi.md section 8.2).
//!
//! The settings are the ones of the specification, and the runner writes them on the command
//! line of the container, so that the container and the specification cannot drift apart.

/// The version of PostgreSQL the image holds (section 8.1).
pub const POSTGRES_VERSION: u16 = 16;

/// The role that owns the tables and builds the indexes (section 8.2).
pub const BUILDER_ROLE: &str = "builder";

/// The role that runs the statement of a miner (section 8.2).
pub const READER_ROLE: &str = "reader";

/// The time budget of one statement of the builder, in milliseconds (section 8.2).
pub const BUILDER_STATEMENT_TIMEOUT_MS: u32 = 30_000;

/// The settings of the container, in the order of the specification (section 8.2).
pub const POSTGRES_SETTINGS: [(&str, &str); 14] = [
    ("max_parallel_workers_per_gather", "0"),
    ("jit", "off"),
    ("autovacuum", "off"),
    ("fsync", "off"),
    ("timezone", "UTC"),
    ("shared_buffers", "256MB"),
    ("work_mem", "64MB"),
    ("random_page_cost", "1.1"),
    ("effective_cache_size", "768MB"),
    ("temp_file_limit", "1GB"),
    ("lock_timeout", "1s"),
    ("idle_in_transaction_session_timeout", "10s"),
    ("track_io_timing", "off"),
    ("default_statistics_target", "10000"),
];

/// The settings of the container, as the command of the container writes them.
#[must_use]
pub fn settings_arguments() -> Vec<String> {
    let mut arguments = Vec::with_capacity(POSTGRES_SETTINGS.len() * 2);
    for (key, value) in POSTGRES_SETTINGS {
        arguments.push("-c".to_string());
        arguments.push(format!("{key}={value}"));
    }
    arguments
}

/// The time budget of one statement of the reader (section 8.2).
///
/// The budget is ten times the wall time of the anchor of the task, clamped between five
/// and twenty seconds.
#[must_use]
pub fn reader_statement_timeout_ms(baseline_wall_ms: u64) -> u32 {
    let scaled = baseline_wall_ms.saturating_mul(10);
    let clamped = scaled.clamp(5_000, 20_000);
    u32::try_from(clamped).unwrap_or(20_000)
}
