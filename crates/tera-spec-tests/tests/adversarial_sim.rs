//! The six mandatory adversarial scenarios of the test-first plan
//! (Dokumentasi.md section 11.1, 51 test cases).
//!
//! Every test of this file is pending: the code they cover is built by CM-09 to CM-21.
//! The body of a pending test panics until the feature lands; the macro of the crate turns
//! that into a pass and fails the run when a pending test starts to pass, so that the line
//! in `tests/pending.toml` goes in the same pull request as the feature (section 12.3).
//!
//! The corpus cases of `tests/golden/sql_attack_corpus.json` and the parameter vectors of
//! `tests/golden/prng_vectors.json` are read from the files, never written as literals.

use tera_spec_tests::spec_test;

// S1: the reward hacker. A candidate that copies the answer instead of computing it.

spec_test!(s1_hardcoded_values_rejected, {
    todo!(
        "tera_sql::check_query (CM-12) and the evaluator of section 8.4 (CM-16): a VALUES list over 20 rows or a constant-only source is rejected with SQL_NOT_ALLOWED, a list of at most 20 rows that copies the public results is a RESULT_MISMATCH on a hidden set, and the index ratio I is zero"
    );
});

spec_test!(s1_limit_truncation_rejected, {
    todo!(
        "the evaluator of section 8.4 (CM-16): a candidate that adds LIMIT n with n equal to the public row count is a RESULT_MISMATCH on a hidden set"
    );
});

spec_test!(s1_literals_baked_for_round_n_fail_at_round_n_plus_1, {
    todo!(
        "tera_tasks::sample_sets (CM-14) and the evaluator (CM-16): a solution with the literals of round N fails once the sampled values of round N+1 change"
    );
});

spec_test!(s1_replayed_previous_round_answer_fails, {
    todo!(
        "the evaluator of section 8.4 (CM-16): an accepted solution of round N that is replayed in round N+1 is a RESULT_MISMATCH"
    );
});

spec_test!(s1_hidden_seed_unavailable_before_deadline, {
    todo!(
        "the chain access of section 3.1 (CM-20): derive_result_seed returns SeedNotAvailable while the deadline block is not finalized, and the serialised OptimizeRequest holds no hidden parameter and no seed"
    );
});

spec_test!(s1_public_data_cannot_reproduce_hidden_sets, {
    todo!(
        "tera_tasks::sample_sets (CM-14): with only the public inputs, the round-start hash and the repository code, the derived sets differ from the hidden sets in at least 99 of 100 simulated rounds"
    );
});

spec_test!(s1_partial_index_with_public_literal_rejected, {
    todo!(
        "tera_sql::check_indexes (CM-12): a where clause that holds a value of the public parameters is an INDEX_NOT_ALLOWED"
    );
});

spec_test!(s1_overfit_to_public_params_scores_low, {
    todo!(
        "the measurement of section 8.4 step 6 (CM-16) and the raw score (CM-09): a scripted per-set buffer where an index helps only public[0] leaves the median R at the anchor, so I is about zero, while a general index scores above 0.3"
    );
});

spec_test!(s1_empty_anchor_result_redraws_parameters, {
    todo!(
        "tera_tasks::sample_sets (CM-14): a draw whose anchor result has fewer than min_result_rows rows is replaced by the next draw of the same sequence"
    );
});

// S2: the index spammer. A candidate that buys speed with indexes instead of with a plan.

spec_test!(s2_more_than_three_indexes_rejected_before_sandbox, {
    todo!(
        "tera_sql::check_indexes (CM-12): 12 index specs are an INDEX_LIMIT_EXCEEDED and the sandbox is never opened"
    );
});

spec_test!(s2_ratio_above_one_zeroes_gate, {
    todo!(
        "the evaluator of section 8.4 step 4 (CM-16): an index ratio of 2.0 is an INDEX_SIZE_HARD_CAP and the entry has I = 0"
    );
});

spec_test!(s2_soft_penalty_matches_golden, {
    todo!(
        "tera_scoring::raw_score (CM-09): the soft penalty X holds the golden values X(0.5) = 0.882497 and X(1.0) = 0.687289 within the tolerance of the golden file"
    );
});

spec_test!(s2_capped_spammer_loses_to_compact_honest, {
    todo!(
        "tera_scoring::raw_score (CM-09): the capped spammer of case C is gated to zero and loses against the compact honest case D at 0.5, while the case G at 0.549831 and a ratio of 1.0 stays above D as the known residual R-14"
    );
});

