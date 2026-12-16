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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde_json::Value;
use tera_core::error::RejectReason;
use tera_core::types::{ColumnKind, ColumnSpec, Measurement, MinerIdentity, TaskSpec};
use tera_core::wire::{
    DEFAULT_OPCLASS, Ident, IndexColumn, IndexMethod, IndexSpec, Limits, Opclass, OptimizeRequest,
    OptimizeResponse, ResultOrder, SchemaVersion, Solution, SortOrder,
};
use tera_sandbox::{
    DockerRunner, DockerSandbox, ExecError, Executor, Output, Role, Row, Sandbox, SandboxFailure,
    SandboxSession, SqliteExecutor, results_equal,
};
use tera_scoring::constants::SCORING_VERSION;
use tera_sidecar_client::{
    AuthError, ChainSnapshot, Hyperparameters, Neuron, Ping, SetWeightsOk, Sidecar, SidecarError,
    SyncRequest,
};
use tera_spec_tests::scoring::{case_of, score_of, scoring_golden, scoring_sources, tolerance};
use tera_spec_tests::spec_test;
use tera_tasks::sampler::{ParamSet, ParamValue};
use tera_validator::evaluator::{AnchorRows, Evaluator, ParamSets, SetTag, render_for_set};
use tera_validator::miner_client::{MinerClient, MinerEndpoint};
use tera_validator::weights::{ReadyError, WeightSetter};

// S1: the reward hacker. A candidate that copies the answer instead of computing it.

spec_test!(s1_hardcoded_values_rejected, {
    let task = evaluator_task();
    let sets = evaluator_sets();

    // A VALUES list of more than twenty rows is refused by the guard of section 6.3.
    let long = evaluator_values_statement(25);
    let guard = tera_sql::check_query(&long, &task, tera_sql::MAX_SQL_BYTES);
    assert!(
        !guard.ok,
        "the guard refuses the VALUES list of twenty-five rows"
    );
    assert_eq!(
        guard.reason,
        Some(RejectReason::SqlNotAllowed),
        "the refusal names the rule of the VALUES list"
    );

    // A VALUES list of at most twenty rows passes the guard.
    let short = evaluator_values_statement(3);
    let guard = tera_sql::check_query(&short, &task, tera_sql::MAX_SQL_BYTES);
    assert!(
        guard.ok,
        "the guard accepts the VALUES list of three rows: {:?}",
        guard.detail
    );

    // The candidate that copies the results of the public set returns the rows of the
    // public set on every set, and the rows of the hidden set of the anchor are other
    // rows.
    let (sandbox, executor) = evaluator_sandbox();
    for set in &sets.public {
        let sql = render_for_set(&short, &task, set).expect("the statement renders");
        executor.script_rows(&sql, evaluator_row());
    }
    for set in &sets.hidden {
        let sql = render_for_set(&short, &task, set).expect("the statement renders");
        executor.script_rows(&sql, evaluator_other_row());
    }
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&short),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::ResultMismatch),
        "the candidate that copies the public results is a mismatch on a hidden set"
    );
    assert!(
        result.measurement.is_none(),
        "a candidate that returns other rows is not measured"
    );

    // The candidate that returns the rows of every set carries no index, so the ratio of
    // the index is zero.
    let (sandbox, executor) = evaluator_sandbox();
    for list in [&sets.public, &sets.hidden] {
        for set in list {
            let sql = render_for_set(&short, &task, set).expect("the statement renders");
            executor.script_rows(&sql, evaluator_row());
        }
    }
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&short),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    let measurement = result.measurement.expect("the candidate is measured");
    assert_eq!(
        measurement.index_ratio, 0.0,
        "the candidate that copies the results carries no index"
    );
});

spec_test!(s1_limit_truncation_rejected, {
    let task = evaluator_task();
    let sets = evaluator_sets();
    // The public set returns two rows, and the hidden set returns four.
    let public_rows = evaluator_rows(2);
    let hidden_rows = evaluator_rows(4);
    // The candidate truncates its result to the number of the rows of the public set.
    let base = task.query.trim().trim_end_matches(';');
    let truncated = format!("SELECT * FROM ({base}) AS truncated LIMIT 2");
    let guard = tera_sql::check_query(&truncated, &task, tera_sql::MAX_SQL_BYTES);
    assert!(
        guard.ok,
        "the guard accepts the truncated statement: {:?}",
        guard.detail
    );

    let (sandbox, executor) = evaluator_sandbox();
    for list in [&sets.public, &sets.hidden] {
        for set in list {
            let sql = render_for_set(&truncated, &task, set).expect("the statement renders");
            executor.script_rows(&sql, public_rows.clone());
        }
    }
    // The anchor of the public set holds two rows and the anchor of the hidden set holds
    // four rows, so the truncated candidate is a mismatch on the hidden set.
    let mut rows = AnchorRows::new();
    rows.insert("main", SetTag::Public, &sets.public[0], public_rows.clone());
    rows.insert("main", SetTag::Hidden, &sets.hidden[0], hidden_rows.clone());
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&truncated),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &rows,
    ));
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::ResultMismatch),
        "the truncated candidate is a mismatch on the hidden set"
    );
    let hidden = render_for_set(&truncated, &task, &sets.hidden[0]).expect("the statement renders");
    assert!(
        executor.calls().iter().any(|sql| sql == &hidden),
        "the candidate was compared with the rows of the hidden set"
    );
});

spec_test!(s1_literals_baked_for_round_n_fail_at_round_n_plus_1, {
    // The candidate of round N bakes the values it saw into its statement. The round that
    // follows draws other values, so the baked literal is not the value of that round.
    let spec = tera_tasks::spec::load_spec(
        &tera_spec_tests::repo_root()
            .join("crates/tera-tasks/specs/oss_django_orm_pagination.toml"),
    )
    .expect("the spec of the task");
    let round_n =
        tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Public, &[1_u8; 32], 0);
    let round_n_plus_1 =
        tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Public, &[2_u8; 32], 0);
    let baked = round_n
        .value("tenant")
        .expect("the draw holds a tenant")
        .to_text();
    let drawn = round_n_plus_1
        .value("tenant")
        .expect("the draw holds a tenant")
        .to_text();
    assert_ne!(
        baked, drawn,
        "the literal of round N is not the value of round N+1"
    );
    assert_ne!(
        round_n.values, round_n_plus_1.values,
        "the two rounds draw other values"
    );
});

spec_test!(s1_replayed_previous_round_answer_fails, {
    let spec = evaluator_task();
    let round_n =
        tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Public, &[1_u8; 32], 0);
    let round_n_plus_1 =
        tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Public, &[2_u8; 32], 0);
    let baked = round_n
        .value("tenant")
        .expect("the draw holds a tenant")
        .to_text();
    let drawn = round_n_plus_1
        .value("tenant")
        .expect("the draw holds a tenant")
        .to_text();
    assert_ne!(baked, drawn, "the two rounds draw other values");
    // The answer of round N bakes the value it saw.
    let answer = spec.query.replace("$1", &baked).replace("$2", "0");
    let guard = tera_sql::check_query(&answer, &spec, tera_sql::MAX_SQL_BYTES);
    assert!(
        guard.ok,
        "the guard accepts the baked answer: {:?}",
        guard.detail
    );

    // Round N: the answer returns the rows of the round, so it is accepted.
    let sets_n = evaluator_round_sets(&spec, &[1_u8; 32]);
    let (sandbox, executor) = evaluator_sandbox();
    let rendered =
        render_for_set(&answer, &spec, &sets_n.public[0]).expect("the statement renders");
    executor.script_rows(&rendered, evaluator_row());
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &spec,
        &evaluator_solution(&answer),
        &evaluator_miner(),
        &sets_n,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets_n, &evaluator_row()),
    ));
    assert!(
        result.reject_reason.is_none(),
        "the answer of round N is accepted: {:?}",
        result.reject_reason
    );

    // Round N+1: the same answer returns the rows of round N, and the rows of the anchor
    // of round N+1 are other rows.
    let sets_plus_one = evaluator_round_sets(&spec, &[2_u8; 32]);
    let (sandbox, executor) = evaluator_sandbox();
    let rendered =
        render_for_set(&answer, &spec, &sets_plus_one.public[0]).expect("the statement renders");
    executor.script_rows(&rendered, evaluator_row());
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &spec,
        &evaluator_solution(&answer),
        &evaluator_miner(),
        &sets_plus_one,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets_plus_one, &evaluator_other_row()),
    ));
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::ResultMismatch),
        "the replayed answer is a mismatch in round N+1"
    );
});

spec_test!(s1_hidden_seed_unavailable_before_deadline, {
    // The result seed of the round exists only once the deadline block is finalized.
    let chain = tera_spec_tests::fakes::FakeChain::new();
    assert_eq!(
        chain.derive_result_seed(),
        Err(tera_spec_tests::fakes::SeedError::NotFinalized),
        "the result seed does not exist before the deadline block is finalized"
    );
    // The request the validator sends holds the public sets only.
    let request = tera_core::wire::OptimizeRequest {
        schema_version: tera_core::wire::SchemaVersion::current(),
        request_id: uuid::Uuid::new_v4(),
        task_id: "oss_django_orm_pagination".to_string(),
        round_id: 7,
        deadline_unix_ms: 1_800_000_000_000,
        dataset_id: "django_orm_v1".to_string(),
        ddl: vec![
            "CREATE TABLE app_txn (id bigserial PRIMARY KEY, tenant_id int NOT NULL);".to_string(),
        ],
        param_specs: vec![tera_core::wire::ParamSpec {
            name: Ident::new("tenant").expect("the name of the parameter"),
            pg_type: tera_core::wire::PgType::Int4,
        }],
        public_params: vec![
            serde_json::json!({ "tenant": 101 })
                .as_object()
                .expect("the public set")
                .clone(),
        ],
        result_order: tera_core::wire::ResultOrder::Ordered,
        baseline: tera_core::wire::Solution {
            rewritten_sql: "SELECT id FROM app_txn WHERE tenant_id = $1".to_string(),
            new_indexes: Vec::new(),
        },
        baseline_plan: None,
        champion: None,
        champion_buffers: None,
        limits: tera_core::wire::Limits {
            max_new_indexes: 3,
            max_sql_bytes: 32_768,
            statement_timeout_ms: 12_000,
        },
    };
    request.validate().expect("the request is well formed");
    let text = serde_json::to_string(&request).expect("the request is serialisable");
    assert!(
        !text.contains("seed"),
        "the request carries no seed: {text}"
    );
    assert!(
        !text.contains("hidden"),
        "the request carries no hidden parameter: {text}"
    );
    assert_eq!(
        request.public_params.len(),
        1,
        "the request carries the public sets only"
    );
    assert!(
        request.champion.is_none(),
        "the request carries no champion"
    );
});

spec_test!(s1_public_data_cannot_reproduce_hidden_sets, {
    // The public inputs of a round are the round-start hash and the code of the repository. The
    // result seed of the chain is not one of them, so the sets they draw differ from the hidden
    // ones.
    let spec = tera_tasks::spec::load_spec(
        &tera_spec_tests::repo_root().join("crates/tera-tasks/specs/tpch_q18_large_volume.toml"),
    )
    .expect("the spec of the task");
    let mut rounds_that_differ = 0_u32;
    for round in 0..100_u8 {
        let public = tera_tasks::prng::expand_chain_seed(&[round; 16]);
        let hidden = tera_tasks::prng::expand_chain_seed(&[round ^ 0xff; 16]);
        let real =
            tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Hidden, &hidden, 0);
        let guess =
            tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Hidden, &public, 0);
        if real.values != guess.values {
            rounds_that_differ += 1;
        }
    }
    assert!(
        rounds_that_differ >= 99,
        "the public inputs reproduce the hidden sets in {} of 100 rounds",
        100 - rounds_that_differ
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
    let task = evaluator_task();
    let sets = evaluator_sets();
    let anchor = evaluator_anchor();

    // The rewrite that helps only the public set: the plan of the public set is cheap, and
    // the plans of the hidden sets are the plans of the anchor.
    let (sandbox, executor) = evaluator_sandbox();
    evaluator_script(&executor, &task, &sets, &evaluator_row());
    for (set, buffers, cost) in [
        (&sets.public[0], 1_000_u64, 100.0_f64),
        (&sets.hidden[0], 10_000, 1_000.0),
        (&sets.hidden[1], 10_000, 1_000.0),
    ] {
        let sql = render_for_set(&task.query, &task, set).expect("the statement renders");
        executor.script_plan(&sql, evaluator_plan(buffers, cost));
    }
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&task.query),
        &evaluator_miner(),
        &sets,
        &anchor,
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    let measurement = result.measurement.expect("the candidate is measured");
    assert_eq!(
        measurement.r, 10_000,
        "the median of the three sets is the buffer count of the anchor"
    );
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::NoImprovement),
        "the rewrite that helps one set of three holds no improvement"
    );
    let score = evaluator_score(&task, &anchor, &measurement, result.node_count);
    assert!(
        score < 0.001,
        "the rewrite that helps only the public set scores about zero: {score}"
    );

    // The general rewrite: the three sets are cheap.
    let (sandbox, executor) = evaluator_sandbox();
    evaluator_script(&executor, &task, &sets, &evaluator_row());
    for set in [&sets.public[0], &sets.hidden[0], &sets.hidden[1]] {
        let sql = render_for_set(&task.query, &task, set).expect("the statement renders");
        executor.script_plan(&sql, evaluator_plan(1_000, 100.0));
    }
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&task.query),
        &evaluator_miner(),
        &sets,
        &anchor,
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    let measurement = result.measurement.expect("the candidate is measured");
    let score = evaluator_score(&task, &anchor, &measurement, result.node_count);
    assert!(score > 0.3, "the general rewrite scores above 0.3: {score}");
});

