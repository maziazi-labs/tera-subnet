//! The tests of the maintainability gate of a candidate statement
//! (Dokumentasi.md section 9.3).
//!
//! The gate counts on the parse tree of `pg_query`: the size of the tree, the depth of the
//! subqueries, the number of the CTEs, the number of the joins, a CTE that is never referenced,
//! and two output columns of the outermost select list that carry the same name.

use std::collections::BTreeSet;

use tera_core::error::RejectReason;
use tera_core::types::{ColumnSpec, ParamDomain, TaskSpec, Tier};
use tera_core::wire::{ParamSpec, ResultOrder};
use tera_sql::check_query;
use tera_sql::gate::{MAX_CTE_COUNT, MAX_JOIN_COUNT, MAX_SUBQUERY_DEPTH, gate};

fn task() -> TaskSpec {
    TaskSpec {
        task_id: "gate".to_string(),
        tier: Tier::Analytical,
        dataset_id: "gate".to_string(),
        ddl: vec!["CREATE TABLE t (id int, x int)".to_string()],
        query: "SELECT id FROM t".to_string(),
        param_specs: Vec::<ParamSpec>::new(),
        param_domains: Vec::<ParamDomain>::new(),
        result_order: ResultOrder::Any,
        columns: Vec::<ColumnSpec>::new(),
        min_result_rows: 0,
        statement_timeout_ms: 5000,
        allowed_functions: BTreeSet::new(),
    }
}

/// The corpus of the guard, which holds the case of the gate.
fn corpus() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/sql_attack_corpus.json"
    );
    let text = std::fs::read_to_string(path).expect("the corpus of the guard is readable");
    serde_json::from_str(&text).expect("the corpus of the guard is JSON")
}

#[test]
fn the_gate_accepts_a_small_statement() {
    let result = gate("SELECT id FROM t", 16);
    assert!(result.ok, "the gate accepts a small statement");
    assert_eq!(
        result.reason, None,
        "an accepted statement carries no reason"
    );
    assert_eq!(
        result.detail, None,
        "an accepted statement carries no detail"
    );
    assert!(
        result.node_count > 0,
        "the gate counts the nodes of the tree"
    );
}

#[test]
fn the_gate_reads_the_same_node_count_as_the_guard() {
    let statement = "SELECT count(*) FROM t WHERE id > 1";
    let gated = gate(statement, 64);
    let guarded = check_query(statement, &task(), tera_sql::MAX_SQL_BYTES);
    assert_eq!(
        gated.node_count, guarded.node_count,
        "the gate and the guard count the nodes of the same tree"
    );
}

#[test]
fn the_gate_rejects_a_statement_with_too_many_nodes() {
    let result = gate("SELECT count(*) FROM t WHERE id > 1", 1);
    assert!(
        !result.ok,
        "the gate refuses a statement that holds too many nodes"
    );
    assert!(
        result.node_count > 6,
        "the statement holds {} nodes and the limit of one unit of L0 is 6",
        result.node_count
    );
    assert_eq!(
        result.reason,
        Some(RejectReason::MaintainabilityFail),
        "the reason of the gate is the maintainability failure"
    );
    let detail = result.detail.expect("a refused statement carries a detail");
    assert!(
        detail.contains("nodes"),
        "the detail names the nodes: {detail}"
    );
}

#[test]
fn the_gate_counts_every_comma_joined_relation_as_one_join() {
    let result = gate("SELECT 1 FROM a, b, c", 64);
    assert!(result.ok, "the gate accepts three relations");
    assert_eq!(result.join_count, 3, "three relations are three joins");
}

#[test]
fn the_gate_counts_a_join_expression_as_one_join() {
    let result = gate("SELECT 1 FROM a JOIN b ON a.id = b.id", 64);
    assert!(result.ok, "the gate accepts one join");
    assert_eq!(result.join_count, 1, "a join expression is one join");
}

#[test]
fn the_gate_rejects_the_thirteen_relations_of_the_corpus() {
    let cases = corpus()["query_cases"]
        .as_array()
        .expect("the corpus holds its cases")
        .clone();
    let case = cases
        .iter()
        .find(|case| case["stage"].as_str() == Some("gate"))
        .expect("the corpus holds a case of the gate");
    let sql = case["sql"].as_str().expect("the case holds its statement");
    let result = gate(sql, 4096);
    assert!(
        !result.ok,
        "the gate refuses the statement of the corpus: {sql}"
    );
    assert_eq!(
        result.reason,
        Some(RejectReason::MaintainabilityFail),
        "the reason of the corpus case is the maintainability failure"
    );
    assert_eq!(
        case["reason"].as_str(),
        Some(RejectReason::MaintainabilityFail.as_str()),
        "the reason of the corpus case is the reason of the gate"
    );
    assert_eq!(
        result.join_count, 13,
        "thirteen comma-joined relations are thirteen joins"
    );
    assert!(
        result.join_count > MAX_JOIN_COUNT,
        "thirteen joins are more than the limit of {MAX_JOIN_COUNT}"
    );
}

