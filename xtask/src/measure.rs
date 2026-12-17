//! The measurement of the anchor of every task (Dokumentasi.md sections 8.5 and 8.8).
//!
//! `cargo xtask measure-anchors --out DIR --image FAMILY=DIGEST ...`
//!
//! The specification says that a measurement job runs the anchor on the new digests and
//! opens a pull request that writes `crates/tera-tasks/lock.json` (section 8.8). This module
//! is that measurement job. For every task it:
//!
//! 1. opens a fresh container from the published image, with the flags of section 8.1 and the
//!    settings of section 8.2 that `tera-sandbox` writes on the command line of the container;
//! 2. runs the anchor of the task once as a warm-up and then `ANCHOR_RUNS` times, reading the
//!    buffers, the cost, and the execution time of `EXPLAIN (ANALYZE, BUFFERS, TIMING OFF)`;
//! 3. runs the anchor on `ANCHOR_SAMPLE_SETS` parameter sets of the deterministic sampler of
//!    `tera-tasks`, counting the rows and the bytes of every result;
//! 4. counts the rows of every table of the dataset and the size of the domain of the task;
//! 5. writes the measurement as JSON, in the shape that `tera-finops lock-task` reads.
//!
//! The rules of section 8.5 are the rules of `tera_tasks::lock_task`, not the rules of this
//! module: this module never clamps, rounds, or replaces a measured value, so a task that
//! cannot pass the rules fails in `lock-task` with the values it actually measured.
//!
//! The seed of the sampled sets. Section 8.5 says "200 sampled parameter sets" and does not
//! name a seed. The lock does not record the seed either, because it records only what the
//! anchor measured, so the seed is local to this job: a fixed chain seed, expanded by the
//! generator of section 8.3, drawn with the public tag. A rerun of the job draws the same
//! sets, so the check is repeatable.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tera_core::types::TaskSpec;
use tera_sandbox::image::{IMAGE_FAMILIES, family_of_task};
use tera_sandbox::measurement::{buffers_of, cost_of, median_f64, median_u64};
use tera_sandbox::runner::{DockerRunner, Output, Role, container_name};
use tera_sandbox::settings::{BUILDER_STATEMENT_TIMEOUT_MS, POSTGRES_VERSION};
use tera_sql::{Literal, ParamSet as SqlParamSet, check_query, render_with_params};
use tera_tasks::lock::{ANCHOR_RUNS, ANCHOR_SAMPLE_SETS, MAX_STATEMENT_TIMEOUT_MS};
use tera_tasks::sampler::{DomainSpec, ParamValue};
use tera_tasks::spec::load_spec;
use tera_tasks::{SeedTag, expand_chain_seed, sample_sets};

use crate::repo_root;

/// The directory of the task specs, from the root of the repository.
const SPECS_DIR: &str = "crates/tera-tasks/specs";

/// The families of the images the measurement needs.
const FAMILIES: [&str; 4] = IMAGE_FAMILIES;

/// The tasks of the measurement, in the order of the specification (section 8.8).
const TASKS: [&str; 5] = [
    "tpch_q09_profit_measure",
    "tpch_q18_large_volume",
    "job_17a_multi_join",
    "oss_supabase_audit_filter",
    "oss_django_orm_pagination",
];

/// The fixed chain seed of the measurement (section 8.3): sixteen bytes.
const ANCHOR_CHAIN_SEED: &[u8; 16] = b"pgfin-anchor-001";

/// The tenant of the task `oss_django_orm_pagination` needs at least this many rows.
const DJANGO_MIN_TENANT_ROWS: i64 = 20_050;

/// The options of the command.
struct Options {
    /// The directory the measurements are written to.
    out: PathBuf,
    /// The image of every family, by the name of the family.
    images: BTreeMap<String, String>,
    /// The tasks to measure.
    tasks: Vec<String>,
    /// The number of sampled sets of a task.
    sample_sets: usize,
    /// Whether the measurement may run on an architecture other than `x86_64`.
    allow_arch_mismatch: bool,
}

/// Run the subcommand.
pub fn run(args: &[String]) -> Result<(), crate::Failure> {
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(message) => return Err(crate::Failure::usage(message)),
    };
    let arch = uname_m();
    if arch != "x86_64" && !options.allow_arch_mismatch {
        return Err(crate::Failure::check(format!(
            "the measurement must run on a native x86_64 host, this host is {arch}: the images \
             are linux/amd64 and a wall time of an emulated run is not a wall time of the lock \
             (section 8.5, R-15). Pass --allow-arch-mismatch only for a smoke test that is \
             never committed"
        )));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| crate::Failure::check(format!("the runtime does not start: {error}")))?;
    runtime.block_on(measure_all(&options, &arch))
}

