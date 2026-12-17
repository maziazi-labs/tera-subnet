//! The task specs and the lock file of the tasks (Dokumentasi.md sections 8.3, 8.5, and 10).

use std::path::{Path, PathBuf};

use tera_core::types::{DomainKind, TaskSpec};
use tera_tasks::lock::{
    AnchorMeasurement, LockedTask, TaskLock, lock_task, read_lock, statement_timeout_ms, write_lock,
};
use tera_tasks::prng::SeedTag;
use tera_tasks::sampler::{DomainSpec, ParamValue, sample_set_with_anchor, sample_sets};
use tera_tasks::spec::{RawTaskToml, load_spec};

/// The directory of the specs of the crate.
fn specs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("specs")
}

/// The identifier of every task of the subnet.
const TASKS: [&str; 5] = [
    "tpch_q09_profit_measure",
    "tpch_q18_large_volume",
    "job_17a_multi_join",
    "oss_supabase_audit_filter",
    "oss_django_orm_pagination",
];

/// The spec of one task of the subnet.
fn spec_of(task_id: &str) -> TaskSpec {
    let path = specs_dir().join(format!("{task_id}.toml"));
    load_spec(&path).unwrap_or_else(|error| panic!("the spec {task_id}: {error}"))
}

/// Every spec of the crate loads, and holds what section 10 asks for.
#[test]
fn every_spec_of_the_repo_loads() {
    for task_id in TASKS {
        let spec = spec_of(task_id);
        assert_eq!(spec.task_id, task_id, "the spec holds its task");
        assert!(!spec.ddl.is_empty(), "the task {task_id} holds its schema");
        assert!(!spec.query.is_empty(), "the task {task_id} holds its query");
        assert!(
            !spec.allowed_functions.is_empty(),
            "the task {task_id} holds its functions"
        );
        assert!(
            spec.min_result_rows > 0,
            "the task {task_id} holds its least rows"
        );
        assert!(
            !spec.param_domains.is_empty(),
            "the task {task_id} holds its domains"
        );
        assert!(
            spec.statement_timeout_ms > 0,
            "the task {task_id} holds its budget"
        );
        assert!(
            !spec.columns.is_empty(),
            "the task {task_id} holds its columns"
        );
    }
}

/// The tiers of the tasks are the ones of section 10.
#[test]
fn every_spec_of_the_repo_holds_its_tier() {
    let expected = [
        (
            "tpch_q09_profit_measure",
            tera_core::types::Tier::Analytical,
        ),
        ("tpch_q18_large_volume", tera_core::types::Tier::Analytical),
        ("job_17a_multi_join", tera_core::types::Tier::JoinOrder),
        (
            "oss_supabase_audit_filter",
            tera_core::types::Tier::IndexTuning,
        ),
        (
            "oss_django_orm_pagination",
            tera_core::types::Tier::IndexTuning,
        ),
    ];
    for (task_id, tier) in expected {
        assert_eq!(
            spec_of(task_id).tier,
            tier,
            "the task {task_id} holds its tier"
        );
    }
}

/// The lock file of the tasks round trips.
#[test]
fn the_lock_file_round_trips() {
    let mut lock = TaskLock::new();
    lock.tasks.insert(
        "oss_django_orm_pagination".to_string(),
        LockedTask {
            family: "django".to_string(),
            image_digest: "sha256:0".repeat(32),
            postgres_version: 16,
            arch: "aarch64".to_string(),
            r0: 12_345,
            c0: 42_000.5,
            l0: 50,
            baseline_wall_ms: 1_200,
            statement_timeout_ms: 12_000,
            allowed_tenants: Some(vec![101, 205]),
        },
    );
    let path = std::env::temp_dir().join(format!("tera-tasks-lock-{}.json", std::process::id()));
    write_lock(&path, &lock).unwrap_or_else(|error| panic!("the lock file: {error}"));
    let read = read_lock(&path).unwrap_or_else(|error| panic!("the lock file: {error}"));
    assert_eq!(read, lock, "the lock file holds the lock");
    assert!(
        !path.with_extension("json.tmp").exists(),
        "the temporary file is gone"
    );
    std::fs::remove_file(&path).expect("the lock file is removed");
}