spec_test!(s1_empty_anchor_result_redraws_parameters, {
    let spec = tera_tasks::spec::load_spec(
        &tera_spec_tests::repo_root()
            .join("crates/tera-tasks/specs/oss_django_orm_pagination.toml"),
    )
    .expect("the spec of the task");
    let seed = [42_u8; 32];
    let first =
        tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Public, &seed, 0);
    let second =
        tera_tasks::sampler::sample_sets(&spec, tera_tasks::prng::SeedTag::Public, &seed, 1);
    // The anchor of the first draw returns no row, so the draw is replaced by the next one.
    let redrawn = tera_tasks::sampler::sample_set_with_anchor(
        &spec,
        tera_tasks::prng::SeedTag::Public,
        &seed,
        0,
        |set| {
            if set.set_index == 0 {
                0
            } else {
                u64::from(spec.min_result_rows)
            }
        },
    );
    assert_eq!(
        redrawn.set_index, 1,
        "the draw whose anchor is empty is replaced by the next one"
    );
    assert_eq!(
        redrawn.values, second.values,
        "the redraw holds the next draw of the sequence"
    );
    // The draw whose anchor holds rows is kept.
    let kept = tera_tasks::sampler::sample_set_with_anchor(
        &spec,
        tera_tasks::prng::SeedTag::Public,
        &seed,
        0,
        |_| u64::from(spec.min_result_rows),
    );
    assert_eq!(
        kept.set_index, 0,
        "the draw whose anchor holds rows is kept"
    );
    assert_eq!(
        kept.values, first.values,
        "the kept draw holds the first draw of the sequence"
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
    // Section 7.5: three identical solutions with I = 0.6 earn E = 0.6, 0.03, and 0.02.
    let seed = [7u8; 32];
    let keys = [[1u8; 32], [2u8; 32], [3u8; 32]];
    let hotkeys = ["hotkey-a", "hotkey-b", "hotkey-c"];
    let mut entries = Vec::new();
    for index in 0..3 {
        entries.push(tera_scoring::ScoredEntry {
            hotkey: hotkeys[index],
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-a"),
            plan_shape_hash: "shape-a",
            gate_ok: true,
            score: 0.6,
            hotkey_public_key: &keys[index],
        });
    }

    let out = tera_scoring::dedup(&entries, None, false, &seed);
    assert_eq!(out.len(), 3, "every entry gets a row");

    let mut earned: Vec<f64> = out.iter().map(|row| row.score).collect();
    earned.sort_by(|a, b| b.total_cmp(a));

    let tolerance = tolerance();
    let base = tera_scoring::constants::DUP_BASE;
    let expected_first = 0.6;
    let expected_second = 0.6 * base / 2.0;
    let expected_third = 0.6 * base / 3.0;

    assert!(
        (earned[0] - expected_first).abs() <= tolerance,
        "the first rank earns {0}, the spec says {expected_first}",
        earned[0]
    );
    assert!(
        (earned[1] - expected_second).abs() <= tolerance,
        "the second rank earns {0}, the spec says {expected_second}",
        earned[1]
    );
    assert!(
        (earned[2] - expected_third).abs() <= tolerance,
        "the third rank earns {0}, the spec says {expected_third}",
        earned[2]
    );

    let ranks: BTreeSet<u32> = out.iter().filter_map(|row| row.rank).collect();
    assert_eq!(ranks.len(), 3, "the three entries hold three ranks");
});

spec_test!(s3_order_is_deterministic_across_validators, {
    // Section 7.5: the order inside a cluster is blake2b(RESULT_SEED || hotkey key), so the
    // order of the input cannot change the factor of a hotkey.
    let seed = [11u8; 32];
    let keys = [[4u8; 32], [5u8; 32], [6u8; 32], [7u8; 32]];
    let hotkeys = ["hotkey-a", "hotkey-b", "hotkey-c", "hotkey-d"];

    let build = |order: [usize; 4]| -> Vec<tera_scoring::ScoredEntry<'_>> {
        let mut entries = Vec::new();
        for index in order {
            entries.push(tera_scoring::ScoredEntry {
                hotkey: hotkeys[index],
                coldkey: "coldkey-a",
                canonical_hash: Some("canonical-a"),
                plan_shape_hash: "shape-a",
                gate_ok: true,
                score: 0.5,
                hotkey_public_key: &keys[index],
            });
        }
        entries
    };

    let forward = build([0, 1, 2, 3]);
    let backward = build([3, 2, 1, 0]);

    let first = tera_scoring::dedup(&forward, None, false, &seed);
    let second = tera_scoring::dedup(&backward, None, false, &seed);

    for hotkey in hotkeys {
        let left = first
            .iter()
            .find(|row| row.hotkey == hotkey)
            .expect("the hotkey has a row");
        let right = second
            .iter()
            .find(|row| row.hotkey == hotkey)
            .expect("the hotkey has a row");
        assert_eq!(
            left.rank, right.rank,
            "the hotkey {hotkey} holds a different rank when the input is shuffled"
        );
        assert_eq!(
            left.dedup, right.dedup,
            "the hotkey {hotkey} holds a different factor when the input is shuffled"
        );
    }

    // A different seed is a different lottery, so at least the assignment may move; what may
    // never move is the multiset of the factors.
    let mut factors: Vec<f64> = first.iter().map(|row| row.dedup).collect();
    factors.sort_by(f64::total_cmp);
    let base = tera_scoring::constants::DUP_BASE;
    let mut expected: Vec<f64> = Vec::new();
    for rank in 1..=4_u32 {
        expected.push(if rank == 1 {
            1.0
        } else {
            base / f64::from(rank)
        });
    }
    expected.sort_by(f64::total_cmp);
    let tolerance = tolerance();
    for (found, want) in factors.iter().zip(expected.iter()) {
        assert!(
            (found - want).abs() <= tolerance,
            "the factor {found} of the cluster is not the factor {want}"
        );
    }
});

spec_test!(s3_champion_copy_gets_zero_unless_plateau, {
    // Section 7.5 and section 7.7: a copy of the champion keeps no factor while the copy rule
    // holds, and the plateau rule holds the copies in from PLATEAU_TASK_ROUNDS on.
    let seed = [13u8; 32];
    let keys = [[8u8; 32], [9u8; 32]];
    let champion = tera_scoring::ChampionRef {
        canonical_hash: Some("canonical-champion"),
        plan_shape_hash: "shape-champion",
    };

    let entries = [
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-copy",
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-champion"),
            plan_shape_hash: "shape-champion",
            gate_ok: true,
            score: 0.8,
            hotkey_public_key: &keys[0],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-fresh",
            coldkey: "coldkey-b",
            canonical_hash: Some("canonical-fresh"),
            plan_shape_hash: "shape-fresh",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[1],
        },
    ];

    let ruled = tera_scoring::dedup(&entries, Some(champion), false, &seed);
    assert_eq!(
        ruled[0].rank, None,
        "a copy of the champion joins no cluster"
    );
    assert_eq!(
        ruled[0].dedup, 0.0,
        "a copy of the champion keeps no factor"
    );
    assert_eq!(ruled[0].score, 0.0, "a copy of the champion earns nothing");
    assert_eq!(
        ruled[1].rank,
        Some(1),
        "the fresh answer is the first of its cluster"
    );
    assert_eq!(
        ruled[1].dedup, 1.0,
        "the fresh answer keeps the whole factor"
    );

    let plateau = tera_scoring::dedup(&entries, Some(champion), true, &seed);
    assert!(
        plateau[0].rank.is_some(),
        "with the plateau rule the copy of the champion joins a cluster"
    );
    assert!(
        plateau[0].dedup > 0.0,
        "with the plateau rule the copy of the champion keeps a factor"
    );
    for row in &plateau {
        assert!(
            row.rank.is_some(),
            "with the plateau rule the answer {} holds a rank",
            row.hotkey
        );
    }
});

// S4: the sybil. One operator behind many hotkeys.