impl Options {
    /// Read the options of the command line.
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self {
            out: PathBuf::new(),
            images: BTreeMap::new(),
            tasks: Vec::new(),
            sample_sets: ANCHOR_SAMPLE_SETS,
            allow_arch_mismatch: false,
        };
        let mut rest = args.iter();
        while let Some(argument) = rest.next() {
            match argument.as_str() {
                "--out" => {
                    options.out = PathBuf::from(next_value(&mut rest, "--out")?);
                }
                "--image" => {
                    let value = next_value(&mut rest, "--image")?;
                    let Some((family, reference)) = value.split_once('=') else {
                        return Err(format!(
                            "--image takes FAMILY=REFERENCE, this value is {value}"
                        ));
                    };
                    if !FAMILIES.contains(&family) {
                        return Err(format!("the family {family} is not a family of the images"));
                    }
                    options
                        .images
                        .insert(family.to_string(), reference.to_string());
                }
                "--task" => options.tasks.push(next_value(&mut rest, "--task")?),
                "--sample-sets" => {
                    let value = next_value(&mut rest, "--sample-sets")?;
                    options.sample_sets = value
                        .parse()
                        .map_err(|error| format!("--sample-sets: {error}"))?;
                }
                "--allow-arch-mismatch" => options.allow_arch_mismatch = true,
                other => return Err(format!("unknown option {other}")),
            }
        }
        if options.out.as_os_str().is_empty() {
            return Err("--out is needed".to_string());
        }
        for family in FAMILIES {
            if !options.images.contains_key(family) {
                return Err(format!("--image {family}=DIGEST is needed"));
            }
        }
        if options.tasks.is_empty() {
            options.tasks = TASKS.iter().map(ToString::to_string).collect();
        }
        Ok(options)
    }
}

/// One value of an option.
fn next_value<'a>(
    rest: &mut impl Iterator<Item = &'a String>,
    option: &str,
) -> Result<String, String> {
    rest.next()
        .cloned()
        .ok_or_else(|| format!("{option} takes a value"))
}

/// Measure every task of the command.
async fn measure_all(options: &Options, arch: &str) -> Result<(), crate::Failure> {
    fs::create_dir_all(&options.out).map_err(|error| {
        crate::Failure::check(format!(
            "the directory {} is not created: {error}",
            options.out.display()
        ))
    })?;
    let runner = DockerRunner::new();
    for task_id in &options.tasks {
        let spec_path = specs_dir().join(format!("{task_id}.toml"));
        let spec = load_spec(&spec_path).map_err(|error| {
            crate::Failure::check(format!("the spec of the task {task_id}: {error}"))
        })?;
        let family = family_of_task(&spec.task_id).ok_or_else(|| {
            crate::Failure::check(format!("the task {} has no family", spec.task_id))
        })?;
        let reference = options
            .images
            .get(family)
            .map(String::as_str)
            .ok_or_else(|| crate::Failure::check(format!("the image of the family {family}")))?;
        let measurement = measure_task(&runner, &spec, family, reference, options, arch).await?;
        let path = options.out.join(format!("{}.json", spec.task_id));
        let text = serde_json::to_string_pretty(&measurement)
            .map_err(|error| crate::Failure::check(format!("the measurement: {error}")))?;
        fs::write(&path, format!("{text}\n"))
            .map_err(|error| crate::Failure::check(format!("{}: {error}", path.display())))?;
        summary(&spec, &measurement, &path);
    }
    Ok(())
}

/// Measure the anchor of one task.
async fn measure_task(
    runner: &DockerRunner,
    spec: &TaskSpec,
    family: &str,
    reference: &str,
    options: &Options,
    arch: &str,
) -> Result<Value, crate::Failure> {
    let container = container_name();
    runner
        .start(reference, &container)
        .await
        .map_err(|error| crate::Failure::check(format!("the container {reference}: {error}")))?;
    let result = measure_in(runner, spec, family, reference, options, arch, &container).await;
    let _ = runner.stop(&container).await;
    result
}

