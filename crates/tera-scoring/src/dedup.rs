//! The de-duplication of one task round (Dokumentasi.md section 7.5).
//!
//! The round hands over the scored entries after the champion handling; this module decides the
//! participants, groups them into clusters, and gives every entry its factor `D`. The score is
//! `E = I · D`. Three relations decide the clusters: the gate `G` of the round, the hashes of the
//! statement, and the coldkey that pays for the hotkey. The order inside a cluster follows the
//! result seed, which no miner sees before it answers.

use std::collections::HashMap;

use crate::constants::DUP_BASE;

/// The number of lottery bytes that order a cluster.
///
/// Sixteen bytes keep the collision of two tickets practically impossible, and the tie falls to
/// the SS58 string.
pub const LOTTERY_DIGEST_LEN: usize = 16;

/// The champion of a task, as far as the de-duplication needs it (section 7.7).
#[derive(Debug, Clone, Copy)]
pub struct ChampionRef<'a> {
    /// The canonical hash of the champion, if the champion has one.
    pub canonical_hash: Option<&'a str>,
    /// The plan-shape hash of the champion.
    pub plan_shape_hash: &'a str,
}

/// One scored entry of a task round.
#[derive(Debug, Clone, Copy)]
pub struct ScoredEntry<'a> {
    /// The SS58 address of the hotkey; it is also the tie break inside a cluster.
    pub hotkey: &'a str,
    /// The SS58 address of the coldkey that pays for the hotkey.
    pub coldkey: &'a str,
    /// The hash of the canonical query, when the evaluator produced one.
    pub canonical_hash: Option<&'a str>,
    /// The hash of the shape of the plan of section 6.3.
    pub plan_shape_hash: &'a str,
    /// The gate `G` of section 7.1.
    pub gate_ok: bool,
    /// The raw score `I` of section 7.2; it is zero when the gate is closed.
    pub score: f64,
    /// The 32 bytes of the hotkey public key, the second half of the lottery ticket.
    pub hotkey_public_key: &'a [u8; 32],
}

/// The factor of one entry and the score it leaves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deduped<'a> {
    /// The SS58 address of the hotkey.
    pub hotkey: &'a str,
    /// The factor `D` of section 7.5.
    pub dedup: f64,
    /// The score after the de-duplication, `E = I · D`.
    pub score: f64,
    /// The rank inside the cluster, one-based; `None` when the entry joins no cluster.
    pub rank: Option<u32>,
}

/// The lottery ticket of one hotkey, `blake2b(RESULT_SEED ‖ hotkey_public_key_32_bytes)`.
///
/// The seed is unknown to the miners until after they answer, and every validator derives the
/// same value, so the order inside a cluster cannot be ground against.
#[must_use]
pub fn lottery_key(
    result_seed: &[u8; 32],
    hotkey_public_key: &[u8; 32],
) -> [u8; LOTTERY_DIGEST_LEN] {
    use blake2::Blake2b;
    use blake2::digest::Digest;
    use blake2::digest::consts::U16;

    let mut hasher = Blake2b::<U16>::new();
    hasher.update(result_seed);
    hasher.update(hotkey_public_key);
    let digest = hasher.finalize();
    let mut out = [0u8; LOTTERY_DIGEST_LEN];
    out.copy_from_slice(&digest);
    out
}

/// The root of the union-find tree that holds `index`.
fn find(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}

/// Joins the trees of `a` and `b`, keeping the smaller root.
fn union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        let (keep, drop) = if ra < rb { (ra, rb) } else { (rb, ra) };
        parent[drop] = keep;
    }
}

