//! The local check of a candidate (Dokumentasi.md section 6.8).
//!
//! A 1 GB VM has no room for a local PostgreSQL, so the loop of the `llm_loop` strategy
//! checks a candidate with the shared guard of `tera-sql` and with the rules of the indexes.
//! The detail of the refusal is the feedback of the next iteration: the model repairs its
//! own answer without a database.

use std::collections::BTreeSet;

use serde_json::Value;
use tera_core::types::{TaskSpec, Tier};
use tera_core::wire::{OptimizeRequest, Solution};
use tera_sql::{GuardResult, Literal, ParamSet, check_indexes, check_query};

/// The task of the request, as the guard reads it.
///
/// The request carries the schema, the anchor, and the parameters of the round, which is
/// what the guard needs. The columns and the domains of the task are not part of the wire
/// of the request, and the guard does not read them.
fn task_of(request: &OptimizeRequest) -> TaskSpec {
    TaskSpec {
        task_id: request.task_id.clone(),
        tier: Tier::Analytical,
        dataset_id: request.dataset_id.clone(),
        ddl: request.ddl.clone(),
        query: request.baseline.rewritten_sql.clone(),
        param_specs: request.param_specs.clone(),
        param_domains: Vec::new(),
        result_order: request.result_order,
        columns: Vec::new(),
        min_result_rows: 0,
        statement_timeout_ms: request.limits.statement_timeout_ms,
        allowed_functions: BTreeSet::new(),
    }
}

/// The parameter sets of the request, as the rules of the indexes read them.
fn param_sets(request: &OptimizeRequest) -> Vec<ParamSet> {
    request
        .public_params
        .iter()
        .map(|values| {
            let mut set = ParamSet::new();
            for (name, value) in values {
                set.values.insert(name.clone(), literal_of(value));
            }
            set
        })
        .collect()
}

/// The value of one parameter, as the rules of the indexes read it.
fn literal_of(value: &Value) -> Literal {
    match value {
        Value::Bool(flag) => Literal::Boolean(*flag),
        Value::Number(number) => match number.as_i64() {
            Some(number) => Literal::Integer(number),
            None => Literal::Float(number.to_string()),
        },
        Value::String(text) => Literal::Text(text.clone()),
        _ => Literal::Null,
    }
}

/// Check a candidate against the local guard and the rules of the indexes.
///
/// # Errors
///
/// Returns the detail of the first refusal: the statement the guard refuses, or the index the
/// rules of the indexes refuse.
pub fn check(request: &OptimizeRequest, candidate: &Solution) -> Result<(), String> {
    let task = task_of(request);
    let limit = request.limits.max_sql_bytes as usize;
    let statement = check_query(&candidate.rewritten_sql, &task, limit);
    if !statement.ok {
        return Err(detail_of(&statement));
    }
    let anchor = check_query(&request.baseline.rewritten_sql, &task, limit);
    let mut tables = statement.tables.clone();
    tables.extend(anchor.tables);
    let params = param_sets(request);
    for result in check_indexes(&candidate.new_indexes, &tables, &params, &task) {
        if !result.ok {
            return Err(detail_of(&result));
        }
    }
    Ok(())
}

/// The detail of a refusal, in words the model can read.
fn detail_of(result: &GuardResult) -> String {
    let reason = result.reason.map_or_else(
        || "the candidate is refused".to_string(),
        |reason| reason.to_string(),
    );
    match &result.detail {
        Some(detail) => format!("{reason}: {detail}"),
        None => reason,
    }
}
