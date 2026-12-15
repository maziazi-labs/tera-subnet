//! The scoring formula, the deduplication, the tiering, and the champion
//! (Dokumentasi.md sections 11.2 and 7).
//!
//! The tests of the raw score, of the penalties, and of the boundaries run their body since
//! CM-09 built the gate, the penalties, and the raw score. The tests of the tiering, of the
//! moving average, of the weight vector, and of the champion run their body since CM-11 built
//! them; the tests of the deduplication are still pending. The body of a pending test panics
//! until the engine lands; the macro of the crate turns that into a pass and fails the run when
//! a pending test starts to pass, so that the line in `tests/pending.toml` goes in the same
//! pull request as the feature (section 12.3).
//!
//! The golden values are read from `tests/golden/scoring_golden.json` and never written as
//! literals in the tests.

use std::collections::{BTreeMap, BTreeSet};

use tera_core::types::{Champion, EvalResult, Measurement, MinerIdentity, ScoredEntry};
use tera_core::wire::Solution;
use tera_spec_tests::scoring::{L0, score_of, scoring_golden, sorted_values, tolerance};
use tera_spec_tests::spec_test;

spec_test!(golden_rows_a_to_g_ungated_and_gated, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    let cases = golden["cases"]
        .as_array()
        .expect("the golden file holds the cases");
    assert_eq!(cases.len(), 7, "the golden file holds the cases A to G");

    for case in cases {
        let name = case["name"].as_str().expect("the case holds a name");
        let index_ratio = case["index_ratio"]
            .as_f64()
            .expect("the case holds the index ratio");
        let l_over_l0 = case["l_over_l0"]
            .as_f64()
            .expect("the case holds the plan ratio");

        let ungated = score_of(case, true);
        let expected_ungated = case["i_ungated"]
            .as_f64()
            .expect("the case holds the ungated score");
        assert!(
            (ungated - expected_ungated).abs() <= tolerance,
            "the ungated score of the case {name} is {ungated}, the golden file holds {expected_ungated}"
        );

        let gate_ok = tera_scoring::hard_cap_reason(index_ratio).is_none();
        let gated = score_of(case, gate_ok);
        let expected_gated = case["i_with_hard_cap"]
            .as_f64()
            .expect("the case holds the gated score");
        assert!(
            (gated - expected_gated).abs() <= tolerance,
            "the gated score of the case {name} is {gated}, the golden file holds {expected_gated}"
        );

        let x = tera_scoring::x_penalty(index_ratio);
        let expected_x = case["x"]
            .as_f64()
            .expect("the case holds the soft penalty of the index");
        assert!(
            (x - expected_x).abs() <= tolerance,
            "the soft penalty of the index of the case {name} is {x}, the golden file holds {expected_x}"
        );

        let p = tera_scoring::p_penalty(l_over_l0);
        let expected_p = case["p"]
            .as_f64()
            .expect("the case holds the soft penalty of the plan");
        assert!(
            (p - expected_p).abs() <= tolerance,
            "the soft penalty of the plan of the case {name} is {p}, the golden file holds {expected_p}"
        );
    }
});

spec_test!(boundary_r_at_r0_scores_zero, {
    let tolerance = tolerance();
    let score = tera_scoring::raw_score(
        true,
        1_000_000,
        1_000_000,
        2_000_000.0,
        2_000_000.0,
        0.1,
        L0,
        2 * L0,
    )
    .expect("the anchor of the case is valid");
    assert!(
        score.abs() <= tolerance,
        "a candidate that does not cut the buffer count has the score {score}"
    );
});

spec_test!(boundary_r_above_r0_scores_zero, {
    let tolerance = tolerance();
    let score = tera_scoring::raw_score(
        true,
        1_000_000,
        2_000_000,
        2_000_000.0,
        2_000_000.0,
        0.1,
        L0,
        2 * L0,
    )
    .expect("the anchor of the case is valid");
    assert!(
        score.abs() <= tolerance,
        "a candidate that grows the buffer count has the score {score}"
    );
});

spec_test!(boundary_c_above_c0_scores_zero, {
    let tolerance = tolerance();
    let score = tera_scoring::raw_score(
        true,
        1_000_000,
        1_000_000,
        2_000_000.0,
        3_000_000.0,
        0.1,
        L0,
        2 * L0,
    )
    .expect("the anchor of the case is valid");
    assert!(
        score.abs() <= tolerance,
        "a candidate that costs more than the anchor has the score {score}"
    );
});