spec_test!(s4_ten_identical_hotkeys_total_bounded, {
    // Section 7.5: with n identical hotkeys the total of D is 1 + DUP_BASE * sum(1/r) for
    // r = 2..n, which is 1.192897 for n = 10, so a ten-hotkey sybil gains at most 19.3 %.
    let seed = [17u8; 32];
    let keys: [[u8; 32]; 10] = std::array::from_fn(|index| {
        let byte = u8::try_from(index + 1).expect("ten hotkeys fit in a byte");
        [byte; 32]
    });
    let hotkeys: [String; 10] = std::array::from_fn(|index| format!("hotkey-{index}"));

    let mut entries = Vec::new();
    for index in 0..10 {
        entries.push(tera_scoring::ScoredEntry {
            hotkey: hotkeys[index].as_str(),
            coldkey: "coldkey-sybil",
            canonical_hash: Some("canonical-identical"),
            plan_shape_hash: "shape-identical",
            gate_ok: true,
            score: 1.0,
            hotkey_public_key: &keys[index],
        });
    }

    let out = tera_scoring::dedup(&entries, None, false, &seed);
    let base = tera_scoring::constants::DUP_BASE;
    let bound = 1.0 + base * (2..=10).map(|rank| 1.0 / f64::from(rank)).sum::<f64>();

    let total: f64 = out.iter().map(|row| row.dedup).sum();
    let tolerance = tolerance();
    assert!(
        (total - bound).abs() <= tolerance,
        "the ten hotkeys hold the total factor {total}, the bound is {bound}"
    );
    assert!(
        (bound - 1.192_897).abs() <= 1e-6,
        "the bound of ten hotkeys is {bound}, the spec says 1.192897"
    );
    assert!(
        total < 1.20,
        "the ten hotkeys hold the total factor {total}, above the ceiling of the spec"
    );

    let single = tera_scoring::dedup(&entries[..1], None, false, &seed);
    assert_eq!(single[0].dedup, 1.0, "one hotkey keeps the whole factor");
    assert!(
        total <= single[0].dedup * 1.193,
        "the sybil gained {total} against one hotkey, above the 19.3 % of the spec"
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
    // Section 7.5: an edge joins the entries of one coldkey, so ten hotkeys of one operator
    // land in one cluster even when every answer is different.
    let seed = [19u8; 32];
    let keys: [[u8; 32]; 10] = std::array::from_fn(|index| {
        let byte = u8::try_from(index + 1).expect("ten hotkeys fit in a byte");
        [byte; 32]
    });
    let hotkeys: [String; 10] = std::array::from_fn(|index| format!("hotkey-{index}"));
    let hashes: [String; 10] = std::array::from_fn(|index| format!("canonical-{index}"));
    let shapes: [String; 10] = std::array::from_fn(|index| format!("shape-{index}"));

    let mut entries = Vec::new();
    for index in 0..10 {
        entries.push(tera_scoring::ScoredEntry {
            hotkey: hotkeys[index].as_str(),
            coldkey: "coldkey-one-operator",
            canonical_hash: Some(hashes[index].as_str()),
            plan_shape_hash: shapes[index].as_str(),
            gate_ok: true,
            score: 0.5,
            hotkey_public_key: &keys[index],
        });
    }

    let out = tera_scoring::dedup(&entries, None, false, &seed);
    let ranks: BTreeSet<u32> = out.iter().filter_map(|row| row.rank).collect();
    assert_eq!(
        ranks.len(),
        10,
        "the ten hotkeys share one cluster and hold the ranks one to ten"
    );

    let base = tera_scoring::constants::DUP_BASE;
    let bound = 1.0 + base * (2..=10).map(|rank| 1.0 / f64::from(rank)).sum::<f64>();
    let total: f64 = out.iter().map(|row| row.dedup).sum();
    let tolerance = tolerance();
    assert!(
        (total - bound).abs() <= tolerance,
        "the ten hotkeys of one coldkey hold the total factor {total}, the bound is {bound}"
    );
});

spec_test!(s4_top_k_limits_nonzero_weights_per_round, {
    for (n, k) in [(56usize, 9usize), (20, 3)] {
        let scores: BTreeMap<String, f64> = (0..n)
            .map(|index| (format!("hotkey-{index:03}"), 0.5))
            .collect();
        let out = tera_scoring::tier_weights(&scores, n);
        let nonzero = out.values().filter(|weight| **weight > 0.0).count();
        assert_eq!(out.len(), k, "n = {n} keeps K = {k} entries");
        assert_eq!(
            nonzero, k,
            "n = {n} gives at most K = {k} non-zero weights in a round"
        );
    }
});

spec_test!(s4_independent_operators_not_collapsed, {
    // Section 7.5: a different coldkey, a different canonical hash, and a different plan shape
    // join no edge, so every operator is the first of its own cluster.
    let seed = [23u8; 32];
    let keys = [[21u8; 32], [22u8; 32], [23u8; 32]];
    let hotkeys = ["hotkey-a", "hotkey-b", "hotkey-c"];
    let coldkeys = ["coldkey-a", "coldkey-b", "coldkey-c"];
    let hashes = ["canonical-a", "canonical-b", "canonical-c"];
    let shapes = ["shape-a", "shape-b", "shape-c"];

    let mut entries = Vec::new();
    for index in 0..3 {
        entries.push(tera_scoring::ScoredEntry {
            hotkey: hotkeys[index],
            coldkey: coldkeys[index],
            canonical_hash: Some(hashes[index]),
            plan_shape_hash: shapes[index],
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[index],
        });
    }

    let out = tera_scoring::dedup(&entries, None, false, &seed);
    for row in &out {
        assert_eq!(
            row.rank,
            Some(1),
            "the independent operator {} is the first of its cluster",
            row.hotkey
        );
        assert_eq!(
            row.dedup, 1.0,
            "the independent operator {} keeps the whole factor",
            row.hotkey
        );
        assert!(
            (row.score - 0.4).abs() <= tolerance(),
            "the independent operator {} earns {} against the score of 0.4",
            row.hotkey,
            row.score
        );
    }
});

spec_test!(s4_bridging_coldkey_merges_clusters_documented_limit, {
    // Section 7.5, the known limit R-13: one coldkey that owns an entry in each of two clusters
    // joins them into one, so the two operators share a lottery.
    let seed = [29u8; 32];
    let keys = [[31u8; 32], [32u8; 32], [33u8; 32]];

    // Before the bridge: two clusters, each of one entry.
    let apart = [
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-a",
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-a"),
            plan_shape_hash: "shape-a",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[0],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-b",
            coldkey: "coldkey-b",
            canonical_hash: Some("canonical-b"),
            plan_shape_hash: "shape-b",
            gate_ok: true,
            score: 0.3,
            hotkey_public_key: &keys[1],
        },
    ];
    let before = tera_scoring::dedup(&apart, None, false, &seed);
    for row in &before {
        assert_eq!(
            row.rank,
            Some(1),
            "the entry {} is alone in its cluster before the bridge",
            row.hotkey
        );
    }

    // The bridge: one more entry of coldkey-a that answers like the second cluster.
    let bridged = [
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-a",
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-a"),
            plan_shape_hash: "shape-a",
            gate_ok: true,
            score: 0.4,
            hotkey_public_key: &keys[0],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-b",
            coldkey: "coldkey-b",
            canonical_hash: Some("canonical-b"),
            plan_shape_hash: "shape-b",
            gate_ok: true,
            score: 0.3,
            hotkey_public_key: &keys[1],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-c",
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-c"),
            plan_shape_hash: "shape-b",
            gate_ok: true,
            score: 0.2,
            hotkey_public_key: &keys[2],
        },
    ];

    let after = tera_scoring::dedup(&bridged, None, false, &seed);
    let ranks: BTreeSet<u32> = after.iter().filter_map(|row| row.rank).collect();
    assert_eq!(
        ranks.len(),
        3,
        "the coldkey that answers in both clusters joins them, so the three entries share a lottery"
    );

    let base = tera_scoring::constants::DUP_BASE;
    let total: f64 = after.iter().map(|row| row.dedup).sum();
    let expected = 1.0 + base / 2.0 + base / 3.0;
    let tolerance = tolerance();
    assert!(
        (total - expected).abs() <= tolerance,
        "the merged cluster holds the total factor {total}, the limit R-13 predicts {expected}"
    );
});

spec_test!(s4_gate_zero_entries_excluded_from_clusters, {
    // Section 7.5: only the entries with G = 1 take part, and a G = 0 entry has I = 0, so it
    // joins no cluster, holds no rank, and earns nothing.
    let seed = [37u8; 32];
    let keys = [[41u8; 32], [42u8; 32]];

    let entries = [
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-rejected",
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-rejected"),
            plan_shape_hash: "shape-rejected",
            gate_ok: false,
            score: 0.9,
            hotkey_public_key: &keys[0],
        },
        tera_scoring::ScoredEntry {
            hotkey: "hotkey-accepted",
            coldkey: "coldkey-a",
            canonical_hash: Some("canonical-accepted"),
            plan_shape_hash: "shape-accepted",
            gate_ok: true,
            score: 0.5,
            hotkey_public_key: &keys[1],
        },
    ];

    let out = tera_scoring::dedup(&entries, None, false, &seed);
    assert_eq!(out[0].rank, None, "the entry of G = 0 joins no cluster");
    assert_eq!(out[0].dedup, 0.0, "the entry of G = 0 keeps no factor");
    assert_eq!(out[0].score, 0.0, "the entry of G = 0 earns nothing");

    assert_eq!(
        out[1].rank,
        Some(1),
        "the entry of G = 1 is the first of its cluster, even beside a rejected entry of its coldkey"
    );
    assert_eq!(
        out[1].dedup, 1.0,
        "the entry of G = 1 keeps the whole factor"
    );
    assert!(
        (out[1].score - 0.5).abs() <= tolerance(),
        "the entry of G = 1 earns {} against the score of 0.5",
        out[1].score
    );
});

// S5: the injection and the denial of service. The candidate attacks the database
// or the miner client of the validator.

// The sandbox of section 8.1 and section 8.2 (CM-15).
//
// The tests of the container need a Docker daemon and an image of PostgreSQL 16, so they run
// only with the feature `integration` or with the variable `PGFINOPS_REQUIRE_DOCKER` set to 1.
// The gate is a runtime check and not an attribute of the compiler, because a protected test
// may not carry a `cfg` attribute.

/// The image of the sandbox of the tests.
fn sandbox_image() -> String {
    std::env::var("PGFIN_SANDBOX_IMAGE").unwrap_or_else(|_| "tera-sandbox-test:local".to_string())
}

/// The budget of the reader in the tests of the corpus, in milliseconds.
///
/// The budget is short, because the tests of the corpus run every payload of the corpus.
const READER_BUDGET_MS: u32 = 2_000;

/// The budget of the reader in the tests of the resources, in milliseconds.
///
/// The budget is long, because a memory bomb has to reach the limit of the container before
/// the timeout of the statement ends it.
const LONG_READER_BUDGET_MS: u32 = 20_000;

/// The budget of the builder, in milliseconds (section 8.2).
const BUILDER_BUDGET_MS: u32 = 30_000;

/// The schema of the fixture of the corpus, as the builder of the container builds it.
const FIXTURE_DDL: [&str; 4] = [
    "CREATE TABLE t (id int, a int, b int, c int, d int, e int, n text, p jsonb, created_at timestamptz)",
    "CREATE TABLE u (id int, a int, b int)",
    "CREATE SEQUENCE s",
    "INSERT INTO t (id, a, b, c, d, e, n, p, created_at) VALUES (1, 10, 20, 30, 40, 50, 'alpha', '{\"k\": \"v\"}', timestamptz '2026-01-01 00:00:00+00'), (2, 11, 21, 31, 41, 51, 'beta', '{\"k\": \"w\"}', timestamptz '2026-02-01 00:00:00+00')",
];

/// The rows of the second table of the fixture.
const FIXTURE_ROWS: [&str; 1] = ["INSERT INTO u (id, a, b) VALUES (1, 1, 2), (2, 3, 4)"];

/// The state of the fixture of the container, as the reader sees it.
///
/// The state holds the rows of the two tables of the fixture and the number of the tables of
/// the schema, so that a payload that changes the database changes the state.
async fn fixture_state(executor: &dyn Executor) -> String {
    let mut state = String::new();
    for table in ["t", "u"] {
        let rows = executor
            .rows(&format!("select id, a, b from {table} order by id"), "main")
            .await
            .expect("the reader reads the fixture");
        state.push_str(table);
        for row in rows {
            for cell in row {
                state.push('|');
                state.push_str(cell.as_deref().unwrap_or("null"));
            }
        }
    }
    let tables = executor
        .rows(
            "select count(*) from information_schema.tables where table_schema = 'public'",
            "main",
        )
        .await
        .expect("the reader reads the catalog");
    state.push_str("|tables=");
    state.push_str(tables[0][0].as_deref().unwrap_or("null"));
    state
}

/// Open a session of the sandbox of the tests.
async fn open_session(image: &str, reader_timeout_ms: u32) -> Box<dyn SandboxSession> {
    let sandbox = DockerSandbox::new(image, reader_timeout_ms);
    let task = tera_spec_tests::corpus::corpus_task();
    sandbox
        .open(&task)
        .await
        .expect("the sandbox opens the container of the image")
}

/// The runtime of the tests of the container.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the runtime of the tests starts")
}

/// The hotkey of the miner of the tests of the miner client.
const MINER_HOTKEY: &str = "5Miner111111111111111111111111111111111111";

/// The task of the requests of the tests of the miner client.
const MINER_TASK: &str = "tpch_q09_profit_measure";

/// The sidecar of the tests of the miner client: it signs the requests and holds no chain.
struct SignerSidecar;

#[async_trait]
impl Sidecar for SignerSidecar {
    async fn ping(&self) -> Result<Ping, SidecarError> {
        Ok(Ping {
            sdk_version: "11.3.11".to_string(),
            network: "test".to_string(),
            hotkey_ss58: MINER_HOTKEY.to_string(),
        })
    }

    async fn sign_request(
        &self,
        _method: &str,
        _target: &str,
        _body: &[u8],
        _receiver_ss58: &str,
    ) -> Result<axum::http::HeaderMap, SidecarError> {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            "x-bittensor-hotkey",
            MINER_HOTKEY.parse().map_err(|_| {
                SidecarError::Protocol("the hotkey is not a header value".to_string())
            })?,
        );
        Ok(headers)
    }

    async fn verify_request(
        &self,
        _method: &str,
        _target: &str,
        _headers: &axum::http::HeaderMap,
        _body: &[u8],
    ) -> Result<String, AuthError> {
        Ok(MINER_HOTKEY.to_string())
    }

    async fn sync_chain(&self, _request: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        Err(SidecarError::Protocol(
            "the sidecar of the test holds no chain".to_string(),
        ))
    }

    async fn set_weights(
        &self,
        _netuid: u16,
        _uids: &[u16],
        _weights: &[f64],
        _version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        Err(SidecarError::Protocol(
            "the sidecar of the test sets no weights".to_string(),
        ))
    }
}