/// De-duplicates the entries of one task round and gives every entry its `D`.
///
/// An entry that copies the champion gets `D = 0` and joins no cluster, unless the plateau rule
/// of section 7.7 is active. Only entries with `G = 1` join a cluster. The clusters are the
/// connected components of the graph whose edges join the same canonical hash, the same plan
/// shape, or the same coldkey. Rank one gets `D = 1`, rank `r > 1` gets `D = DUP_BASE / r`.
///
/// The result keeps the order of the input, so an evaluator can zip it back to its own entries.
#[must_use]
pub fn dedup<'a>(
    entries: &[ScoredEntry<'a>],
    champion: Option<ChampionRef<'_>>,
    plateau_active: bool,
    result_seed: &[u8; 32],
) -> Vec<Deduped<'a>> {
    let is_copy: Vec<bool> = entries
        .iter()
        .map(|entry| {
            if plateau_active {
                return false;
            }
            champion.is_some_and(|champ| {
                entry.plan_shape_hash == champ.plan_shape_hash
                    || (entry.canonical_hash.is_some()
                        && entry.canonical_hash == champ.canonical_hash)
            })
        })
        .collect();

    let participants: Vec<usize> = (0..entries.len())
        .filter(|&index| entries[index].gate_ok && !is_copy[index])
        .collect();

    let mut parent: Vec<usize> = (0..entries.len()).collect();
    let mut by_canonical: HashMap<&str, usize> = HashMap::new();
    let mut by_plan_shape: HashMap<&str, usize> = HashMap::new();
    let mut by_coldkey: HashMap<&str, usize> = HashMap::new();
    for &index in &participants {
        let entry = &entries[index];
        if let Some(hash) = entry.canonical_hash {
            join_or_insert(&mut by_canonical, &mut parent, hash, index);
        }
        join_or_insert(
            &mut by_plan_shape,
            &mut parent,
            entry.plan_shape_hash,
            index,
        );
        join_or_insert(&mut by_coldkey, &mut parent, entry.coldkey, index);
    }

    let mut clusters: HashMap<usize, Vec<usize>> = HashMap::new();
    for &index in &participants {
        clusters
            .entry(find(&mut parent, index))
            .or_default()
            .push(index);
    }

    let mut rank_of_entry: HashMap<usize, u32> = HashMap::new();
    for members in clusters.values_mut() {
        let mut tickets: Vec<([u8; LOTTERY_DIGEST_LEN], &str, usize)> = members
            .iter()
            .map(|&index| {
                let entry = &entries[index];
                (
                    lottery_key(result_seed, entry.hotkey_public_key),
                    entry.hotkey,
                    index,
                )
            })
            .collect();
        tickets.sort_unstable();
        for (position, (_, _, index)) in tickets.into_iter().enumerate() {
            rank_of_entry.insert(index, u32::try_from(position + 1).unwrap_or(u32::MAX));
        }
    }

    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let rank = rank_of_entry.get(&index).copied();
            let dedup = match rank {
                Some(1) => 1.0,
                Some(rank) => DUP_BASE / f64::from(rank),
                None => 0.0,
            };
            Deduped {
                hotkey: entry.hotkey,
                dedup,
                score: entry.score * dedup,
                rank,
            }
        })
        .collect()
}

/// Joins the entry to the group of `key`, or records the entry as the first of that group.
fn join_or_insert<'a>(
    seen: &mut HashMap<&'a str, usize>,
    parent: &mut [usize],
    key: &'a str,
    index: usize,
) {
    if let Some(&first) = seen.get(key) {
        union(parent, first, index);
    } else {
        seen.insert(key, index);
    }
}

#[cfg(test)]
mod tests {
    use super::{ChampionRef, ScoredEntry, dedup, lottery_key};
    use crate::constants::DUP_BASE;

    const SEED: [u8; 32] = [7u8; 32];
    const KEY_A: [u8; 32] = [1u8; 32];
    const KEY_B: [u8; 32] = [2u8; 32];
    const KEY_C: [u8; 32] = [3u8; 32];

