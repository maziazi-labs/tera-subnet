//! Wire types of the miner protocol (Dokumentasi.md section 5.3).

use serde_json::{Map, Value, json};
use tera_core::wire::{
    ErrorEnvelope, Ident, IndexColumn, IndexMethod, IndexSpec, Limits, MAX_PUBLIC_PARAM_SETS,
    MAX_REWRITTEN_SQL_CHARS, NullsOrder, Opclass, OptimizeRequest, OptimizeResponse, ParamSpec,
    PgType, ResultOrder, SCHEMA_VERSION, SchemaVersion, Solution, SortOrder,
};

fn example_request() -> Value {
    json!({
        "schema_version": "1",
        "request_id": "0c0b0a3e-0000-4000-8000-000000000000",
        "task_id": "tpch_q18_large_volume",
        "round_id": 1042,
        "deadline_unix_ms": 1_797_000_000_000_u64,
        "dataset_id": "ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch@sha256:ab12",
        "ddl": ["CREATE TABLE lineitem (l_orderkey bigint, PRIMARY KEY (l_orderkey));"],
        "param_specs": [
            { "name": "qty", "pg_type": "numeric" },
            { "name": "since", "pg_type": "date" }
        ],
        "public_params": [
            { "qty": 280, "since": "1992-06-01" },
            { "qty": 255, "since": "1993-02-10" }
        ],
        "result_order": "ordered",
        "baseline": { "rewritten_sql": "SELECT 1", "new_indexes": [] },
        "champion": null,
        "champion_buffers": null,
        "limits": { "max_new_indexes": 3, "max_sql_bytes": 32768, "statement_timeout_ms": 5000 }
    })
}

fn example_response() -> Value {
    json!({
        "schema_version": "1",
        "request_id": "0c0b0a3e-0000-4000-8000-000000000000",
        "task_id": "tpch_q18_large_volume",
        "round_id": 1042,
        "solution": {
            "rewritten_sql": "SELECT 1",
            "new_indexes": [
                {
                    "name": "ix_1",
                    "table": "orders",
                    "method": "btree",
                    "columns": [{ "expr": "o_orderdate" }],
                    "include": ["o_custkey", "o_totalprice"],
                    "where": null
                }
            ]
        },
        "notes": "covering index"
    })
}

#[test]
fn the_example_request_deserialises() {
    let request: OptimizeRequest = serde_json::from_value(example_request()).expect("request");
    assert_eq!(request.schema_version.as_str(), "1");
    assert_eq!(request.task_id, "tpch_q18_large_volume");
    assert_eq!(request.round_id, 1042);
    assert_eq!(request.deadline_unix_ms, 1_797_000_000_000);
    assert_eq!(
        request.request_id.to_string(),
        "0c0b0a3e-0000-4000-8000-000000000000"
    );
}

#[test]
fn the_example_request_carries_the_parameters() {
    let request: OptimizeRequest = serde_json::from_value(example_request()).expect("request");
    assert_eq!(request.ddl.len(), 1);
    assert_eq!(request.param_specs.len(), 2);
    assert_eq!(request.param_specs[0].name.as_str(), "qty");
    assert_eq!(request.param_specs[0].pg_type, PgType::Numeric);
    assert_eq!(request.param_specs[1].pg_type, PgType::Date);
    assert_eq!(request.public_params.len(), 2);
    assert_eq!(request.public_params[0]["qty"], json!(280));
    assert_eq!(request.result_order, ResultOrder::Ordered);
}

#[test]
fn the_example_request_carries_the_anchor_and_the_limits() {
    let request: OptimizeRequest = serde_json::from_value(example_request()).expect("request");
    assert_eq!(request.baseline.rewritten_sql, "SELECT 1");
    assert_eq!(request.baseline.new_indexes.len(), 0);
    assert!(request.champion.is_none());
    assert!(request.champion_buffers.is_none());
    assert!(request.baseline_plan.is_none());
    assert_eq!(request.limits.max_new_indexes, 3);
    assert_eq!(request.limits.max_sql_bytes, 32768);
    assert_eq!(request.limits.statement_timeout_ms, 5000);
}

