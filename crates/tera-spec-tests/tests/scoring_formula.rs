//! The scoring formula, the deduplication, the tiering, and the champion
//! (Dokumentasi.md sections 11.2 and 7).
//!
//! Every test of this file but one is pending: the scoring engine is built by CM-09 to
//! CM-11. The body of a pending test panics until the engine lands; the macro of the crate
//! turns that into a pass and fails the run when a pending test starts to pass, so that the
//! line in `tests/pending.toml` goes in the same pull request as the feature (section 12.3).
//!
//! The golden values are read from `tests/golden/scoring_golden.json` and never written as
//! literals in the tests.

use tera_spec_tests::spec_test;

spec_test!(golden_rows_a_to_g_ungated_and_gated, {
    todo!(
        "tera_scoring::raw_score (CM-09): the cases A to G of the golden file, the columns i_ungated and i_with_hard_cap, with the tolerance of the file"
    );
});

spec_test!(boundary_r_at_r0_scores_zero, {
    todo!("tera_scoring::raw_score (CM-09): R = R0 scores zero");
});

spec_test!(boundary_r_above_r0_scores_zero, {
    todo!("tera_scoring::raw_score (CM-09): R > R0 scores zero");
});

spec_test!(boundary_c_above_c0_scores_zero, {
    todo!("tera_scoring::raw_score (CM-09): C > C0 scores zero");
});

spec_test!(boundary_index_ratio_quarter_and_one, {
    todo!("tera_scoring::raw_score (CM-09): the index ratio of exactly 0.25 and of exactly 1.0");
});

spec_test!(boundary_plan_ratio_three, {
    todo!("tera_scoring::raw_score (CM-09): the plan ratio L/L0 of exactly 3");
});

spec_test!(invalid_anchor_returns_an_error, {
    todo!(
        "tera_scoring::raw_score (CM-09): R0 below MIN_R0, C0 of zero or less, NaN, and a negative value return an error"
    );
});

spec_test!(score_is_bounded_and_monotone, {
    todo!(
        "tera_scoring::raw_score (CM-09): the properties of section 7.3, 0 <= I <= 1, G = 0 gives I = 0, and I does not grow with R, C, the index ratio, or L"
    );
});

spec_test!(penalty_terms_are_monotone, {
    todo!(
        "tera_scoring::raw_score (CM-09): X and P do not grow with the index ratio and with the plan ratio; the x_values and p_values of the golden file"
    );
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