/// Measure the anchor inside a running container.
async fn measure_in(
    runner: &DockerRunner,
    spec: &TaskSpec,
    family: &str,
    reference: &str,
    options: &Options,
    arch: &str,
    container: &str,
) -> Result<Value, crate::Failure> {
    wait_until_ready(runner, container).await?;
    let timeout = MAX_STATEMENT_TIMEOUT_MS;
    let l0 = check_query(&spec.query, spec, tera_sql::MAX_SQL_BYTES).node_count;
    let seed32raw = expand_chain_seed(ANCHOR_CHAIN_SEED);
    // The tenants of `oss_django_orm_pagination` come from the dataset, not from the spec.
    // The spec names the range of the dataset and the lock records the tenants that hold at
    // least `DJANGO_MIN_TENANT_ROWS` rows (Appendix A.5).
    let allowed_tenants = if spec.task_id == "oss_django_orm_pagination" {
        let tenants = allowed_tenants(runner, container).await?;
        if tenants.is_empty() {
            return Err(crate::Failure::check(format!(
                "no tenant of {} holds at least {DJANGO_MIN_TENANT_ROWS} rows",
                spec.task_id
            )));
        }
        Some(tenants)
    } else {
        None
    };
    let anchor_set = sample_sets_for(
        spec,
        SeedTag::Public,
        &seed32raw,
        0,
        allowed_tenants.as_deref(),
    );
    let anchor_sql = render(spec, &anchor_set)?;

    let warm_up = explain(runner, container, &anchor_sql, timeout).await?;
    if warm_up.0 == 0 {
        return Err(crate::Failure::check(format!(
            "the anchor of the task {} touched no buffer: the image is empty or the anchor \
             selects nothing",
            spec.task_id
        )));
    }
    let mut buffers = Vec::with_capacity(ANCHOR_RUNS);
    let mut costs = Vec::with_capacity(ANCHOR_RUNS);
    let mut walls = Vec::with_capacity(ANCHOR_RUNS);
    for _ in 0..ANCHOR_RUNS {
        let (plan_buffers, plan_cost, wall_ms) =
            explain(runner, container, &anchor_sql, timeout).await?;
        buffers.push(plan_buffers);
        costs.push(plan_cost);
        walls.push(wall_ms);
    }
    let r0 = median_u64(&buffers);
    let c0 = median_f64(&costs);
    let baseline_wall_ms = median_u64(&walls);

    let mut anchor_rows = Vec::with_capacity(options.sample_sets);
    let mut result_bytes = Vec::with_capacity(options.sample_sets);
    for index in 0..options.sample_sets {
        let set = sample_sets_for(
            spec,
            SeedTag::Public,
            &seed32raw,
            u32::try_from(index).unwrap_or(u32::MAX),
            allowed_tenants.as_deref(),
        );
        let sql = render(spec, &set)?;
        let (rows, bytes) = result_size(runner, container, &sql, timeout).await?;
        anchor_rows.push(rows);
        result_bytes.push(bytes);
    }
    let average_result_bytes = mean(&result_bytes);
    let max_table_rows = max_table_rows(runner, container, spec).await?;
    let domain_size = domain_size(spec)?;

    Ok(json!({
        "task_id": spec.task_id,
        "family": family,
        "image_digest": digest_of(reference),
        "postgres_version": POSTGRES_VERSION,
        "arch": arch,
        "r0": r0,
        "c0": c0,
        "l0": l0,
        "baseline_wall_ms": baseline_wall_ms,
        "buffer_totals": buffers,
        "max_table_rows": max_table_rows,
        "anchor_rows": anchor_rows,
        "average_result_bytes": average_result_bytes,
        "domain_size": domain_size,
        "max_sql_bytes": tera_sql::MAX_SQL_BYTES,
        "allowed_tenants": allowed_tenants,
    }))
}