/// The lock of a task that meets the rules of section 8.5.
#[test]
fn the_lock_of_a_toy_fixture_meets_the_rules() {
    let spec = spec_of("oss_django_orm_pagination");
    let measurement = toy_measurement(&spec);
    let locked = lock_task(&spec, &measurement)
        .unwrap_or_else(|error| panic!("the lock of the toy fixture: {error}"));
    assert_eq!(locked.r0, measurement.r0, "the lock holds the buffers");
    assert_eq!(locked.c0, measurement.c0, "the lock holds the cost");
    assert_eq!(locked.l0, measurement.l0, "the lock holds the rows");
    assert_eq!(locked.arch, "aarch64", "the lock holds the architecture");
    assert_eq!(
        locked.statement_timeout_ms, 12_000,
        "the lock holds the budget of one statement"
    );
    assert_eq!(
        locked.allowed_tenants,
        Some(vec![101, 205]),
        "the lock holds the tenants"
    );
}

/// The rules of section 8.5 refuse a lock that does not meet them.
#[test]
fn the_rules_of_the_lock_refuse_a_weak_anchor() {
    let spec = spec_of("oss_django_orm_pagination");
    let mut measurement = toy_measurement(&spec);
    measurement.r0 = 10;
    assert!(
        lock_task(&spec, &measurement).is_err(),
        "the anchor that read too few buffers is refused"
    );
    let mut measurement = toy_measurement(&spec);
    measurement.baseline_wall_ms = 5_000;
    assert!(
        lock_task(&spec, &measurement).is_err(),
        "the anchor that ran too long is refused"
    );
    let mut measurement = toy_measurement(&spec);
    measurement.buffer_totals = vec![10_000, 20_000, 30_000];
    assert!(
        lock_task(&spec, &measurement).is_err(),
        "the anchor whose buffers disagree is refused"
    );
    let mut measurement = toy_measurement(&spec);
    measurement.max_table_rows = 3_000_000;
    assert!(
        lock_task(&spec, &measurement).is_err(),
        "the anchor whose tables are too large is refused"
    );
    let mut measurement = toy_measurement(&spec);
    measurement.anchor_rows[0] = 0;
    assert!(
        lock_task(&spec, &measurement).is_err(),
        "the anchor that returned too few rows is refused"
    );
    let mut measurement = toy_measurement(&spec);
    measurement.domain_size = 1;
    assert!(
        lock_task(&spec, &measurement).is_err(),
        "the task whose answers fit into a statement is refused"
    );
}

/// The budget of one statement follows the wall time of the anchor (section 8.2).
#[test]
fn the_statement_timeout_follows_the_anchor() {
    assert_eq!(statement_timeout_ms(100), 5_000, "the floor of the budget");
    assert_eq!(
        statement_timeout_ms(1_500),
        15_000,
        "ten times the wall time"
    );
    assert_eq!(
        statement_timeout_ms(9_000),
        20_000,
        "the ceiling of the budget"
    );
}

/// The measurements of a toy fixture that meets the rules of section 8.5.
fn toy_measurement(spec: &TaskSpec) -> AnchorMeasurement {
    AnchorMeasurement {
        task_id: spec.task_id.clone(),
        family: "django".to_string(),
        image_digest: "sha256:0".repeat(32),
        postgres_version: 16,
        arch: "aarch64".to_string(),
        r0: 12_345,
        c0: 42_000.5,
        l0: 50,
        baseline_wall_ms: 1_200,
        buffer_totals: vec![12_345, 12_350, 12_340],
        max_table_rows: 1_500_000,
        anchor_rows: vec![50; 200],
        average_result_bytes: 1_024,
        domain_size: 401,
        max_sql_bytes: 32_768,
        allowed_tenants: Some(vec![101, 205]),
    }
}

