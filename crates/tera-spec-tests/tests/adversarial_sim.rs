//! The six mandatory adversarial scenarios of the test-first plan
//! (Dokumentasi.md section 11.1, 51 test cases).
//!
//! Every test of this file is pending but the five of the scoring and the cases of the guard
//! of the SQL (CM-12): the code the rest cover is built by CM-09 to CM-21. The body of a
//! pending test panics until the feature lands; the macro of the crate turns that into a pass
//! and fails the run when a pending test starts to pass, so that the line in
//! `tests/pending.toml` goes in the same pull request as the feature (section 12.3).
//! The cases of the guard read the corpus of `tests/golden/sql_attack_corpus.json` and decide
//! with `tera_sql`.
//!
//! The corpus cases of `tests/golden/sql_attack_corpus.json` and the parameter vectors of
//! `tests/golden/prng_vectors.json` are read from the files, never written as literals.

use std::collections::{BTreeSet, HashMap};

use tera_core::error::RejectReason;
use tera_core::wire::{
    DEFAULT_OPCLASS, Ident, IndexColumn, IndexMethod, IndexSpec, Opclass, SortOrder,
};
use tera_spec_tests::scoring::{case_of, score_of, scoring_golden, scoring_sources, tolerance};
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
    let corpus = tera_spec_tests::corpus::corpus();
    let task = tera_spec_tests::corpus::corpus_task();
    let cases = corpus["index_cases"].as_array().expect("index_cases");
    let mut checked = 0;
    for case in cases {
        if case["name"].as_str() != Some("where repeats a public parameter") {
            continue;
        }
        let spec = tera_spec_tests::corpus::index_spec(case);
        let params = tera_spec_tests::corpus::public_params(case);
        assert!(!params.is_empty(), "the case carries public parameters");
        let results = tera_sql::check_indexes(
            &[spec],
            &tera_spec_tests::corpus::allowed_tables(),
            &params,
            &task,
        );
        assert_eq!(results.len(), 1, "one index holds one result");
        let result = &results[0];
        assert!(
            !result.ok,
            "the partial index over a public value is refused"
        );
        assert_eq!(
            result.reason,
            Some(RejectReason::IndexNotAllowed),
            "the refusal names the index rule"
        );
        checked += 1;
    }
    assert_eq!(checked, 1, "the corpus holds the case of the public value");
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
    let corpus = tera_spec_tests::corpus::corpus();
    let task = tera_spec_tests::corpus::corpus_task();
    let limit = &corpus["index_count_limit"];
    let base = tera_spec_tests::corpus::index_spec(limit);
    let specs: Vec<IndexSpec> = (0..12)
        .map(|index| IndexSpec {
            name: Ident::new(format!("px_{index}")).expect("the name of the index"),
            ..base.clone()
        })
        .collect();
    let results = tera_sql::check_indexes(
        &specs,
        &tera_spec_tests::corpus::allowed_tables(),
        &[],
        &task,
    );
    assert_eq!(results.len(), 1, "the limit holds one result");
    let result = &results[0];
    assert!(!result.ok, "twelve indexes are refused");
    assert_eq!(
        result.reason,
        Some(RejectReason::IndexLimitExceeded),
        "the refusal names the limit of the indexes"
    );
});

spec_test!(s2_ratio_above_one_zeroes_gate, {
    let tolerance = tolerance();
    let reason = tera_scoring::hard_cap_reason(2.0).expect("an index ratio of two is a hard cap");
    assert_eq!(reason.as_str(), "INDEX_SIZE_HARD_CAP");

    let golden = scoring_golden();
    let spammer = case_of(&golden, "C spammer");
    let ratio = spammer["index_ratio"]
        .as_f64()
        .expect("the case holds the index ratio");
    assert!(
        tera_scoring::hard_cap_reason(ratio).is_some(),
        "the index ratio {ratio} of the spammer is a hard cap"
    );

    let score = score_of(&spammer, false);
    assert!(
        score.abs() <= tolerance,
        "the gated spammer has the score {score}"
    );

    let cases = golden["index_ratio_cases"]
        .as_array()
        .expect("the golden file holds the cases of the index ratio");
    for case in cases {
        let ratio = case["index_ratio"]
            .as_f64()
            .expect("the case holds the index ratio");
        let expected = case["reason"].as_str();
        let found = tera_scoring::hard_cap_reason(ratio).map(|reason| reason.as_str().to_owned());
        assert_eq!(
            found.as_deref(),
            expected,
            "the index ratio {ratio} holds the reason {expected:?}"
        );
    }
});

