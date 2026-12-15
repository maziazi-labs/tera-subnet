//! The statistics of the comparison (Dokumentasi.md section 13.3).
//!
//! The decision rule of section 13.3 reads: arms 2 and 3 are "approximately equal" when
//! their median reductions differ by less than 5 percentage points and the 95 percent
//! bootstrap confidence intervals overlap. The rule is implemented here, once, and the
//! numbers it reads are the numbers the report of the run publishes, so that a reader can
//! recompute the verdict from the published file.
//!
//! The bootstrap is deterministic: the generator of the sampler of the tasks draws the
//! resamples, so the same values give the same interval on every machine.

use tera_tasks::prng::SplitMix64;

/// The number of the resamples of the bootstrap.
pub const BOOTSTRAP_RESAMPLES: usize = 2_000;

/// The share of the resamples outside the interval, split on both sides.
const ALPHA: f64 = 0.05;

/// The state of the generator of the bootstrap, so that the interval never moves.
const BOOTSTRAP_SEED: u64 = 0x5046_494E_5F42_4F4F;

/// The gap of the medians under which two arms are approximately equal, in points.
pub const EQUALITY_GAP_POINTS: f64 = 5.0;

/// The reduction of the Buffer I/O of an answer against the anchor, in percent.
///
/// The reduction is negative when the answer reads more blocks than the anchor, and it is
/// zero when the anchor read no block at all, because no share of nothing is a share.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn reduction_percent(anchor_buffers: u64, candidate_buffers: u64) -> f64 {
    if anchor_buffers == 0 {
        return 0.0;
    }
    (1.0 - candidate_buffers as f64 / anchor_buffers as f64) * 100.0
}

/// The median of a set of values.
///
/// The median of an empty set is zero, and the caller sees it as a set that was never
/// measured.
#[must_use]
pub fn median(values: &[f64]) -> f64 {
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

/// The percentile of a set of values, with the nearest rank rule.
///
/// The p90 of a set of ten values is its ninth value after the sort, the smallest value
/// with nine tenths of the set at or below it, and the p90 of a set of one value is that
/// value. The percentile of an empty set is zero.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn percentile(values: &[f64], share: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let rank = (share * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[rank.min(sorted.len()) - 1]
}

/// The 95 percent bootstrap confidence interval of the median of a set of values.
///
/// The interval is the interval of the medians of the resamples: the resample draws as many
/// values as the set holds, with a replacement, and the interval holds the 2.5 percent and
/// the 97.5 percent of those medians. The interval of an empty set is zero on both sides.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn bootstrap_ci(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mut generator = SplitMix64::new(BOOTSTRAP_SEED);
    let mut medians = Vec::with_capacity(BOOTSTRAP_RESAMPLES);
    for _ in 0..BOOTSTRAP_RESAMPLES {
        let mut resample = Vec::with_capacity(values.len());
        for _ in 0..values.len() {
            let index = (generator.next_u64() % values.len() as u64) as usize;
            resample.push(values[index]);
        }
        medians.push(median(&resample));
    }
    medians.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let low = percentile(&medians, ALPHA / 2.0);
    let high = percentile(&medians, 1.0 - ALPHA / 2.0);
    (low, high)
}

/// Whether two intervals overlap.
///
/// The intervals that only share their border overlap, because a rule of the decision reads
/// "less than", and a gap of exactly the border is not a gap.
#[must_use]
pub fn intervals_overlap(first: (f64, f64), second: (f64, f64)) -> bool {
    first.0 <= second.1 && second.0 <= first.1
}

/// The verdict of the decision rule of section 13.3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    /// Whether the two arms are approximately equal.
    pub approximately_equal: bool,
    /// The gap of the two medians, in points.
    pub gap_points: f64,
    /// Whether the two intervals overlap.
    pub ci_overlap: bool,
}