/// A draw whose anchor result is empty is replaced by the next draw of the sequence (section 8.3).
#[test]
fn a_draw_with_an_empty_anchor_is_replaced() {
    let spec = spec_of("oss_django_orm_pagination");
    let seed = [7_u8; 32];
    let first = sample_sets(&spec, SeedTag::Public, &seed, 0);
    let second = sample_sets(&spec, SeedTag::Public, &seed, 1);
    assert_ne!(first, second, "the two draws of the sequence differ");
    let redrawn = sample_set_with_anchor(&spec, SeedTag::Public, &seed, 0, |set| {
        if set.set_index == 0 { 0 } else { 50 }
    });
    assert_eq!(
        redrawn.set_index, 1,
        "the draw whose anchor is empty is replaced by the next one"
    );
    assert_eq!(
        redrawn, second,
        "the redraw holds the next draw of the sequence"
    );
    let kept = sample_set_with_anchor(&spec, SeedTag::Public, &seed, 0, |_| 50);
    assert_eq!(
        kept.set_index, 0,
        "the draw whose anchor holds rows is kept"
    );
    assert_eq!(
        kept, first,
        "the kept draw holds the first draw of the sequence"
    );
}

/// The values a draw holds stay inside their domain.
#[test]
fn a_draw_holds_the_values_of_its_domains() {
    let spec = spec_of("oss_django_orm_pagination");
    let seed = [7_u8; 32];
    let set = sample_sets(&spec, SeedTag::Public, &seed, 0);
    let tenant = match set.value("tenant") {
        Some(ParamValue::Integer(value)) => *value,
        other => panic!("the draw holds the tenant {other:?}"),
    };
    assert!(
        (1..=200).contains(&tenant),
        "the tenant {tenant} is one of the tenants of the dataset"
    );
    let offset = match set.value("offset") {
        Some(ParamValue::Integer(value)) => *value,
        other => panic!("the draw holds the offset {other:?}"),
    };
    assert!(
        (0..=1_000).contains(&offset) && offset % 50 == 0,
        "the offset {offset} is one of the offsets of the domain"
    );
    assert_eq!(
        set.ordered(&spec).len(),
        2,
        "the draw holds one value per parameter of the signature"
    );
}

/// The threshold of the large volume order task stays below the largest sum of an order (four
/// line items of at most 50 each, so 200): a higher threshold selects no order at all.
#[test]
fn the_threshold_of_q18_stays_below_the_largest_order_sum() {
    let spec = spec_of("tpch_q18_large_volume");
    let domain = spec
        .param_domains
        .iter()
        .find(|domain| domain.name == "qty")
        .unwrap_or_else(|| panic!("the task holds the qty domain"));
    let parsed = DomainSpec::read(&domain.name, domain.kind, &domain.spec)
        .unwrap_or_else(|error| panic!("the qty domain: {error}"));
    let DomainSpec::IntRange { max, .. } = parsed else {
        panic!("the qty domain is an int range");
    };
    assert!(
        max < 200,
        "the largest threshold {max} stays below the largest order sum of 200"
    );
}

/// The window of two dates fills two parameters of the signature.
#[test]
fn a_window_of_dates_fills_two_parameters() {
    let spec = spec_of("oss_supabase_audit_filter");
    let set = sample_sets(&spec, SeedTag::Public, &[3_u8; 32], 0);
    let ordered = set.ordered(&spec);
    assert_eq!(ordered.len(), 2, "the window fills the two dates");
    let (ParamValue::Date(start), ParamValue::Date(end)) = (&ordered[0], &ordered[1]) else {
        panic!("the window holds two dates: {ordered:?}");
    };
    assert!(
        start.as_str() >= "2026-01-01" && start.as_str() <= "2026-11-30",
        "the window starts inside its domain: {start}"
    );
    assert!(
        end >= start,
        "the window ends after it starts: {start} {end}"
    );
}

/// The domain of a kind, read from the entries of its table.
fn domain_of(
    kind: DomainKind,
    entries: Vec<(&str, toml::Value)>,
) -> Result<DomainSpec, tera_tasks::sampler::DomainError> {
    let mut table = toml::Table::new();
    for (key, value) in entries {
        table.insert(key.to_string(), value);
    }
    DomainSpec::read("d", kind, &table)
}