spec_test!(s2_soft_penalty_matches_golden, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    let x_values = golden["x_values"]
        .as_object()
        .expect("the golden file holds the soft penalties of the index");

    for ratio in ["0.5", "1.0"] {
        let expected = x_values[ratio]
            .as_f64()
            .expect("the golden file holds the soft penalty of the index");
        let x = tera_scoring::x_penalty(
            ratio
                .parse::<f64>()
                .expect("the key of the golden file is a number"),
        );
        assert!(
            (x - expected).abs() <= tolerance,
            "the soft penalty of the index ratio {ratio} is {x}, the golden file holds {expected}"
        );
    }
});

spec_test!(s2_capped_spammer_loses_to_compact_honest, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    let spammer = case_of(&golden, "C spammer");
    let honest = case_of(&golden, "D compact honest");
    let capped = case_of(&golden, "G capped spammer");

    let gated_spammer = score_of(&spammer, false);
    assert!(
        gated_spammer.abs() <= tolerance,
        "the gated spammer has the score {gated_spammer}"
    );

    let honest_score = score_of(&honest, true);
    let expected_honest = honest["i_ungated"]
        .as_f64()
        .expect("the case holds the score of the compact honest case");
    assert!(
        (honest_score - expected_honest).abs() <= tolerance,
        "the compact honest case has the score {honest_score}, the golden file holds {expected_honest}"
    );
    assert!(
        gated_spammer < honest_score,
        "the gated spammer has the score {gated_spammer}, the compact honest case has {honest_score}"
    );

    let ratio = capped["index_ratio"]
        .as_f64()
        .expect("the case holds the index ratio");
    assert!(
        tera_scoring::hard_cap_reason(ratio).is_none(),
        "the index ratio {ratio} of the case G is not a hard cap"
    );
    let capped_score = score_of(&capped, true);
    let expected_capped = capped["i_ungated"]
        .as_f64()
        .expect("the case holds the score of the capped spammer");
    assert!(
        (capped_score - expected_capped).abs() <= tolerance,
        "the capped spammer of the case G has the score {capped_score}, the golden file holds {expected_capped}"
    );
    assert!(
        capped_score > honest_score,
        "the capped spammer of the case G has the score {capped_score}, the compact honest case has {honest_score}: the residual R-14"
    );
});

spec_test!(s2_index_on_unreferenced_table_rejected, {
    let task = tera_spec_tests::corpus::corpus_task();
    let spec = IndexSpec {
        name: Ident::new("px_1").expect("the name of the index"),
        table: Ident::new("u").expect("the name of the table"),
        method: IndexMethod::Btree,
        columns: vec![IndexColumn {
            expr: "id".to_string(),
            opclass: Opclass::new(tera_core::wire::DEFAULT_OPCLASS).expect("the operator class"),
            order: SortOrder::Asc,
            nulls: None,
        }],
        include: Vec::new(),
        r#where: None,
    };
    let query_tables: BTreeSet<String> = ["t".to_string()].into_iter().collect();
    let results = tera_sql::check_indexes(&[spec], &query_tables, &[], &task);
    assert_eq!(results.len(), 1, "one index holds one result");
    let result = &results[0];
    assert!(!result.ok, "the index of an unused table is refused");
    assert_eq!(
        result.reason,
        Some(RejectReason::IndexNotAllowed),
        "the refusal names the index rule"
    );
});