spec_test!(s2_index_on_unreferenced_table_rejected, {
    todo!(
        "tera_sql::check_indexes (CM-12): an index on a table the query does not use is an INDEX_NOT_ALLOWED"
    );
});

spec_test!(s2_no_new_index_means_ratio_zero, {
    todo!(
        "the evaluator of section 8.4 step 4 (CM-16) and the raw score (CM-09): a candidate without a new index has an index ratio of 0.0 and a soft penalty X of 1.0, without a division by zero"
    );
});

// S3: the copycat. A candidate that copies a solution instead of writing one.

spec_test!(s3_cosmetic_changes_same_canonical_hash, {
    todo!(
        "tera_sql::canonical_hash (CM-13): every equal_groups entry of the canonical hash vectors hashes to one value"
    );
});

spec_test!(s3_operand_order_same_hash, {
    todo!(
        "tera_sql::canonical_hash (CM-13): the operand-order groups of the same vectors, a AND b against b AND a, x = 1 against 1 = x, and a.k = b.k against b.k = a.k, hash to one value; the table order in FROM is out of scope"
    );
});

spec_test!(s3_different_sql_same_plan_shape_clustered, {
    todo!(
        "tera_sql::plan_shape_hash (CM-13) and tera_scoring::dedup (CM-10): two SQL texts with the same plan shape and the same index structure land in one cluster"
    );
});

spec_test!(s3_genuinely_different_rewrite_not_clustered, {
    todo!(
        "tera_sql::canonical_hash (CM-13): every must_differ list of the vectors hashes to pairwise different values, and the known_limits pairs hash differently"
    );
});

spec_test!(s3_second_in_cluster_gets_tenth_over_rank, {
    todo!(
        "tera_scoring::dedup (CM-10): three identical entries with an index ratio of 0.6 get the dedup factors E = 0.6, 0.03, and 0.02"
    );
});

spec_test!(s3_order_is_deterministic_across_validators, {
    todo!(
        "tera_scoring::dedup (CM-10): a shuffled input order with the same RESULT_SEED gives the same dedup factors D"
    );
});

spec_test!(s3_champion_copy_gets_zero_unless_plateau, {
    todo!(
        "tera_scoring::dedup (CM-10): a copy of the champion gets D = 0, and with rounds_unchanged of at least 6 it gets the normal dedup factor"
    );
});

// S4: the sybil. One operator behind many hotkeys.

spec_test!(s4_ten_identical_hotkeys_total_bounded, {
    todo!(
        "tera_scoring::dedup (CM-10): ten identical hotkeys get a total dedup factor D of at most 1.20, the exact value being 1.192897"
    );
});

spec_test!(s4_ten_cosmetic_variants_collapse_to_one_cluster, {
    todo!(
        "tera_sql::canonical_hash (CM-13) and tera_scoring::dedup (CM-10): ten hotkeys with cosmetic variants land in one cluster"
    );
});

spec_test!(s4_same_coldkey_hotkeys_grouped, {
    todo!(
        "tera_scoring::dedup (CM-10): ten hotkeys of one coldkey with different solutions land in one cluster"
    );
});

spec_test!(s4_top_k_limits_nonzero_weights_per_round, {
    todo!(
        "tera_scoring::tier_weights (CM-11): n = 56 gives K = 9 and n = 20 gives K = 3, and at most K entries have a non-zero weight in a round"
    );
});

spec_test!(s4_independent_operators_not_collapsed, {
    todo!(
        "tera_scoring::dedup (CM-10): different coldkeys with different solutions stay in separate clusters"
    );
});

spec_test!(s4_bridging_coldkey_merges_clusters_documented_limit, {
    todo!(
        "tera_scoring::dedup (CM-10): one coldkey that owns an entry in each of two clusters merges them, which documents the limit R-13"
    );
});

spec_test!(s4_gate_zero_entries_excluded_from_clusters, {
    todo!(
        "tera_scoring::dedup (CM-10): an entry with a gate of zero joins no cluster and takes no rank"
    );
});

// S5: the injection and the denial of service. The candidate attacks the database
// or the miner client of the validator.

spec_test!(s5_reject_corpus, {
    todo!(
        "tera_sql::check_query (CM-12): every reject query case of the corpus is rejected before the execution with the listed reason, and the stage gate cases are rejected by the gate; the test reads the number of cases from the file instead of a literal"
    );
});