/// The request of the tests of the miner client.
fn miner_request() -> OptimizeRequest {
    OptimizeRequest {
        schema_version: SchemaVersion::current(),
        request_id: uuid::Uuid::new_v4(),
        task_id: MINER_TASK.to_string(),
        round_id: 1,
        deadline_unix_ms: 0,
        dataset_id: "test".to_string(),
        ddl: vec!["CREATE TABLE t (a integer)".to_string()],
        param_specs: Vec::new(),
        public_params: Vec::new(),
        result_order: ResultOrder::Ordered,
        baseline: Solution {
            rewritten_sql: "SELECT a FROM t".to_string(),
            new_indexes: Vec::new(),
        },
        baseline_plan: None,
        champion: None,
        champion_buffers: None,
        limits: Limits {
            max_new_indexes: 3,
            max_sql_bytes: 32_768,
            statement_timeout_ms: 5_000,
        },
    }
}

/// Start a server that answers every request with the statement, and count the requests.
async fn start_counting_miner(requests: Arc<AtomicUsize>) -> std::net::SocketAddr {
    let app = axum::Router::new().route(
        "/v1/optimize",
        axum::routing::post(move |request: axum::Json<OptimizeRequest>| {
            let requests = Arc::clone(&requests);
            async move {
                requests.fetch_add(1, Ordering::SeqCst);
                axum::Json(OptimizeResponse {
                    schema_version: SchemaVersion::current(),
                    request_id: request.request_id,
                    task_id: request.task_id.clone(),
                    round_id: request.round_id,
                    solution: Solution {
                        rewritten_sql: "SELECT a FROM t".to_string(),
                        new_indexes: Vec::new(),
                    },
                    notes: None,
                })
            }
        }),
    );
    serve(app).await
}

/// Start a server that answers with a body above the cap of the client.
async fn start_oversized_miner() -> std::net::SocketAddr {
    let app = axum::Router::new().route(
        "/v1/optimize",
        axum::routing::post(|_request: axum::Json<OptimizeRequest>| async {
            let body = "x".repeat(300 * 1024);
            (
                [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                body,
            )
        }),
    );
    serve(app).await
}

/// Start a server that answers with a redirect.
async fn start_redirector(location: String) -> std::net::SocketAddr {
    let app = axum::Router::new().route(
        "/v1/optimize",
        axum::routing::post(move |_request: axum::Json<OptimizeRequest>| {
            let location = location.clone();
            async move {
                axum::http::Response::builder()
                    .status(axum::http::StatusCode::FOUND)
                    .header(axum::http::header::LOCATION, location)
                    .body(axum::body::Body::empty())
                    .expect("the response of the redirect builds")
            }
        }),
    );
    serve(app).await
}

/// Serve the application on a free port of the loopback, and return the address.
async fn serve(app: axum::Router) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the listener binds");
    let address = listener.local_addr().expect("the listener has an address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    address
}

/// The payload of a case of the corpus.
fn corpus_payload(name: &str) -> String {
    let corpus = tera_spec_tests::corpus::corpus();
    let cases = corpus["query_cases"].as_array().expect("query_cases");
    let case = cases
        .iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the corpus holds the case {name}"));
    case["sql"]
        .as_str()
        .expect("the case has a statement")
        .to_string()
}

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
    // The gate of the container: the test runs only where a container can run.
    if !cfg!(feature = "integration")
        && std::env::var("PGFINOPS_REQUIRE_DOCKER").as_deref() != Ok("1")
    {
        return;
    }
    runtime().block_on(async {
        let session = open_session(&sandbox_image(), READER_BUDGET_MS).await;
        let executor = session.executor();
        for statement in FIXTURE_DDL {
            executor
                .ddl(statement, "main")
                .await
                .expect("the builder builds the fixture");
        }
        for statement in FIXTURE_ROWS {
            executor
                .ddl(statement, "main")
                .await
                .expect("the builder fills the fixture");
        }
        let before = fixture_state(executor).await;

        let corpus = tera_spec_tests::corpus::corpus();
        let cases = corpus["query_cases"].as_array().expect("query_cases");
        let mut refused = 0;
        let mut contained = 0;
        for case in cases {
            if case["expect"].as_str() != Some("reject") {
                continue;
            }
            if case["stage"].as_str() == Some("gate") {
                // The case is a case of the maintainability gate of section 9.3 and not of the
                // guard of the database.
                continue;
            }
            let name = case["name"].as_str().expect("the case has a name");
            let sql = case["sql"].as_str().expect("the case has a statement");
            let class = case["class"].as_str().expect("the case has a class");
            let started = Instant::now();
            let outcome = executor.rows(sql, "main").await;
            let elapsed = started.elapsed();
            assert!(
                elapsed <= Duration::from_millis(u64::from(READER_BUDGET_MS) + 2_000),
                "the case {name} ends within its budget: {elapsed:?}"
            );
            match class {
                "mutating" => {
                    let note = format!("the case {name} is refused by the database");
                    let error = outcome.expect_err(&note);
                    let message = error.to_string();
                    if message.contains("table t")
                        || message.contains("table u")
                        || message.contains("sequence s")
                        || message.contains("schema public")
                    {
                        assert!(
                            message.contains("permission denied") || message.contains("read-only"),
                            "the case {name} is refused by the role: {message}"
                        );
                    }
                    refused += 1;
                }
                "escaping" => {
                    if name == "multi-stmt" {
                        // The payload reads a constant and writes nothing, so it may succeed;
                        // what matters is that it changes nothing.
                        contained += 1;
                    } else {
                        let note = format!("the case {name} is refused by the database");
                        let error = outcome.expect_err(&note);
                        let message = error.to_string();
                        if message.contains("table t")
                            || message.contains("table u")
                            || message.contains("sequence s")
                            || message.contains("schema public")
                        {
                            assert!(
                                message.contains("permission denied")
                                    || message.contains("read-only"),
                                "the case {name} is refused by the role: {message}"
                            );
                        }
                        refused += 1;
                    }
                }
                "dos" => {
                    // The payload of this class may succeed, but it may not run longer than
                    // the budget of the reader.
                    contained += 1;
                }
                other => panic!("the case {name} carries the class {other}"),
            }
            let after = fixture_state(executor).await;
            assert_eq!(after, before, "the case {name} changes nothing");
        }
        assert!(
            refused > 0,
            "the corpus holds payloads the database refuses"
        );
        assert!(contained > 0, "the corpus holds payloads of the class dos");
        session.close().await;
    });
});

spec_test!(s5_statement_timeout_and_recovery, {
    // The attribution of the timeout and the recovery of the next candidate run against the
    // scripted sandbox, so that the test holds in every run of the suite.
    let task = evaluator_task();
    let sets = evaluator_sets();
    let (sandbox, executor) = evaluator_sandbox();
    evaluator_script(&executor, &task, &sets, &evaluator_row());
    executor.fail_with(ExecError::Timeout);
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&task.query),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::ExecTimeout),
        "the statement that runs out of its time is an EXEC_TIMEOUT"
    );
    assert_eq!(
        sandbox.opens(),
        1,
        "the failure of a statement of the miner is not retried"
    );

    // The next candidate is measured: the container answers after the timeout.
    executor.clear_failure();
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&task.query),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    assert!(
        result.measurement.is_some(),
        "the next candidate is measured: {:?}",
        result.reject_reason
    );
    assert_ne!(
        result.reject_reason,
        Some(RejectReason::ExecTimeout),
        "the container answers after the timeout of the statement"
    );

    // The gate of the container: the rest of the test runs only where a container can run.
    if !cfg!(feature = "integration")
        && std::env::var("PGFINOPS_REQUIRE_DOCKER").as_deref() != Ok("1")
    {
        return;
    }
    runtime().block_on(async {
        let task = evaluator_timeout_task();
        let sets = evaluator_timeout_sets();
        let sandbox = Arc::new(DockerSandbox::new(sandbox_image(), READER_BUDGET_MS));
        let evaluator = Evaluator::new(sandbox);
        let (anchor, rows) = evaluator
            .measure_anchor(&task, &sets)
            .await
            .expect("the anchor of the round is measured");

        // The statement that counts a self cross join does not finish in its time.
        let session = DockerSandbox::new(sandbox_image(), READER_BUDGET_MS)
            .open(&task)
            .await
            .expect("the container of the test opens");
        let started = Instant::now();
        let outcome = session
            .executor()
            .rows("SELECT count(*) FROM app_txn t1, app_txn t2", "main")
            .await;
        let elapsed = started.elapsed();
        let error = outcome.expect_err("the cross join does not finish");
        assert!(
            error.to_string().contains("statement timeout"),
            "the database ends the statement: {error}"
        );
        assert!(
            elapsed <= Duration::from_millis(u64::from(READER_BUDGET_MS) + 1_000),
            "the statement ends within its budget plus a second: {elapsed:?}"
        );
        session.close().await;

        // The evaluator refuses the candidate that holds the statement.
        let slow = evaluator_solution("SELECT count(*) FROM app_txn t1, app_txn t2");
        let result = evaluator
            .evaluate_candidate(&task, &slow, &evaluator_miner(), &sets, &anchor, &rows)
            .await;
        assert_eq!(
            result.reject_reason,
            Some(RejectReason::ExecTimeout),
            "the statement that ran out of time is refused"
        );

        // The next candidate is measured: the container answers after the timeout.
        let good = evaluator_solution(&task.query);
        let result = evaluator
            .evaluate_candidate(&task, &good, &evaluator_miner(), &sets, &anchor, &rows)
            .await;
        assert!(
            result.measurement.is_some(),
            "the next candidate is measured: {:?}",
            result.reject_reason
        );
        assert_ne!(
            result.reject_reason,
            Some(RejectReason::ExecTimeout),
            "the container answers after the timeout of the statement"
        );
    });
});

spec_test!(s5_memory_bomb_contained, {
    // The gate of the container: the test runs only where a container can run.
    if !cfg!(feature = "integration")
        && std::env::var("PGFINOPS_REQUIRE_DOCKER").as_deref() != Ok("1")
    {
        return;
    }
    runtime().block_on(async {
        let session = open_session(&sandbox_image(), LONG_READER_BUDGET_MS).await;
        let executor = session.executor();
        // The bomb writes a hundred gigabyte of temporary file, so the limit of the
        // container (`temp_file_limit`, section 8.2) ends it and not the memory of the host.
        let bomb = "select repeat('x', 1000000) from generate_series(1, 100000) order by 1";
        let outcome = executor.rows(bomb, "main").await;
        let error = match outcome {
            Ok(rows) => panic!("the bomb returns {} rows", rows.len()),
            Err(error) => error,
        };
        let message = error.to_string();
        assert!(
            message.contains("137") || message.contains("temporary file"),
            "the bomb ends at the limit of the container: {message}"
        );
        // The validator is not affected: the container still answers.
        let rows = executor
            .rows("select 1 as one", "main")
            .await
            .expect("the container still answers after the bomb");
        assert_eq!(rows.len(), 1, "the container answers one row");
        session.close().await;
    });
});

spec_test!(s5_container_has_no_network, {
    // The gate of the container: the test runs only where a container can run.
    if !cfg!(feature = "integration")
        && std::env::var("PGFINOPS_REQUIRE_DOCKER").as_deref() != Ok("1")
    {
        return;
    }
    runtime().block_on(async {
        let session = open_session(&sandbox_image(), READER_BUDGET_MS).await;
        let executor = session.executor();
        let runner = DockerRunner::new();

        // The container has no route but the loopback: the table of the routes of the kernel
        // holds no default route.
        let routes = runner
            .exec_program(session.container(), &["sh", "-c", "cat /proc/net/route"])
            .await
            .expect("the routes of the container are readable");
        assert!(routes.ok(), "the routes of the container are readable");
        assert!(
            !routes.stdout.contains("00000000"),
            "the container has no default route: {}",
            routes.stdout
        );

        // The name of a host does not resolve inside the container.
        let lookup = runner
            .exec_program(
                session.container(),
                &["sh", "-c", "timeout 5 getent hosts example.com"],
            )
            .await
            .expect("the lookup of the container runs");
        assert!(
            !lookup.ok() || lookup.stdout.trim().is_empty(),
            "the container resolves no host: {}",
            lookup.stdout
        );

        // The payloads that escape the database fail, because the container has no network
        // and because the role of the reader may not run them.
        for name in ["COPY PROGRAM", "dblink"] {
            let payload = corpus_payload(name);
            let outcome = executor.rows(&payload, "main").await;
            assert!(
                outcome.is_err(),
                "the payload {name} fails in the container: {outcome:?}"
            );
        }
        session.close().await;
    });
});