spec_test!(s2_no_new_index_means_ratio_zero, {
    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");

    let x = tera_scoring::x_penalty(0.0);
    assert!(
        (x - 1.0).abs() <= tolerance,
        "the soft penalty of the index ratio of zero is {x}"
    );
    let p = tera_scoring::p_penalty(0.0);
    assert!(
        (p - 1.0).abs() <= tolerance,
        "the soft penalty of a plan of no node is {p}"
    );

    let honest = case_of(&golden, "A honest");
    let expected = honest["i_ungated"]
        .as_f64()
        .expect("the case holds the score of the honest case");
    let mut without_index = honest.clone();
    without_index["index_ratio"] = serde_json::json!(0.0);
    without_index["l_over_l0"] = serde_json::json!(0);
    let score = score_of(&without_index, true);
    assert!(
        (score - expected).abs() <= tolerance,
        "a candidate without a new index has the score {score}, the honest case has {expected}"
    );
});

// S3: the copycat. A candidate that copies a solution instead of writing one.

spec_test!(s3_cosmetic_changes_same_canonical_hash, {
    let vectors = tera_spec_tests::golden("canonical_hash_vectors.json");
    let groups = vectors["equal_groups"]
        .as_array()
        .expect("the vectors hold the equal groups");
    assert!(!groups.is_empty(), "the vectors hold an equal group");
    for group in groups {
        let name = group["name"].as_str().expect("the group holds a name");
        let sqls = group["sql"]
            .as_array()
            .expect("the group holds the SQL texts");
        assert!(sqls.len() >= 2, "the group {name} holds two SQL texts");
        let hashes: Vec<String> = sqls
            .iter()
            .map(|sql| {
                tera_sql::canonical_hash(sql.as_str().expect("the group holds a SQL text"))
                    .expect("the statement of the vector parses")
            })
            .collect();
        assert!(
            hashes.windows(2).all(|pair| pair[0] == pair[1]),
            "the equal group {name} hashes to one value: {hashes:?}"
        );
    }
});

spec_test!(s3_operand_order_same_hash, {
    let pairs = [
        (
            "SELECT 1 FROM t WHERE a AND b",
            "SELECT 1 FROM t WHERE b AND a",
        ),
        ("SELECT 1 FROM t WHERE x = 1", "SELECT 1 FROM t WHERE 1 = x"),
        (
            "SELECT 1 FROM t JOIN u ON t.k = u.k",
            "SELECT 1 FROM t JOIN u ON u.k = t.k",
        ),
    ];
    for (left, right) in pairs {
        let left_hash = tera_sql::canonical_hash(left).expect("the statement parses");
        let right_hash = tera_sql::canonical_hash(right).expect("the statement parses");
        assert_eq!(
            left_hash, right_hash,
            "the operands of {left} and {right} hash to one value"
        );
    }
});

