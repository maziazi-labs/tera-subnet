//! The task specs (Dokumentasi.md section 10 and Appendix A).
//!
//! Every task of the subnet has one TOML file under `crates/tera-tasks/specs/`. The file holds
//! the schema of the dataset, the anchor query, the parameters of the task, and the shape of the
//! result. The lock file holds what the anchor measured, so the file itself stays small.
//!
//! The types of `tera_core` are the types of the wire: the spec is read into them, so that the
//! guard, the sandbox, and the validator read one task.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tera_core::types::{ColumnKind, ColumnSpec, DomainKind, ParamDomain, TaskSpec, Tier};
use tera_core::wire::{Ident, ParamSpec, PgType, ResultOrder};

use crate::lock::{LockError, MIN_STATEMENT_TIMEOUT_MS, TaskLock};
use crate::sampler::DomainError;

/// The name of the lock file, next to the directory of the specs.
pub const LOCK_FILE_NAME: &str = "lock.json";

/// The error of a task spec.
#[derive(Debug)]
pub enum SpecError {
    /// The file could not be read.
    Io(std::io::Error),
    /// The file is not a task spec.
    Parse(toml::de::Error),
    /// A domain of the spec is malformed.
    Domain(DomainError),
    /// The lock file of the tasks is broken.
    Lock(LockError),
    /// The spec does not hold what section 10 asks for.
    Invalid(String),
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "the task spec: {error}"),
            Self::Parse(error) => write!(formatter, "the task spec is not valid TOML: {error}"),
            Self::Domain(error) => write!(formatter, "the task spec: {error}"),
            Self::Lock(error) => write!(formatter, "the task spec: {error}"),
            Self::Invalid(detail) => write!(formatter, "the task spec: {detail}"),
        }
    }
}

impl std::error::Error for SpecError {}

impl From<std::io::Error> for SpecError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<toml::de::Error> for SpecError {
    fn from(error: toml::de::Error) -> Self {
        Self::Parse(error)
    }
}

impl From<DomainError> for SpecError {
    fn from(error: DomainError) -> Self {
        Self::Domain(error)
    }
}

impl From<LockError> for SpecError {
    fn from(error: LockError) -> Self {
        Self::Lock(error)
    }
}

/// One column of the result of a task, as the spec writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawColumnSpec {
    /// The kind of the column.
    pub kind: ColumnKind,
    /// The digits a numeric column is rounded to.
    #[serde(default)]
    pub round_digits: Option<u8>,
}

/// One parameter of a task, as the spec writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawParamSpec {
    /// The name of the parameter.
    pub name: String,
    /// The PostgreSQL type of the parameter.
    pub pg_type: PgType,
}

/// One domain of the parameters of a task, as the spec writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawParamDomain {
    /// The name of the domain.
    pub name: String,
    /// The kind of the domain.
    pub kind: DomainKind,
    /// The values of the domain.
    pub spec: toml::Table,
}

/// The task spec, as the file writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawTaskToml {
    /// The identifier of the task.
    pub task_id: String,
    /// The tier of the task.
    pub tier: Tier,
    /// The dataset of the task.
    pub dataset_id: String,
    /// The schema of the dataset.
    pub ddl: Vec<String>,
    /// The anchor query of the task.
    pub query: String,
    /// The parameters of the task.
    pub param_specs: Vec<RawParamSpec>,
    /// The values the parameters may take.
    pub param_domains: Vec<RawParamDomain>,
    /// Whether the rows of the result have an order.
    pub result_order: ResultOrder,
    /// The columns of the result.
    pub columns: Vec<RawColumnSpec>,
    /// The least rows the result must have.
    pub min_result_rows: u32,
    /// The functions the task allows.
    #[serde(default)]
    pub allowed_functions: BTreeSet<String>,
    /// The time budget of one statement, in milliseconds; the lock holds the measured one.
    #[serde(default)]
    pub statement_timeout_ms: Option<u32>,
}