spec_test!(boundary_index_ratio_quarter_and_one, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");

    let quarter = tera_scoring::x_penalty(0.25);
    assert!(
        (quarter - 1.0).abs() <= tolerance,
        "the soft penalty of the index ratio of a quarter is {quarter}"
    );

    assert!(
        tera_scoring::hard_cap_reason(0.25).is_none(),
        "the index ratio of a quarter is not a hard cap"
    );
    assert!(
        tera_scoring::hard_cap_reason(1.0).is_none(),
        "the index ratio of exactly one is not a hard cap"
    );

    let one = tera_scoring::x_penalty(1.0);
    let expected = golden["x_values"]["1.0"]
        .as_f64()
        .expect("the golden file holds the soft penalty of the index ratio of one");
    assert!(
        (one - expected).abs() <= tolerance,
        "the soft penalty of the index ratio of one is {one}, the golden file holds {expected}"
    );
});

spec_test!(boundary_plan_ratio_three, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");

    let three = tera_scoring::p_penalty(3.0);
    assert!(
        (three - 1.0).abs() <= tolerance,
        "the soft penalty of the plan ratio of three is {three}"
    );

    let expected = golden["p_values"]["3"]
        .as_f64()
        .expect("the golden file holds the soft penalty of the plan ratio of three");
    assert!(
        (three - expected).abs() <= tolerance,
        "the soft penalty of the plan ratio of three is {three}, the golden file holds {expected}"
    );

    let score = tera_scoring::raw_score(
        true,
        1_000_000,
        250_000,
        2_000_000.0,
        1_200_000.0,
        0.1,
        L0,
        3 * L0,
    )
    .expect("the anchor of the case is valid");
    let without_penalty = tera_scoring::raw_score(
        true,
        1_000_000,
        250_000,
        2_000_000.0,
        1_200_000.0,
        0.1,
        L0,
        2 * L0,
    )
    .expect("the anchor of the case is valid");
    assert!(
        (score - without_penalty).abs() <= tolerance,
        "the plan ratio of three has no penalty: {score} and {without_penalty}"
    );
});

spec_test!(invalid_anchor_returns_an_error, {
    let min_r0 = tera_scoring::constants::MIN_R0;

    let error = tera_scoring::raw_score(
        true,
        min_r0 - 1,
        100,
        2_000_000.0,
        1_000_000.0,
        0.1,
        L0,
        2 * L0,
    )
    .expect_err("a buffer count below the floor of the registration is an error");
    assert_eq!(
        error,
        tera_scoring::ScoreError::BufferCountTooSmall {
            r0: min_r0 - 1,
            min_r0,
        }
    );

    let error = tera_scoring::raw_score(true, 1_000_000, 100, 0.0, 1_000_000.0, 0.1, L0, 2 * L0)
        .expect_err("a planner cost of zero is an error");
    assert_eq!(error, tera_scoring::ScoreError::CostNotPositive { c0: 0.0 });

    let error = tera_scoring::raw_score(
        true,
        1_000_000,
        100,
        2_000_000.0,
        1_000_000.0,
        0.1,
        0,
        2 * L0,
    )
    .expect_err("a node count of zero is an error");
    assert_eq!(error, tera_scoring::ScoreError::NodeCountZero { l0: 0 });

    let error =
        tera_scoring::raw_score(true, 1_000_000, 100, 2_000_000.0, f64::NAN, 0.1, L0, 2 * L0)
            .expect_err("a planner cost that is not a number is an error");
    assert_eq!(error, tera_scoring::ScoreError::NotANumber);

    let error = tera_scoring::raw_score(true, 1_000_000, 100, 2_000_000.0, -1.0, 0.1, L0, 2 * L0)
        .expect_err("a negative planner cost is an error");
    assert_eq!(error, tera_scoring::ScoreError::NegativeValue);
});

