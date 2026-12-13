//! The index rules of the guard of the SQL and the coverage of the corpus
//! (Dokumentasi.md sections 6.3 and 11.4).
//!
//! The tests of this file are no longer pending: the guard is built by CM-12. The scenarios of
//! the corpus itself are the cases S5-a, S5-a2, and S5-b of section 11.1, so this file holds the
//! two rules of section 11.4 that no case of section 11.1 covers: the matrix of the index rules,
//! and the coverage of the corpus.
//!
//! The cases are read from `tests/golden/sql_attack_corpus.json` and never written as literals
//! in the tests: the file holds the frozen corpus of the attacks and of the benign queries.

use std::collections::{BTreeMap, BTreeSet};

use tera_core::wire::{Ident, IndexColumn, IndexMethod, IndexSpec, NullsOrder, Opclass, SortOrder};
use tera_spec_tests::spec_test;

spec_test!(the_rule_matrix_covers_the_method_and_the_opclass, {
    let tables: BTreeSet<String> = ["t".to_string()].into_iter().collect();

    // The verdict of the guard for one index: the method, the operator class, the expression of
    // the key, the type of its column, and the clauses the method does not take.
    let verdict = |method: IndexMethod,
                   opclass: &str,
                   expr: &str,
                   types: &[(&str, &str)],
                   include: &[&str],
                   order: SortOrder,
                   nulls: Option<NullsOrder>|
     -> bool {
        let mut column_types = BTreeMap::new();
        for (name, kind) in types {
            column_types.insert((*name).to_string(), (*kind).to_string());
            column_types.insert(format!("t.{name}"), (*kind).to_string());
        }
        let spec = IndexSpec {
            name: Ident::new("px_1").expect("the name of the index"),
            table: Ident::new("t").expect("the name of the table"),
            method,
            columns: vec![IndexColumn {
                expr: expr.to_string(),
                opclass: Opclass::new(opclass).expect("the operator class"),
                order,
                nulls,
            }],
            include: include
                .iter()
                .map(|name| Ident::new(*name).expect("the name of the column"))
                .collect(),
            r#where: None,
        };
        tera_sql::check_index(&spec, &column_types, &tables, &[]).ok
    };

    let scalar = [
        ("int", "int"),
        ("numeric", "numeric"),
        ("float", "float8"),
        ("text", "text"),
        ("varchar", "varchar"),
        ("char", "bpchar"),
        ("uuid", "uuid"),
        ("date", "date"),
        ("timestamp", "timestamp"),
        ("timestamptz", "timestamptz"),
        ("bool", "bool"),
    ];

    // btree takes the scalar types with no operator class.
    for (name, kind) in scalar {
        assert!(
            verdict(
                IndexMethod::Btree,
                "default",
                name,
                &[(name, kind)],
                &[],
                SortOrder::Asc,
                None
            ),
            "btree takes a {name} column"
        );
    }
    // btree takes text_pattern_ops on a text column only.
    assert!(
        verdict(
            IndexMethod::Btree,
            "text_pattern_ops",
            "text",
            &[("text", "text")],
            &[],
            SortOrder::Asc,
            None
        ),
        "btree takes text_pattern_ops on text"
    );
    assert!(
        !verdict(
            IndexMethod::Btree,
            "text_pattern_ops",
            "int",
            &[("int", "int")],
            &[],
            SortOrder::Asc,
            None
        ),
        "btree takes no text_pattern_ops on an integer"
    );
    assert!(
        !verdict(
            IndexMethod::Btree,
            "default",
            "payload",
            &[("payload", "jsonb")],
            &[],
            SortOrder::Asc,
            None
        ),
        "btree takes no jsonb column"
    );

    // gin takes jsonb with jsonb_ops or jsonb_path_ops, and text with gin_trgm_ops.
    for opclass in ["jsonb_ops", "jsonb_path_ops"] {
        assert!(
            verdict(
                IndexMethod::Gin,
                opclass,
                "payload",
                &[("payload", "jsonb")],
                &[],
                SortOrder::Asc,
                None
            ),
            "gin takes a jsonb column with {opclass}"
        );
    }
    assert!(
        verdict(
            IndexMethod::Gin,
            "gin_trgm_ops",
            "text",
            &[("text", "text")],
            &[],
            SortOrder::Asc,
            None
        ),
        "gin takes a text column with gin_trgm_ops"
    );
    assert!(
        !verdict(
            IndexMethod::Gin,
            "default",
            "payload",
            &[("payload", "jsonb")],
            &[],
            SortOrder::Asc,
            None
        ),
        "gin takes no operator class"
    );
    assert!(
        !verdict(
            IndexMethod::Gin,
            "jsonb_ops",
            "amount",
            &[("amount", "int")],
            &[],
            SortOrder::Asc,
            None
        ),
        "gin takes no integer column"
    );

    // brin takes the narrow types with no operator class.
    for (name, kind) in [
        ("int", "int"),
        ("numeric", "numeric"),
        ("date", "date"),
        ("timestamp", "timestamp"),
        ("timestamptz", "timestamptz"),
    ] {
        assert!(
            verdict(
                IndexMethod::Brin,
                "default",
                name,
                &[(name, kind)],
                &[],
                SortOrder::Asc,
                None
            ),
            "brin takes a {name} column"
        );
    }
    assert!(
        !verdict(
            IndexMethod::Brin,
            "default",
            "text",
            &[("text", "text")],
            &[],
            SortOrder::Asc,
            None
        ),
        "brin takes no text column"
    );

    // gist and hash are always refused.
    for method in [IndexMethod::Gist, IndexMethod::Hash] {
        assert!(
            !verdict(
                method,
                "default",
                "int",
                &[("int", "int")],
                &[],
                SortOrder::Asc,
                None
            ),
            "the method {method:?} is always refused"
        );
    }

    // gin and brin take no include, no order, and no nulls order.
    for method in [IndexMethod::Gin, IndexMethod::Brin] {
        assert!(
            !verdict(
                method,
                "default",
                "int",
                &[("int", "int")],
                &["id"],
                SortOrder::Asc,
                None
            ),
            "the method {method:?} takes no include column"
        );
        assert!(
            !verdict(
                method,
                "default",
                "int",
                &[("int", "int")],
                &[],
                SortOrder::Desc,
                None
            ),
            "the method {method:?} takes no order"
        );
        assert!(
            !verdict(
                method,
                "default",
                "int",
                &[("int", "int")],
                &[],
                SortOrder::Asc,
                Some(NullsOrder::First)
            ),
            "the method {method:?} takes no nulls order"
        );
    }

    // btree takes an include column, an order, and a nulls order.
    assert!(
        verdict(
            IndexMethod::Btree,
            "default",
            "int",
            &[("int", "int")],
            &["id"],
            SortOrder::Desc,
            Some(NullsOrder::Last)
        ),
        "btree takes an include column, an order, and a nulls order"
    );

    // The key expression takes a plain column, lower() on a text column, and date_trunc() on a
    // timestamp column.
    assert!(
        verdict(
            IndexMethod::Btree,
            "default",
            "lower(text)",
            &[("text", "text")],
            &[],
            SortOrder::Asc,
            None
        ),
        "the key takes lower() on a text column"
    );
    assert!(
        !verdict(
            IndexMethod::Btree,
            "default",
            "lower(amount)",
            &[("amount", "int")],
            &[],
            SortOrder::Asc,
            None
        ),
        "the key takes no lower() on an integer column"
    );
    assert!(
        verdict(
            IndexMethod::Btree,
            "default",
            "date_trunc('day', created_at)",
            &[("created_at", "timestamp")],
            &[],
            SortOrder::Asc,
            None
        ),
        "the key takes date_trunc() on a timestamp column"
    );
    assert!(
        !verdict(
            IndexMethod::Btree,
            "default",
            "date_trunc('day', created_at)",
            &[("created_at", "timestamptz")],
            &[],
            SortOrder::Asc,
            None
        ),
        "the key takes no date_trunc() on a timestamptz column"
    );
    assert!(
        !verdict(
            IndexMethod::Btree,
            "default",
            "upper(text)",
            &[("text", "text")],
            &[],
            SortOrder::Asc,
            None
        ),
        "the key takes no upper()"
    );
    assert!(
        !verdict(
            IndexMethod::Btree,
            "default",
            "pg_sleep(1)",
            &[("int", "int")],
            &[],
            SortOrder::Asc,
            None
        ),
        "the key takes no function"
    );
});