#[test]
fn the_example_response_deserialises() {
    let response: OptimizeResponse = serde_json::from_value(example_response()).expect("response");
    assert_eq!(response.schema_version.as_str(), "1");
    assert_eq!(response.solution.new_indexes.len(), 1);
    let index = &response.solution.new_indexes[0];
    assert_eq!(index.name.as_str(), "ix_1");
    assert_eq!(index.table.as_str(), "orders");
    assert_eq!(index.method, IndexMethod::Btree);
    assert_eq!(index.columns.len(), 1);
    assert_eq!(index.columns[0].expr, "o_orderdate");
    assert_eq!(index.columns[0].opclass.as_str(), "default");
    assert_eq!(index.columns[0].order, SortOrder::Asc);
    assert_eq!(index.columns[0].nulls, None);
    assert_eq!(index.include.len(), 2);
    assert_eq!(index.where_clause(), None);
    assert_eq!(response.notes.as_deref(), Some("covering index"));
}

#[test]
fn the_response_serialises_back_to_the_same_shape() {
    let response: OptimizeResponse = serde_json::from_value(example_response()).expect("response");
    let value = serde_json::to_value(&response).expect("serialise");
    assert_eq!(value, example_response());
}

#[test]
fn an_unknown_field_is_rejected() {
    let mut value = example_request();
    value["extra"] = json!(1);
    let error = serde_json::from_value::<OptimizeRequest>(value).expect_err("unknown field");
    assert!(
        error.to_string().contains("extra"),
        "the error names the field: {error}"
    );
}

#[test]
fn an_unknown_index_method_is_rejected() {
    let mut value = example_response();
    value["solution"]["new_indexes"][0]["method"] = json!("hash_table");
    assert!(serde_json::from_value::<OptimizeResponse>(value).is_err());
}

#[test]
fn the_where_clause_uses_the_reserved_key() {
    let mut value = example_response();
    value["solution"]["new_indexes"][0]["where"] = json!("o_totalprice > 0");
    let response: OptimizeResponse = serde_json::from_value(value).expect("response");
    let index = &response.solution.new_indexes[0];
    assert_eq!(index.where_clause(), Some("o_totalprice > 0"));
    let back = serde_json::to_value(&response).expect("serialise");
    assert_eq!(
        back["solution"]["new_indexes"][0]["where"],
        json!("o_totalprice > 0")
    );
}

#[test]
fn the_public_parameter_sets_are_at_most_five() {
    let mut value = example_request();
    let mut params = Vec::new();
    for index in 0..=MAX_PUBLIC_PARAM_SETS {
        let mut set = Map::new();
        set.insert("qty".to_string(), json!(index));
        params.push(Value::Object(set));
    }
    value["public_params"] = Value::Array(params);
    let request: OptimizeRequest = serde_json::from_value(value).expect("request");
    assert!(request.validate().is_err());
}

#[test]
fn an_empty_statement_is_rejected() {
    let solution = Solution {
        rewritten_sql: String::new(),
        new_indexes: Vec::new(),
    };
    assert!(solution.validate().is_err());
}

#[test]
fn a_statement_that_is_too_long_is_rejected() {
    let solution = Solution {
        rewritten_sql: "x".repeat(MAX_REWRITTEN_SQL_CHARS + 1),
        new_indexes: Vec::new(),
    };
    assert!(solution.validate().is_err());
}

#[test]
fn an_index_without_columns_is_rejected() {
    let spec = IndexSpec {
        name: Ident::new("ix_1").expect("name"),
        table: Ident::new("orders").expect("table"),
        method: IndexMethod::Btree,
        columns: Vec::new(),
        include: Vec::new(),
        r#where: None,
    };
    assert!(spec.validate().is_err());
}

#[test]
fn an_identifier_is_checked() {
    assert!(Ident::new("orders").is_ok());
    assert!(Ident::new("").is_err());
    assert!(Ident::new("Orders").is_err());
    assert!(Ident::new("1orders").is_err());
    assert!(Ident::new("order items").is_err());
    assert!(Ident::new("o".repeat(64)).is_err());
    assert!(Ident::new("o".repeat(63)).is_ok());
}

