//! The constants of the scoring engine (Dokumentasi.md section 7.8).

use tera_scoring::constants::{
    CANDIDATE_BUDGET_S, DUP_BASE, ETA, GAMMA, INDEX_RATIO_HARD, MAX_COMPARE_ROWS,
    MAX_CONCURRENT_SANDBOXES, MAX_EVAL_PER_ROUND, MAX_NEW_INDEXES, MAX_WEIGHT_ENTRIES, MIN_R0, P_K,
    P_THRESHOLD, PLATEAU_TASK_ROUNDS, RATCHET_MIN_GAIN, SCORING_VERSION, STABILITY_TOL, THETA,
    TIER_WEIGHT, TOP_FRACTION, W_C, W_FLOOR, W_R, X_K, X_THRESHOLD,
};

#[test]
fn the_source_constants_hold_their_values() {
    assert_eq!(W_R, 0.75);
    assert_eq!(W_C, 0.25);
    assert_eq!(X_K, 0.5);
    assert_eq!(X_THRESHOLD, 0.25);
    assert_eq!(P_K, 0.25);
    assert_eq!(P_THRESHOLD, 3.0);
    assert_eq!(DUP_BASE, 0.1);
    assert_eq!(THETA, 0.05);
    assert_eq!(TOP_FRACTION, 0.15);
    assert_eq!(GAMMA, 2.0);
    assert_eq!(ETA, 0.2);
    assert_eq!(RATCHET_MIN_GAIN, 0.02);
    assert_eq!(STABILITY_TOL, 0.005);
    assert_eq!(W_FLOOR, 1e-3);
}

#[test]
fn the_added_constants_hold_their_values() {
    assert_eq!(INDEX_RATIO_HARD, 1.0);
    assert_eq!(TIER_WEIGHT, 1.0 / 3.0);
    assert_eq!(PLATEAU_TASK_ROUNDS, 6);
    assert_eq!(MIN_R0, 5000);
    // The version was raised to two by CM-09 with the gate, the penalties, and the raw score,
    // to three by CM-15 with the sandbox and its measurement, and to four by CM-17 with the
    // canonical hash of a query (rule V-7 of section 12.7); CM-16 raised it to five with the
    // evaluator of the validator; the golden file of the scoring
    // carries the same number.
    assert_eq!(SCORING_VERSION, 5);
}

#[test]
fn the_limits_hold_their_values() {
    assert_eq!(MAX_NEW_INDEXES, 3);
    assert_eq!(MAX_WEIGHT_ENTRIES, 64);
    assert_eq!(MAX_COMPARE_ROWS, 10_000);
    assert_eq!(CANDIDATE_BUDGET_S, 60);
    assert_eq!(MAX_CONCURRENT_SANDBOXES, 2);
    assert_eq!(MAX_EVAL_PER_ROUND, 16);
}
