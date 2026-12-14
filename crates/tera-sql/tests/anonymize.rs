//! The tests of the anonymizer of the SQL (Dokumentasi.md sections 6.4 and 9.1).
//!
//! The cases are read from `tests/golden/anonymizer_cases.json`, so that the frozen cases and
//! the strings that must not survive the anonymisation stay in one place.

use tera_core::wire::{Ident, IndexColumn, IndexMethod, IndexSpec, Opclass, SortOrder};
use tera_sql::anonymize::{
    AnonError, TokenMap, anonymize, deanonymize_index, deanonymize_sql, split_statements,
};
use tera_sql::canonical_hash;

/// The salt of the tests.
const SALT: &[u8] = b"the-salt-of-the-tests-of-the-anonymizer";

/// The cases of the anonymizer.
fn cases() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/anonymizer_cases.json"
    );
    let text = std::fs::read_to_string(path).expect("the cases of the anonymizer are readable");
    serde_json::from_str(&text).expect("the cases of the anonymizer are JSON")
}

/// The cases of the anonymizer, as a list.
fn case_list() -> Vec<serde_json::Value> {
    cases()["cases"]
        .as_array()
        .expect("the cases of the anonymizer are a list")
        .clone()
}

/// The SQL of one case.
fn sql_of(case: &serde_json::Value) -> String {
    case["sql"]
        .as_str()
        .expect("the case holds a SQL")
        .to_string()
}

#[test]
fn the_anonymizer_hides_the_names_and_the_literals_of_every_case() {
    for case in case_list() {
        let name = case["name"].as_str().expect("the case holds a name");
        let sql = sql_of(&case);
        let bundle = anonymize(&[], &sql, SALT).expect("the statement anonymises");
        let mut text = bundle.query.clone();
        for statement in &bundle.ddl {
            text.push(' ');
            text.push_str(statement);
        }
        let hidden = text.to_lowercase();
        for forbidden in case["must_not_contain"].as_array().expect("a list") {
            let forbidden = forbidden.as_str().expect("a text");
            assert!(
                !hidden.contains(&forbidden.to_lowercase()),
                "the anonymised statement of the case {name} still holds {forbidden}: {text}"
            );
        }
    }
}

#[test]
fn the_anonymizer_masks_the_keys_of_the_json_operators() {
    let sql =
        "SELECT payload->>'email', payload->'profile'->>'ssn' FROM accounts WHERE payload ? 'beta'";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    for forbidden in ["email", "ssn", "profile", "beta"] {
        assert!(
            !bundle.query.to_lowercase().contains(forbidden),
            "the anonymised statement still holds {forbidden}: {}",
            bundle.query
        );
    }
    assert!(
        bundle.query.contains('$'),
        "the keys of the JSON operators become parameters: {}",
        bundle.query
    );
}

#[test]
fn the_round_trip_keeps_the_canonical_hash() {
    for case in case_list() {
        let name = case["name"].as_str().expect("the case holds a name");
        let sql = sql_of(&case);
        let bundle = anonymize(&[], &sql, SALT).expect("the statement anonymises");
        let restored =
            deanonymize_sql(&bundle.query, &bundle.mapping).expect("the statement restores");
        assert_eq!(
            canonical_hash(&restored).expect("the restored statement hashes"),
            canonical_hash(&sql).expect("the original statement hashes"),
            "the round trip of the case {name} keeps the canonical hash"
        );
    }
}

#[test]
fn the_anonymizer_is_deterministic_for_one_salt() {
    let sql = "SELECT id, name FROM users WHERE id = 42 AND name LIKE 'a%'";
    let first = anonymize(&[], sql, SALT).expect("the statement anonymises");
    let second = anonymize(&[], sql, SALT).expect("the statement anonymises");
    assert_eq!(first.query, second.query, "one salt gives one statement");
    assert_eq!(first.mapping, second.mapping, "one salt gives one map");
}

#[test]
fn another_salt_gives_another_token() {
    let sql = "SELECT id FROM users";
    let first = anonymize(&[], sql, SALT).expect("the statement anonymises");
    let second = anonymize(&[], sql, b"another-salt").expect("the statement anonymises");
    assert_ne!(first.query, second.query, "two salts give two statements");
}

#[test]
fn the_tokens_of_one_class_never_collide() {
    let sql = "SELECT a.id, b.id FROM alpha a JOIN beta b ON a.id = b.id";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    let tokens: Vec<&String> = bundle.mapping.tables.values().collect();
    let mut unique = tokens.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), tokens.len(), "two tables never share a token");
}

