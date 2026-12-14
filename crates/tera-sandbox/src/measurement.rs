//! The measurement of the buffers and of the cost of a statement (section 8.4 step 6).
//!
//! The measurement reads the plan that `EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)`
//! answers, and it compares two runs of the same statement, so that a set that does not
//! repeat within the tolerance of the specification is not measured.

use serde_json::Value;
use tera_scoring::constants::STABILITY_TOL;

/// The measurement of one statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// The total of the buffers the plan touched.
    pub buffers: u64,
    /// The total cost of the plan.
    pub cost: f64,
}

impl Measurement {
    /// The measurement of a plan.
    #[must_use]
    pub fn of_plan(plan: &Value) -> Self {
        Self {
            buffers: buffers_of(plan),
            cost: cost_of(plan),
        }
    }
}

/// The total of the buffers the plan touched.
///
/// The Buffer I/O of the specification is the shared hit, the shared read, the temporary read,
/// and the temporary written of the top plan node (section 7.1, rule C-05); the root of the
/// plan holds the counters of the whole plan, so the root holds the total.
#[must_use]
pub fn buffers_of(plan: &Value) -> u64 {
    let hit = counter(plan, "Shared Hit Blocks");
    let read = counter(plan, "Shared Read Blocks");
    let temp_read = counter(plan, "Temp Read Blocks");
    let temp_written = counter(plan, "Temp Written Blocks");
    hit.saturating_add(read)
        .saturating_add(temp_read)
        .saturating_add(temp_written)
}

/// The total cost of the plan.
#[must_use]
pub fn cost_of(plan: &Value) -> f64 {
    plan.get("Total Cost")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

/// One counter of the plan.
fn counter(plan: &Value, name: &str) -> u64 {
    plan.get(name).and_then(Value::as_u64).unwrap_or(0)
}

/// Whether two measurements of the buffers agree within the tolerance.
///
/// The tolerance is relative, so a set of many buffers is held to the same share as a set
/// of few buffers.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn is_stable(first: u64, second: u64) -> bool {
    let largest = first.max(second);
    if largest == 0 {
        return true;
    }
    let difference = first.abs_diff(second) as f64;
    difference / largest as f64 <= STABILITY_TOL
}

/// Whether two measurements of the cost agree within the tolerance.
#[must_use]
pub fn is_stable_cost(first: f64, second: f64) -> bool {
    let largest = first.max(second);
    if largest <= 0.0 {
        return true;
    }
    (first - second).abs() / largest <= STABILITY_TOL
}

/// The median of the measurements of the buffers.
///
/// A set without a measurement has no median; the median of such a set is zero, and the
/// caller sees it as a set that was never measured.
#[must_use]
pub fn median_u64(values: &[u64]) -> u64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    if sorted.is_empty() {
        return 0;
    }
    if sorted.len().is_multiple_of(2) {
        let low = sorted[middle - 1];
        let high = sorted[middle];
        low.midpoint(high)
    } else {
        sorted[middle]
    }
}

/// The median of the measurements of the cost.
///
/// A set without a measurement has no median; the median of such a set is zero, and the
/// caller sees it as a set that was never measured.
#[must_use]
pub fn median_f64(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let middle = sorted.len() / 2;
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len().is_multiple_of(2) {
        f64::midpoint(sorted[middle - 1], sorted[middle])
    } else {
        sorted[middle]
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Measurement, buffers_of, cost_of, is_stable, median_u64};

    #[test]
    fn the_buffers_of_the_plan_are_the_counters_of_the_root() {
        let plan = json!({
            "Node Type": "Aggregate",
            "Shared Hit Blocks": 100,
            "Shared Read Blocks": 25,
            "Temp Read Blocks": 7,
            "Temp Written Blocks": 3,
            "Total Cost": 43757.0,
        });
        assert_eq!(
            buffers_of(&plan),
            135,
            "the buffers are the counters of the root, the temporary ones included"
        );
        assert_eq!(cost_of(&plan), 43757.0, "the cost is the cost of the root");
        let measurement = Measurement::of_plan(&plan);
        assert_eq!(
            measurement.buffers, 135,
            "the measurement holds the buffers"
        );
    }

    #[test]
    fn two_measurements_within_the_tolerance_are_stable() {
        assert!(is_stable(1000, 1004), "the two measurements are stable");
        assert!(
            !is_stable(1000, 1010),
            "the two measurements are not stable"
        );
        assert!(is_stable(0, 0), "the two empty measurements are stable");
    }

    #[test]
    fn the_median_of_three_measurements_is_the_middle_one() {
        assert_eq!(
            median_u64(&[30, 10, 20]),
            20,
            "the median of three is the middle"
        );
        assert_eq!(
            median_u64(&[10, 20]),
            15,
            "the median of two is their middle"
        );
    }

    #[test]
    fn a_set_without_a_measurement_has_the_median_zero() {
        assert_eq!(median_u64(&[]), 0, "the median of no set is zero");
        assert_eq!(super::median_f64(&[]), 0.0, "the median of no set is zero");
    }
}
