//! The renderer of the statements and of the indexes (Dokumentasi.md section 6.3).
//!
//! The renderer writes the values of the parameters into the parse tree, so that the text of the
//! statement never carries a value that the miner wrote, and it writes the DDL of an index with
//! the name the validator assigns.

use std::collections::{BTreeMap, BTreeSet};

use tera_core::wire::{Ident, IndexColumn, IndexMethod, IndexSpec, Opclass, ParamSpec, PgType};
use tera_sql::types::Literal;
use tera_sql::{ParamSet, RenderError, render_index_ddl, render_with_params};

/// The parameter of the tests.
fn spec(name: &str, kind: PgType) -> ParamSpec {
    ParamSpec {
        name: Ident::new(name).expect("the name of the parameter"),
        pg_type: kind,
    }
}

#[test]
fn a_value_replaces_its_placeholder() {
    let specs = [spec("amount", PgType::Int8)];
    let params = ParamSet::new().with("amount", Literal::Integer(42));
    let rendered = render_with_params("SELECT id FROM t WHERE amount > $1", &params, &specs)
        .expect("the statement renders");
    assert!(
        rendered.contains("42"),
        "the value is in the text: {rendered}"
    );
    assert!(
        !rendered.contains("$1"),
        "the placeholder is gone: {rendered}"
    );
}

#[test]
fn a_text_value_is_quoted() {
    let specs = [spec("name", PgType::Text)];
    let params = ParamSet::new().with("name", Literal::Text("o'brien".to_string()));
    let rendered = render_with_params("SELECT id FROM t WHERE label = $1", &params, &specs)
        .expect("the statement renders");
    assert!(
        rendered.contains("'o''brien'"),
        "the value is quoted: {rendered}"
    );
    assert!(
        !rendered.contains("$1"),
        "the placeholder is gone: {rendered}"
    );
}

#[test]
fn a_null_value_renders_as_null() {
    let specs = [spec("name", PgType::Text)];
    let params = ParamSet::new().with("name", Literal::Null);
    let rendered = render_with_params("SELECT id FROM t WHERE label = $1", &params, &specs)
        .expect("the statement renders");
    assert!(rendered.contains("NULL"), "the value is null: {rendered}");
}

#[test]
fn a_placeholder_without_a_value_is_an_error() {
    let specs = [spec("amount", PgType::Int8)];
    let params = ParamSet::new();
    let outcome = render_with_params("SELECT id FROM t WHERE amount > $1", &params, &specs);
    assert_eq!(outcome, Err(RenderError::MissingValue(1)));
}

#[test]
fn a_statement_that_does_not_parse_is_an_error() {
    let specs = [spec("amount", PgType::Int8)];
    let params = ParamSet::new().with("amount", Literal::Integer(1));
    let outcome = render_with_params("SELECT FROM WHERE", &params, &specs);
    assert!(matches!(outcome, Err(RenderError::Parse(_))));
}

#[test]
fn the_ddl_of_an_index_carries_the_assigned_name() {
    let spec = IndexSpec {
        name: Ident::new("px_1").expect("the name of the index"),
        table: Ident::new("t").expect("the name of the table"),
        method: IndexMethod::Btree,
        columns: vec![IndexColumn {
            expr: "created_at".to_string(),
            opclass: Opclass::new(tera_core::wire::DEFAULT_OPCLASS).expect("the operator class"),
            order: tera_core::wire::SortOrder::Desc,
            nulls: Some(tera_core::wire::NullsOrder::Last),
        }],
        include: vec![Ident::new("id").expect("the name of the column")],
        r#where: Some("amount > 0".to_string()),
    };
    let ddl = render_index_ddl(&spec, "px_1");
    assert!(ddl.starts_with("CREATE INDEX CONCURRENTLY px_1 ON t USING btree "));
    assert!(
        ddl.contains("\"created_at\" DESC NULLS LAST"),
        "the key: {ddl}"
    );
    assert!(
        ddl.contains("INCLUDE (\"id\")"),
        "the include is quoted: {ddl}"
    );
    assert!(ddl.ends_with("WHERE amount > 0"), "the predicate: {ddl}");
}

/// The index of a candidate whose key and predicate carry a second statement.
fn hostile_spec() -> IndexSpec {
    IndexSpec {
        name: Ident::new("px_1").expect("the name of the index"),
        table: Ident::new("t").expect("the name of the table"),
        method: IndexMethod::Btree,
        columns: vec![IndexColumn {
            expr: "id; DROP TABLE t".to_string(),
            opclass: Opclass::new(tera_core::wire::DEFAULT_OPCLASS).expect("the operator class"),
            order: tera_core::wire::SortOrder::Asc,
            nulls: None,
        }],
        include: Vec::new(),
        r#where: Some("amount > 0; DROP TABLE t".to_string()),
    }
}

#[test]
fn a_key_with_a_second_statement_is_refused() {
    let types = BTreeMap::from([("id".to_string(), "int".to_string())]);
    let tables = BTreeSet::from(["t".to_string()]);
    let result = tera_sql::check_index(&hostile_spec(), &types, &tables, &[]);
    assert!(!result.ok, "the key with a second statement is refused");
}

#[test]
fn a_predicate_with_a_second_statement_is_refused() {
    let types = BTreeMap::from([("id".to_string(), "int".to_string())]);
    let tables = BTreeSet::from(["t".to_string()]);
    let mut spec = hostile_spec();
    spec.columns[0].expr = "id".to_string();
    let result = tera_sql::check_index(&spec, &types, &tables, &[]);
    assert!(
        !result.ok,
        "the predicate with a second statement is refused"
    );
}

#[test]
fn the_ddl_of_an_index_holds_one_statement() {
    let ddl = render_index_ddl(&hostile_spec(), "px_1");
    let parsed = pg_query::parse(&ddl, 0).expect("the DDL of the index parses");
    assert_eq!(
        parsed.protobuf.stmts.len(),
        1,
        "the DDL of the index holds one statement: {ddl}"
    );
}

#[test]
fn the_ddl_of_an_index_holds_no_text_of_the_miner() {
    let ddl = render_index_ddl(&hostile_spec(), "px_1");
    assert!(
        !ddl.contains("DROP TABLE"),
        "the DDL holds no text of the miner: {ddl}"
    );
}

#[test]
fn the_name_of_a_column_of_a_key_is_quoted() {
    let mut spec = hostile_spec();
    spec.columns[0].expr = "lower(\"a); DROP TABLE t; --\")".to_string();
    spec.r#where = None;
    let ddl = render_index_ddl(&spec, "px_1");
    let parsed = pg_query::parse(&ddl, 0).expect("the DDL of the index parses");
    assert_eq!(
        parsed.protobuf.stmts.len(),
        1,
        "the DDL of the index holds one statement: {ddl}"
    );
}

#[test]
fn a_placeholder_inside_a_case_is_replaced() {
    let specs = [spec("amount", PgType::Int8)];
    let params = ParamSet::new().with("amount", Literal::Integer(7));
    let rendered = render_with_params(
        "SELECT CASE WHEN amount > $1 THEN 1 ELSE 0 END FROM t",
        &params,
        &specs,
    )
    .expect("the statement renders");
    assert!(
        !rendered.contains("$1"),
        "the placeholder is gone: {rendered}"
    );
    assert!(
        rendered.contains('7'),
        "the value is in the text: {rendered}"
    );
}