/// The domains that do not hold what the generator of the reference can draw are refused.
#[test]
fn the_domains_that_the_generator_cannot_draw_are_refused() {
    assert!(
        domain_of(
            DomainKind::IntRange,
            vec![
                ("min", toml::Value::Integer(0)),
                ("max", toml::Value::Integer(10_000_000_000)),
            ]
        )
        .is_err(),
        "the range of more than 2^32 values is refused"
    );
    assert!(
        domain_of(
            DomainKind::IntRange,
            vec![
                ("min", toml::Value::Integer(i64::MIN)),
                ("max", toml::Value::Integer(i64::MAX)),
            ]
        )
        .is_err(),
        "the range that overflows is refused"
    );
    assert!(
        domain_of(
            DomainKind::DateRange,
            vec![
                ("start", toml::Value::String("2026-12-31".to_string())),
                ("end", toml::Value::String("2026-01-01".to_string())),
            ]
        )
        .is_err(),
        "the range that ends before it starts is refused"
    );
    assert!(
        domain_of(
            DomainKind::DateRange,
            vec![
                ("start", toml::Value::String("2026-02-31".to_string())),
                ("end", toml::Value::String("2026-03-01".to_string())),
            ]
        )
        .is_err(),
        "the day the month does not have is refused"
    );
    assert!(
        domain_of(
            DomainKind::DateWindow,
            vec![
                ("start_min", toml::Value::String("2026-11-30".to_string())),
                ("start_max", toml::Value::String("2026-01-01".to_string())),
                ("span_min", toml::Value::Integer(7)),
                ("span_max", toml::Value::Integer(60)),
            ]
        )
        .is_err(),
        "the window that ends before it starts is refused"
    );
}

/// The lock file of another version is refused.
#[test]
fn a_lock_file_of_another_version_is_refused() {
    let mut lock = TaskLock::new();
    lock.schema_version = 99;
    let path = std::env::temp_dir().join(format!("tera-tasks-version-{}.json", std::process::id()));
    write_lock(&path, &lock).unwrap_or_else(|error| panic!("the lock file: {error}"));
    assert!(
        read_lock(&path).is_err(),
        "the lock file of another version is refused"
    );
    std::fs::remove_file(&path).expect("the lock file is removed");
}

/// A window of dates names exactly two parameters of the signature.
#[test]
fn a_window_names_two_parameters() {
    let raw: RawTaskToml = toml::from_str(
        r#"
task_id = "window"
tier = "index_tuning"
dataset_id = "window_v1"
ddl = ["CREATE TABLE t (id int);"]
query = "SELECT id FROM t WHERE a >= $1 AND a < $2"
param_specs = [{ name = "from", pg_type = "date" }]
param_domains = [
  { name = "from", kind = "date_window", spec = { start_min = "2026-01-01", start_max = "2026-11-30", span_min = 7, span_max = 60 } },
]
result_order = "any"
columns = [{ kind = "int" }]
min_result_rows = 1
"#,
    )
    .expect("the spec is valid TOML");
    assert!(
        raw.hydrate(None).is_err(),
        "the window that names one parameter is refused"
    );
}

/// The lock holds the measured time budget of the task.
#[test]
fn the_lock_holds_the_measured_budget() {
    let raw: RawTaskToml = toml::from_str(
        r#"
task_id = "measured"
tier = "index_tuning"
dataset_id = "measured_v1"
ddl = ["CREATE TABLE t (id int);"]
query = "SELECT id FROM t"
param_specs = []
param_domains = []
result_order = "any"
columns = [{ kind = "int" }]
min_result_rows = 1
statement_timeout_ms = 9000
"#,
    )
    .expect("the spec is valid TOML");
    let mut lock = TaskLock::new();
    lock.tasks.insert(
        "measured".to_string(),
        LockedTask {
            family: "measured".to_string(),
            image_digest: "sha256:0".repeat(32),
            postgres_version: 16,
            arch: "aarch64".to_string(),
            r0: 12_345,
            c0: 42_000.5,
            l0: 50,
            baseline_wall_ms: 1_200,
            statement_timeout_ms: 12_000,
            allowed_tenants: None,
        },
    );
    let spec = raw.hydrate(Some(&lock)).expect("the spec holds");
    assert_eq!(
        spec.statement_timeout_ms, 12_000,
        "the measured budget of the lock wins"
    );
    let spec = raw.hydrate(None).expect("the spec holds");
    assert_eq!(
        spec.statement_timeout_ms, 9_000,
        "the budget of the file is used when there is no lock"
    );
}