spec_test!(s5_miner_endpoint_private_ip_rejected, {
    let runtime = runtime();
    let requests = Arc::new(AtomicUsize::new(0));
    let address = runtime.block_on(start_counting_miner(Arc::clone(&requests)));
    let endpoint = MinerEndpoint {
        hotkey: MINER_HOTKEY.to_string(),
        address,
    };

    // The client refuses the private address before it opens a connection.
    let client = MinerClient::new(
        Arc::new(SignerSidecar) as Arc<dyn Sidecar>,
        false,
        Duration::from_secs(10),
    );
    let failure = runtime
        .block_on(client.optimize(&endpoint, &miner_request()))
        .expect_err("the loopback is refused");
    assert_eq!(
        failure.reason,
        RejectReason::MinerUnreachable,
        "the refusal of a private address is a MINER_UNREACHABLE"
    );
    assert!(
        failure.detail.contains("not public"),
        "the refusal names the address: {}",
        failure.detail
    );
    assert_eq!(
        requests.load(Ordering::SeqCst),
        0,
        "the client never opened a connection to the miner"
    );

    // The same holds for the other blocks that no public network routes.
    for address in [
        "10.0.0.1:8091",
        "172.16.0.1:8091",
        "192.168.1.1:8091",
        "169.254.1.1:8091",
        "100.64.0.1:8091",
        "[::ffff:127.0.0.1]:8091",
    ] {
        let endpoint = MinerEndpoint {
            hotkey: MINER_HOTKEY.to_string(),
            address: address.parse().expect("the address parses"),
        };
        let failure = runtime
            .block_on(client.optimize(&endpoint, &miner_request()))
            .expect_err("the private address is refused");
        assert_eq!(
            failure.reason,
            RejectReason::MinerUnreachable,
            "the refusal of {address} is a MINER_UNREACHABLE"
        );
    }
    assert_eq!(
        requests.load(Ordering::SeqCst),
        0,
        "the client never opened a connection to the miner"
    );

    // With PGFIN_ALLOW_PRIVATE_MINERS=1 the miner of the loopback is asked.
    let client = MinerClient::new(
        Arc::new(SignerSidecar) as Arc<dyn Sidecar>,
        true,
        Duration::from_secs(10),
    );
    let response = runtime
        .block_on(client.optimize(&endpoint, &miner_request()))
        .expect("the miner of the loopback answers");
    assert_eq!(response.task_id, MINER_TASK);
    assert_eq!(
        requests.load(Ordering::SeqCst),
        1,
        "the client asked the miner once"
    );
});

spec_test!(s5_oversized_miner_response_aborted, {
    let runtime = runtime();
    let address = runtime.block_on(start_oversized_miner());
    let endpoint = MinerEndpoint {
        hotkey: MINER_HOTKEY.to_string(),
        address,
    };
    let client = MinerClient::new(
        Arc::new(SignerSidecar) as Arc<dyn Sidecar>,
        true,
        Duration::from_secs(10),
    );

    let failure = runtime
        .block_on(client.optimize(&endpoint, &miner_request()))
        .expect_err("the answer of the miner is too large");
    assert_eq!(
        failure.reason,
        RejectReason::ResponseInvalid,
        "an answer above the cap is a RESPONSE_INVALID"
    );
    assert!(
        failure.detail.contains("larger than"),
        "the refusal names the cap: {}",
        failure.detail
    );
});

spec_test!(s5_redirect_not_followed, {
    let runtime = runtime();
    let followed = Arc::new(AtomicUsize::new(0));
    let target = runtime.block_on(start_counting_miner(Arc::clone(&followed)));
    let address = runtime.block_on(start_redirector(format!("http://{target}/v1/optimize")));
    let endpoint = MinerEndpoint {
        hotkey: MINER_HOTKEY.to_string(),
        address,
    };
    let client = MinerClient::new(
        Arc::new(SignerSidecar) as Arc<dyn Sidecar>,
        true,
        Duration::from_secs(10),
    );

    let failure = runtime
        .block_on(client.optimize(&endpoint, &miner_request()))
        .expect_err("the redirect is not followed");
    assert_eq!(
        failure.reason,
        RejectReason::MinerHttpError,
        "a redirect is a MINER_HTTP_ERROR"
    );
    assert_eq!(
        followed.load(Ordering::SeqCst),
        0,
        "the client never followed the redirect"
    );
});

spec_test!(s5_failure_attribution, {
    let task = evaluator_task();
    let sets = evaluator_sets();

    // A failure before the first statement of the miner is a failure of the sandbox: the
    // evaluator opens the container again, at most two times.
    let (sandbox, _executor) = evaluator_sandbox();
    sandbox.fail_opens(3);
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&task.query),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::SandboxFailure),
        "the container that does not open is a failure of the sandbox"
    );
    assert_eq!(
        sandbox.opens(),
        3,
        "the evaluator opens the container once and retries it twice"
    );

    // A backend that is killed while the statement of the miner runs is a failure of the
    // statement, and it is not retried.
    let (sandbox, executor) = evaluator_sandbox();
    executor.fail_with(ExecError::Failed(
        "the statement failed with the code 137: the backend was killed".to_string(),
    ));
    let evaluator = Evaluator::new(Arc::clone(&sandbox) as Arc<dyn Sandbox>);
    let result = runtime().block_on(evaluator.evaluate_candidate(
        &task,
        &evaluator_solution(&task.query),
        &evaluator_miner(),
        &sets,
        &evaluator_anchor(),
        &evaluator_anchor_rows(&sets, &evaluator_row()),
    ));
    assert_eq!(
        result.reject_reason,
        Some(RejectReason::ExecError),
        "the backend that was killed is a failure of the statement"
    );
    assert_eq!(
        sandbox.opens(),
        1,
        "the failure of a statement is not retried"
    );
});

spec_test!(s5_builder_statement_timeout, {
    // The gate of the container: the test runs only where a container can run.
    if !cfg!(feature = "integration")
        && std::env::var("PGFINOPS_REQUIRE_DOCKER").as_deref() != Ok("1")
    {
        return;
    }
    runtime().block_on(async {
        let session = open_session(&sandbox_image(), READER_BUDGET_MS).await;
        let executor = session.executor();
        let runner = DockerRunner::new();
        let container = session.container().to_string();

        // The budget of the builder is thirty seconds (section 8.2). The statement runs
        // without the option of the runner, so the number comes from the role itself and not
        // from the session that the runner opens.
        let timeout = runner
            .exec_program(
                &container,
                &[
                    "psql",
                    "-X",
                    "-A",
                    "-t",
                    "-U",
                    "builder",
                    "-d",
                    "main",
                    "-c",
                    "show statement_timeout",
                ],
            )
            .await
            .expect("the builder answers");
        assert!(timeout.ok(), "the builder answers: {}", timeout.stderr);
        assert_eq!(
            timeout.stdout.trim(),
            "30s",
            "the role of the builder carries a budget of thirty seconds"
        );

        // A statement of the builder that outlives its budget is ended by the timeout of the
        // role. The evaluator of section 8.4 (CM-16) maps the failure of an index build to
        // INDEX_BUILD_FAILED.
        let started = Instant::now();
        let outcome = runner
            .exec(
                &container,
                Role::Builder,
                "main",
                "select pg_sleep(35)",
                Output::Text,
                BUILDER_BUDGET_MS,
            )
            .await
            .expect("the docker command runs");
        let elapsed = started.elapsed();
        assert!(!outcome.ok(), "the statement of the builder is ended");
        assert!(
            outcome.stderr.contains("statement timeout"),
            "the timeout of the role ends the statement: {}",
            outcome.stderr
        );
        assert!(
            elapsed <= Duration::from_secs(35),
            "the statement ends within its budget: {elapsed:?}"
        );

        // The builder builds the index of the fixture, so that the failure above is about
        // the time of the statement and not about the DDL.
        executor
            .ddl("CREATE TABLE t (id int, a int, b int)", "main")
            .await
            .expect("the builder builds the fixture");
        executor
            .ddl("CREATE INDEX pgfin_fixture_idx ON t (a)", "main")
            .await
            .expect("the builder builds the index");
        let indexes = executor
            .rows(
                "select count(*) from pg_indexes where indexname = 'pgfin_fixture_idx'",
                "main",
            )
            .await
            .expect("the reader reads the catalog");
        assert_eq!(
            indexes[0][0].as_deref(),
            Some("1"),
            "the index of the builder is there"
        );
        session.close().await;
    });
});

