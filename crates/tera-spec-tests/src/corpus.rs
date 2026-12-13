//! The helpers of the SQL corpus for the spec tests (Dokumentasi.md sections 6.3 and 9.4).
//!
//! The corpus of `tests/golden/sql_attack_corpus.json` is the frozen list of the attacks and of
//! the benign queries. The guard of section 6.3 decides on a task, so the helpers here build the
//! task of the corpus: its schema holds every table of the corpus, its parameters are the ones
//! the task queries use, and its functions are the ones the corpus allows.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use tera_core::types::{ColumnSpec, DomainKind, ParamDomain, TaskSpec, Tier};
use tera_core::wire::{
    Ident, IndexColumn, IndexMethod, IndexSpec, NullsOrder, Opclass, ParamSpec, PgType,
    ResultOrder, SortOrder,
};
use tera_sql::types::{Literal, ParamSet};

/// The columns of the table `t` of the corpus, with the type the index rules read.
const COLUMNS_OF_T: [(&str, &str); 8] = [
    ("a", "int"),
    ("b", "int"),
    ("c", "int"),
    ("d", "int"),
    ("e", "int"),
    ("n", "text"),
    ("p", "jsonb"),
    ("created_at", "timestamptz"),
];

/// The corpus of the guard.
#[must_use]
pub fn corpus() -> Value {
    crate::golden("sql_attack_corpus.json")
}

/// The tables the corpus allows.
#[must_use]
pub fn allowed_tables() -> BTreeSet<String> {
    corpus()["allowed_tables"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|name| name.as_str())
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The functions the corpus allows.
#[must_use]
pub fn allowed_functions() -> BTreeSet<String> {
    corpus()["allowed_functions"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|name| name.as_str())
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The task the corpus is checked against.
///
/// The schema holds every table the corpus allows, so that the guard accepts the benign
/// queries, and the three parameters the task queries of Appendix A use.
#[must_use]
pub fn corpus_task() -> TaskSpec {
    let mut ddl = Vec::new();
    for table in allowed_tables() {
        ddl.push(ddl_of(&table));
    }
    let param_specs: Vec<ParamSpec> = ["p1", "p2", "p3"]
        .iter()
        .map(|name| ParamSpec {
            name: ident(name),
            pg_type: PgType::Int4,
        })
        .collect();
    let param_domains = param_specs
        .iter()
        .map(|spec| ParamDomain {
            name: spec.name.as_str().to_string(),
            kind: DomainKind::IntRange,
            spec: toml::Table::new(),
        })
        .collect();
    TaskSpec {
        task_id: "corpus".to_string(),
        tier: Tier::Analytical,
        dataset_id: "corpus".to_string(),
        ddl,
        query: "SELECT id FROM t".to_string(),
        param_specs,
        param_domains,
        result_order: ResultOrder::Any,
        columns: Vec::<ColumnSpec>::new(),
        min_result_rows: 0,
        statement_timeout_ms: 5000,
        allowed_functions: allowed_functions(),
    }
}

/// The DDL of one table of the corpus.
fn ddl_of(table: &str) -> String {
    if table == "t" {
        let columns: Vec<String> = COLUMNS_OF_T
            .iter()
            .map(|(name, kind)| format!("{name} {kind}"))
            .collect();
        return format!("CREATE TABLE t (id int, {})", columns.join(", "));
    }
    format!("CREATE TABLE {table} (id int)")
}

/// The name of a column of the corpus, as the index rules read it.
#[must_use]
pub fn column_types(overrides: &Value) -> BTreeMap<String, String> {
    let mut types = BTreeMap::new();
    for (name, kind) in COLUMNS_OF_T {
        types.insert(name.to_string(), kind.to_string());
        types.insert(format!("t.{name}"), kind.to_string());
    }
    if let Some(list) = overrides.as_object() {
        for (name, kind) in list {
            let Some(kind) = kind.as_str() else {
                continue;
            };
            types.insert(name.clone(), kind.to_string());
        }
    }
    types
}

/// The index of a corpus case, as the guard reads it.
#[must_use]
pub fn index_spec(case: &Value) -> IndexSpec {
    let spec = &case["spec"];
    let table = spec["table"].as_str().expect("the index has a table");
    let method = match spec["method"].as_str().expect("the index has a method") {
        "gin" => IndexMethod::Gin,
        "brin" => IndexMethod::Brin,
        "gist" => IndexMethod::Gist,
        "hash" => IndexMethod::Hash,
        _ => IndexMethod::Btree,
    };
    let columns = spec["columns"]
        .as_array()
        .expect("the index has columns")
        .iter()
        .map(|column| IndexColumn {
            expr: column["expr"]
                .as_str()
                .expect("the column has an expression")
                .to_string(),
            opclass: opclass(column["opclass"].as_str()),
            order: match column["order"].as_str() {
                Some("desc") => SortOrder::Desc,
                _ => SortOrder::Asc,
            },
            nulls: match column["nulls"].as_str() {
                Some("first") => Some(NullsOrder::First),
                Some("last") => Some(NullsOrder::Last),
                _ => None,
            },
        })
        .collect();
    let include = spec["include"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|name| name.as_str())
                .map(ident)
                .collect()
        })
        .unwrap_or_default();
    IndexSpec {
        name: ident("px_1"),
        table: ident(table),
        method,
        columns,
        include,
        r#where: spec["where"].as_str().map(ToString::to_string),
    }
}

/// The operator class of a column of an index.
fn opclass(value: Option<&str>) -> Opclass {
    match value {
        Some(name) => Opclass::new(name).unwrap_or_else(|_| {
            Opclass::new(tera_core::wire::DEFAULT_OPCLASS).expect("the default operator class")
        }),
        None => Opclass::new(tera_core::wire::DEFAULT_OPCLASS).expect("the default operator class"),
    }
}

/// The public parameter sets of a corpus case.
#[must_use]
pub fn public_params(case: &Value) -> Vec<ParamSet> {
    let Some(list) = case["public_params"].as_array() else {
        return Vec::new();
    };
    list.iter().map(param_set).collect()
}

/// One set of public parameter values.
fn param_set(value: &Value) -> ParamSet {
    let mut values = BTreeMap::new();
    let Some(fields) = value.as_object() else {
        return ParamSet::new();
    };
    for (name, value) in fields {
        let literal = match value {
            Value::Number(number) => match number.as_i64() {
                Some(value) => Literal::Integer(value),
                None => Literal::Float(number.to_string()),
            },
            Value::String(text) => Literal::Text(text.clone()),
            Value::Bool(flag) => Literal::Boolean(*flag),
            _ => Literal::Null,
        };
        values.insert(name.clone(), literal);
    }
    ParamSet { values }
}

/// The identifier of a name of the corpus.
fn ident(name: &str) -> Ident {
    Ident::new(name).unwrap_or_else(|_| Ident::new("px_1").expect("the fallback identifier"))
}