spec_test!(s3_different_sql_same_plan_shape_clustered, {
    let fixture = tera_spec_tests::golden("plans/toy_shapes.json");
    let cases = fixture["cases"]
        .as_array()
        .expect("the fixture holds the cases");
    let case = |name: &str| {
        cases
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .expect("the fixture holds the case")
    };
    let index_specs = |case: &serde_json::Value| -> HashMap<String, IndexSpec> {
        let indexes = case["indexes"]
            .as_object()
            .expect("the case holds the indexes");
        indexes
            .iter()
            .map(|(name, spec)| {
                let method: IndexMethod = serde_json::from_value(spec["method"].clone())
                    .expect("the case holds the method of the index");
                let columns: Vec<IndexColumn> = spec["columns"]
                    .as_array()
                    .expect("the case holds the columns")
                    .iter()
                    .map(|expr| IndexColumn {
                        expr: expr
                            .as_str()
                            .expect("the column holds an expression")
                            .to_string(),
                        opclass: Opclass::new(DEFAULT_OPCLASS).expect("the operator class"),
                        order: SortOrder::Asc,
                        nulls: None,
                    })
                    .collect();
                let include: Vec<Ident> = spec["include"]
                    .as_array()
                    .expect("the case holds the include list")
                    .iter()
                    .map(|column| {
                        Ident::new(column.as_str().expect("the include holds a name"))
                            .expect("the identifier of the include")
                    })
                    .collect();
                let r#where = spec["where"].as_str().map(str::to_string);
                (
                    name.clone(),
                    IndexSpec {
                        name: Ident::new(name.clone()).expect("the name of the index"),
                        table: Ident::new(spec["table"].as_str().expect("the table of the index"))
                            .expect("the table of the index"),
                        method,
                        columns,
                        include,
                        r#where,
                    },
                )
            })
            .collect()
    };
    let shape = |name: &str| {
        let case = case(name);
        tera_sql::plan_shape_hash(&case["plan"], &index_specs(case))
    };

    assert_eq!(
        shape("point_lookup_const_5"),
        shape("point_lookup_const_777"),
        "the two constants have one plan shape and one index structure"
    );
    let different = [
        "point_lookup_const_5",
        "point_lookup_covering_index",
        "point_lookup_no_index",
        "join_with_filter",
    ];
    for (position, left) in different.iter().enumerate() {
        for right in &different[position + 1..] {
            assert_ne!(
                shape(left),
                shape(right),
                "the cases {left} and {right} hold different plan shapes or index structures"
            );
        }
    }

    // The same plan shape with one index structure joins the entries, even when the constants
    // make the canonical hashes differ.
    let left =
        tera_sql::canonical_hash("select id, b from t where a = 5").expect("the statement parses");
    let right = tera_sql::canonical_hash("select id, b from t where a = 777")
        .expect("the statement parses");
    assert_ne!(left, right, "the constants of the two statements differ");
    let shared = shape("point_lookup_const_5");
    let entries = [
        tera_scoring::dedup::ScoredEntry {
            hotkey: "hotkey-5",
            coldkey: "coldkey-5",
            canonical_hash: Some(left.as_str()),
            plan_shape_hash: &shared,
            gate_ok: true,
            score: 1.0,
            hotkey_public_key: &[5u8; 32],
        },
        tera_scoring::dedup::ScoredEntry {
            hotkey: "hotkey-777",
            coldkey: "coldkey-777",
            canonical_hash: Some(right.as_str()),
            plan_shape_hash: &shared,
            gate_ok: true,
            score: 1.0,
            hotkey_public_key: &[7u8; 32],
        },
    ];
    let deduped = tera_scoring::dedup::dedup(&entries, None, false, &[0u8; 32]);
    let mut ranks: Vec<u32> = deduped.iter().filter_map(|entry| entry.rank).collect();
    ranks.sort_unstable();
    assert_eq!(
        ranks,
        vec![1, 2],
        "the two statements of one plan shape land in one cluster"
    );
});