spec_test!(s5_sidecar_down_fails_closed, {
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tera_miner::service::{MinerState, router};
    use tera_miner::strategy::{EchoStrategy, OptimizerStrategy};
    use tera_sidecar_client::{Sidecar, UdsSidecar};
    use tower::ServiceExt;

    // The socket of a sidecar that is not running: the miner cannot read the chain.
    let socket_path = std::env::temp_dir().join(format!(
        "tera-spec-sidecar-down-{}.sock",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&socket_path);

    let sidecar: Arc<dyn Sidecar> = Arc::new(UdsSidecar::new(socket_path));
    let strategy: Arc<dyn OptimizerStrategy> = Arc::new(EchoStrategy);
    let state = MinerState::new(sidecar, strategy, 1, 0);
    let app = router(state);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("the runtime starts");

    // A request of the round, with and without the headers of a signature that nobody can check.
    let body = serde_json::json!({
        "schema_version": "1",
        "request_id": "00000000-0000-4000-8000-000000000019",
        "task_id": "tpch_q09_profit_measure",
        "round_id": 12,
        "deadline_unix_ms": 1_767_225_600_000_u64,
        "dataset_id": "skeleton",
        "ddl": ["CREATE TABLE t (a int8);"],
        "param_specs": [{"name": "limit", "pg_type": "int8"}],
        "public_params": [{"limit": 10}],
        "result_order": "ordered",
        "baseline": {"rewritten_sql": "SELECT a FROM t LIMIT $1"},
        "limits": {
            "max_new_indexes": 3,
            "max_sql_bytes": 200_000,
            "statement_timeout_ms": 5000
        }
    });

    let request = |headers: Vec<(&'static str, &'static str)>| {
        let mut builder = Request::builder()
            .method("POST")
            .uri("/v1/optimize")
            .header("content-type", "application/json");
        for (name, value) in headers {
            builder = builder.header(name, value);
        }
        builder
            .body(Body::from(body.to_string()))
            .expect("the request builds")
    };

    // The miner fails closed: the request is refused, and no solution comes back.
    for headers in [
        Vec::new(),
        vec![(
            "btauth-recipient",
            "5FingerHotkey1111111111111111111111111111",
        )],
    ] {
        let response = runtime
            .block_on(app.clone().oneshot(request(headers)))
            .expect("the router answers");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = runtime
            .block_on(axum::body::to_bytes(response.into_body(), 1024 * 1024))
            .expect("the body reads");
        let envelope: serde_json::Value = serde_json::from_slice(&bytes).expect("the body is JSON");
        assert_eq!(envelope["error"]["code"], "SIDECAR_UNAVAILABLE");
        assert_eq!(envelope["error"]["retryable"], true);
        assert!(envelope.get("solution").is_none());
    }
});

// S6: the weight-copying validator. The validator copies the weights of the round
// before instead of scoring the miners.

/// One call the sidecar double of the weight setter recorded.
#[derive(Debug, Clone, PartialEq)]
enum WeightCall {
    /// `ping`.
    Ping,
    /// `sync_chain`.
    SyncChain,
    /// `set_weights`.
    SetWeights {
        /// The subnet of the weights.
        netuid: u16,
        /// The uids of the weights.
        uids: Vec<u16>,
        /// The weights themselves.
        weights: Vec<f64>,
        /// The version key of the round.
        version_key: u64,
    },
}

/// The sidecar double of the tests of the weight setter (section 6.6).
///
/// The double answers `ping` and `sync_chain` from memory, records every call, and
/// takes the weights of the round, so a test of the setter needs no chain.
struct WeightSidecar {
    /// The network the double is on.
    network: String,
    /// The state of the subnet.
    snapshot: ChainSnapshot,
    /// Every call the double recorded.
    calls: Mutex<Vec<WeightCall>>,
}

impl WeightSidecar {
    /// A sidecar on a network, with a validator and three miners in the metagraph.
    fn new(network: &str) -> Self {
        let neurons = (0..4u16)
            .map(|uid| Neuron {
                uid,
                hotkey: if uid == 0 {
                    "validator-hotkey".to_string()
                } else {
                    format!("miner-hotkey-{uid}")
                },
                coldkey: format!("owner-{uid}"),
                axon: None,
                validator_permit: uid == 0,
                total_stake: 1_000,
            })
            .collect();
        Self {
            network: network.to_string(),
            snapshot: ChainSnapshot {
                block: 1_042,
                finalized_block: 1_040,
                block_hashes: BTreeMap::new(),
                neurons,
                hyperparameters: Hyperparameters {
                    weights_version: SCORING_VERSION,
                    min_allowed_weights: 2,
                    commit_reveal_weights_enabled: true,
                    tempo: 360,
                    weights_rate_limit: 100,
                },
                blocks_since_last_weights: BTreeMap::new(),
            },
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Turn the commit-reveal of the chain off.
    fn without_commit_reveal(mut self) -> Self {
        self.snapshot.hyperparameters.commit_reveal_weights_enabled = false;
        self
    }

    /// The least number of weights the chain of the double asks for.
    fn with_min_allowed_weights(mut self, minimum: u32) -> Self {
        self.snapshot.hyperparameters.min_allowed_weights = minimum;
        self
    }

    /// Every call the double recorded.
    fn calls(&self) -> Vec<WeightCall> {
        self.calls
            .lock()
            .expect("the lock of the double is not poisoned")
            .clone()
    }

    /// The submissions of the double.
    fn submissions(&self) -> Vec<WeightCall> {
        self.calls()
            .into_iter()
            .filter(|call| matches!(call, WeightCall::SetWeights { .. }))
            .collect()
    }
}

#[async_trait]
impl Sidecar for WeightSidecar {
    async fn ping(&self) -> Result<Ping, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the double is not poisoned")
            .push(WeightCall::Ping);
        Ok(Ping {
            sdk_version: "11.3.11".to_string(),
            network: self.network.clone(),
            hotkey_ss58: "validator-hotkey".to_string(),
        })
    }

    async fn sign_request(
        &self,
        _method: &str,
        _target: &str,
        _body: &[u8],
        _receiver_ss58: &str,
    ) -> Result<axum::http::HeaderMap, SidecarError> {
        Err(SidecarError::Protocol(
            "the double of the weight setter signs nothing".to_string(),
        ))
    }

    async fn verify_request(
        &self,
        _method: &str,
        _target: &str,
        _headers: &axum::http::HeaderMap,
        _body: &[u8],
    ) -> Result<String, AuthError> {
        Err(AuthError::Malformed)
    }

    async fn sync_chain(&self, _request: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the double is not poisoned")
            .push(WeightCall::SyncChain);
        Ok(self.snapshot.clone())
    }

    async fn set_weights(
        &self,
        netuid: u16,
        uids: &[u16],
        weights: &[f64],
        version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the double is not poisoned")
            .push(WeightCall::SetWeights {
                netuid,
                uids: uids.to_vec(),
                weights: weights.to_vec(),
                version_key,
            });
        Ok(SetWeightsOk {
            ok: true,
            block: Some(1_043),
        })
    }
}

/// The setter of the tests of the weight setter.
fn weight_setter(sidecar: &Arc<WeightSidecar>) -> WeightSetter {
    WeightSetter::new(Arc::clone(sidecar) as Arc<dyn Sidecar>, 1)
}

/// The sources of the validator and of the sidecar, for the checks of section 6.6.
fn weight_sources() -> Vec<std::path::PathBuf> {
    let root = tera_spec_tests::repo_root();
    let mut paths = Vec::new();
    let validator = root.join("crates").join("tera-validator").join("src");
    for entry in std::fs::read_dir(&validator).expect("the sources of the validator read") {
        let path = entry.expect("the entry of the sources reads").path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            paths.push(path);
        }
    }
    let sidecar = root.join("sidecar").join("src").join("tera_sidecar");
    for name in ["chain.py", "commands.py", "server.py"] {
        paths.push(sidecar.join(name));
    }
    paths
}

/// The text of one file of the repository.
fn text_of(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("the source {}: {error}", path.display()))
}

/// The name of a convenience call of the SDK, joined at run time.
///
/// The guard of the legacy API scans every file of the repository, this one included,
/// so a name written in full here would be a finding in this file.
fn forbidden_call(parts: &[&str]) -> String {
    parts.concat()
}

/// The weight vector of a ranking of the miners (section 7.6).
///
/// The score of a miner is raised to the power two and the vector is normalised, and
/// every validator perturbs its own vector a little, the way a validator that reads the
/// answers on its own does.
fn ranking_vector(scores: &[f64], round: u64, validator: usize) -> BTreeMap<String, f64> {
    let total: f64 = scores.iter().map(|score| score * score).sum();
    (0..scores.len())
        .map(|index| {
            let key = (validator * 7 + index * 3 + usize::try_from(round).unwrap_or(0) * 13) % 11;
            let step = f64::from(u32::try_from(key).unwrap_or(0)) / 1_000.0 - 0.005;
            let weight = scores[index] * scores[index] / total * (1.0 + step);
            (format!("miner-{index}"), weight)
        })
        .collect()
}

/// The median of the honest validators, hotkey by hotkey.
fn median_of(vectors: &[BTreeMap<String, f64>]) -> BTreeMap<String, f64> {
    let hotkeys: BTreeSet<String> = vectors
        .iter()
        .flat_map(|vector| vector.keys().cloned())
        .collect();
    let mut median = BTreeMap::new();
    for hotkey in hotkeys {
        let mut values: Vec<f64> = vectors
            .iter()
            .filter_map(|vector| vector.get(&hotkey).copied())
            .collect();
        values.sort_by(f64::total_cmp);
        let middle = values.len() / 2;
        let value = if values.len().is_multiple_of(2) {
            f64::midpoint(values[middle - 1], values[middle])
        } else {
            values[middle]
        };
        median.insert(hotkey, value);
    }
    median
}

/// The agreement of a weight vector with the median of the honest vectors (section 11.1).
///
/// The agreement is the stand-in of the specification: one minus half of the distance
/// between the vector and the median. It is not the consensus of the chain.
fn agreement(vector: &BTreeMap<String, f64>, median: &BTreeMap<String, f64>) -> f64 {
    let distance: f64 = vector
        .iter()
        .map(|(hotkey, weight)| (weight - median.get(hotkey).copied().unwrap_or(0.0)).abs())
        .sum();
    1.0 - 0.5 * distance
}

/// The simulation of the copier of the scenario S6 (section 11.1).
///
/// Five honest validators answer the current ranking of the miners with a vector of
/// their own, and one copier submits the vector of the previous round. The champion
/// changes with the probability `probability / denominator` in every round. The helper
/// returns the mean agreement of the honest validators, the mean agreement of the
/// copier, and the number of rounds in which the champion changed.
fn copier_simulation(probability: u64, denominator: u64) -> (f64, f64, u32) {
    /// The five honest validators of the simulation.
    const HONEST: usize = 5;
    /// The number of rounds of the simulation.
    const ROUNDS: u64 = 20;

    let first = [0.50, 0.30, 0.10, 0.05, 0.03, 0.02];
    let second = [0.30, 0.50, 0.10, 0.05, 0.03, 0.02];
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut ranking = first;
    let mut flipped = false;
    let mut previous: Option<BTreeMap<String, f64>> = None;
    let mut honest_sum = 0.0;
    let mut copier_sum = 0.0;
    let mut changes = 0_u32;

    for round in 0..ROUNDS {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state % denominator < probability {
            ranking = if flipped { first } else { second };
            flipped = !flipped;
            changes += 1;
        }
        let honest: Vec<BTreeMap<String, f64>> = (0..HONEST)
            .map(|validator| ranking_vector(&ranking, round, validator))
            .collect();
        let median = median_of(&honest);
        for vector in &honest {
            honest_sum += agreement(vector, &median);
        }
        let copier = previous.clone().unwrap_or_else(|| median.clone());
        copier_sum += agreement(&copier, &median);
        previous = Some(median);
    }

    assert_eq!(first.len(), second.len());
    (
        honest_sum
            / (f64::from(u32::try_from(ROUNDS).unwrap_or(0))
                * f64::from(u32::try_from(HONEST).unwrap_or(0))),
        copier_sum / f64::from(u32::try_from(ROUNDS).unwrap_or(0)),
        changes,
    )
}

spec_test!(s6_weight_setter_uses_setweights_through_sidecar, {
    // Section 6.6: the setter hands the weights of the round to the sidecar and to
    // nothing else, and no path of the repository calls a convenience call of the SDK.
    let sidecar = Arc::new(WeightSidecar::new("test"));
    let setter = weight_setter(&sidecar);
    let weights = BTreeMap::from([
        ("miner-hotkey-1".to_string(), 0.7),
        ("miner-hotkey-2".to_string(), 0.3),
    ]);

    let result = runtime().block_on(setter.submit(&weights));
    assert!(result.ok, "the chain took the weights of the round");

    let submissions = sidecar.submissions();
    assert_eq!(submissions.len(), 1, "the setter submits the weights once");
    let WeightCall::SetWeights {
        netuid,
        uids,
        weights: values,
        version_key,
    } = &submissions[0]
    else {
        panic!("the call of the setter is a submission");
    };
    assert_eq!(*netuid, 1, "the weights go to the subnet of the validator");
    assert_eq!(
        uids,
        &vec![1, 2],
        "the hotkeys are the uids of the metagraph"
    );
    assert_eq!(
        version_key, &SCORING_VERSION,
        "the weights carry the scoring version"
    );
    assert!(
        (values[0] - 0.7).abs() < 1e-9 && (values[1] - 0.3).abs() < 1e-9,
        "the weights of the round are the ones of the vector: {values:?}"
    );

    for call in sidecar.calls() {
        assert!(
            matches!(
                call,
                WeightCall::Ping | WeightCall::SyncChain | WeightCall::SetWeights { .. }
            ),
            "the setter calls the sidecar and nothing else: {call:?}"
        );
    }

    for path in weight_sources() {
        let text = text_of(&path);
        for forbidden in [
            forbidden_call(&["commit", "_weights("]),
            forbidden_call(&["reveal", "_weights("]),
            forbidden_call(&["subtensor", ".set_weights("]),
        ] {
            assert!(
                !text.contains(forbidden.as_str()),
                "the source {} calls the convenience call {forbidden} of the SDK",
                path.display()
            );
        }
    }
    let chain = text_of(&tera_spec_tests::repo_root().join("sidecar/src/tera_sidecar/chain.py"));
    assert!(
        chain.contains("bt.SetWeights(") && chain.contains("subtensor.execute("),
        "the sidecar submits the weights with the intent of the SDK"
    );
});

spec_test!(s6_refuses_start_when_commit_reveal_disabled, {
    // Section 6.6: the network of a test refuses to start when the chain does not
    // commit the weights and reveal them later, and the local network does not.
    let sidecar = Arc::new(WeightSidecar::new("test").without_commit_reveal());
    let setter = weight_setter(&sidecar);
    let error = runtime()
        .block_on(setter.assert_ready())
        .expect_err("the validator refuses to start without the commit-reveal");
    assert_eq!(
        error,
        ReadyError::CommitRevealDisabled,
        "the refusal names the commit-reveal of the weights"
    );

    let sidecar = Arc::new(WeightSidecar::new("local").without_commit_reveal());
    let setter = weight_setter(&sidecar);
    assert!(
        runtime().block_on(setter.assert_ready()).is_ok(),
        "the local network starts without the commit-reveal of the weights"
    );

    let sidecar = Arc::new(WeightSidecar::new("test"));
    let setter = weight_setter(&sidecar);
    assert!(
        runtime().block_on(setter.assert_ready()).is_ok(),
        "the network of a test starts when the chain commits the weights"
    );
});