/// Say what the measurement holds, and whether a rule of section 8.5 fails on it.
fn summary(spec: &TaskSpec, measurement: &Value, path: &Path) {
    let rows = measurement["anchor_rows"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let least = rows
        .iter()
        .filter_map(Value::as_u64)
        .min()
        .unwrap_or_default();
    let least_allowed = u64::from(spec.min_result_rows);
    print!(
        "measure-anchors: {} R0 {} C0 {} L0 {} wall {} ms, rows {}..{} (least {}), {} sets, {} -> ",
        spec.task_id,
        measurement["r0"],
        measurement["c0"],
        measurement["l0"],
        measurement["baseline_wall_ms"],
        least,
        rows.iter()
            .filter_map(Value::as_u64)
            .max()
            .unwrap_or_default(),
        least_allowed,
        rows.len(),
        path.display()
    );
    if least < least_allowed {
        println!("THE ANCHOR RETURNS FEWER THAN min_result_rows={least_allowed} ROWS ON A SET");
    } else {
        println!("every set returns at least {least_allowed} rows");
    }
}

/// Wait until the container answers (section 8.4 step 3).
async fn wait_until_ready(runner: &DockerRunner, container: &str) -> Result<(), crate::Failure> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let outcome = runner
            .exec(
                container,
                Role::Reader,
                "main",
                "SELECT 1",
                Output::Text,
                5_000,
            )
            .await;
        if let Ok(outcome) = outcome
            && outcome.ok()
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(crate::Failure::check(
                "the container did not answer in thirty seconds".to_string(),
            ));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The buffers, the cost, and the execution time of the anchor (section 8.4 step 6).
///
/// The wall time is the `Execution Time` of the plan, in milliseconds: it is the time
/// PostgreSQL spent running the statement, so the time of the `docker exec` around it and
/// the time of the planning are not part of the baseline of section 8.5.
async fn explain(
    runner: &DockerRunner,
    container: &str,
    sql: &str,
    timeout: u32,
) -> Result<(u64, f64, u64), crate::Failure> {
    let statement = format!("EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON) {sql}");
    let outcome = exec(runner, container, Role::Reader, "main", &statement, timeout).await?;
    let value: Value = serde_json::from_str(outcome.trim()).map_err(|error| {
        crate::Failure::check(format!(
            "the plan is not JSON: {error}; the statement wrote {}",
            outcome.trim()
        ))
    })?;
    let first = value
        .get(0)
        .ok_or_else(|| crate::Failure::check(format!("the plan is empty: {}", outcome.trim())))?;
    let plan = first
        .get("Plan")
        .ok_or_else(|| crate::Failure::check("the plan holds no node".to_string()))?;
    let wall = first
        .get("Execution Time")
        .and_then(Value::as_f64)
        .ok_or_else(|| crate::Failure::check("the plan carries no Execution Time".to_string()))?;
    Ok((buffers_of(plan), cost_of(plan), millis(wall)))
}

/// The rows and the bytes of the result of a statement.
async fn result_size(
    runner: &DockerRunner,
    container: &str,
    sql: &str,
    timeout: u32,
) -> Result<(u64, u64), crate::Failure> {
    let statement = format!("COPY ({sql}) TO STDOUT");
    let outcome = exec(runner, container, Role::Reader, "main", &statement, timeout).await?;
    let rows = u64::try_from(outcome.lines().count()).unwrap_or(u64::MAX);
    let bytes = u64::try_from(outcome.len()).unwrap_or(u64::MAX);
    Ok((rows, bytes))
}

/// The most rows a table of the dataset holds (section 8.5).
async fn max_table_rows(
    runner: &DockerRunner,
    container: &str,
    spec: &TaskSpec,
) -> Result<u64, crate::Failure> {
    let mut most = 0_u64;
    for table in table_names(spec) {
        let statement = format!("SELECT count(*) FROM \"{table}\"");
        let outcome = exec(
            runner,
            container,
            Role::Reader,
            "main",
            &statement,
            BUILDER_STATEMENT_TIMEOUT_MS,
        )
        .await?;
        let rows = outcome
            .trim()
            .parse::<u64>()
            .map_err(|error| crate::Failure::check(format!("the rows of {table}: {error}")))?;
        most = most.max(rows);
    }
    Ok(most)
}

/// The set of the parameters of the task, with the tenant drawn from the tenants the lock
/// allows (Appendix A.5).
///
/// The spec names the range of the tenants of the dataset, and the measurement knows which of
/// them hold at least `DJANGO_MIN_TENANT_ROWS` rows. Only those keep every offset of the
/// domain inside the rows of the tenant. The draw is deterministic: the set takes the tenant at
/// its index in the allowed list, so a rerun draws the same sets.
fn sample_sets_for(
    spec: &TaskSpec,
    tag: SeedTag,
    seed32raw: &[u8; 32],
    set_index: u32,
    tenants: Option<&[i64]>,
) -> tera_tasks::ParamSet {
    let mut set = sample_sets(spec, tag, seed32raw, set_index);
    let Some(tenants) = tenants else {
        return set;
    };
    if tenants.is_empty() {
        return set;
    }
    let index = usize::try_from(set_index).unwrap_or(usize::MAX) % tenants.len();
    set.values
        .insert("tenant".to_string(), ParamValue::Integer(tenants[index]));
    set
}

/// The tenants the task `oss_django_orm_pagination` may use (Appendix A.5), from the
/// lightest to the heaviest.
///
/// The sampling gives the set at its own index the tenant at the same position in this list, so
/// the anchor set (index 0) lands on the lightest tenant: the correlated subquery of the task
/// grows with the rows of the tenant, and the anchor has to stay inside the rule of section 8.5.
async fn allowed_tenants(
    runner: &DockerRunner,
    container: &str,
) -> Result<Vec<i64>, crate::Failure> {
    let statement = format!(
        "SELECT tenant_id FROM app_txn GROUP BY tenant_id \
         HAVING count(*) >= {DJANGO_MIN_TENANT_ROWS} ORDER BY count(*) ASC, tenant_id"
    );
    let outcome = exec(
        runner,
        container,
        Role::Reader,
        "main",
        &statement,
        BUILDER_STATEMENT_TIMEOUT_MS,
    )
    .await?;
    outcome
        .lines()
        .map(|line| {
            line.trim()
                .parse::<i64>()
                .map_err(|error| crate::Failure::check(format!("the tenant {line}: {error}")))
        })
        .collect()
}

/// The image of a reference, with its digest.
fn digest_of(reference: &str) -> String {
    reference
        .split_once('@')
        .map_or_else(|| reference.to_string(), |(_, digest)| digest.to_string())
}

/// The names of the tables of the schema of a task.
fn table_names(spec: &TaskSpec) -> Vec<String> {
    spec.ddl
        .iter()
        .filter_map(|statement| {
            let rest = statement.trim_start().strip_prefix("CREATE TABLE ")?;
            let name: String = rest
                .chars()
                .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// The size of the domain of a task (section 8.5).
fn domain_size(spec: &TaskSpec) -> Result<u64, crate::Failure> {
    let mut size = 1_u64;
    for domain in &spec.param_domains {
        let parsed =
            DomainSpec::read(&domain.name, domain.kind, &domain.spec).map_err(|error| {
                crate::Failure::check(format!("the domain {} of the task: {error}", domain.name))
            })?;
        size = size.saturating_mul(count_of(&parsed)?);
    }
    Ok(size)
}

/// The number of values of one domain of a task.
fn count_of(domain: &DomainSpec) -> Result<u64, crate::Failure> {
    Ok(match domain {
        DomainSpec::Choice { values } => u64::try_from(values.len()).unwrap_or(u64::MAX),
        DomainSpec::IntRange { min, max, step } => {
            u64::try_from((max - min) / step + 1).unwrap_or(u64::MAX)
        }
        DomainSpec::DateRange { start, end } => {
            let days = parse_date(end)?.saturating_sub(parse_date(start)?);
            u64::try_from(days + 1).unwrap_or(u64::MAX)
        }
        DomainSpec::DateWindow {
            start_min,
            start_max,
            span_min,
            span_max,
        } => {
            let days = parse_date(start_max)?.saturating_sub(parse_date(start_min)?);
            let starts = u64::try_from(days + 1).unwrap_or(u64::MAX);
            let spans = u64::try_from(span_max - span_min + 1).unwrap_or(u64::MAX);
            starts.saturating_mul(spans)
        }
        DomainSpec::TextTemplate { slots, .. } => slots.iter().fold(1_u64, |size, values| {
            size.saturating_mul(u64::try_from(values.len()).unwrap_or(u64::MAX))
        }),
    })
}

/// A date of a domain, as the day count of `tera-tasks`.
fn parse_date(text: &str) -> Result<i64, crate::Failure> {
    tera_tasks::dates::parse_date(text)
        .map_err(|error| crate::Failure::check(format!("the date {text} of a domain: {error:?}")))
}

/// The statement of an anchor, with the values of a parameter set.
fn render(spec: &TaskSpec, set: &tera_tasks::ParamSet) -> Result<String, crate::Failure> {
    let mut values = SqlParamSet::new();
    for (index, value) in set.ordered(spec).iter().enumerate() {
        let Some(parameter) = spec.param_specs.get(index) else {
            return Err(crate::Failure::check(format!(
                "the set holds more values than the signature of {}",
                spec.task_id
            )));
        };
        values
            .values
            .insert(parameter.name.as_str().to_string(), literal(value));
    }
    render_with_params(&spec.query, &values, &spec.param_specs).map_err(|error| {
        crate::Failure::check(format!("the anchor of {}: {error:?}", spec.task_id))
    })
}

/// The value of a parameter, as the renderer reads it.
fn literal(value: &ParamValue) -> Literal {
    match value {
        ParamValue::Integer(number) => Literal::Integer(*number),
        ParamValue::Text(text) | ParamValue::Date(text) => Literal::Text(text.clone()),
        ParamValue::DateWindow { start, end } => Literal::Text(format!("{start}/{end}")),
    }
}

/// The mean of the values, rounded down.
fn mean(values: &[u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let sum: u128 = values.iter().map(|value| u128::from(*value)).sum();
    u64::try_from(sum / u128::try_from(values.len()).unwrap_or(1)).unwrap_or(u64::MAX)
}

/// A time in milliseconds, rounded to the nearest millisecond.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn millis(seconds: f64) -> u64 {
    if seconds <= 0.0 {
        return 0;
    }
    seconds.round() as u64
}

/// Run a statement as the reader and return what it wrote.
async fn exec(
    runner: &DockerRunner,
    container: &str,
    role: Role,
    database: &str,
    sql: &str,
    timeout: u32,
) -> Result<String, crate::Failure> {
    let outcome = runner
        .exec(container, role, database, sql, Output::Text, timeout)
        .await
        .map_err(|error| crate::Failure::check(format!("the statement: {error}")))?;
    if !outcome.ok() {
        return Err(crate::Failure::check(format!(
            "the statement failed with the code {}: {}",
            outcome.status,
            outcome.stderr.trim()
        )));
    }
    Ok(outcome.stdout)
}

/// The architecture of the host, as `uname -m` writes it (section 8.5).
fn uname_m() -> String {
    std::process::Command::new("uname")
        .arg("-m")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(
            || std::env::consts::ARCH.to_string(),
            |text| text.trim().to_string(),
        )
}

/// The directory of the specs of the tasks.
fn specs_dir() -> PathBuf {
    repo_root().join(SPECS_DIR)
}

/// The usage of the command.
pub fn usage() {
    eprintln!(
        "  measure-anchors --out DIR --image FAMILY=DIGEST [--image FAMILY=DIGEST ...] \\\n                   [--task ID ...] [--sample-sets N] [--allow-arch-mismatch]"
    );
    eprintln!("    the anchor of every task on the published images (section 8.5 and 8.8)");
}

#[cfg(test)]
mod tests {
    use super::{count_of, table_names};
    use tera_tasks::sampler::DomainSpec;

    #[test]
    fn the_domain_of_a_choice_holds_its_values() {
        let domain = DomainSpec::Choice {
            values: vec![
                tera_tasks::sampler::ParamValue::Integer(1),
                tera_tasks::sampler::ParamValue::Integer(2),
            ],
        };
        assert_eq!(
            count_of(&domain)
                .map_err(|error| error.message)
                .expect("the domain is parsed"),
            2,
            "the domain holds its two values"
        );
    }

    #[test]
    fn the_domain_of_a_range_holds_every_step() {
        let domain = DomainSpec::IntRange {
            min: 0,
            max: 20_000,
            step: 50,
        };
        assert_eq!(
            count_of(&domain)
                .map_err(|error| error.message)
                .expect("the domain is parsed"),
            401,
            "the range holds 401 values"
        );
    }

    #[test]
    fn the_tables_of_a_schema_are_read_from_the_ddl() {
        let spec = tera_core::types::TaskSpec {
            task_id: "t".to_string(),
            tier: tera_core::types::Tier::Analytical,
            dataset_id: "d".to_string(),
            ddl: vec![
                "CREATE TABLE one (id int);".to_string(),
                "CREATE TABLE two (id int);".to_string(),
            ],
            query: "SELECT 1".to_string(),
            param_specs: Vec::new(),
            param_domains: Vec::new(),
            result_order: tera_core::wire::ResultOrder::Any,
            columns: Vec::new(),
            min_result_rows: 1,
            statement_timeout_ms: 5_000,
            allowed_functions: std::collections::BTreeSet::new(),
        };
        assert_eq!(
            table_names(&spec),
            vec!["one".to_string(), "two".to_string()],
            "the names of the tables are read from the schema"
        );
    }
}
