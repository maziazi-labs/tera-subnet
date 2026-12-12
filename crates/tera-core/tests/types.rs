//! Types shared by the crates (Dokumentasi.md section 6.1 and section 6.10).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use tera_core::error::RejectReason;
use tera_core::types::{
    BufferCounts, Champion, ColumnKind, ColumnSpec, DomainKind, EvalResult, Measurement,
    MinerFailure, MinerIdentity, ParamDomain, RoundRecord, ScoredEntry, SetMeasurement, TaskSpec,
    Tier, WeightSubmitResult,
};
use tera_core::wire::{Ident, ParamSpec, PgType, ResultOrder};

fn measurement() -> Measurement {
    Measurement {
        r: 1_000,
        c: 1.5,
        per_set: vec![SetMeasurement {
            buffers: BufferCounts {
                shared_hit: 10,
                shared_read: 20,
                temp_read: 30,
                temp_written: 40,
            },
            planner_total_cost: 1.5,
            plan_json: json!({"Plan": {}}),
            stable: true,
        }],
        plan_shape_hash: "abc".to_string(),
        new_index_bytes: 0,
        base_table_bytes: 1_000,
        index_ratio: 0.0,
        wall_ms: 12.5,
    }
}

#[test]
fn the_buffer_counts_add_up() {
    let counts = BufferCounts {
        shared_hit: 1,
        shared_read: 2,
        temp_read: 3,
        temp_written: 4,
    };
    assert_eq!(counts.total(), 10);
}

#[test]
fn a_task_spec_carries_the_documented_fields() {
    let spec = TaskSpec {
        task_id: "tpch_q18_large_volume".to_string(),
        tier: Tier::Analytical,
        dataset_id: "ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch@sha256:ab12".to_string(),
        ddl: vec!["CREATE TABLE lineitem (l_orderkey bigint);".to_string()],
        query: "SELECT $1".to_string(),
        param_specs: vec![ParamSpec {
            name: Ident::new("qty").expect("name"),
            pg_type: PgType::Numeric,
        }],
        param_domains: vec![ParamDomain {
            name: "qty".to_string(),
            kind: DomainKind::IntRange,
            spec: toml::Table::new(),
        }],
        result_order: ResultOrder::Ordered,
        columns: vec![ColumnSpec {
            kind: ColumnKind::Numeric,
            round_digits: Some(2),
        }],
        min_result_rows: 1,
        statement_timeout_ms: 5_000,
        allowed_functions: BTreeSet::from(["sum".to_string()]),
    };
    assert_eq!(spec.tier, Tier::Analytical);
    assert_eq!(spec.param_domains[0].kind, DomainKind::IntRange);
    assert_eq!(spec.columns[0].kind, ColumnKind::Numeric);
    assert!(spec.allowed_functions.contains("sum"));
}

#[test]
fn a_round_record_carries_the_documented_fields() {
    let entry = ScoredEntry {
        result: EvalResult {
            miner: MinerIdentity {
                uid: 7,
                hotkey: "hotkey".to_string(),
                coldkey: "coldkey".to_string(),
            },
            reject_reason: Some(RejectReason::ResultMismatch),
            solution: None,
            canonical_hash: None,
            node_count: None,
            measurement: None,
        },
        gate_ok: false,
        i: 0.0,
        d: 0.0,
        e: 0.0,
        verified: false,
    };
    let record = RoundRecord {
        round_id: 1_042,
        task_id: "tpch_q18_large_volume".to_string(),
        public_seed_hex: "00".to_string(),
        result_seed_hex: "11".to_string(),
        task_lock_digest: "sha256:lock".to_string(),
        sandbox_image_digest: "sha256:image".to_string(),
        arch: "x86_64".to_string(),
        anchor: measurement(),
        champion_before: None,
        champion_after: Some(Champion {
            task_id: "tpch_q18_large_volume".to_string(),
            solution: tera_core::wire::Solution {
                rewritten_sql: "SELECT 1".to_string(),
                new_indexes: Vec::new(),
            },
            r: 900,
            round_id: 1_041,
            rounds_unchanged: 2,
        }),
        entries: vec![entry],
        tier_weights: BTreeMap::from([("analytical".to_string(), 1.0)]),
        submitted: Some(WeightSubmitResult {
            ok: true,
            block: Some(123),
            error_code: None,
        }),
        late_start: false,
        ema_cold_start: true,
    };
    assert_eq!(record.entries.len(), 1);
    assert!(!record.entries[0].gate_ok);
    assert!(!record.entries[0].verified);
    assert!(record.ema_cold_start);
    assert!(!record.late_start);
    assert_eq!(record.tier_weights["analytical"], 1.0);
}

#[test]
fn a_miner_failure_names_the_reason_and_the_detail() {
    let failure = MinerFailure {
        reason: RejectReason::MinerTimeout,
        detail: "no answer after 600 s".to_string(),
    };
    assert_eq!(failure.reason, RejectReason::MinerTimeout);
    assert_eq!(failure.detail, "no answer after 600 s");
}
