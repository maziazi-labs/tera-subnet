//! The scoring formula, the deduplication, the tiering, and the champion
//! (Dokumentasi.md sections 11.2 and 7).
//!
//! The tests of the raw score, of the penalties, and of the boundaries run their body since
//! CM-09 built the gate, the penalties, and the raw score. The tests of the deduplication, of
//! the tiering, and of the champion are still pending, because the engine is built by CM-09 to
//! CM-11. The body of a pending test panics until the engine lands; the macro of the crate
//! turns that into a pass and fails the run when a pending test starts to pass, so that the
//! line in `tests/pending.toml` goes in the same pull request as the feature (section 12.3).
//!
//! The golden values are read from `tests/golden/scoring_golden.json` and never written as
//! literals in the tests.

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
    todo!(
        "tera_scoring::dedup (CM-10): the same entries in another order get the same D, with the same RESULT_SEED"
    );
});

spec_test!(champion_copy_gets_no_deduplication, {
    todo!(
        "tera_scoring::dedup (CM-10): an entry with the canonical hash or the plan shape hash of the champion gets D = 0"
    );
});

spec_test!(cluster_closure_merges_by_coldkey, {
    todo!(
        "tera_scoring::dedup (CM-10): the clusters are the connected components of the same canonical hash, the same plan shape hash, or the same coldkey"
    );
});

spec_test!(tier_weights_sum_to_one_and_hold_the_golden, {
    todo!(
        "tera_scoring::tier_weights (CM-11): the weights of a tier sum to one and hold the golden values of the top_k of the golden file with n = 20"
    );
});

spec_test!(tier_weights_keep_at_most_k_entries, {
    todo!("tera_scoring::tier_weights (CM-11): at most K = ceil(0.15 * n) entries are kept");
});

spec_test!(tier_weights_filter_below_theta, {
    todo!(
        "tera_scoring::tier_weights (CM-11): an entry with a score of or below THETA is not eligible"
    );
});

spec_test!(ema_update_reaches_a_fixed_point, {
    todo!("tera_scoring::ema_update (CM-11): the same entries every round reach a fixed point");
});

spec_test!(ema_update_leaves_untouched_hotkeys_alone, {
    todo!(
        "tera_scoring::ema_update (CM-11): a hotkey that is not in the update keeps its weight, and an entry with a weight of zero decays"
    );
});

spec_test!(ema_update_handles_the_eta_edges, {
    todo!(
        "tera_scoring::ema_update (CM-11): the edges of ETA, a weight of zero decays the old one and a weight of one replaces it"
    );
});

spec_test!(weight_vector_honours_the_floor, {
    todo!("tera_scoring::weight_vector (CM-11): an entry below W_FLOOR is left out");
});

spec_test!(weight_vector_honours_the_entry_cap, {
    todo!("tera_scoring::weight_vector (CM-11): at most MAX_WEIGHT_ENTRIES entries are submitted");
});

spec_test!(weight_vector_fills_the_minimum, {
    todo!("tera_scoring::weight_vector (CM-11): the vector grows to min_allowed_weights entries");
});

spec_test!(next_champion_keeps_the_champion_below_two_percent, {
    todo!("tera_scoring::next_champion (CM-11): a gain below RATCHET_MIN_GAIN keeps the champion");
});

spec_test!(next_champion_keeps_the_champion_on_an_equal_result, {
    todo!(
        "tera_scoring::next_champion (CM-11): an entry with the same R as the champion does not replace it"
    );
});

spec_test!(next_champion_ignores_a_regression, {
    todo!(
        "tera_scoring::next_champion (CM-11): an entry with a worse R never becomes the champion"
    );
});

spec_test!(next_champion_rejects_a_failed_verification, {
    todo!(
        "tera_scoring::next_champion (CM-11): an entry that fails the verify sets never becomes the champion"
    );
});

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