impl RawTaskToml {
    /// The task the file holds, with the defaults of the lock.
    ///
    /// # Errors
    ///
    /// Returns [`SpecError`] when a name, a domain, or the signature of the parameters does not
    /// hold what section 10 asks for.
    pub fn hydrate(&self, locked: Option<&TaskLock>) -> Result<TaskSpec, SpecError> {
        let mut param_specs = Vec::with_capacity(self.param_specs.len());
        for raw in &self.param_specs {
            let name = Ident::new(raw.name.clone())
                .map_err(|error| SpecError::Invalid(format!("the parameter {raw:?}: {error}")))?;
            param_specs.push(ParamSpec {
                name,
                pg_type: raw.pg_type,
            });
        }
        let mut param_domains = Vec::with_capacity(self.param_domains.len());
        for raw in &self.param_domains {
            crate::sampler::DomainSpec::read(&raw.name, raw.kind, &raw.spec)?;
            param_domains.push(ParamDomain {
                name: raw.name.clone(),
                kind: raw.kind,
                spec: raw.spec.clone(),
            });
        }
        let columns = self
            .columns
            .iter()
            .map(|raw| ColumnSpec {
                kind: raw.kind,
                round_digits: raw.round_digits,
            })
            .collect();
        let statement_timeout_ms = locked
            .and_then(|lock| lock.tasks.get(&self.task_id))
            .map_or_else(
                || {
                    self.statement_timeout_ms
                        .unwrap_or(MIN_STATEMENT_TIMEOUT_MS)
                },
                |task| task.statement_timeout_ms,
            );
        let spec = TaskSpec {
            task_id: self.task_id.clone(),
            tier: self.tier,
            dataset_id: self.dataset_id.clone(),
            ddl: self.ddl.clone(),
            query: self.query.clone(),
            param_specs,
            param_domains,
            result_order: self.result_order,
            columns,
            min_result_rows: self.min_result_rows,
            statement_timeout_ms,
            allowed_functions: self.allowed_functions.clone(),
        };
        validate_signature(&spec)?;
        Ok(spec)
    }
}

/// The names of the parameters one domain of a task fills.
fn names_of(domain: &ParamDomain) -> Vec<&str> {
    if domain.kind == DomainKind::DateWindow {
        domain.name.split('+').collect()
    } else {
        vec![domain.name.as_str()]
    }
}

/// The check that the domains of the task fill the parameters of its signature, in order.
fn validate_signature(spec: &TaskSpec) -> Result<(), SpecError> {
    let mut expected: Vec<&str> = Vec::new();
    for domain in &spec.param_domains {
        let names = names_of(domain);
        if domain.kind == DomainKind::DateWindow && names.len() != 2 {
            return Err(SpecError::Invalid(format!(
                "the window {} names {} parameters, two are needed",
                domain.name,
                names.len()
            )));
        }
        expected.extend(names);
    }
    let actual: Vec<&str> = spec
        .param_specs
        .iter()
        .map(|parameter| parameter.name.as_str())
        .collect();
    if expected != actual {
        return Err(SpecError::Invalid(format!(
            "the domains of the task fill {expected:?}, the signature holds {actual:?}"
        )));
    }
    Ok(())
}

/// The lock file that belongs to a spec file: the file next to the directory of the specs.
#[must_use]
pub fn lock_path(spec_path: &Path) -> PathBuf {
    spec_path.parent().and_then(Path::parent).map_or_else(
        || PathBuf::from(LOCK_FILE_NAME),
        |directory| directory.join(LOCK_FILE_NAME),
    )
}

/// Read the task spec of a file.
///
/// The lock file next to the specs holds the defaults of the task: the time budget of one
/// statement and the tenants of the task.
///
/// # Errors
///
/// Returns [`SpecError`] when the file cannot be read, is not a task spec, or does not hold what
/// section 10 asks for.
pub fn load_spec(path: &Path) -> Result<TaskSpec, SpecError> {
    let text = fs::read_to_string(path)?;
    let raw: RawTaskToml = toml::from_str(&text)?;
    let lock = match read_lock_of(path) {
        Ok(lock) => Some(lock),
        Err(LockError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(SpecError::Lock(error)),
    };
    raw.hydrate(lock.as_ref())
}

/// Read the lock file that belongs to a spec file.
///
/// # Errors
///
/// Returns [`LockError`] when the file cannot be read or is not a lock file.
pub fn read_lock_of(spec_path: &Path) -> Result<TaskLock, LockError> {
    crate::lock::read_lock(&lock_path(spec_path))
}

/// Read the task spec of a file, with the lock of the tasks.
pub fn load_spec_with_lock(path: &Path, lock: &TaskLock) -> Result<TaskSpec, SpecError> {
    let text = fs::read_to_string(path)?;
    let raw: RawTaskToml = toml::from_str(&text)?;
    raw.hydrate(Some(lock))
}