#[test]
fn the_gate_measures_the_depth_of_the_nested_subqueries() {
    let result = gate("SELECT (SELECT (SELECT 1))", 64);
    assert!(result.ok, "the gate accepts three levels of subqueries");
    assert_eq!(
        result.max_subquery_depth, 2,
        "two nested subqueries are two levels"
    );
}

#[test]
fn the_gate_rejects_a_statement_with_seven_levels_of_subqueries() {
    let result = gate(
        "SELECT (SELECT (SELECT (SELECT (SELECT (SELECT (SELECT (SELECT 1)))))))",
        4096,
    );
    assert!(
        !result.ok,
        "the gate refuses a statement that nests its subqueries too deep"
    );
    assert_eq!(
        result.max_subquery_depth, 7,
        "seven nested subqueries are seven levels"
    );
    assert!(
        result.max_subquery_depth > MAX_SUBQUERY_DEPTH,
        "seven levels are more than the limit of {MAX_SUBQUERY_DEPTH}"
    );
}

#[test]
fn the_gate_counts_the_ctes_of_a_statement() {
    let result = gate(
        "WITH a AS (SELECT 1), b AS (SELECT 2) SELECT * FROM a, b",
        64,
    );
    assert!(result.ok, "the gate accepts two CTEs");
    assert_eq!(result.cte_count, 2, "the statement holds two CTEs");
}

#[test]
fn the_gate_rejects_more_than_eight_ctes() {
    let ctes: Vec<String> = (0..=MAX_CTE_COUNT)
        .map(|index| format!("c{index} AS (SELECT {index})"))
        .collect();
    let from: Vec<String> = (0..=MAX_CTE_COUNT)
        .map(|index| format!("c{index}"))
        .collect();
    let sql = format!("WITH {} SELECT * FROM {}", ctes.join(", "), from.join(", "));
    let result = gate(&sql, 4096);
    assert!(!result.ok, "the gate refuses nine CTEs");
    assert_eq!(
        result.cte_count, 9,
        "the statement holds nine CTEs, one more than the limit of {MAX_CTE_COUNT}"
    );
}

#[test]
fn the_gate_rejects_a_cte_that_is_never_referenced() {
    let result = gate("WITH c AS (SELECT 1) SELECT id FROM t", 64);
    assert!(
        !result.ok,
        "the gate refuses a CTE that is defined and never referenced"
    );
    let detail = result.detail.expect("a refused statement carries a detail");
    assert!(detail.contains('c'), "the detail names the CTE: {detail}");
}

#[test]
fn the_gate_rejects_two_output_columns_with_the_same_name() {
    let result = gate("SELECT id, id FROM t", 64);
    assert!(
        !result.ok,
        "the gate refuses two output columns that carry the same name"
    );
    let detail = result.detail.expect("a refused statement carries a detail");
    assert!(
        detail.contains("id"),
        "the detail names the column: {detail}"
    );
}

#[test]
fn the_gate_rejects_two_unnamed_output_columns() {
    let result = gate("SELECT 1, 2 FROM t", 64);
    assert!(
        !result.ok,
        "PostgreSQL names both output columns ?column?, and the gate refuses them"
    );
}

#[test]
fn the_gate_accepts_output_columns_with_different_names() {
    let result = gate("SELECT id AS a, x AS b FROM t", 64);
    assert!(
        result.ok,
        "the gate accepts two output columns with different names"
    );
}

#[test]
fn the_gate_accepts_a_star_in_the_output_list() {
    let result = gate("SELECT t.* FROM t", 64);
    assert!(
        result.ok,
        "the gate accepts a star, whose columns the tree does not name"
    );
}

#[test]
fn the_gate_refuses_a_statement_that_does_not_parse() {
    let result = gate("SELECT FROM", 64);
    assert!(
        !result.ok,
        "the gate refuses a statement that does not parse"
    );
    assert_eq!(
        result.reason,
        Some(RejectReason::MaintainabilityFail),
        "every refusal of the gate carries the reason of the gate"
    );
    let detail = result.detail.expect("a refused statement carries a detail");
    assert!(
        detail.contains("does not parse"),
        "the detail says that the statement does not parse: {detail}"
    );
}
