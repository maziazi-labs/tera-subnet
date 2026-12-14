//! The `lock-task` subcommand: the lock of the task of a validator.
//!
//! Specification: Dokumentasi.md section 8.5 and section 10. Work lane: lane:sql and lane:core.
//! Built by CM-14 and CM-17.
//!
//! The lock of a task is the record of what the anchor of the task measured. The rules of
//! section 8.5 are the rules of `tera_tasks::lock_task`, and the measurement of the anchor is
//! read from the standard input as JSON, because the measurement job of section 8.8 is the one
//! that runs the anchor.
//!
//! The command writes the lock file of the crate `tera-tasks`, `crates/tera-tasks/lock.json`,
//! and `--dry-run` writes nothing.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Deserialize;
use tera_tasks::lock::{AnchorMeasurement, LockedTask, TaskLock, lock_task, read_lock, write_lock};
use tera_tasks::spec::load_spec;

use crate::options::{self, Options};

/// The directory of the specs of the crate `tera-tasks`, from the root of the repository.
const SPECS_DIR: &str = "crates/tera-tasks/specs";

/// The measurement of the anchor of a task, as it is read from the standard input.
///
/// The measurement is the one of section 8.5: the fields carry the names of the fields of
/// `tera_tasks::lock::AnchorMeasurement`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Measurement {
    /// The task the anchor belongs to.
    task_id: String,
    /// The family of the image of the task.
    family: String,
    /// The digest of the image of the task.
    image_digest: String,
    /// The version of PostgreSQL of the image.
    postgres_version: u16,
    /// The architecture the task was measured on.
    arch: String,
    /// The buffers the anchor read.
    r0: u64,
    /// The cost the planner estimated for the anchor.
    c0: f64,
    /// The rows the anchor returned.
    l0: u64,
    /// The wall time of the anchor, in milliseconds.
    baseline_wall_ms: u64,
    /// The buffers the anchor read over its runs.
    buffer_totals: Vec<u64>,
    /// The most rows a table of the dataset holds.
    max_table_rows: u64,
    /// The rows the anchor returned over the sampled parameter sets.
    anchor_rows: Vec<u64>,
    /// The mean size of the result of the anchor, in bytes.
    average_result_bytes: u64,
    /// The size of the domain of the task.
    domain_size: u64,
    /// The largest statement the guard allows, in bytes.
    max_sql_bytes: u64,
    /// The tenants of the task, when the task asks for one of them.
    #[serde(default)]
    allowed_tenants: Option<Vec<i64>>,
}

impl From<Measurement> for AnchorMeasurement {
    fn from(measurement: Measurement) -> Self {
        Self {
            task_id: measurement.task_id,
            family: measurement.family,
            image_digest: measurement.image_digest,
            postgres_version: measurement.postgres_version,
            arch: measurement.arch,
            r0: measurement.r0,
            c0: measurement.c0,
            l0: measurement.l0,
            baseline_wall_ms: measurement.baseline_wall_ms,
            buffer_totals: measurement.buffer_totals,
            max_table_rows: measurement.max_table_rows,
            anchor_rows: measurement.anchor_rows,
            average_result_bytes: measurement.average_result_bytes,
            domain_size: measurement.domain_size,
            max_sql_bytes: measurement.max_sql_bytes,
            allowed_tenants: measurement.allowed_tenants,
        }
    }
}

/// Run the subcommand.
pub fn run(args: &[String]) -> ExitCode {
    if options::wants_help(args) {
        print_help();
        return ExitCode::SUCCESS;
    }
    let options = Options::parse(args);
    if let Some(unknown) = options.unknown(&["dry-run"]) {
        eprintln!("tera-finops lock-task: unknown option --{unknown}");
        return ExitCode::from(2);
    }
    let Some(task_id) = options.positional().first() else {
        eprintln!("tera-finops lock-task: the task is needed");
        print_help();
        return ExitCode::from(2);
    };
    let dry_run = options.has("dry-run");
    let Some(spec_path) = spec_path_of(task_id) else {
        eprintln!(
            "tera-finops lock-task: the directory {SPECS_DIR} is not found, the command runs in the repository"
        );
        return ExitCode::from(2);
    };
    let spec = match load_spec(&spec_path) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!(
                "tera-finops lock-task: the spec of the task {task_id} does not load: {error}"
            );
            return ExitCode::from(1);
        }
    };
    let measurement = match read_measurement() {
        Ok(measurement) => measurement,
        Err(error) => {
            eprintln!("tera-finops lock-task: the measurement does not read: {error}");
            return ExitCode::from(1);
        }
    };
    let locked = match lock_task(&spec, &measurement.into()) {
        Ok(locked) => locked,
        Err(error) => {
            eprintln!("tera-finops lock-task: the lock of the task {task_id} is refused: {error}");
            return ExitCode::from(1);
        }
    };
    report(task_id, &locked, dry_run);
    if dry_run {
        return ExitCode::SUCCESS;
    }
    let path = lock_path_of(&spec_path);
    match write_lock_of(&path, task_id, locked) {
        Ok(()) => {
            println!(
                "tera-finops lock-task: the lock of the task {task_id} is written to {}",
                path.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("tera-finops lock-task: the lock file is not written: {error}");
            ExitCode::from(1)
        }
    }
}