#[test]
fn an_operator_class_is_checked() {
    assert!(Opclass::new("int8_ops").is_ok());
    assert!(Opclass::new("").is_err());
    assert!(Opclass::new("INT8_OPS").is_err());
}

#[test]
fn the_schema_version_is_one() {
    assert_eq!(SCHEMA_VERSION, "1");
    assert_eq!(SchemaVersion::CURRENT, "1");
    assert_eq!(SchemaVersion::current().as_str(), "1");
    assert!(SchemaVersion::new("").is_none());
    assert!(SchemaVersion::new("2").is_some());
}

#[test]
fn the_error_envelope_has_the_documented_shape() {
    let envelope: ErrorEnvelope = serde_json::from_value(json!({
        "error": {
            "code": "AUTH_STALE",
            "message": "nonce outside the 10 s past / 2 s future window",
            "request_id": "5f6c",
            "retryable": true,
            "details": {}
        }
    }))
    .expect("envelope");
    assert_eq!(envelope.error.code.as_str(), "AUTH_STALE");
    assert!(envelope.error.retryable);
    assert_eq!(envelope.error.details.len(), 0);
    let value = serde_json::to_value(&envelope).expect("serialise");
    assert_eq!(value["error"]["code"], json!("AUTH_STALE"));
}

#[test]
fn the_parameter_types_are_the_documented_ones() {
    let all = [
        (PgType::Int4, "int4"),
        (PgType::Int8, "int8"),
        (PgType::Numeric, "numeric"),
        (PgType::Float8, "float8"),
        (PgType::Text, "text"),
        (PgType::Varchar, "varchar"),
        (PgType::Char, "char"),
        (PgType::Uuid, "uuid"),
        (PgType::Date, "date"),
        (PgType::Timestamp, "timestamp"),
        (PgType::Timestamptz, "timestamptz"),
        (PgType::Bool, "bool"),
        (PgType::Jsonb, "jsonb"),
    ];
    for (pg_type, name) in all {
        assert_eq!(
            serde_json::to_value(pg_type).expect("serialise"),
            json!(name)
        );
        let spec = ParamSpec {
            name: Ident::new("p").expect("name"),
            pg_type,
        };
        assert_eq!(spec.pg_type, pg_type);
    }
}

#[test]
fn the_index_methods_are_the_documented_ones() {
    let all = [
        (IndexMethod::Btree, "btree"),
        (IndexMethod::Gin, "gin"),
        (IndexMethod::Brin, "brin"),
        (IndexMethod::Gist, "gist"),
        (IndexMethod::Hash, "hash"),
    ];
    for (method, name) in all {
        assert_eq!(
            serde_json::to_value(method).expect("serialise"),
            json!(name)
        );
    }
}

#[test]
fn the_column_orders_are_the_documented_ones() {
    assert_eq!(
        serde_json::to_value(SortOrder::Asc).expect("serialise"),
        json!("asc")
    );
    assert_eq!(
        serde_json::to_value(SortOrder::Desc).expect("serialise"),
        json!("desc")
    );
    assert_eq!(
        serde_json::to_value(NullsOrder::First).expect("serialise"),
        json!("first")
    );
    assert_eq!(
        serde_json::to_value(NullsOrder::Last).expect("serialise"),
        json!("last")
    );
    assert_eq!(
        serde_json::to_value(ResultOrder::Any).expect("serialise"),
        json!("any")
    );
}

#[test]
fn the_limits_are_an_echo() {
    let limits = Limits {
        max_new_indexes: 3,
        max_sql_bytes: 32768,
        statement_timeout_ms: 5000,
    };
    let value = serde_json::to_value(limits).expect("serialise");
    assert_eq!(value["max_new_indexes"], json!(3));
    assert_eq!(value["max_sql_bytes"], json!(32768));
    assert_eq!(value["statement_timeout_ms"], json!(5000));
}

#[test]
fn an_index_column_defaults_are_applied() {
    let column: IndexColumn =
        serde_json::from_value(json!({ "expr": "o_orderdate" })).expect("column");
    assert_eq!(column.opclass.as_str(), "default");
    assert_eq!(column.order, SortOrder::Asc);
    assert_eq!(column.nulls, None);
}