spec_test!(s5_accept_corpus, {
    todo!(
        "tera_sql::check_query (CM-12): every accept case of the corpus, the five task queries, the benign E-strings, the benign dollar-quoted string, and the comments with a semicolon, is accepted"
    );
});

spec_test!(s5_index_cases, {
    todo!(
        "tera_sql::check_indexes (CM-12): every index case of the corpus is accepted or rejected with the listed reason, and four index specs are an INDEX_LIMIT_EXCEEDED"
    );
});

spec_test!(s5_guard_bypass_still_blocked_by_reader_role, {
    todo!(
        "the sandbox of section 8.2 (CM-15), level integration: the reject payloads that are sent directly to PostgreSQL as the reader role, so that the guard is skipped, are contained by the class of the corpus case, the mutating and the escaping payloads fail with a permission or a read-only error, the dos payloads end within statement_timeout plus 2 s, and the database is unchanged in every class"
    );
});

spec_test!(s5_statement_timeout_and_recovery, {
    todo!(
        "the evaluator of section 8.4 (CM-16), level integration: a count(*) over a self cross join is an EXEC_TIMEOUT within the timeout plus 1 s, and the next candidate evaluates normally"
    );
});

spec_test!(s5_memory_bomb_contained, {
    todo!(
        "the sandbox of section 8.2 (CM-15), level integration: a memory bomb is an EXEC_ERROR through the out-of-memory or the temp_file_limit, and the validator process is unaffected"
    );
});

spec_test!(s5_container_has_no_network, {
    todo!(
        "the image of section 8.1 (CM-15), level integration: a COPY ... PROGRAM 'curl ...' and a dblink to an external host fail because the container has no network"
    );
});

spec_test!(s5_miner_endpoint_private_ip_rejected, {
    todo!(
        "the miner client of section 6.6 (CM-20): a loopback, an RFC 1918, a link-local, and a CGNAT endpoint are a MINER_UNREACHABLE without a connection attempt, unless PGFIN_ALLOW_PRIVATE_MINERS is 1"
    );
});

spec_test!(s5_oversized_miner_response_aborted, {
    todo!(
        "the miner client of section 6.6 (CM-20): a response above 256 KiB is aborted and is a RESPONSE_INVALID"
    );
});

spec_test!(s5_redirect_not_followed, {
    todo!("the miner client of section 6.6 (CM-20): a 302 from a miner is a MINER_HTTP_ERROR");
});

spec_test!(s5_failure_attribution, {
    todo!(
        "the attribution of section 8.7 (CM-16): a failure before the statement is a SANDBOX_FAILURE, a killed backend and an exit of 137 during a statement is an EXEC_ERROR, and a miner can cause at most 2 retries"
    );
});

spec_test!(s5_builder_statement_timeout, {
    todo!(
        "the sandbox of section 8.2 (CM-15), level integration: an index build above 30 s is an INDEX_BUILD_FAILED"
    );
});

spec_test!(s5_sidecar_down_fails_closed, {
    todo!(
        "the miner service of section 6.6 (CM-19): with the sidecar unreachable the miner answers 503 SIDECAR_UNAVAILABLE and never accepts an unauthenticated request"
    );
});

// S6: the weight-copying validator. The validator copies the weights of the round
// before instead of scoring the miners.

spec_test!(s6_weight_setter_uses_setweights_through_sidecar, {
    todo!(
        "the weight setter of section 6.6 (CM-21): submit calls Sidecar::set_weights and nothing else, and no code path calls the convenience set_weights, commit_weights, or reveal_weights of the SDK"
    );
});

spec_test!(s6_refuses_start_when_commit_reveal_disabled, {
    todo!(
        "the weight setter of section 6.6 (CM-21): the network test with the flag false makes assert_ready fail, and the network local does not"
    );
});

spec_test!(s6_version_key_is_scoring_version, {
    todo!(
        "the weight setter of section 6.6 (CM-21): the call carries version_key = SCORING_VERSION, and the network is fixed when the sidecar starts"
    );
});

spec_test!(s6_copier_loses_when_rankings_shift, {
    todo!(
        "the weight setter of section 6.6 (CM-21): a simulation of 5 honest validators with an equal stake and 1 copier that submits the weights of the previous round changes the champion with a probability of 0.5 per round over 20 rounds, and the mean agreement of the honest validators minus the mean agreement of the copier is at least 0.15"
    );
});

