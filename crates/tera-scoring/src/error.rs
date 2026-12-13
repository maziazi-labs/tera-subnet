//! The errors of the scoring engine (Dokumentasi.md section 7.1).
//!
//! The anchor of a task is checked when the task is registered (section 8.5) and the values of
//! one candidate are checked when the candidate is scored, so a malformed anchor or a malformed
//! measurement never reaches the weight vector.

use std::fmt;

/// The reason a raw score cannot be computed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScoreError {
    /// The buffer count of the anchor is below the floor of the registration.
    BufferCountTooSmall {
        /// The buffer count of the anchor.
        r0: u64,
        /// The floor of the registration.
        min_r0: u64,
    },
    /// The planner cost of the anchor is zero or negative.
    CostNotPositive {
        /// The planner cost of the anchor.
        c0: f64,
    },
    /// The node count of the anchor is zero.
    NodeCountZero {
        /// The node count of the anchor.
        l0: u32,
    },
    /// A value is not a number.
    NotANumber,
    /// A value is negative.
    NegativeValue,
}

impl fmt::Display for ScoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferCountTooSmall { r0, min_r0 } => {
                write!(
                    f,
                    "the anchor buffer count {r0} is below the floor of {min_r0}"
                )
            }
            Self::CostNotPositive { c0 } => {
                write!(f, "the anchor planner cost {c0} is not positive")
            }
            Self::NodeCountZero { l0 } => {
                write!(f, "the anchor node count {l0} is zero")
            }
            Self::NotANumber => write!(f, "a value of the score is not a number"),
            Self::NegativeValue => write!(f, "a value of the score is negative"),
        }
    }
}

impl std::error::Error for ScoreError {}