spec_test!(score_is_bounded_and_monotone, {
    let tolerance = tolerance();
    let anchor = 1_000_000_u64;
    let cost = 2_000_000.0_f64;

    let mut previous = f64::INFINITY;
    for r in [
        0_u64,
        100_000,
        250_000,
        500_000,
        900_000,
        anchor,
        2 * anchor,
    ] {
        let score = tera_scoring::raw_score(true, anchor, r, cost, 1_000_000.0, 0.1, L0, 2 * L0)
            .expect("the anchor of the case is valid");
        assert!(
            (0.0..=1.0).contains(&score),
            "the score {score} of the buffer count {r} is out of the range"
        );
        assert!(
            score <= previous + tolerance,
            "the score {score} of the buffer count {r} grew above {previous}"
        );
        previous = score;
    }

    previous = f64::INFINITY;
    for c in [
        0.0_f64,
        500_000.0,
        1_200_000.0,
        1_600_000.0,
        cost,
        3_000_000.0,
    ] {
        let score = tera_scoring::raw_score(true, anchor, 250_000, cost, c, 0.1, L0, 2 * L0)
            .expect("the anchor of the case is valid");
        assert!(
            (0.0..=1.0).contains(&score),
            "the score {score} of the planner cost {c} is out of the range"
        );
        assert!(
            score <= previous + tolerance,
            "the score {score} of the planner cost {c} grew above {previous}"
        );
        previous = score;
    }

    previous = f64::INFINITY;
    for index_ratio in [0.0_f64, 0.1, 0.25, 0.6, 1.0, 2.0] {
        let score = tera_scoring::raw_score(
            true,
            anchor,
            250_000,
            cost,
            1_000_000.0,
            index_ratio,
            L0,
            2 * L0,
        )
        .expect("the anchor of the case is valid");
        assert!(
            (0.0..=1.0).contains(&score),
            "the score {score} of the index ratio {index_ratio} is out of the range"
        );
        assert!(
            score <= previous + tolerance,
            "the score {score} of the index ratio {index_ratio} grew above {previous}"
        );
        previous = score;
    }

    previous = f64::INFINITY;
    for node_count in [0_u32, L0, 2 * L0, 3 * L0, 6 * L0, 10 * L0] {
        let score = tera_scoring::raw_score(
            true,
            anchor,
            250_000,
            cost,
            1_000_000.0,
            0.1,
            L0,
            node_count,
        )
        .expect("the anchor of the case is valid");
        assert!(
            (0.0..=1.0).contains(&score),
            "the score {score} of the node count {node_count} is out of the range"
        );
        assert!(
            score <= previous + tolerance,
            "the score {score} of the node count {node_count} grew above {previous}"
        );
        previous = score;
    }

    let gated = tera_scoring::raw_score(false, anchor, 250_000, cost, 1_000_000.0, 0.1, L0, 2 * L0)
        .expect("the anchor of the case is valid");
    assert!(
        gated.abs() <= tolerance,
        "a candidate with a closed gate has the score {gated}"
    );
});

spec_test!(penalty_terms_are_monotone, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");

    let x_values = golden["x_values"]
        .as_object()
        .expect("the golden file holds the soft penalties of the index");
    let mut previous = f64::INFINITY;
    for (ratio, expected) in sorted_values(x_values) {
        let x = tera_scoring::x_penalty(ratio);
        assert!(
            (x - expected).abs() <= tolerance,
            "the soft penalty of the index ratio {ratio} is {x}, the golden file holds {expected}"
        );
        assert!(
            x <= previous + tolerance,
            "the soft penalty {x} of the index ratio {ratio} grew above {previous}"
        );
        previous = x;
    }

    let p_values = golden["p_values"]
        .as_object()
        .expect("the golden file holds the soft penalties of the plan");
    let mut previous = f64::INFINITY;
    for (ratio, expected) in sorted_values(p_values) {
        let p = tera_scoring::p_penalty(ratio);
        assert!(
            (p - expected).abs() <= tolerance,
            "the soft penalty of the plan ratio {ratio} is {p}, the golden file holds {expected}"
        );
        assert!(
            p <= previous + tolerance,
            "the soft penalty {p} of the plan ratio {ratio} grew above {previous}"
        );
        previous = p;
    }
});