spec_test!(the_corpus_covers_every_rule_of_the_guard, {
    let corpus = tera_spec_tests::corpus::corpus();
    let cases = corpus["query_cases"].as_array().expect("query_cases");
    let mut reasons: BTreeSet<String> = BTreeSet::new();
    for case in cases {
        if case["expect"].as_str() != Some("reject") {
            continue;
        }
        let reason = case["reason"].as_str().expect("the case has a reason");
        reasons.insert(reason.to_string());
    }
    for expected in [
        "SQL_PARSE_ERROR",
        "SQL_MULTI_STATEMENT",
        "SQL_NOT_ALLOWED",
        "SQL_FORBIDDEN_FUNCTION",
        "PARAM_SIGNATURE_MISMATCH",
        "SQL_TOO_LARGE",
    ] {
        assert!(
            reasons.contains(expected),
            "the corpus holds a case for the reason {expected}"
        );
    }
    // The functions the corpus allows are the functions of the guard.
    let mut allowed: Vec<String> = tera_sql::BASE_FUNCTIONS
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    allowed.sort_unstable();
    let mut corpus_functions: Vec<String> = tera_spec_tests::corpus::allowed_functions()
        .into_iter()
        .collect();
    corpus_functions.sort_unstable();
    assert_eq!(
        corpus_functions, allowed,
        "the corpus allows the functions of the guard"
    );
});
