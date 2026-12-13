//! The tiering, the exponential moving average, the weight vector, and the champion
//! (Dokumentasi.md sections 7.6 and 7.7).
//!
//! The tier of a round updates only its own exponential moving average; the final weight of a
//! hotkey is the sum of its tier weights, one third each. The maps are keyed by hotkey, never by
//! UID, so a recycled UID inherits nothing.

use std::collections::{BTreeMap, BTreeSet};

use tera_core::types::{Champion, ScoredEntry};

use crate::constants::{GAMMA, MAX_WEIGHT_ENTRIES, RATCHET_MIN_GAIN, THETA, TIER_WEIGHT, W_FLOOR};

/// The number of entries one round keeps, `K = max(1, ceil(TOP_FRACTION * n))`.
///
/// The golden file writes the ceiling with integer arithmetic, `max(1, (15 * n + 99) / 100)`,
/// so the count does not depend on the rounding of a float.
fn top_k(n_miners: usize) -> usize {
    (n_miners.saturating_mul(15).saturating_add(99) / 100).max(1)
}

/// The weight of every kept hotkey of one tier in one round (section 7.6).
///
/// The eligible hotkeys have a score above `THETA`; the round keeps the best `K` of them by
/// score, with ties broken by hotkey order, and normalises the kept scores with the power
/// `GAMMA`. The result holds only the kept hotkeys; a hotkey that was evaluated but is not
/// eligible has a weight of zero and decays in [`ema_update`].
#[must_use]
pub fn tier_weights(scores: &BTreeMap<String, f64>, n_miners: usize) -> BTreeMap<String, f64> {
    let mut eligible: Vec<(&String, f64)> = scores
        .iter()
        .filter(|(_, score)| **score > THETA)
        .map(|(hotkey, score)| (hotkey, *score))
        .collect();
    if eligible.is_empty() {
        return BTreeMap::new();
    }
    // The map iterates in hotkey order, so a stable sort keeps the tie in hotkey order.
    eligible.sort_by(|left, right| right.1.total_cmp(&left.1));
    eligible.truncate(top_k(n_miners));

    let total: f64 = eligible
        .iter()
        .map(|(_, score)| libm::pow(*score, GAMMA))
        .sum();
    eligible
        .into_iter()
        .map(|(hotkey, score)| (hotkey.clone(), libm::pow(score, GAMMA) / total))
        .collect()
}

/// Updates one tier of the exponential moving average (section 7.6).
///
/// Every hotkey in `touched` moves towards its weight of the round, `(1 - eta) * previous +
/// eta * weight`; a touched hotkey without a weight decays. A hotkey that is not in `touched`
/// keeps its weight, because a tier that was not evaluated this round is held unchanged.
#[must_use]
pub fn ema_update(
    prev: &BTreeMap<String, f64>,
    new: &BTreeMap<String, f64>,
    eta: f64,
    touched: &BTreeSet<String>,
) -> BTreeMap<String, f64> {
    let mut out = prev.clone();
    for hotkey in touched {
        let previous = prev.get(hotkey).copied().unwrap_or(0.0);
        let weight = new.get(hotkey).copied().unwrap_or(0.0);
        out.insert(hotkey.clone(), (1.0 - eta) * previous + eta * weight);
    }
    out
}

/// The final weight of every hotkey over the tiers (section 7.6).
///
/// The weight of a tier is `TIER_WEIGHT` (one third), and the weight of a hotkey is the sum of
/// its weights over the tiers. A hotkey that only appears in one tier keeps one third of its
/// weight there.
#[must_use]
pub fn combine_tiers(per_tier: &BTreeMap<String, BTreeMap<String, f64>>) -> BTreeMap<String, f64> {
    let mut combined: BTreeMap<String, f64> = BTreeMap::new();
    for tier in per_tier.values() {
        for (hotkey, weight) in tier {
            *combined.entry(hotkey.clone()).or_insert(0.0) += TIER_WEIGHT * weight;
        }
    }
    combined
}