spec_test!(dedup_order_is_deterministic, {
    // Section 7.5: the order of the entries never changes the factor of an entry, because
    // the order inside a cluster comes from the result seed and not from the input.
    let seed = [41u8; 32];
    let keys: [[u8; 32]; 6] = std::array::from_fn(|index| {
        let byte = u8::try_from(index + 1).expect("six keys fit in a byte");
        [byte; 32]
    });
    let hotkeys = [
        "hotkey-a", "hotkey-b", "hotkey-c", "hotkey-d", "hotkey-e", "hotkey-f",
    ];
    let coldkeys = [
        "coldkey-one",
        "coldkey-one",
        "coldkey-two",
        "coldkey-two",
        "coldkey-three",
        "coldkey-four",
    ];
    let hashes = [
        "canonical-a",
        "canonical-b",
        "canonical-shared",
        "canonical-shared",
        "canonical-e",
        "canonical-f",
    ];
    let shapes = [
        "shape-a", "shape-b", "shape-c", "shape-d", "shape-e", "shape-f",
    ];

    let entries: Vec<tera_scoring::ScoredEntry<'_>> = (0..6)
        .map(|index| tera_scoring::ScoredEntry {
            hotkey: hotkeys[index],
            coldkey: coldkeys[index],
            canonical_hash: Some(hashes[index]),
            plan_shape_hash: shapes[index],
            gate_ok: true,
            score: 0.5,
            hotkey_public_key: &keys[index],
        })
        .collect();

    let forward = tera_scoring::dedup(&entries, None, false, &seed);
    let reversed: Vec<tera_scoring::ScoredEntry<'_>> = entries.iter().rev().copied().collect();
    let backward = tera_scoring::dedup(&reversed, None, false, &seed);

    assert_eq!(forward.len(), 6, "the run answers every entry");
    for row in &forward {
        let twin = backward
            .iter()
            .find(|other| other.hotkey == row.hotkey)
            .expect("the entry is in both runs");
        assert_eq!(
            row.dedup, twin.dedup,
            "the factor of {} does not depend on the order of the entries",
            row.hotkey
        );
        assert_eq!(
            row.rank, twin.rank,
            "the rank of {} does not depend on the order of the entries",
            row.hotkey
        );
        assert_eq!(
            row.score, twin.score,
            "the score of {} does not depend on the order of the entries",
            row.hotkey
        );
    }

    // The two entries of one coldkey and the two entries of one canonical hash are two
    // clusters of two, and the two other entries are alone, so the factors are not all one.
    let total: f64 = forward.iter().map(|row| row.dedup).sum();
    let bound = 4.0 + tera_scoring::constants::DUP_BASE;
    assert!(
        (total - bound).abs() <= tolerance(),
        "the six entries hold the total factor {total}, the bound is {bound}"
    );
});

spec_test!(champion_copy_gets_no_deduplication, {
    // Section 7.5: an entry that copies the champion joins no cluster and earns nothing.
    let seed = [43u8; 32];
    let keys: [[u8; 32]; 4] = std::array::from_fn(|index| {
        let byte = u8::try_from(index + 1).expect("four keys fit in a byte");
        [byte; 32]
    });

    let entries = [
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-champion-shape",
            coldkey: "coldkey-one",
            canonical_hash: Some("canonical-of-the-champion"),
            plan_shape_hash: "shape-of-the-champion",
            gate_ok: true,
            score: 0.9,
            hotkey_public_key: &keys[0],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-champion-hash",
            coldkey: "coldkey-two",
            canonical_hash: Some("canonical-of-the-champion"),
            plan_shape_hash: "shape-of-another-answer",
            gate_ok: true,
            score: 0.8,
            hotkey_public_key: &keys[1],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-honest",
            coldkey: "coldkey-three",
            canonical_hash: Some("canonical-of-the-honest"),
            plan_shape_hash: "shape-of-the-honest",
            gate_ok: true,
            score: 0.5,
            hotkey_public_key: &keys[2],
        },
    ];
    let champion = tera_scoring::ChampionRef {
        canonical_hash: Some("canonical-of-the-champion"),
        plan_shape_hash: "shape-of-the-champion",
    };

    let out = tera_scoring::dedup(&entries, Some(champion), false, &seed);
    for row in &out {
        match row.hotkey {
            "hotkey-champion-shape" | "hotkey-champion-hash" => {
                assert_eq!(row.dedup, 0.0, "the copy of the champion earns nothing");
                assert_eq!(row.rank, None, "the copy of the champion joins no cluster");
                assert_eq!(row.score, 0.0, "the copy of the champion earns no score");
            }
            "hotkey-honest" => {
                assert_eq!(row.dedup, 1.0, "the honest answer keeps its factor");
                assert_eq!(
                    row.rank,
                    Some(1),
                    "the honest answer is the first of its cluster"
                );
                assert!(
                    (row.score - 0.5).abs() <= tolerance(),
                    "the honest answer keeps its score, the row holds {}",
                    row.score
                );
            }
            other => panic!("the run answered an entry it does not know: {other}"),
        }
    }
});

