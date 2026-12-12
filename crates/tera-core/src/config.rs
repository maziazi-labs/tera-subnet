//! The round timeline and the limits of the miner service
//! (Dokumentasi.md section 3.1 and section 5.1).

/// The blocks one round lasts (section 3.1).
pub const ROUND_BLOCKS: u64 = 120;

/// The blocks the validators wait for the miners (section 3.1).
pub const COLLECT_BLOCKS: u64 = 50;

/// The blocks the evaluation must end before the next round starts (section 3.1).
pub const EVAL_END_MARGIN_BLOCKS: u64 = 10;

/// The tasks of the subnet, in the order the rounds run them (section 3.1).
pub const TASK_ORDER: [&str; 5] = [
    "tpch_q09_profit_measure",
    "tpch_q18_large_volume",
    "job_17a_multi_join",
    "oss_supabase_audit_filter",
    "oss_django_orm_pagination",
];

/// The body cap of the miner service, in bytes (section 5.1).
pub const MAX_REQUEST_BODY_BYTES: usize = 256 * 1024;

/// The most optimize requests the miner runs at once (section 5.1).
pub const MINER_MAX_CONCURRENCY: usize = 2;

/// The requests one verified hotkey may send per minute (section 5.1).
pub const REQUESTS_PER_MINUTE_PER_HOTKEY: u32 = 20;

/// The stake a caller needs when the environment does not say otherwise (section 6.9).
pub const DEFAULT_MIN_VALIDATOR_STAKE: u64 = 0;

/// The seconds a signed request may be old (section 5.5).
pub const AUTH_WINDOW_PAST_SECONDS: u64 = 10;

/// The seconds a signed request may be from the future (section 5.5).
pub const AUTH_WINDOW_FUTURE_SECONDS: u64 = 2;

/// The address the miner listens on when the environment does not say otherwise (section 6.9).
pub const DEFAULT_BIND: &str = "0.0.0.0:8091";

/// The round a block belongs to (section 3.1).
#[must_use]
pub fn round_id(block: u64) -> u64 {
    block / ROUND_BLOCKS
}

/// The first block of a round (section 3.1).
#[must_use]
pub fn round_start_block(round_id: u64) -> u64 {
    round_id * ROUND_BLOCKS
}

/// The block the validators stop waiting for the miners (section 3.1).
#[must_use]
pub fn deadline_block(round_id: u64) -> u64 {
    round_start_block(round_id) + COLLECT_BLOCKS
}

/// The task of a round (section 3.1).
#[must_use]
pub fn task_for_round(round_id: u64) -> &'static str {
    let index = u64::try_from(TASK_ORDER.len()).expect("the task list fits in a u64");
    TASK_ORDER[usize::try_from(round_id % index).expect("the index fits in a usize")]
}