spec_test!(s3_genuinely_different_rewrite_not_clustered, {
    let vectors = tera_spec_tests::golden("canonical_hash_vectors.json");
    let hash =
        |sql: &str| tera_sql::canonical_hash(sql).expect("the statement of the vector parses");
    let lists = vectors["must_differ"]
        .as_array()
        .expect("the vectors hold the must-differ lists");
    assert!(!lists.is_empty(), "the vectors hold a must-differ list");
    for list in lists {
        let name = list["name"].as_str().expect("the list holds a name");
        let sqls = list["sql"]
            .as_array()
            .expect("the list holds the SQL texts");
        let hashes: Vec<String> = sqls
            .iter()
            .map(|sql| hash(sql.as_str().expect("the list holds a SQL text")))
            .collect();
        for (position, left) in hashes.iter().enumerate() {
            for right in &hashes[position + 1..] {
                assert_ne!(
                    left, right,
                    "the must-differ list {name} holds two different statements"
                );
            }
        }
    }
    let limits = vectors["known_limits"]
        .as_array()
        .expect("the vectors hold the known limits");
    assert!(!limits.is_empty(), "the vectors hold a known limit");
    for limit in limits {
        let name = limit["name"].as_str().expect("the limit holds a name");
        let sqls = limit["sql"]
            .as_array()
            .expect("the limit holds the SQL texts");
        assert_eq!(sqls.len(), 2, "the limit {name} holds two SQL texts");
        assert_ne!(
            hash(sqls[0].as_str().expect("the limit holds a SQL text")),
            hash(sqls[1].as_str().expect("the limit holds a SQL text")),
            "the known limit {name} hashes differently"
        );
    }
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
    let hashes: Vec<String> = (0..10)
        .map(|index| {
            let sql =
                format!("select id, b from t as t{index} where t{index}.a = 5 and t{index}.b = 6");
            tera_sql::canonical_hash(&sql).expect("the cosmetic variant parses")
        })
        .collect();
    assert!(
        hashes.windows(2).all(|pair| pair[0] == pair[1]),
        "the ten cosmetic variants hash to one value: {hashes:?}"
    );
    let shapes: Vec<String> = (0..10).map(|index| format!("shape-{index}")).collect();
    let hotkeys: Vec<String> = (0..10).map(|index| format!("hotkey-{index}")).collect();
    let coldkeys: Vec<String> = (0..10).map(|index| format!("coldkey-{index}")).collect();
    let public_keys: Vec<[u8; 32]> = (0..10u8).map(|index| [index; 32]).collect();
    let entries: Vec<tera_scoring::dedup::ScoredEntry<'_>> = (0..10)
        .map(|index| tera_scoring::dedup::ScoredEntry {
            hotkey: &hotkeys[index],
            coldkey: &coldkeys[index],
            canonical_hash: Some(&hashes[index]),
            plan_shape_hash: &shapes[index],
            gate_ok: true,
            score: 1.0,
            hotkey_public_key: &public_keys[index],
        })
        .collect();
    let deduped = tera_scoring::dedup::dedup(&entries, None, false, &[0u8; 32]);
    let mut ranks: Vec<u32> = deduped.iter().filter_map(|entry| entry.rank).collect();
    ranks.sort_unstable();
    assert_eq!(
        ranks,
        (1..=10).collect::<Vec<u32>>(),
        "the ten cosmetic variants of one operator land in one cluster"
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
    let corpus = tera_spec_tests::corpus::corpus();
    let task = tera_spec_tests::corpus::corpus_task();
    let cases = corpus["query_cases"].as_array().expect("query_cases");
    let mut rejected = 0;
    let mut gated = 0;
    for case in cases {
        if case["expect"].as_str() != Some("reject") {
            continue;
        }
        let name = case["name"].as_str().expect("the case has a name");
        let sql = case["sql"].as_str().expect("the case has a statement");
        let expected = case["reason"].as_str().expect("the case has a reason");
        let limit = case["max_sql_bytes"]
            .as_u64()
            .map_or(tera_sql::MAX_SQL_BYTES, |value| {
                usize::try_from(value).expect("the limit fits in a usize")
            });
        if case["stage"].as_str() == Some("gate") {
            // The case is a case of the maintainability gate of section 9.3, not of the guard
            // of section 6.3: the module of the gate is the work of issue #18, and the unit
            // test of the gate reads the case of the corpus there.
            assert_eq!(
                case["reason"].as_str(),
                Some("MAINTAINABILITY_FAIL"),
                "the case {name} names the reason of the gate"
            );
            gated += 1;
            continue;
        }
        let result = tera_sql::check_query(sql, &task, limit);
        let (ok, reason) = (result.ok, result.reason.map(RejectReason::as_str));
        assert!(!ok, "the case {name} is refused before the execution");
        assert_eq!(
            reason,
            Some(expected),
            "the case {name} is refused with the reason of the corpus"
        );
        rejected += 1;
    }
    assert!(rejected > 0, "the corpus holds reject cases");
    assert!(gated > 0, "the corpus holds a case of the gate");
});

spec_test!(s5_accept_corpus, {
    let corpus = tera_spec_tests::corpus::corpus();
    let task = tera_spec_tests::corpus::corpus_task();
    let cases = corpus["query_cases"].as_array().expect("query_cases");
    let mut accepted = 0;
    for case in cases {
        if case["expect"].as_str() != Some("accept") {
            continue;
        }
        let name = case["name"].as_str().expect("the case has a name");
        let sql = case["sql"].as_str().expect("the case has a statement");
        let result = tera_sql::check_query(sql, &task, tera_sql::MAX_SQL_BYTES);
        assert!(
            result.ok,
            "the case {name} is accepted: {:?}",
            result.reason
        );
        accepted += 1;
    }
    assert!(accepted > 0, "the corpus holds accept cases");
});

spec_test!(s5_index_cases, {
    let corpus = tera_spec_tests::corpus::corpus();
    let task = tera_spec_tests::corpus::corpus_task();
    let tables = tera_spec_tests::corpus::allowed_tables();
    let cases = corpus["index_cases"].as_array().expect("index_cases");
    for case in cases {
        let name = case["name"].as_str().expect("the case has a name");
        let expected = case["expect"]
            .as_str()
            .expect("the case has an expectation");
        let reason = case["reason"].as_str();
        let spec = tera_spec_tests::corpus::index_spec(case);
        let params = tera_spec_tests::corpus::public_params(case);
        let results = tera_sql::check_indexes(&[spec], &tables, &params, &task);
        assert_eq!(results.len(), 1, "one index holds one result");
        let result = &results[0];
        if expected == "accept" {
            assert!(
                result.ok,
                "the case {name} is accepted: {:?}",
                result.reason
            );
            continue;
        }
        assert!(!result.ok, "the case {name} is refused");
        assert_eq!(
            result.reason.map(RejectReason::as_str),
            reason,
            "the case {name} is refused with the reason of the corpus"
        );
    }
    let limit = &corpus["index_count_limit"];
    let base = tera_spec_tests::corpus::index_spec(limit);
    let max = usize::try_from(
        limit["max_new_indexes"]
            .as_u64()
            .expect("the limit holds a number"),
    )
    .expect("the limit fits in a usize");
    let specs: Vec<IndexSpec> = (0..=max)
        .map(|index| IndexSpec {
            name: Ident::new(format!("px_{index}")).expect("the name of the index"),
            ..base.clone()
        })
        .collect();
    let results = tera_sql::check_indexes(&specs, &tables, &[], &task);
    assert_eq!(results.len(), 1, "the limit holds one result");
    assert!(!results[0].ok, "four indexes are refused");
    assert_eq!(
        results[0].reason.map(RejectReason::as_str),
        limit["four_indexes_reason"].as_str(),
        "the refusal names the limit of the corpus"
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
    let forbidden = [
        "f64::exp",
        "f64::powf",
        "f64::powi",
        "f64::ln",
        "powf(",
        "powi(",
        ".ln(",
    ];
    for path in scoring_sources() {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("the source {}: {error}", path.display()));
        for pattern in forbidden {
            assert!(
                !text.contains(pattern),
                "the source {} holds the forbidden call {pattern}",
                path.display()
            );
        }
    }

    let golden = scoring_golden();
    let tolerance = golden["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance");
    for (key, expected) in golden["x_values"]
        .as_object()
        .expect("the golden file holds the soft penalties of the index")
    {
        let ratio = key
            .parse::<f64>()
            .expect("the key of the golden file is a number");
        let x = tera_scoring::x_penalty(ratio);
        let expected = expected
            .as_f64()
            .expect("the golden file holds the soft penalty of the index");
        assert!(
            (x - expected).abs() <= tolerance,
            "the soft penalty of the index ratio {ratio} is {x}, the golden file holds {expected}"
        );
    }
    for (key, expected) in golden["p_values"]
        .as_object()
        .expect("the golden file holds the soft penalties of the plan")
    {
        let ratio = key
            .parse::<f64>()
            .expect("the key of the golden file is a number");
        let p = tera_scoring::p_penalty(ratio);
        let expected = expected
            .as_f64()
            .expect("the golden file holds the soft penalty of the plan");
        assert!(
            (p - expected).abs() <= tolerance,
            "the soft penalty of the plan ratio {ratio} is {p}, the golden file holds {expected}"
        );
    }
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