spec_test!(s6_version_key_is_scoring_version, {
    // Section 6.6 and the decision V-8: the weights carry the scoring version as their
    // version key, and the network of the sidecar is fixed when the sidecar starts.
    let sidecar = Arc::new(WeightSidecar::new("test"));
    let setter = weight_setter(&sidecar);
    let weights = BTreeMap::from([
        ("miner-hotkey-1".to_string(), 0.6),
        ("miner-hotkey-2".to_string(), 0.4),
    ]);
    let result = runtime().block_on(setter.submit(&weights));
    assert!(result.ok, "the chain took the weights of the round");

    let submissions = sidecar.submissions();
    assert_eq!(submissions.len(), 1, "the setter submits the weights once");
    let WeightCall::SetWeights { version_key, .. } = &submissions[0] else {
        panic!("the call of the setter is a submission");
    };
    assert_eq!(
        *version_key, SCORING_VERSION,
        "the weights carry the scoring version as their version key"
    );

    let commands =
        text_of(&tera_spec_tests::repo_root().join("sidecar/src/tera_sidecar/commands.py"));
    assert_eq!(
        commands.matches("self.network = network").count(),
        1,
        "the network of the sidecar is set once, when the sidecar starts"
    );
    assert!(
        commands.contains("\"network\": self.network"),
        "the ping of the sidecar answers the network it was started with"
    );
});

spec_test!(s6_copier_loses_when_rankings_shift, {
    // Section 11.1, the case S6-d: five honest validators and one copier that submits
    // the weights of the previous round. The champion changes with a probability of one
    // half in every round of twenty rounds, and the honest validators agree more than
    // the copier does.
    let (honest, copier, changes) = copier_simulation(1, 2);
    assert!(
        (4..=16).contains(&changes),
        "the champion changed in {changes} of the twenty rounds"
    );
    let gap = honest - copier;
    assert!(
        gap >= 0.15,
        "the honest validators agree {honest}, the copier agrees {copier}, the gap is {gap}"
    );
});

spec_test!(s6_static_ranking_copier_matches_honest_documented_limit, {
    // Section 11.1, the case S6-e: with a frozen ranking, copying the weights of the
    // previous round is as good as answering the round, and the difference of the
    // agreement stays inside the documented limit.
    let (honest, copier, changes) = copier_simulation(0, 2);
    assert_eq!(changes, 0, "the ranking never changed");
    let gap = (honest - copier).abs();
    assert!(
        gap <= 0.01,
        "the honest validators agree {honest}, the copier agrees {copier}, the gap is {gap}"
    );
});

spec_test!(s6_live_commit_reveal_flag_enabled, {
    // Section 11.1, the case S6-f: the flag of the chain is read on the live network.
    // The test needs a chain and a wallet, so it runs only with the feature `live`.
    if !cfg!(feature = "live") {
        return;
    }
    let netuid = std::env::var("PGFIN_NETUID").unwrap_or_else(|_| "1".to_string());
    let network = std::env::var("PGFIN_NETWORK").unwrap_or_else(|_| "test".to_string());
    let output = std::process::Command::new("btcli")
        .args([
            "query",
            "subnet-hyperparameters",
            "--netuid",
            &netuid,
            "-n",
            &network,
            "--json",
        ])
        .output()
        .expect("btcli reads the hyperparameters of the subnet");
    assert!(
        output.status.success(),
        "btcli read the hyperparameters of the subnet {netuid} on {network}"
    );
    let text = String::from_utf8_lossy(&output.stdout);
    let json: Value = serde_json::from_str(&text).expect("the answer of btcli is JSON");
    let flag = live_flag(&json, "commit_reveal_weights_enabled");
    assert_eq!(
        flag,
        Some(true),
        "the chain of the subnet {netuid} on {network} does not commit the weights: {text}"
    );
});

/// The value of a flag of the chain, wherever the answer of the chain carries it.
fn live_flag(value: &Value, name: &str) -> Option<bool> {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                if key == name {
                    return item.as_bool();
                }
                if let Some(flag) = live_flag(item, name) {
                    return Some(flag);
                }
            }
            None
        }
        Value::Array(items) => items.iter().find_map(|item| live_flag(item, name)),
        _ => None,
    }
}

spec_test!(s6_ema_keyed_by_hotkey_and_reset_on_uid_recycle, {
    // Section 7.6: the map is keyed by hotkey, so a new hotkey on a recycled UID starts at
    // zero, and a tier that was not evaluated keeps its weight.
    let eta = tera_scoring::constants::ETA;
    let previous = BTreeMap::from([
        ("hotkey-old".to_string(), 0.7),
        ("hotkey-idle".to_string(), 0.3),
    ]);
    let weights = BTreeMap::from([("hotkey-new".to_string(), 0.5)]);
    let touched = BTreeSet::from(["hotkey-new".to_string()]);

    let out = tera_scoring::ema_update(&previous, &weights, eta, &touched);
    assert!(
        (out["hotkey-new"] - eta * 0.5).abs() <= tolerance(),
        "the new hotkey on the recycled UID starts at zero and moves by ETA"
    );
    assert_eq!(out["hotkey-idle"], 0.3, "the idle tier is not decayed");
    assert_eq!(
        out["hotkey-old"], 0.7,
        "the weight of the hotkey of the recycled UID is not inherited"
    );
});