/// Say what the lock of the task holds.
fn report(task_id: &str, locked: &LockedTask, dry_run: bool) {
    println!(
        "tera-finops lock-task: the lock of the task {task_id} holds R0 {}, C0 {}, L0 {}, the wall time {} ms, the image {}, the PostgreSQL {}, and the architecture {}",
        locked.r0,
        locked.c0,
        locked.l0,
        locked.baseline_wall_ms,
        locked.image_digest,
        locked.postgres_version,
        locked.arch
    );
    if dry_run {
        println!("tera-finops lock-task: the dry run writes nothing");
    }
}

/// The spec of the task, in the directory of the specs of the crate `tera-tasks`.
fn spec_path_of(task_id: &str) -> Option<PathBuf> {
    root_of().map(|root| root.join(SPECS_DIR).join(format!("{task_id}.toml")))
}

/// The root of the repository, the directory that holds the specs of the tasks.
fn root_of() -> Option<PathBuf> {
    let start = std::env::current_dir().ok()?;
    let mut root: Option<&Path> = None;
    for directory in start.ancestors() {
        if directory.join(SPECS_DIR).is_dir() {
            root = Some(directory);
            break;
        }
    }
    root.map(Path::to_path_buf)
}

/// The lock file of the tasks, next to the directory of the specs.
fn lock_path_of(spec_path: &Path) -> PathBuf {
    spec_path.parent().and_then(Path::parent).map_or_else(
        || PathBuf::from("lock.json"),
        |directory| directory.join("lock.json"),
    )
}

/// Write the lock of the task into the lock file, and keep the locks of the other tasks.
fn write_lock_of(path: &Path, task_id: &str, locked: LockedTask) -> Result<(), String> {
    let mut lock = match read_lock(path) {
        Ok(lock) => lock,
        Err(error) => match error {
            tera_tasks::lock::LockError::Io(ref io)
                if io.kind() == std::io::ErrorKind::NotFound =>
            {
                TaskLock::new()
            }
            _ => return Err(error.to_string()),
        },
    };
    lock.tasks.insert(task_id.to_string(), locked);
    write_lock(path, &lock).map_err(|error| error.to_string())
}

/// The measurement of the anchor, read from the standard input as JSON.
fn read_measurement() -> Result<Measurement, String> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// The help of the subcommand.
fn print_help() {
    println!("tera-finops lock-task: the lock of the task of a validator.");
    println!();
    println!("Usage:");
    println!("  tera-finops lock-task [--dry-run] <TASK_ID>");
    println!();
    println!("Options:");
    println!("  --dry-run   the lock is measured, and nothing is written");
    println!();
    println!("The measurement of the anchor is read from the standard input as JSON, because the");
    println!("measurement job of section 8.8 is the one that runs the anchor:");
    println!("  tera-finops lock-task tpch_q09_profit_measure < measurement.json");
    println!();
    println!(
        "The command writes the lock file of the crate tera-tasks, crates/tera-tasks/lock.json,"
    );
    println!("and it fails when a rule of section 8.5 does not hold: the anchor read at least");
    println!("MIN_R0 buffers, it ran in at most two seconds, its buffers agreed over its runs,");
    println!("every table of the dataset holds at most two million rows, the anchor returned");
    println!(
        "enough rows over the sampled parameter sets, and a table of all answers does not fit"
    );
    println!("into a solution.");
    println!();
    println!(
        "The rules of the lock are the rules of tera_tasks::lock_task, in the crate tera-tasks."
    );
}