/// The submitted weight vector (section 7.6).
///
/// The vector holds the hotkeys whose weight reaches `W_FLOOR`, at most `MAX_WEIGHT_ENTRIES`
/// of them. When fewer than `min_allowed_weights` entries remain, the next largest positive
/// weights fill the vector up to that minimum. The entries are normalised to sum to one, so the
/// sidecar hands the chain the same shares on every validator.
#[must_use]
pub fn weight_vector(
    w: &BTreeMap<String, f64>,
    min_allowed_weights: usize,
) -> BTreeMap<String, f64> {
    let mut positive: Vec<(&String, f64)> = w
        .iter()
        .filter(|(_, weight)| **weight > 0.0)
        .map(|(hotkey, weight)| (hotkey, *weight))
        .collect();
    // The map iterates in hotkey order, so a stable sort keeps the tie in hotkey order.
    positive.sort_by(|left, right| right.1.total_cmp(&left.1));

    let minimum = min_allowed_weights.min(MAX_WEIGHT_ENTRIES);
    let mut kept: Vec<(&String, f64)> = positive
        .iter()
        .filter(|(_, weight)| *weight >= W_FLOOR)
        .take(MAX_WEIGHT_ENTRIES)
        .map(|(hotkey, weight)| (*hotkey, *weight))
        .collect();
    if kept.len() < minimum {
        let mut chosen: BTreeSet<&String> = kept.iter().map(|(hotkey, _)| *hotkey).collect();
        for (hotkey, weight) in &positive {
            if kept.len() >= minimum || kept.len() >= MAX_WEIGHT_ENTRIES {
                break;
            }
            if chosen.insert(*hotkey) {
                kept.push((hotkey, *weight));
            }
        }
    }

    let total: f64 = kept.iter().map(|(_, weight)| *weight).sum();
    kept.into_iter()
        .map(|(hotkey, weight)| (hotkey.clone(), weight / total))
        .collect()
}

/// The champion of a task after one round (section 7.7).
///
/// The best entry with a closed gate omitted, with the verification passed, and that is not a
/// copy of the current champion becomes the champion when it cuts the current buffer count
/// `r_current_now` by at least `RATCHET_MIN_GAIN`. Otherwise the champion stays and its
/// `rounds_unchanged` grows by one; a new champion resets it to zero. With no current champion
/// the best verified entry is adopted.
#[must_use]
pub fn next_champion(
    current: Option<&Champion>,
    entries: &[ScoredEntry],
    r_current_now: Option<u64>,
    round_id: u64,
) -> Option<Champion> {
    let best = entries
        .iter()
        .filter(|entry| entry.gate_ok && entry.verified)
        .filter(|entry| !is_champion_copy(entry, current))
        .filter_map(|entry| {
            entry
                .result
                .measurement
                .as_ref()
                .map(|measurement| (entry, measurement.r))
        })
        .min_by(|left, right| {
            left.1
                .cmp(&right.1)
                .then_with(|| left.0.result.miner.hotkey.cmp(&right.0.result.miner.hotkey))
        });

    let Some((entry, r_new)) = best else {
        return current.map(held_unchanged);
    };
    let Some(solution) = entry.result.solution.clone() else {
        return current.map(held_unchanged);
    };
    let task_id = current.map_or_else(String::new, |champion| champion.task_id.clone());

    let Some(baseline) = r_current_now.or_else(|| current.map(|champion| champion.r)) else {
        return Some(Champion {
            task_id,
            solution,
            r: r_new,
            round_id,
            rounds_unchanged: 0,
        });
    };
    let gain = relative_gain(baseline, r_new);
    if gain >= RATCHET_MIN_GAIN {
        Some(Champion {
            task_id,
            solution,
            r: r_new,
            round_id,
            rounds_unchanged: 0,
        })
    } else {
        current.map(held_unchanged)
    }
}

/// The share of the old buffer count that the new one cuts.
#[allow(clippy::cast_precision_loss)]
fn relative_gain(baseline: u64, new: u64) -> f64 {
    if baseline == 0 {
        0.0
    } else {
        (baseline as f64 - new as f64) / baseline as f64
    }
}

/// Whether the entry repeats the statement of the champion.
///
/// `Champion` carries the solution but not its hashes, so a copy is the same statement; the
/// hashes of section 7.5 remain the authority of the de-duplication.
fn is_champion_copy(entry: &ScoredEntry, current: Option<&Champion>) -> bool {
    current.is_some_and(|champion| entry.result.solution.as_ref() == Some(&champion.solution))
}

/// The champion after a round without a change: its counter grows by one.
fn held_unchanged(champion: &Champion) -> Champion {
    Champion {
        rounds_unchanged: champion.rounds_unchanged.saturating_add(1),
        ..champion.clone()
    }
}
