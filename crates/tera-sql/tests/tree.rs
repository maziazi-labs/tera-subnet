//! The tests of the traversal of the tree of a statement (Dokumentasi.md section 6.3).
//!
//! The traversal reaches every node of the tree of a statement, so the guard sees every
//! function and every placeholder of a statement, and the renderer writes every value of a
//! parameter into the tree.

use std::collections::BTreeSet;

use tera_core::types::{ColumnSpec, ParamDomain, TaskSpec, Tier};
use tera_core::wire::{Ident, ParamSpec, PgType, ResultOrder};
use tera_sql::types::Literal;
use tera_sql::{ParamSet, check_query, render_with_params};

fn spec(name: &str, kind: PgType) -> ParamSpec {
    ParamSpec {
        name: Ident::new(name).expect("the name of the parameter"),
        pg_type: kind,
    }
}

fn task() -> TaskSpec {
    TaskSpec {
        task_id: "tree".to_string(),
        tier: Tier::Analytical,
        dataset_id: "tree".to_string(),
        ddl: vec!["CREATE TABLE t (id int, x int)".to_string()],
        query: "SELECT id FROM t".to_string(),
        param_specs: vec![spec("p1", PgType::Int4)],
        param_domains: Vec::<ParamDomain>::new(),
        result_order: ResultOrder::Any,
        columns: Vec::<ColumnSpec>::new(),
        min_result_rows: 0,
        statement_timeout_ms: 5000,
        allowed_functions: BTreeSet::new(),
    }
}

#[test]
fn the_guard_sees_every_function() {
    let statements = [
        "SELECT count(pg_sleep(1)) OVER () FROM t",
        "SELECT CASE pg_sleep(1) WHEN 1 THEN 2 END FROM t",
        "SELECT sum(x) FILTER (WHERE pg_sleep(1) > 0) FROM t",
        "SELECT ARRAY[pg_sleep(1)] FROM t",
        "SELECT nullif(pg_sleep(1), 0) FROM t",
        "SELECT id FROM t LIMIT pg_sleep(1)",
        "SELECT count(*) OVER (ORDER BY pg_sleep(1)) FROM t",
        "SELECT (pg_sleep(1)).f FROM t",
        "SELECT substring(x from pg_sleep(1)) FROM t",
        "SELECT id FROM t WHERE id = ANY (SELECT id FROM t WHERE x = pg_sleep(1))",
        "WITH c AS (SELECT pg_sleep(1) AS v) SELECT v FROM c",
        "SELECT a FROM t WHERE b = pg_sleep(1) AND c = 2 OR d = 3",
    ];
    let task = task();
    let mut accepted = Vec::new();
    for statement in statements {
        let result = check_query(statement, &task, tera_sql::MAX_SQL_BYTES);
        if result.ok {
            accepted.push(statement.to_string());
        }
    }
    assert!(
        accepted.is_empty(),
        "the statements with a forbidden function that the guard accepted:\n{}",
        accepted.join("\n")
    );
}

#[test]
fn the_guard_sees_every_parameter() {
    let statements = [
        "SELECT id FROM t LIMIT $9",
        "SELECT CASE $9 WHEN 1 THEN 2 END FROM t",
        "SELECT ARRAY[$9] FROM t",
        "SELECT id FROM t OFFSET $9",
        "WITH c AS (SELECT $9 AS v) SELECT v FROM c",
        "SELECT a FROM t WHERE b = $9 AND c = 2 OR d = 3",
    ];
    let task = task();
    let mut accepted = Vec::new();
    for statement in statements {
        let result = check_query(statement, &task, tera_sql::MAX_SQL_BYTES);
        if result.ok {
            accepted.push(statement.to_string());
        }
    }
    assert!(
        accepted.is_empty(),
        "the statements with a parameter out of range that the guard accepted:\n{}",
        accepted.join("\n")
    );
}

#[test]
fn no_placeholder_survives() {
    let statements = [
        "SELECT CASE WHEN a > $1 THEN 1 ELSE 0 END FROM t",
        "SELECT CASE $1 WHEN 1 THEN 2 ELSE 3 END FROM t",
        "SELECT COALESCE($1, 0) FROM t",
        "SELECT NULLIF($1, 0) FROM t",
        "SELECT GREATEST($1, 0) FROM t",
        "SELECT LEAST($1, 0) FROM t",
        "SELECT ARRAY[$1, 2] FROM t",
        "SELECT ROW($1, 2) FROM t",
        "SELECT $1::int FROM t",
        "SELECT CAST($1 AS int) FROM t",
        "SELECT a FROM t WHERE b = $1 ORDER BY $1",
        "SELECT a FROM t LIMIT $1",
        "SELECT abs($1) FROM t",
        "SELECT count(*) FROM t GROUP BY a HAVING count(*) > $1",
        "SELECT a FROM t WHERE id IN (SELECT id FROM u WHERE x = $1)",
        "WITH c AS (SELECT $1 AS v) SELECT v FROM c",
        "SELECT a FROM t JOIN u ON t.id = u.id AND u.x = $1",
        "SELECT a FROM t WHERE $1 IS TRUE",
        "SELECT a FROM t WHERE b IS NOT DISTINCT FROM $1",
        "SELECT ($1)::text[] [1]",
        "SELECT unnest($1::int[])",
        "SELECT row_number() OVER (ORDER BY $1) FROM t",
        "SELECT sum(a) FILTER (WHERE b > $1) FROM t",
        "SELECT a FROM t WHERE b IN ($1)",
        "SELECT a FROM t WHERE b BETWEEN $1 AND $2",
        "SELECT f(x => $1) FROM t",
        "SELECT a FROM t GROUP BY GROUPING SETS (($1))",
        "SELECT a FROM t WHERE b = $1 AND c = $2 OR d = $3",
        "SELECT coalesce(sum($1), 0) FROM t",
        "SELECT json_build_object('a', $1) FROM t",
        "SELECT a FROM t WHERE b = $1 ORDER BY a LIMIT $2 OFFSET $3",
        "SELECT (SELECT $1) FROM t",
        "SELECT a FROM t WHERE EXTRACT(YEAR FROM ts) = $1",
        "SELECT a FROM t WHERE b = ANY($1::int[])",
        "SELECT a FROM t WHERE b = ALL($1::int[])",
        "SELECT a FROM t WHERE b = $1::text",
        "SELECT * FROM t WHERE a IN (VALUES ($1), ($2))",
        "SELECT a COLLATE \"C\" FROM t WHERE b = $1",
        "SELECT trim(both ' ' from $1) FROM t",
        "SELECT a FROM t WHERE b = $1 INTERSECT SELECT c FROM u WHERE d = $2",
        "SELECT a FROM t WHERE (b, c) = ($1, $2)",
        "SELECT a FROM t WHERE b = $1 OR (c = $2 AND d = $3)",
    ];
    let specs = [
        spec("p1", PgType::Int8),
        spec("p2", PgType::Int8),
        spec("p3", PgType::Int8),
    ];
    let params = ParamSet::new()
        .with("p1", Literal::Integer(7))
        .with("p2", Literal::Integer(8))
        .with("p3", Literal::Integer(9));
    let mut failures = Vec::new();
    for statement in statements {
        match render_with_params(statement, &params, &specs) {
            Ok(text) => {
                if text.contains("$1") || text.contains("$2") || text.contains("$3") {
                    failures.push(format!("{statement} => {text}"));
                }
            }
            Err(error) => failures.push(format!("{statement} => error {error:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "the placeholders that remain:\n{}",
        failures.join("\n")
    );
}
