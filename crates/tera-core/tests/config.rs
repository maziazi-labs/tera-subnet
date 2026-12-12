//! Round timeline and limits (Dokumentasi.md section 3.1 and section 5.1).

use tera_core::config::{
    COLLECT_BLOCKS, EVAL_END_MARGIN_BLOCKS, MAX_REQUEST_BODY_BYTES, MINER_MAX_CONCURRENCY,
    REQUESTS_PER_MINUTE_PER_HOTKEY, ROUND_BLOCKS, TASK_ORDER, deadline_block, round_id,
    round_start_block, task_for_round,
};

#[test]
fn the_round_timeline_holds_the_documented_constants() {
    assert_eq!(ROUND_BLOCKS, 120);
    assert_eq!(COLLECT_BLOCKS, 50);
    assert_eq!(EVAL_END_MARGIN_BLOCKS, 10);
    assert_eq!(
        TASK_ORDER,
        [
            "tpch_q09_profit_measure",
            "tpch_q18_large_volume",
            "job_17a_multi_join",
            "oss_supabase_audit_filter",
            "oss_django_orm_pagination",
        ]
    );
}

#[test]
fn a_block_maps_to_a_round() {
    assert_eq!(round_id(0), 0);
    assert_eq!(round_id(119), 0);
    assert_eq!(round_id(120), 1);
    assert_eq!(round_id(1_042 * ROUND_BLOCKS + 7), 1_042);
}

#[test]
fn a_round_maps_to_its_blocks() {
    assert_eq!(round_start_block(1), 120);
    assert_eq!(round_start_block(1_042), 1_042 * 120);
    assert_eq!(deadline_block(1_042), 1_042 * 120 + 50);
    assert_eq!(deadline_block(0), 50);
}

#[test]
fn a_round_picks_the_task_of_its_position() {
    assert_eq!(task_for_round(0), "tpch_q09_profit_measure");
    assert_eq!(task_for_round(1), "tpch_q18_large_volume");
    assert_eq!(task_for_round(4), "oss_django_orm_pagination");
    assert_eq!(task_for_round(5), "tpch_q09_profit_measure");
    assert_eq!(task_for_round(1_042), TASK_ORDER[1_042 % 5]);
}

#[test]
fn the_limits_are_the_documented_ones() {
    assert_eq!(MAX_REQUEST_BODY_BYTES, 256 * 1024);
    assert_eq!(MINER_MAX_CONCURRENCY, 2);
    assert_eq!(REQUESTS_PER_MINUTE_PER_HOTKEY, 20);
}