/// The verdict of the rule on two arms.
///
/// The rule holds when the medians differ by less than 5 percentage points and the 95
/// percent bootstrap confidence intervals overlap. Both conditions must hold; the rule does
/// not pick the one that favours a conclusion.
#[must_use]
pub fn verdict(
    first_median: f64,
    first_ci: (f64, f64),
    second_median: f64,
    second_ci: (f64, f64),
) -> Verdict {
    let gap_points = (first_median - second_median).abs();
    let ci_overlap = intervals_overlap(first_ci, second_ci);
    Verdict {
        approximately_equal: gap_points < EQUALITY_GAP_POINTS && ci_overlap,
        gap_points,
        ci_overlap,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EQUALITY_GAP_POINTS, bootstrap_ci, intervals_overlap, median, percentile,
        reduction_percent, verdict,
    };

    #[test]
    fn the_empirical_reduction_is_the_share_of_the_anchor_that_the_answer_saved() {
        assert_eq!(
            reduction_percent(1_000, 500),
            50.0,
            "the answer read half of the blocks of the anchor"
        );
        assert_eq!(
            reduction_percent(1_000, 1_000),
            0.0,
            "the answer read the blocks of the anchor"
        );
        assert_eq!(
            reduction_percent(1_000, 1_500),
            -50.0,
            "the answer read more blocks than the anchor"
        );
        assert_eq!(
            reduction_percent(0, 500),
            0.0,
            "no share of nothing is a share"
        );
    }

    #[test]
    fn the_empirical_median_of_a_set_is_its_middle() {
        assert_eq!(median(&[10.0, 30.0, 20.0]), 20.0, "the middle of three");
        assert_eq!(median(&[10.0, 20.0]), 15.0, "the middle of two");
        assert_eq!(median(&[]), 0.0, "the median of no set is zero");
    }

    #[test]
    fn the_empirical_p90_of_a_set_is_its_nearest_rank() {
        let values: Vec<f64> = (1_i32..=10).map(f64::from).collect();
        assert_eq!(percentile(&values, 0.9), 9.0, "the p90 of ten values");
        let values: Vec<f64> = (1_i32..=4).map(f64::from).collect();
        assert_eq!(percentile(&values, 0.9), 4.0, "the p90 of four values");
        assert_eq!(percentile(&[], 0.9), 0.0, "the p90 of no set is zero");
    }

    #[test]
    fn the_empirical_interval_of_a_set_holds_its_median() {
        let values: Vec<f64> = (1_i32..=10)
            .map(|number| f64::from(number) * 10.0)
            .collect();
        let (low, high) = bootstrap_ci(&values);
        assert!(low <= 50.0, "the low side holds the median of the set");
        assert!(high >= 50.0, "the high side holds the median of the set");
        assert!(low < high, "the interval is not empty");
    }

    #[test]
    fn the_empirical_interval_of_a_set_is_the_same_every_time() {
        let values: Vec<f64> = (1_i32..=10)
            .map(|number| f64::from(number) * 10.0)
            .collect();
        let first = bootstrap_ci(&values);
        let second = bootstrap_ci(&values);
        assert_eq!(first, second, "the bootstrap is deterministic");
    }

    #[test]
    fn the_empirical_interval_of_no_set_is_zero() {
        assert_eq!(bootstrap_ci(&[]), (0.0, 0.0), "the interval of no set");
    }

    #[test]
    fn the_empirical_intervals_that_share_a_border_overlap() {
        assert!(
            intervals_overlap((0.0, 10.0), (10.0, 20.0)),
            "the intervals share the border ten"
        );
        assert!(
            !intervals_overlap((0.0, 10.0), (11.0, 20.0)),
            "the intervals do not touch"
        );
    }

    #[test]
    fn the_empirical_verdict_holds_when_the_gap_is_small_and_the_intervals_overlap() {
        let result = verdict(38.0, (30.0, 46.0), 41.0, (33.0, 49.0));
        assert!(
            result.approximately_equal,
            "the arms are approximately equal"
        );
        assert!(result.ci_overlap, "the intervals overlap");
        assert_eq!(
            result.gap_points, 3.0,
            "the gap is the distance of the medians"
        );
    }

    #[test]
    fn the_empirical_verdict_fails_when_the_gap_is_wide() {
        let result = verdict(20.0, (15.0, 25.0), 40.0, (35.0, 45.0));
        assert!(
            !result.approximately_equal,
            "the arms are not approximately equal"
        );
        assert!(
            result.gap_points > EQUALITY_GAP_POINTS,
            "the gap is wider than the rule allows"
        );
    }

    #[test]
    fn the_empirical_verdict_fails_when_the_intervals_do_not_overlap() {
        let result = verdict(38.0, (30.0, 40.0), 41.0, (50.0, 60.0));
        assert!(
            !result.approximately_equal,
            "the arms are not approximately equal"
        );
        assert!(!result.ci_overlap, "the intervals do not overlap");
    }
}