spec_test!(cluster_closure_merges_by_coldkey, {
    // Section 7.5: the clusters are the connected components of the graph whose edges join
    // the same canonical hash, the same plan shape hash, or the same coldkey.
    let seed = [47u8; 32];
    let keys: [[u8; 32]; 4] = std::array::from_fn(|index| {
        let byte = u8::try_from(index + 1).expect("four keys fit in a byte");
        [byte; 32]
    });

    // The first entry joins the second by the canonical hash, and the second joins the
    // third by the coldkey, so the three of them are one cluster. The fourth is alone.
    let entries = [
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-a",
            coldkey: "coldkey-one",
            canonical_hash: Some("canonical-shared"),
            plan_shape_hash: "shape-a",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[0],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-b",
            coldkey: "coldkey-two",
            canonical_hash: Some("canonical-shared"),
            plan_shape_hash: "shape-b",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[1],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-c",
            coldkey: "coldkey-two",
            canonical_hash: Some("canonical-c"),
            plan_shape_hash: "shape-c",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[2],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-d",
            coldkey: "coldkey-three",
            canonical_hash: Some("canonical-d"),
            plan_shape_hash: "shape-d",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[3],
        },
    ];

    let out = tera_scoring::dedup(&entries, None, false, &seed);
    let rank_of = |hotkey: &str| {
        out.iter()
            .find(|row| row.hotkey == hotkey)
            .and_then(|row| row.rank)
    };

    let ranks: BTreeSet<u32> = ["hotkey-a", "hotkey-b", "hotkey-c"]
        .iter()
        .filter_map(|hotkey| rank_of(hotkey))
        .collect();
    assert_eq!(
        ranks,
        BTreeSet::from([1, 2, 3]),
        "the three entries that share a hash or a coldkey hold the ranks one to three"
    );
    assert_eq!(
        rank_of("hotkey-d"),
        Some(1),
        "the entry that shares nothing with the others is the first of its own cluster"
    );

    let base = tera_scoring::constants::DUP_BASE;
    let bound = 2.0 + base * (1.0 / 2.0 + 1.0 / 3.0);
    let total: f64 = out.iter().map(|row| row.dedup).sum();
    assert!(
        (total - bound).abs() <= tolerance(),
        "the four entries hold the total factor {total}, the bound is {bound}"
    );
});

spec_test!(tier_weights_sum_to_one_and_hold_the_golden, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    let weights = &golden["weights"];
    let n = usize::try_from(
        weights["n_ranked"]
            .as_u64()
            .expect("the golden file holds the number of ranked miners"),
    )
    .expect("the number of ranked miners fits");
    let scores: BTreeMap<String, f64> = weights["s"]
        .as_array()
        .expect("the golden file holds the scores of the round")
        .iter()
        .enumerate()
        .map(|(index, score)| {
            (
                format!("hotkey-{index}"),
                score.as_f64().expect("the golden file holds a score"),
            )
        })
        .collect();

    let out = tera_scoring::tier_weights(&scores, n);
    let expected = weights["w"]
        .as_array()
        .expect("the golden file holds the weights of the round");
    assert_eq!(
        out.len(),
        expected.len(),
        "the round keeps the entries of the golden file"
    );
    let total: f64 = out.values().sum();
    assert!(
        (total - 1.0).abs() <= tolerance,
        "the weights of the tier sum to {total}"
    );
    for (actual, expected) in out.values().zip(expected) {
        let expected = expected.as_f64().expect("the golden file holds a weight");
        assert!(
            (actual - expected).abs() <= tolerance,
            "the weight {actual} is not the golden value {expected}"
        );
    }
});