#[test]
fn the_anonymizer_keeps_the_limit_and_the_interval() {
    let sql = "SELECT id FROM events LIMIT 100";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    assert!(
        bundle.query.contains("LIMIT 100"),
        "the limit stays as it is written: {}",
        bundle.query
    );
    let sql = "SELECT ts FROM events WHERE ts > now() - INTERVAL '7 days'";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    assert!(
        bundle.query.contains("'7 days'"),
        "the interval keeps its value: {}",
        bundle.query
    );
    assert!(
        !bundle.query.contains('$'),
        "the interval is not a parameter: {}",
        bundle.query
    );
    let restored = deanonymize_sql(&bundle.query, &bundle.mapping).expect("the statement restores");
    assert_eq!(
        canonical_hash(&restored).expect("the restored statement hashes"),
        canonical_hash(sql).expect("the original statement hashes"),
        "the round trip of the interval keeps the canonical hash"
    );
}

#[test]
fn the_anonymizer_refuses_a_statement_that_does_not_parse() {
    let error = anonymize(&[], "SELECT FROM", SALT).expect_err("the statement does not parse");
    assert_eq!(error.code(), "ANON_PARSE_ERROR");
    assert!(matches!(error, AnonError::Parse(_)));
}

#[test]
fn the_anonymizer_refuses_a_statement_that_calls_a_function_of_the_ddl() {
    let ddl =
        vec!["CREATE FUNCTION secret() RETURNS int AS $$ SELECT 1 $$ LANGUAGE sql".to_string()];
    let error =
        anonymize(&ddl, "SELECT secret()", SALT).expect_err("the statement calls a function");
    assert_eq!(error.code(), "ANON_UDF_UNSUPPORTED");
    assert!(matches!(error, AnonError::UdfUnsupported(_)));
}

#[test]
fn the_map_survives_a_round_trip_through_json() {
    let sql = "SELECT id FROM users WHERE name = 'alice'";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    let json = bundle.mapping.to_json();
    let map = TokenMap::from_json(&json).expect("the map reads back");
    assert_eq!(map, bundle.mapping, "the map survives the JSON");
    let restored = deanonymize_sql(&bundle.query, &map).expect("the statement restores");
    assert_eq!(
        canonical_hash(&restored).expect("the restored statement hashes"),
        canonical_hash(sql).expect("the original statement hashes"),
        "the map of the JSON restores the statement"
    );
}

#[test]
fn the_deanonymizer_writes_the_index_with_concurrently() {
    let sql = "SELECT id FROM users WHERE name = 'alice'";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    let table = bundle.mapping.tables["users"].clone();
    let column = bundle.mapping.columns["name"].clone();
    let spec = IndexSpec {
        name: Ident::new("px_1").expect("the name is plain"),
        table: Ident::new(table.as_str()).expect("the token is plain"),
        method: IndexMethod::Btree,
        columns: vec![IndexColumn {
            expr: column.clone(),
            opclass: Opclass::new("default").expect("the operator class is plain"),
            order: SortOrder::default(),
            nulls: None,
        }],
        include: Vec::new(),
        r#where: None,
    };
    let ddl = deanonymize_index(&spec, &bundle.mapping).expect("the index restores");
    assert!(
        ddl.starts_with("CREATE INDEX CONCURRENTLY"),
        "the index is written with CONCURRENTLY: {ddl}"
    );
    assert!(
        ddl.contains("users"),
        "the index names the table of the customer: {ddl}"
    );
    assert!(
        ddl.contains("name"),
        "the index names the column of the customer: {ddl}"
    );
}

#[test]
fn the_splitter_splits_the_statements_of_a_text() {
    let statements = split_statements("SELECT 1; SELECT 2;\n-- a comment\n");
    assert_eq!(statements.len(), 2, "the text holds two statements");
    assert_eq!(statements[0], "SELECT 1", "the first statement is whole");
}

#[test]
fn the_parameters_of_a_run_hold_one_number_each() {
    let ddl = vec!["CREATE INDEX ix ON t (id) WHERE id > 5".to_string()];
    let sql = "SELECT id FROM t WHERE name LIKE $1";
    let bundle = anonymize(&ddl, sql, SALT).expect("the workload anonymises");
    let names: Vec<&str> = bundle
        .param_specs
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        names.len(),
        "every parameter of the run holds its own number: {names:?}"
    );
    let restored = deanonymize_sql(&bundle.query, &bundle.mapping).expect("the query restores");
    assert_eq!(
        restored, sql,
        "the parameter of the customer keeps its number"
    );
}

#[test]
fn the_round_trip_keeps_the_canonical_hash_with_a_ddl() {
    let ddl = vec![
        "CREATE TABLE t (id bigint, name text)".to_string(),
        "CREATE INDEX ix ON t (id) WHERE id > 5".to_string(),
    ];
    let sql = "SELECT id FROM t WHERE name LIKE $1";
    let bundle = anonymize(&ddl, sql, SALT).expect("the workload anonymises");
    let restored = deanonymize_sql(&bundle.query, &bundle.mapping).expect("the query restores");
    assert_eq!(
        canonical_hash(&restored).expect("the restored statement hashes"),
        canonical_hash(sql).expect("the original statement hashes"),
        "the round trip of a workload with a DDL keeps the canonical hash"
    );
}