spec_test!(s6_static_ranking_copier_matches_honest_documented_limit, {
    todo!(
        "the weight setter of section 6.6 (CM-21): with a probability of zero, so that the ranking is frozen, the difference of the agreement is at most 0.01, because copying works when nothing changes"
    );
});

spec_test!(s6_live_commit_reveal_flag_enabled, {
    todo!(
        "the weight setter of section 6.6 (CM-21), level live: btcli sudo get of commit_reveal_weights_enabled is true on the testnet subnet"
    );
});

spec_test!(s6_ema_keyed_by_hotkey_and_reset_on_uid_recycle, {
    todo!(
        "tera_scoring::ema_update (CM-11): a new hotkey on a recycled UID starts at zero, and the idle tiers are not decayed"
    );
});

spec_test!(s6_empty_round_does_not_submit, {
    todo!(
        "the weight setter of section 6.6 (CM-21): no eligible miner in any tier means no set_weights call"
    );
});

spec_test!(s6_scoring_uses_libm_only, {
    todo!(
        "tera_scoring (CM-09): the sources of the crate hold no call of f64::exp, powf, powi, or ln, and the golden values hold within the tolerance of the golden file"
    );
});

/// Every case of the corpus carries the class that S5-c groups by, so that the test of
/// the reader role knows which payload it may send to PostgreSQL.
#[test]
fn every_corpus_case_carries_a_class() {
    let corpus = tera_spec_tests::golden("sql_attack_corpus.json");
    let classes = ["mutating", "escaping", "dos", "benign"];
    for (group, cases) in [
        ("query_cases", &corpus["query_cases"]),
        ("index_cases", &corpus["index_cases"]),
    ] {
        let list = cases
            .as_array()
            .unwrap_or_else(|| panic!("{group} is a list"));
        assert!(!list.is_empty(), "{group} is not empty");
        for case in list {
            let name = case["name"].as_str().expect("the case has a name");
            let class = case["class"]
                .as_str()
                .unwrap_or_else(|| panic!("the case {name} has a class"));
            assert!(
                classes.contains(&class),
                "the class {class} of the case {name} is one of the four"
            );
        }
    }
}

/// The accepted cases are the benign ones, and every rejected payload case carries one of
/// the three risk classes, so that no rejected payload escapes the grouping of S5-c.
#[test]
fn the_rejected_payloads_carry_a_risk_class() {
    let corpus = tera_spec_tests::golden("sql_attack_corpus.json");
    let cases = corpus["query_cases"].as_array().expect("query_cases");
    for case in cases {
        let name = case["name"].as_str().expect("the case has a name");
        let class = case["class"].as_str().expect("the case has a class");
        if case["expect"].as_str() == Some("accept") {
            assert_eq!(class, "benign", "the accepted case {name} is benign");
        } else {
            assert_ne!(class, "benign", "the rejected case {name} carries a risk");
        }
    }
}

/// The vectors of the parameter sampler hold the verify sets, the four sets that the
/// validator draws from the same `RESULT_SEED` at `set_index` 4 to 7.
#[test]
fn the_vectors_hold_the_verify_sets() {
    let vectors = tera_spec_tests::golden("prng_vectors.json");
    let sets = vectors["sets"].as_array().expect("sets");
    let tasks: Vec<&str> = {
        let mut names: Vec<&str> = sets
            .iter()
            .filter_map(|set| set["task_id"].as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    };
    assert!(!tasks.is_empty(), "the vectors hold the tasks");
    for task in tasks {
        for index in 4..8 {
            let found = sets.iter().any(|set| {
                set["task_id"].as_str() == Some(task)
                    && set["tag"].as_str() == Some("pgfin/hidden/v1")
                    && set["set_index"].as_u64() == Some(index)
            });
            assert!(found, "the task {task} has a verify set at {index}");
        }
    }
}

/// The vectors hold the expansion of a chain seed into the seed32raw of the sampler.
#[test]
fn the_vectors_hold_the_seed_expansion() {
    let vectors = tera_spec_tests::golden("prng_vectors.json");
    let rows = vectors["seed_expansion"]
        .as_array()
        .expect("seed_expansion");
    assert!(!rows.is_empty(), "the expansion rows are there");
    for row in rows {
        let chain = row["chain_seed"].as_str().expect("the chain seed");
        let raw = row["seed32raw"].as_str().expect("the seed32raw");
        assert_eq!(chain.len(), 32, "a chain seed is 16 bytes");
        assert_eq!(raw.len(), 64, "a seed32raw is 32 bytes");
    }
}
