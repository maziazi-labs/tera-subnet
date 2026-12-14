//! The `lint-sql` subcommand: the guard and the gate on the statements of a customer.
//!
//! Specification: Dokumentasi.md section 6.3 and section 9.3. Work lane: lane:sql. Built by CM-17.

use std::collections::BTreeSet;
use std::process::ExitCode;

use tera_core::types::{ParamDomain, TaskSpec, Tier};
use tera_core::wire::{Ident, ParamSpec, PgType, ResultOrder};
use tera_sql::anonymize::split_statements;
use tera_sql::gate::gate;
use tera_sql::guard::{MAX_SQL_BYTES, check_query};

use crate::options::{self, Options};

/// The `L0` of the gate when the statement is measured against itself.
///
/// The `L0` of a task is the number of nodes of the anchor query of the task, and a task is
/// not known outside a task, so the linter measures the size of the statement against the
/// statement itself. The other rules of the gate stay the rules of section 9.3.
const SELF_L0: u32 = 1_000_000;

/// Run the subcommand.
pub fn run(args: &[String]) -> ExitCode {
    if options::wants_help(args) {
        print_help();
        return ExitCode::SUCCESS;
    }
    let options = Options::parse(args);
    if let Some(unknown) = options.unknown(&[]) {
        eprintln!("tera-finops lint-sql: unknown option --{unknown}");
        return ExitCode::from(2);
    }
    let paths = options.positional();
    if paths.is_empty() {
        eprintln!("tera-finops lint-sql: the paths of the statements are needed");
        print_help();
        return ExitCode::from(2);
    }
    let mut refused = false;
    for path in paths {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("tera-finops lint-sql: the file {path} is not readable: {error}");
                refused = true;
                continue;
            }
        };
        for statement in split_statements(&text) {
            refused |= !lint(path, &statement);
        }
    }
    if refused {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Lint one statement, and say whether it passed.
fn lint(path: &str, statement: &str) -> bool {
    let guard = check_query(statement, &task(statement), MAX_SQL_BYTES);
    if !guard.ok {
        println!(
            "{path}: the guard refused the statement: {}",
            guard.detail.unwrap_or_else(|| guard
                .reason
                .map_or("no reason".to_string(), |r| r.to_string()))
        );
        return false;
    }
    let first = gate(statement, SELF_L0);
    let l0 = first.node_count.max(1);
    let result = gate(statement, l0);
    if !result.ok {
        println!(
            "{path}: the gate refused the statement: {}",
            result.detail.unwrap_or_else(|| "no detail".to_string())
        );
        return false;
    }
    println!(
        "{path}: the statement passes the guard and the gate ({} nodes, {} subqueries deep, {} CTEs, {} joins)",
        result.node_count, result.max_subquery_depth, result.cte_count, result.join_count
    );
    true
}

/// The task of the linter.
///
/// The task carries the statement itself, so that the tables of the statement are the tables
/// of the task, and one parameter per placeholder, so that the placeholders of the statement
/// are the parameters of the task.
fn task(statement: &str) -> TaskSpec {
    let count = placeholders(statement);
    TaskSpec {
        task_id: "lint".to_string(),
        tier: Tier::Analytical,
        dataset_id: "lint".to_string(),
        ddl: Vec::new(),
        query: statement.to_string(),
        param_specs: (1..=count)
            .map(|number| ParamSpec {
                name: Ident::new(format!("p{number}")).expect("the name of a parameter is plain"),
                pg_type: PgType::Text,
            })
            .collect(),
        param_domains: Vec::<ParamDomain>::new(),
        result_order: ResultOrder::Any,
        columns: Vec::new(),
        min_result_rows: 0,
        statement_timeout_ms: 5000,
        allowed_functions: BTreeSet::new(),
    }
}

/// The number of the placeholders of a statement.
fn placeholders(statement: &str) -> usize {
    let mut largest = 0_usize;
    let bytes: Vec<char> = statement.chars().collect();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == '$' {
            let mut number = String::new();
            let mut next = index + 1;
            while next < bytes.len() && bytes[next].is_ascii_digit() {
                number.push(bytes[next]);
                next += 1;
            }
            if let Ok(value) = number.parse::<usize>() {
                largest = largest.max(value);
            }
            index = next;
            continue;
        }
        index += 1;
    }
    largest
}

/// The help of the subcommand.
fn print_help() {
    println!("tera-finops lint-sql: the guard and the gate on the statements of a customer.");
    println!();
    println!("Usage:");
    println!("  tera-finops lint-sql <PATH>...");
    println!();
    println!("Every file holds one statement or more. The command writes one line per statement,");
    println!("and it fails when the guard or the gate refuses one of them.");
    println!();
    println!("The size of a statement is measured against the statement itself, because the L0 of");
    println!("a task is the number of nodes of the anchor query of the task.");
}