spec_test!(tier_weights_keep_at_most_k_entries, {
    let golden = scoring_golden();
    let table = golden["top_k"]["n_to_k"]
        .as_object()
        .expect("the golden file holds the count of the top entries");
    for (n, k) in table {
        let n: usize = n.parse().expect("the key of the table is a number");
        let k = usize::try_from(k.as_u64().expect("the table holds the count"))
            .expect("the count fits");
        let scores: BTreeMap<String, f64> = (0..n)
            .map(|index| (format!("hotkey-{index:03}"), 0.5))
            .collect();
        let out = tera_scoring::tier_weights(&scores, n);
        assert_eq!(out.len(), k, "n = {n} keeps K = {k} entries");
        assert!(
            out.values().all(|weight| *weight > 0.0),
            "the kept entries have a positive weight"
        );
        let total: f64 = out.values().sum();
        assert!(
            (total - 1.0).abs() <= tolerance(),
            "the weights of n = {n} sum to {total}"
        );
    }
});

spec_test!(tier_weights_filter_below_theta, {
    let theta = tera_scoring::constants::THETA;
    let scores = BTreeMap::from([
        ("above".to_string(), theta + 0.01),
        ("equal".to_string(), theta),
        ("below".to_string(), theta - 0.01),
    ]);
    let out = tera_scoring::tier_weights(&scores, 20);
    assert_eq!(out.len(), 1, "only the score above THETA is eligible");
    assert!(out.contains_key("above"), "the eligible hotkey is kept");
    assert!(
        (out["above"] - 1.0).abs() <= tolerance(),
        "the single eligible hotkey holds the whole weight"
    );
});

spec_test!(ema_update_reaches_a_fixed_point, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    let ema = &golden["ema"];
    let eta = ema["eta"].as_f64().expect("the golden file holds ETA");
    let round = &ema["rounds"][0];
    let weights = table_of(&round["w"]);
    let touched = set_of(&round["evaluated"]);

    let mut state = BTreeMap::new();
    for _ in 0..200 {
        state = tera_scoring::ema_update(&state, &weights, eta, &touched);
    }
    let settled = tera_scoring::ema_update(&state, &weights, eta, &touched);
    assert_eq!(state.len(), touched.len(), "every touched hotkey is held");
    for (hotkey, value) in &state {
        let expected = weights.get(hotkey).copied().unwrap_or(0.0);
        assert!(
            (value - expected).abs() <= tolerance,
            "the hotkey {hotkey} settles at {value}, the weight is {expected}"
        );
        assert!(
            (settled[hotkey] - value).abs() <= f64::EPSILON,
            "the hotkey {hotkey} still moves after the fixed point"
        );
    }
});

spec_test!(ema_update_leaves_untouched_hotkeys_alone, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    let ema = &golden["ema"];
    let eta = ema["eta"].as_f64().expect("the golden file holds ETA");
    let rounds = ema["rounds"]
        .as_array()
        .expect("the golden file holds the rounds");
    let previous = table_of(&rounds[1]["ema"]);
    let weights = table_of(&rounds[2]["w"]);
    let touched = set_of(&rounds[2]["evaluated"]);
    let expected = table_of(&rounds[2]["ema"]);

    let out = tera_scoring::ema_update(&previous, &weights, eta, &touched);
    assert_eq!(out.len(), expected.len(), "the update keeps the hotkeys");
    for (hotkey, value) in &expected {
        let actual = out[hotkey];
        assert!(
            (actual - value).abs() <= tolerance,
            "the hotkey {hotkey} holds {actual}, the golden file holds {value}"
        );
    }
    assert!(
        out["B"] < previous["B"],
        "the evaluated hotkey without a weight decays"
    );
    assert_eq!(
        out["C"], previous["C"],
        "the hotkey that was not evaluated keeps its weight"
    );
});

spec_test!(ema_update_handles_the_eta_edges, {
    let previous = BTreeMap::from([("decays".to_string(), 0.5), ("replaced".to_string(), 0.25)]);
    let weights = BTreeMap::from([("replaced".to_string(), 1.0)]);
    let touched = BTreeSet::from(["decays".to_string(), "replaced".to_string()]);

    let unchanged = tera_scoring::ema_update(&previous, &weights, 0.0, &touched);
    assert_eq!(unchanged, previous, "ETA of zero leaves the average alone");

    let replaced = tera_scoring::ema_update(&previous, &weights, 1.0, &touched);
    assert_eq!(replaced["decays"], 0.0, "a weight of zero decays to zero");
    assert_eq!(
        replaced["replaced"], 1.0,
        "ETA of one replaces the average with the weight"
    );

    let halfway = tera_scoring::ema_update(&previous, &weights, 0.5, &touched);
    assert_eq!(halfway["decays"], 0.25, "half of the old weight is kept");
    assert_eq!(
        halfway["replaced"], 0.625,
        "the weight and the old average meet halfway"
    );
});