    fn entry<'a>(
        hotkey: &'a str,
        coldkey: &'a str,
        shape: &'a str,
        key: &'a [u8; 32],
        score: f64,
    ) -> ScoredEntry<'a> {
        ScoredEntry {
            hotkey,
            coldkey,
            canonical_hash: Some(shape),
            plan_shape_hash: shape,
            gate_ok: true,
            score,
            hotkey_public_key: key,
        }
    }

    #[test]
    fn three_identical_solutions_earn_the_series_of_section_7_5() {
        let entries = [
            entry("hk1", "ck", "same", &KEY_A, 0.6),
            entry("hk2", "ck", "same", &KEY_B, 0.6),
            entry("hk3", "ck", "same", &KEY_C, 0.6),
        ];
        let out = dedup(&entries, None, false, &SEED);
        let mut earned: Vec<f64> = out.iter().map(|row| row.score).collect();
        earned.sort_by(|a, b| b.total_cmp(a));
        assert!((earned[0] - 0.6).abs() < 1e-12, "{earned:?}");
        assert!((earned[1] - 0.03).abs() < 1e-12, "{earned:?}");
        assert!((earned[2] - 0.02).abs() < 1e-12, "{earned:?}");
    }

    #[test]
    fn ten_sybil_hotkeys_gain_at_most_the_bound() {
        let mut hotkeys = Vec::new();
        let mut keys = Vec::new();
        for index in 0..10u8 {
            hotkeys.push(format!("hk{index}"));
            keys.push([index.wrapping_add(10); 32]);
        }
        let entries: Vec<ScoredEntry<'_>> = (0..10)
            .map(|index| ScoredEntry {
                hotkey: hotkeys[index].as_str(),
                coldkey: "ck",
                canonical_hash: Some("same"),
                plan_shape_hash: "same",
                gate_ok: true,
                score: 1.0,
                hotkey_public_key: &keys[index],
            })
            .collect();
        let total: f64 = dedup(&entries, None, false, &SEED)
            .iter()
            .map(|row| row.dedup)
            .sum();
        let bound = 1.0 + DUP_BASE * (2..=10).map(|r| 1.0 / f64::from(r)).sum::<f64>();
        assert!((total - bound).abs() < 1e-12, "{total} != {bound}");
        assert!((bound - 1.192_897).abs() < 1e-6, "{bound}");
    }

    #[test]
    fn champion_copies_get_zero_and_join_no_cluster() {
        let entries = [
            entry("hk1", "ck", "champ", &KEY_A, 0.9),
            entry("hk2", "ck2", "fresh", &KEY_B, 0.5),
        ];
        let champ = ChampionRef {
            canonical_hash: Some("champ"),
            plan_shape_hash: "champ",
        };
        let out = dedup(&entries, Some(champ), false, &SEED);
        assert_eq!(out[0].dedup, 0.0);
        assert_eq!(out[0].rank, None);
        assert_eq!(out[0].score, 0.0);
        assert_eq!(out[1].rank, Some(1));
        assert!((out[1].score - 0.5).abs() < 1e-12);

        let plateau = dedup(&entries, Some(champ), true, &SEED);
        assert!(plateau[0].dedup > 0.0, "the plateau rule holds copies in");
        assert!(plateau[0].rank.is_some());
    }

    #[test]
    fn closed_gate_entries_join_no_cluster() {
        let mut closed = entry("hk1", "ck", "same", &KEY_A, 0.9);
        closed.gate_ok = false;
        let entries = [closed, entry("hk2", "ck", "same", &KEY_B, 0.4)];
        let out = dedup(&entries, None, false, &SEED);
        assert_eq!(out[0].score, 0.0);
        assert_eq!(out[0].rank, None);
        assert_eq!(out[1].rank, Some(1));
    }

    #[test]
    fn independent_operators_stay_apart() {
        let entries = [
            entry("hk1", "ck1", "plan-a", &KEY_A, 0.4),
            entry("hk2", "ck2", "plan-b", &KEY_B, 0.3),
        ];
        let out = dedup(&entries, None, false, &SEED);
        assert_eq!(out[0].rank, Some(1));
        assert_eq!(out[1].rank, Some(1));
        assert_eq!(out[0].dedup, 1.0);
        assert_eq!(out[1].dedup, 1.0);
    }

    #[test]
    fn bridging_coldkey_merges_two_clusters() {
        let entries = [
            entry("hk1", "ck1", "plan-a", &KEY_A, 0.4),
            entry("hk2", "ck2", "plan-b", &KEY_B, 0.3),
            entry("hk3", "ck1", "plan-b", &KEY_C, 0.2),
        ];
        let out = dedup(&entries, None, false, &SEED);
        let mut ranks: Vec<Option<u32>> = out.iter().map(|row| row.rank).collect();
        ranks.sort();
        assert_eq!(ranks, vec![Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn lottery_key_is_stable_and_two_sided() {
        assert_eq!(lottery_key(&SEED, &KEY_A), lottery_key(&SEED, &KEY_A));
        assert_ne!(lottery_key(&SEED, &KEY_A), lottery_key(&SEED, &KEY_B));
        assert_ne!(lottery_key(&SEED, &KEY_A), lottery_key(&[8u8; 32], &KEY_A));
    }
}
