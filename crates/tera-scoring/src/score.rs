//! The gate, the penalties, and the raw score (Dokumentasi.md sections 7.1 to 7.4).
//!
//! The engine computes `exp` and `pow` through `libm` only, so that every platform agrees on the
//! result of a round and every validator computes the same weight (case S6-i of section 11.1).

use tera_core::error::RejectReason;

use crate::constants::{INDEX_RATIO_HARD, MIN_R0, P_K, P_THRESHOLD, W_C, W_R, X_K, X_THRESHOLD};
use crate::error::ScoreError;

/// The soft penalty of the size of the new indexes.
///
/// The penalty is one below the threshold of the improvement and falls with the half life of the
/// excess: `X = exp(-X_K * max(0, index_ratio - X_THRESHOLD))`.
#[must_use]
pub fn x_penalty(index_ratio: f64) -> f64 {
    let excess = (index_ratio - X_THRESHOLD).max(0.0);
    libm::exp(-X_K * excess)
}

/// The soft penalty of the size of the plan.
///
/// The penalty is one up to three times the size of the plan of the anchor and falls with a
/// quarter of the excess: `P = exp(-P_K * max(0, l_over_l0 - P_THRESHOLD))`.
#[must_use]
pub fn p_penalty(l_over_l0: f64) -> f64 {
    let excess = (l_over_l0 - P_THRESHOLD).max(0.0);
    libm::exp(-P_K * excess)
}

/// The reason the hard cap of the size of the new indexes closes the gate.
///
/// The cap of section 7.4 holds a candidate that adds more index than the size of the base
/// table: the ratio of the new indexes over the size of the base table is above one. The
/// evaluator of section 8.4 uses the reason to close the gate, and the entry then has the score
/// of zero.
#[must_use]
pub fn hard_cap_reason(index_ratio: f64) -> Option<RejectReason> {
    if index_ratio > INDEX_RATIO_HARD {
        Some(RejectReason::IndexSizeHardCap)
    } else {
        None
    }
}

/// The raw score of one candidate (section 7.2).
///
/// The score is the product of the gate, the improvement, and the two penalties:
///
/// ```text
/// I = G * (W_R * max(0, (R0 - R) / R0) + W_C * max(0, (C0 - C) / C0)) * X * P
/// ```
///
/// The gate is one when the candidate passed the gate of the evaluator and zero when it did
/// not, so a rejected candidate never has a score. The anchor of the task is checked here as
/// well, because the ratio of the buffer count needs a buffer count that is not zero.
#[allow(clippy::too_many_arguments)]
pub fn raw_score(
    gate_ok: bool,
    r0: u64,
    r: u64,
    c0: f64,
    c: f64,
    index_ratio: f64,
    l0: u32,
    node_count: u32,
) -> Result<f64, ScoreError> {
    check_anchor(r0, c0, l0)?;
    check_measure(c)?;
    check_measure(index_ratio)?;

    let gate = if gate_ok { 1.0 } else { 0.0 };
    let r0_value = to_f64(r0);
    let improvement =
        W_R * ((r0_value - to_f64(r)) / r0_value).max(0.0) + W_C * ((c0 - c) / c0).max(0.0);
    let x = x_penalty(index_ratio);
    let p = p_penalty(to_f64(u64::from(node_count)) / to_f64(u64::from(l0)));
    Ok(gate * improvement * x * p)
}

/// The anchor of a task: the buffer count, the planner cost, and the node count.
fn check_anchor(r0: u64, c0: f64, l0: u32) -> Result<(), ScoreError> {
    if r0 < MIN_R0 {
        return Err(ScoreError::BufferCountTooSmall { r0, min_r0: MIN_R0 });
    }
    if !c0.is_finite() {
        return Err(ScoreError::NotANumber);
    }
    if c0 <= 0.0 {
        return Err(ScoreError::CostNotPositive { c0 });
    }
    if l0 == 0 {
        return Err(ScoreError::NodeCountZero { l0 });
    }
    Ok(())
}

/// One measured value: a number that is not negative.
fn check_measure(value: f64) -> Result<(), ScoreError> {
    if !value.is_finite() {
        return Err(ScoreError::NotANumber);
    }
    if value < 0.0 {
        return Err(ScoreError::NegativeValue);
    }
    Ok(())
}

/// A count as a float.
///
/// The count of a buffer or of a plan is below two to the fifty third, and the double that holds
/// it is the same on every platform, so the rounding of the conversion is the same everywhere.
#[allow(clippy::cast_precision_loss)]
fn to_f64(count: u64) -> f64 {
    count as f64
}