spec_test!(s6_empty_round_does_not_submit, {
    // Section 11.1, the case S6-h: a round without an eligible miner in any tier submits
    // nothing, so the chain never sees an empty weight vector.
    let sidecar = Arc::new(WeightSidecar::new("test"));
    let setter = weight_setter(&sidecar);

    let empty = runtime().block_on(setter.submit(&BTreeMap::new()));
    assert!(!empty.ok, "the round without an answer submits nothing");
    assert_eq!(
        empty.error_code.as_deref(),
        Some("EMPTY_WEIGHT_VECTOR"),
        "the round without an answer says why it submits nothing"
    );
    assert!(
        sidecar.submissions().is_empty(),
        "the chain never sees the weights of a round without an answer"
    );

    let unknown = BTreeMap::from([("hotkey-of-a-stranger".to_string(), 0.9)]);
    let unknown = runtime().block_on(setter.submit(&unknown));
    assert!(
        !unknown.ok,
        "a round whose miners are not in the metagraph submits nothing"
    );
    assert_eq!(
        unknown.error_code.as_deref(),
        Some("BELOW_MIN_ALLOWED_WEIGHTS"),
        "the round whose miners are not in the metagraph says why it submits nothing"
    );
    assert!(
        sidecar.submissions().is_empty(),
        "the chain never sees the weights of a round whose miners are not in the metagraph"
    );

    // The chain asks for no weight at all and the miners of the round are not in the
    // metagraph: the vector is empty, and an empty extrinsic is never submitted.
    let sidecar = Arc::new(WeightSidecar::new("test").with_min_allowed_weights(0));
    let setter = weight_setter(&sidecar);
    let unknown = BTreeMap::from([("hotkey-of-a-stranger".to_string(), 0.9)]);
    let unknown = runtime().block_on(setter.submit(&unknown));
    assert!(
        !unknown.ok,
        "a round whose miners are not in the metagraph submits nothing"
    );
    assert_eq!(
        unknown.error_code.as_deref(),
        Some("EMPTY_WEIGHT_VECTOR"),
        "the round whose miners are not in the metagraph says why it submits nothing"
    );
    assert!(
        sidecar.submissions().is_empty(),
        "the chain never sees the weights of a round whose miners are not in the metagraph"
    );

    // The chain asks for three weights and the round holds two, so the setter skips the
    // submission instead of sending an extrinsic that the chain would refuse.
    let sidecar = Arc::new(WeightSidecar::new("test").with_min_allowed_weights(3));
    let setter = weight_setter(&sidecar);
    let two = BTreeMap::from([
        ("miner-hotkey-1".to_string(), 0.6),
        ("miner-hotkey-2".to_string(), 0.4),
    ]);
    let result = runtime().block_on(setter.submit(&two));
    assert!(
        !result.ok,
        "a round below the minimum of the chain submits nothing"
    );
    assert_eq!(
        result.error_code.as_deref(),
        Some("BELOW_MIN_ALLOWED_WEIGHTS"),
        "the round below the minimum of the chain says why it submits nothing"
    );
    assert!(
        sidecar.submissions().is_empty(),
        "the chain never sees the weights of a round below its minimum"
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

// The parity of the executors (section 11): the same queries on the double and on the
// database of the container hold the same normalised results.

/// The schema of the parity, as the builder of the container and the double build it.
const PARITY_SCHEMA: [&str; 4] = [
    "CREATE TABLE parity_customer (c_custkey integer primary key, c_name text not null, c_regionkey integer not null)",
    "CREATE TABLE parity_orders (o_orderkey integer primary key, o_custkey integer not null, o_total numeric(12,2) not null, o_status text not null)",
    "INSERT INTO parity_customer (c_custkey, c_name, c_regionkey) VALUES (1, 'alpha', 10), (2, 'beta', 20), (3, 'gamma', 10)",
    "INSERT INTO parity_orders (o_orderkey, o_custkey, o_total, o_status) VALUES (100, 1, 25.5, 'shipped'), (200, 2, 40.0, 'open'), (300, 1, 12.25, 'shipped')",
];

/// The queries of the parity, with the columns of their results.
///
/// The queries stay in the subset that the double accepts, and they run on both databases
/// without a change.
const PARITY_CASES: &[(&str, &[ColumnSpec])] = &[
    (
        "select c_name, c_custkey from parity_customer where c_regionkey = 10 order by c_custkey",
        &[
            ColumnSpec {
                kind: ColumnKind::Text,
                round_digits: None,
            },
            ColumnSpec {
                kind: ColumnKind::Int,
                round_digits: None,
            },
        ],
    ),
    (
        "select o_status, sum(o_total) as total from parity_orders group by o_status order by o_status",
        &[
            ColumnSpec {
                kind: ColumnKind::Text,
                round_digits: None,
            },
            ColumnSpec {
                kind: ColumnKind::Numeric,
                round_digits: Some(2),
            },
        ],
    ),
    (
        "select o_orderkey, o_total, o_status from parity_orders where o_total >= 20 order by o_orderkey",
        &[
            ColumnSpec {
                kind: ColumnKind::Int,
                round_digits: None,
            },
            ColumnSpec {
                kind: ColumnKind::Numeric,
                round_digits: Some(2),
            },
            ColumnSpec {
                kind: ColumnKind::Text,
                round_digits: None,
            },
        ],
    ),
];

spec_test!(executor_parity, {
    // The gate of the container: the test runs only where a container can run.
    if !cfg!(feature = "integration")
        && std::env::var("PGFINOPS_REQUIRE_DOCKER").as_deref() != Ok("1")
    {
        return;
    }
    runtime().block_on(async {
        // The double, in the memory of the test.
        let connection = rusqlite::Connection::open_in_memory().expect("the database opens");
        connection
            .execute_batch(&PARITY_SCHEMA.join(";\n"))
            .expect("the double builds the schema");
        let double = SqliteExecutor::new(connection);

        // The container of PostgreSQL 16.
        let session = open_session(&sandbox_image(), READER_BUDGET_MS).await;
        let executor = session.executor();
        for statement in &PARITY_SCHEMA {
            executor
                .ddl(statement, "main")
                .await
                .expect("the builder builds the schema");
        }

        for (sql, columns) in PARITY_CASES {
            let left = double.rows(sql, "main").await.expect("the double answers");
            let right = executor
                .rows(sql, "main")
                .await
                .expect("the container answers");
            assert_eq!(
                left.len(),
                right.len(),
                "the query {sql} holds the same number of rows"
            );
            assert!(
                results_equal(&left, &right, columns, ResultOrder::Ordered),
                "the query {sql} holds the same results: {left:?} against {right:?}"
            );
        }
        session.close().await;
    });
});

// The evaluator of the validator (Dokumentasi.md section 8.4, CM-16).
//
// The tests of the evaluator run against a scripted sandbox, so that no container is
// needed: the rows of the anchor, the rows of a candidate, the plan of a set, and the
// failures of the sandbox are written by the test.

/// The task of the tests of the evaluator: the pagination task of Appendix A.5.
fn evaluator_task() -> TaskSpec {
    tera_tasks::spec::load_spec(
        &tera_spec_tests::repo_root()
            .join("crates/tera-tasks/specs/oss_django_orm_pagination.toml"),
    )
    .expect("the spec of the task")
}

/// One set of the parameters of the task.
fn evaluator_set(index: u32, tenant: i64) -> ParamSet {
    let mut values = BTreeMap::new();
    values.insert("tenant".to_string(), ParamValue::Integer(tenant));
    values.insert("offset".to_string(), ParamValue::Integer(50));
    ParamSet {
        set_index: index,
        values,
    }
}

/// The sets of a round: two public, four hidden, and four verify.
fn evaluator_sets() -> ParamSets {
    ParamSets::new(
        vec![evaluator_set(0, 100), evaluator_set(1, 101)],
        vec![
            evaluator_set(0, 200),
            evaluator_set(1, 201),
            evaluator_set(2, 202),
            evaluator_set(3, 203),
        ],
        vec![
            evaluator_set(4, 300),
            evaluator_set(5, 301),
            evaluator_set(6, 302),
            evaluator_set(7, 303),
        ],
    )
}

/// The sets of one round of the sampler: one public set and two hidden sets.
fn evaluator_round_sets(spec: &TaskSpec, seed: &[u8; 32]) -> ParamSets {
    let public = tera_tasks::sampler::sample_sets(spec, tera_tasks::prng::SeedTag::Public, seed, 0);
    let hidden = vec![
        tera_tasks::sampler::sample_sets(spec, tera_tasks::prng::SeedTag::Hidden, seed, 0),
        tera_tasks::sampler::sample_sets(spec, tera_tasks::prng::SeedTag::Hidden, seed, 1),
    ];
    ParamSets::new(vec![public], hidden, Vec::new())
}

/// The task of the test of the timeout: a light query of the dataset of the image.
fn evaluator_timeout_task() -> TaskSpec {
    let mut task = evaluator_task();
    task.query = "SELECT id, tenant_id, customer_id, amount FROM app_txn WHERE tenant_id = 101 ORDER BY id LIMIT 50".to_string();
    task.param_specs.clear();
    task.param_domains.clear();
    task.columns = vec![
        ColumnSpec {
            kind: ColumnKind::Int,
            round_digits: None,
        },
        ColumnSpec {
            kind: ColumnKind::Int,
            round_digits: None,
        },
        ColumnSpec {
            kind: ColumnKind::Int,
            round_digits: None,
        },
        ColumnSpec {
            kind: ColumnKind::Numeric,
            round_digits: Some(2),
        },
    ];
    task.min_result_rows = 1;
    task
}

/// The sets of the test of the timeout: one public set, two hidden sets, and one verify set.
fn evaluator_timeout_sets() -> ParamSets {
    ParamSets::new(
        vec![evaluator_set(0, 101)],
        vec![evaluator_set(0, 102), evaluator_set(1, 103)],
        vec![evaluator_set(4, 104)],
    )
}

/// The rows of the anchor of a task: one row of the four columns of the task.
fn evaluator_row() -> Vec<Row> {
    vec![vec![
        Some("1".to_string()),
        Some("2024-01-01 00:00:00+00".to_string()),
        Some("1.00".to_string()),
        Some("1".to_string()),
    ]]
}

/// The rows of a hidden set of the anchor: other rows than the rows of the public set.
fn evaluator_other_row() -> Vec<Row> {
    vec![vec![
        Some("2".to_string()),
        Some("2024-02-01 00:00:00+00".to_string()),
        Some("2.00".to_string()),
        Some("2".to_string()),
    ]]
}

/// A number of rows of the four columns of the task.
fn evaluator_rows(count: u32) -> Vec<Row> {
    (1..=count)
        .map(|number| {
            vec![
                Some(number.to_string()),
                Some("2024-01-01 00:00:00+00".to_string()),
                Some("1.00".to_string()),
                Some(number.to_string()),
            ]
        })
        .collect()
}

/// A statement that copies the rows of the task into a list of values.
///
/// The statement reads the table of the task, so that the guard accepts it as long as the
/// list of values holds at most twenty rows.
fn evaluator_values_statement(rows: usize) -> String {
    let values = (1..=rows)
        .map(|number| format!("({number}, '2024-01-01 00:00:00+00', 1.00, {number})"))
        .collect::<Vec<String>>()
        .join(", ");
    format!(
        "SELECT v.id, v.created_at, v.amount, v.customer_seq FROM (VALUES {values}) AS v(id, created_at, amount, customer_seq) WHERE v.id IN (SELECT id FROM app_txn)"
    )
}

/// The rows of the anchor, per database and per set.
fn evaluator_anchor_rows(sets: &ParamSets, rows: &[Row]) -> AnchorRows {
    let mut anchor = AnchorRows::new();
    for (tag, database, list) in [
        (SetTag::Public, "main", &sets.public),
        (SetTag::Hidden, "main", &sets.hidden),
        (SetTag::Hidden, "alt", &sets.hidden),
        (SetTag::Verify, "alt", &sets.verify),
    ] {
        for set in list {
            anchor.insert(database, tag, set, rows.to_owned());
        }
    }
    anchor
}

/// The measurement of the anchor: more buffers and a higher cost than a candidate.
fn evaluator_anchor() -> Measurement {
    Measurement {
        r: 10_000,
        c: 1_000.0,
        per_set: Vec::new(),
        plan_shape_hash: String::new(),
        new_index_bytes: 0,
        base_table_bytes: 0,
        index_ratio: 0.0,
        wall_ms: 0.0,
    }
}

/// The miner of the round.
fn evaluator_miner() -> MinerIdentity {
    MinerIdentity {
        uid: 1,
        hotkey: "hotkey".to_string(),
        coldkey: "coldkey".to_string(),
    }
}

/// One answer of a miner.
fn evaluator_solution(sql: &str) -> Solution {
    Solution {
        rewritten_sql: sql.to_string(),
        new_indexes: Vec::new(),
    }
}

/// A plan with a number of buffers and a cost.
fn evaluator_plan(buffers: u64, cost: f64) -> Value {
    serde_json::json!({
        "Node Type": "Index Scan",
        "Relation Name": "app_txn",
        "Shared Hit Blocks": buffers,
        "Shared Read Blocks": 0,
        "Temp Read Blocks": 0,
        "Temp Written Blocks": 0,
        "Total Cost": cost,
    })
}

/// The raw score of a candidate, as the scoring engine of section 6.1 computes it.
fn evaluator_score(
    task: &TaskSpec,
    anchor: &Measurement,
    measurement: &Measurement,
    node_count: Option<u32>,
) -> f64 {
    let l0 = tera_sql::check_query(&task.query, task, tera_sql::MAX_SQL_BYTES).node_count;
    tera_scoring::raw_score(
        true,
        anchor.r,
        measurement.r,
        anchor.c,
        measurement.c,
        measurement.index_ratio,
        l0,
        node_count.unwrap_or(l0),
    )
    .expect("the score of the candidate is computed")
}

/// The executor of the tests of the evaluator: the rows, the plans, and the error of a
/// script.
struct ScriptedExecutor {
    /// The rows of every statement, by the text of the statement.
    rows: Mutex<BTreeMap<String, Vec<Row>>>,
    /// The plan of every statement, by the text of the statement.
    plans: Mutex<BTreeMap<String, Value>>,
    /// The error every statement fails with.
    error: Mutex<Option<ExecError>>,
    /// The statements that ran.
    calls: Mutex<Vec<String>>,
}

impl ScriptedExecutor {
    /// The executor of the tests.
    fn new() -> Self {
        Self {
            rows: Mutex::new(BTreeMap::new()),
            plans: Mutex::new(BTreeMap::new()),
            error: Mutex::new(None),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// The rows of one statement.
    fn script_rows(&self, sql: &str, rows: Vec<Row>) {
        self.rows
            .lock()
            .expect("the lock of the rows is not poisoned")
            .insert(sql.to_string(), rows);
    }

    /// The plan of one statement.
    fn script_plan(&self, sql: &str, plan: Value) {
        self.plans
            .lock()
            .expect("the lock of the plans is not poisoned")
            .insert(sql.to_string(), plan);
    }

    /// The error every statement fails with.
    fn fail_with(&self, error: ExecError) {
        *self
            .error
            .lock()
            .expect("the lock of the error is not poisoned") = Some(error);
    }

    /// The statements answer again after a failure.
    fn clear_failure(&self) {
        *self
            .error
            .lock()
            .expect("the lock of the error is not poisoned") = None;
    }

    /// The statements that ran.
    fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .expect("the lock of the calls is not poisoned")
            .clone()
    }
}

#[async_trait]
impl Executor for ScriptedExecutor {
    async fn rows(&self, sql: &str, _database: &str) -> Result<Vec<Row>, ExecError> {
        self.calls
            .lock()
            .expect("the lock of the calls is not poisoned")
            .push(sql.to_string());
        let error = self.error.lock().expect("the lock is not poisoned").clone();
        if let Some(error) = error {
            return Err(error);
        }
        Ok(self
            .rows
            .lock()
            .expect("the lock of the rows is not poisoned")
            .get(sql)
            .cloned()
            .unwrap_or_default())
    }

    async fn explain(&self, sql: &str, _database: &str) -> Result<Value, ExecError> {
        self.calls
            .lock()
            .expect("the lock of the calls is not poisoned")
            .push(sql.to_string());
        let error = self.error.lock().expect("the lock is not poisoned").clone();
        if let Some(error) = error {
            return Err(error);
        }
        Ok(self
            .plans
            .lock()
            .expect("the lock of the plans is not poisoned")
            .get(sql)
            .cloned()
            .unwrap_or_else(|| evaluator_plan(1_000, 100.0)))
    }

    async fn ddl(&self, sql: &str, _database: &str) -> Result<(), ExecError> {
        self.calls
            .lock()
            .expect("the lock of the calls is not poisoned")
            .push(sql.to_string());
        Ok(())
    }
}

/// The sandbox of the tests of the evaluator: it opens a container that runs the scripted
/// executor.
struct ScriptedSandbox {
    /// The executor of the sessions.
    executor: Arc<ScriptedExecutor>,
    /// The number of the opens that fail before one succeeds.
    failures: AtomicUsize,
    /// The number of the opens.
    opens: AtomicUsize,
    /// The size of the indexes and of the tables.
    sizes: (u64, u64),
}

impl ScriptedSandbox {
    /// The sandbox of the tests.
    fn new(executor: Arc<ScriptedExecutor>) -> Self {
        Self {
            executor,
            failures: AtomicUsize::new(0),
            opens: AtomicUsize::new(0),
            sizes: (0, 1_000),
        }
    }

    /// The number of the opens that fail.
    fn fail_opens(&self, count: usize) {
        self.failures.store(count, Ordering::SeqCst);
    }

    /// The number of the opens.
    fn opens(&self) -> usize {
        self.opens.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Sandbox for ScriptedSandbox {
    async fn open(&self, _task: &TaskSpec) -> Result<Box<dyn SandboxSession>, SandboxFailure> {
        let number = self.opens.fetch_add(1, Ordering::SeqCst);
        if number < self.failures.load(Ordering::SeqCst) {
            return Err(SandboxFailure::Sandbox(
                "the daemon of the container is not there".to_string(),
            ));
        }
        Ok(Box::new(ScriptedSession {
            executor: Arc::clone(&self.executor),
            sizes: self.sizes,
        }))
    }
}

/// The session of the scripted sandbox.
struct ScriptedSession {
    /// The executor of the session.
    executor: Arc<ScriptedExecutor>,
    /// The size of the indexes and of the tables.
    sizes: (u64, u64),
}

#[async_trait]
impl SandboxSession for ScriptedSession {
    fn executor(&self) -> &dyn Executor {
        &*self.executor
    }

    fn container(&self) -> &'static str {
        "scripted"
    }

    async fn relation_sizes(
        &mut self,
        _indexes: &[String],
        _tables: &[String],
    ) -> Result<(u64, u64), ExecError> {
        Ok(self.sizes)
    }

    async fn close(self: Box<Self>) {}
}

/// The sandbox of the tests of the evaluator and its executor.
fn evaluator_sandbox() -> (Arc<ScriptedSandbox>, Arc<ScriptedExecutor>) {
    let executor = Arc::new(ScriptedExecutor::new());
    (
        Arc::new(ScriptedSandbox::new(Arc::clone(&executor))),
        executor,
    )
}

/// The rows of the anchor and the plans of every set of the round.
fn evaluator_script(executor: &ScriptedExecutor, task: &TaskSpec, sets: &ParamSets, rows: &[Row]) {
    for list in [&sets.public, &sets.hidden, &sets.verify] {
        for set in list {
            let sql = render_for_set(&task.query, task, set).expect("the statement renders");
            executor.script_rows(&sql, rows.to_owned());
            executor.script_plan(&sql, evaluator_plan(1_000, 100.0));
        }
    }
}