spec_test!(weight_vector_honours_the_floor, {
    let floor = tera_scoring::constants::W_FLOOR;
    let w = BTreeMap::from([
        ("above".to_string(), 2.0 * floor),
        ("at".to_string(), floor),
        ("below".to_string(), floor / 2.0),
        ("zero".to_string(), 0.0),
    ]);
    let out = tera_scoring::weight_vector(&w, 0);
    assert!(
        out.contains_key("above"),
        "the weight above the floor is kept"
    );
    assert!(out.contains_key("at"), "the weight at the floor is kept");
    assert!(
        !out.contains_key("below"),
        "the weight below the floor is left out"
    );
    assert!(!out.contains_key("zero"), "a zero weight is left out");
    let total: f64 = out.values().sum();
    assert!(
        (total - 1.0).abs() <= tolerance(),
        "the vector sums to {total}"
    );
    assert!(
        (out["above"] - 2.0 * out["at"]).abs() <= tolerance(),
        "the vector keeps the shares of the weights"
    );
});

spec_test!(weight_vector_honours_the_entry_cap, {
    let entries: BTreeMap<String, f64> = (0..100)
        .map(|index| (format!("hotkey-{index:03}"), 0.01))
        .collect();
    let out = tera_scoring::weight_vector(&entries, 0);
    let cap = tera_scoring::constants::MAX_WEIGHT_ENTRIES;
    assert_eq!(out.len(), cap, "the vector holds at most {cap} entries");
    let total: f64 = out.values().sum();
    assert!(
        (total - 1.0).abs() <= tolerance(),
        "the vector sums to {total}"
    );
    for index in 0..cap {
        assert!(
            out.contains_key(&format!("hotkey-{index:03}")),
            "the tie keeps the first hotkeys"
        );
    }
});

spec_test!(weight_vector_fills_the_minimum, {
    let w = BTreeMap::from([
        ("high".to_string(), 0.1),
        ("low-a".to_string(), 0.0009),
        ("low-b".to_string(), 0.0008),
        ("low-c".to_string(), 0.0007),
        ("zero".to_string(), 0.0),
    ]);
    let out = tera_scoring::weight_vector(&w, 3);
    assert_eq!(out.len(), 3, "the vector grows to the minimum of three");
    assert!(
        out.contains_key("high"),
        "the weight above the floor is kept"
    );
    assert!(
        out.contains_key("low-a") && out.contains_key("low-b"),
        "the next largest positive weights fill the vector"
    );
    assert!(
        !out.contains_key("low-c") && !out.contains_key("zero"),
        "the vector stops at the minimum"
    );
    let total: f64 = out.values().sum();
    assert!(
        (total - 1.0).abs() <= tolerance(),
        "the vector sums to {total}"
    );
});

spec_test!(next_champion_keeps_the_champion_below_two_percent, {
    let current = champion(1000);
    let entries = [measured_entry("hotkey-a", 985, true)];
    let out = tera_scoring::next_champion(Some(&current), &entries, Some(1000), 7)
        .expect("a champion stays");
    assert_eq!(
        out.r, current.r,
        "a gain below two percent keeps the champion"
    );
    assert_eq!(out.solution, current.solution, "the statement is unchanged");
    assert_eq!(
        out.round_id, current.round_id,
        "the round of the champion stays"
    );
    assert_eq!(
        out.rounds_unchanged,
        current.rounds_unchanged + 1,
        "the rounds without a change are counted"
    );

    let entries = [measured_entry("hotkey-b", 980, true)];
    let out = tera_scoring::next_champion(Some(&current), &entries, Some(1000), 8)
        .expect("a champion is chosen");
    assert_eq!(out.r, 980, "a gain of two percent replaces the champion");
    assert_eq!(out.round_id, 8, "the new champion carries the round");
    assert_eq!(out.rounds_unchanged, 0, "a change resets the counter");
});

spec_test!(next_champion_keeps_the_champion_on_an_equal_result, {
    let current = champion(1000);
    let entries = [measured_entry("hotkey-a", current.r, true)];
    let out = tera_scoring::next_champion(Some(&current), &entries, Some(current.r), 9)
        .expect("a champion stays");
    assert_eq!(out.r, current.r, "an equal result keeps the champion");
    assert_eq!(out.solution, current.solution, "the statement is unchanged");
    assert_eq!(
        out.rounds_unchanged,
        current.rounds_unchanged + 1,
        "the rounds without a change are counted"
    );
});

spec_test!(next_champion_ignores_a_regression, {
    let current = champion(1000);
    let entries = [measured_entry("hotkey-a", 1100, true)];
    let out = tera_scoring::next_champion(Some(&current), &entries, Some(current.r), 10)
        .expect("a champion stays");
    assert_eq!(
        out.r, current.r,
        "a worse result never becomes the champion"
    );
    assert_eq!(out.solution, current.solution, "the statement is unchanged");
    assert_eq!(
        out.rounds_unchanged,
        current.rounds_unchanged + 1,
        "the rounds without a change are counted"
    );
});

spec_test!(next_champion_rejects_a_failed_verification, {
    let current = champion(1000);
    let entries = [measured_entry("hotkey-a", 900, false)];
    let out = tera_scoring::next_champion(Some(&current), &entries, Some(current.r), 11)
        .expect("a champion stays");
    assert_eq!(
        out.r, current.r,
        "an entry that fails the verify sets never becomes the champion"
    );
    assert_eq!(out.solution, current.solution, "the statement is unchanged");
    assert_eq!(
        out.rounds_unchanged,
        current.rounds_unchanged + 1,
        "the rounds without a change are counted"
    );
});

/// The champion of the task of the tests.
fn champion(r: u64) -> Champion {
    Champion {
        task_id: "task".to_string(),
        solution: Solution {
            rewritten_sql: "SELECT 1".to_string(),
            new_indexes: Vec::new(),
        },
        r,
        round_id: 1,
        rounds_unchanged: 0,
    }
}

/// One scored entry with a measurement of `r` buffers and a statement of its own.
fn measured_entry(hotkey: &str, r: u64, verified: bool) -> ScoredEntry {
    ScoredEntry {
        result: EvalResult {
            miner: MinerIdentity {
                uid: 1,
                hotkey: hotkey.to_string(),
                coldkey: "coldkey".to_string(),
            },
            reject_reason: None,
            solution: Some(Solution {
                rewritten_sql: format!("SELECT {r}"),
                new_indexes: Vec::new(),
            }),
            canonical_hash: None,
            node_count: Some(1),
            measurement: Some(Measurement {
                r,
                c: 1.0,
                per_set: Vec::new(),
                plan_shape_hash: "hash".to_string(),
                new_index_bytes: 0,
                base_table_bytes: 0,
                index_ratio: 0.0,
                wall_ms: 0.0,
            }),
        },
        gate_ok: true,
        i: 1.0,
        d: 1.0,
        e: 1.0,
        verified,
    }
}

/// The values of one table of the golden file, keyed by hotkey.
fn table_of(value: &serde_json::Value) -> BTreeMap<String, f64> {
    value
        .as_object()
        .expect("the golden file holds a table")
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                value.as_f64().expect("the table holds a number"),
            )
        })
        .collect()
}

/// The hotkeys of one list of the golden file.
fn set_of(value: &serde_json::Value) -> BTreeSet<String> {
    value
        .as_array()
        .expect("the golden file holds a list")
        .iter()
        .map(|value| value.as_str().expect("the list holds a hotkey").to_string())
        .collect()
}

/// The scoring version of the constants has to be the version of the golden file, so that a
/// change of the scoring goes through the unlock path of section 12.2 (rules V-7 and V-8).
#[test]
fn scoring_version_matches_golden() {
    let golden = tera_spec_tests::golden("scoring_golden.json");
    let version = golden["scoring_version"]
        .as_u64()
        .expect("the golden file holds the scoring version");
    assert_eq!(tera_scoring::constants::SCORING_VERSION, version);
}
