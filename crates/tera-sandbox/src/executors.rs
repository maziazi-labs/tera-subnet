//! The executors of the sandbox (Dokumentasi.md section 6.5).
//!
//! An executor runs a statement and answers with the rows, with the plan, or with nothing
//! at all. The production executor runs the statement in the container of PostgreSQL 16,
//! and the double of the unit tests runs it in SQLite; both answer with the same shapes,
//! so that the comparison of two results never depends on the executor.

use std::fmt::Write;
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::Value;
use tera_core::types::{ColumnKind, ColumnSpec};
use tera_core::wire::ResultOrder;
use tera_scoring::constants::MAX_COMPARE_ROWS;

use crate::csv::parse_records;
use crate::decimal::Decimal;
use crate::runner::{DockerRunner, ExecOutcome, Output, Role};

/// One row of a result: the cells, in the order of the columns.
pub type Row = Vec<Option<String>>;

/// The error of an executor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecError {
    /// The database refused the statement.
    Failed(String),
    /// The statement did not finish in the time it was given.
    Timeout,
    /// The statement is outside the subset the executor accepts.
    Unsupported(String),
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(message) => write!(formatter, "the statement failed: {message}"),
            Self::Timeout => write!(formatter, "the statement did not finish in its time"),
            Self::Unsupported(message) => {
                write!(formatter, "the statement is not supported: {message}")
            }
        }
    }
}

impl std::error::Error for ExecError {}

/// The message of a statement that failed.
///
/// The message holds the code of the command of the container, because the code tells the
/// evaluator of section 8.7 that the process of the container was killed (137) and that the
/// failure is an `EXEC_ERROR` and not a refusal of the database.
fn failed(outcome: &ExecOutcome) -> String {
    let stderr = outcome.stderr.trim();
    if stderr.is_empty() {
        return format!("the statement failed with the code {}", outcome.status);
    }
    format!(
        "the statement failed with the code {}: {stderr}",
        outcome.status
    )
}

/// The executor of the statements of a task (section 6.5).
#[async_trait]
pub trait Executor: Send + Sync {
    /// The rows of a statement, as the text of the cells.
    async fn rows(&self, sql: &str, database: &str) -> Result<Vec<Row>, ExecError>;

    /// The plan of a statement, as the JSON of `EXPLAIN`.
    async fn explain(&self, sql: &str, database: &str) -> Result<Value, ExecError>;

    /// The DDL of a statement, which only the role of the builder may run.
    async fn ddl(&self, sql: &str, database: &str) -> Result<(), ExecError>;
}

/// The executor that runs the statements in the container of PostgreSQL 16.
#[derive(Debug, Clone)]
pub struct DockerExecExecutor {
    /// The runner of the container.
    runner: DockerRunner,
    /// The name of the container.
    container: String,
    /// The time budget of one statement of the reader, in milliseconds.
    reader_timeout_ms: u32,
}

impl DockerExecExecutor {
    /// The executor of a container.
    #[must_use]
    pub fn new(runner: DockerRunner, container: impl Into<String>, reader_timeout_ms: u32) -> Self {
        Self {
            runner,
            container: container.into(),
            reader_timeout_ms,
        }
    }

    /// The name of the container.
    #[must_use]
    pub fn container(&self) -> &str {
        &self.container
    }
}

#[async_trait]
impl Executor for DockerExecExecutor {
    async fn rows(&self, sql: &str, database: &str) -> Result<Vec<Row>, ExecError> {
        let outcome = self
            .runner
            .exec(
                &self.container,
                Role::Reader,
                database,
                sql,
                Output::Csv,
                self.reader_timeout_ms,
            )
            .await
            .map_err(exec_error)?;
        if !outcome.ok() {
            return Err(ExecError::Failed(failed(&outcome)));
        }
        Ok(parse_records(&outcome.stdout))
    }

    async fn explain(&self, sql: &str, database: &str) -> Result<Value, ExecError> {
        let statement = format!("EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON) {sql}");
        let outcome = self
            .runner
            .exec(
                &self.container,
                Role::Reader,
                database,
                &statement,
                Output::Text,
                self.reader_timeout_ms,
            )
            .await
            .map_err(exec_error)?;
        if !outcome.ok() {
            return Err(ExecError::Failed(failed(&outcome)));
        }
        let text = outcome.stdout.trim();
        let parsed: Value = serde_json::from_str(text)
            .map_err(|error| ExecError::Failed(format!("the plan is not JSON: {error}")))?;
        plan_of(&parsed)
    }

    async fn ddl(&self, sql: &str, database: &str) -> Result<(), ExecError> {
        let outcome = self
            .runner
            .exec(
                &self.container,
                Role::Builder,
                database,
                sql,
                Output::Text,
                crate::settings::BUILDER_STATEMENT_TIMEOUT_MS,
            )
            .await
            .map_err(exec_error)?;
        if !outcome.ok() {
            return Err(ExecError::Failed(failed(&outcome)));
        }
        Ok(())
    }
}

/// The error of the runner, as the error of an executor.
fn exec_error(error: crate::runner::SandboxError) -> ExecError {
    match error {
        crate::runner::SandboxError::Timeout { .. } => ExecError::Timeout,
        crate::runner::SandboxError::Docker { stderr, .. } => ExecError::Failed(stderr),
    }
}

/// The top node of the plan of an `EXPLAIN`.
fn plan_of(parsed: &Value) -> Result<Value, ExecError> {
    let Some(first) = parsed.get(0) else {
        return Err(ExecError::Failed("the plan holds no node".to_string()));
    };
    match first.get("Plan") {
        Some(plan) => Ok(plan.clone()),
        None => Ok(first.clone()),
    }
}

/// The words the double of the unit tests refuses.
///
/// The double runs the statements of the tests, so it refuses everything that PostgreSQL
/// accepts and SQLite does not, and everything that reads the host or writes the database.
const FORBIDDEN_WORDS: [&str; 45] = [
    "insert",
    "update",
    "delete",
    "drop",
    "create",
    "alter",
    "truncate",
    "grant",
    "revoke",
    "copy",
    "call",
    "do",
    "set",
    "reset",
    "vacuum",
    "analyze",
    "reindex",
    "cluster",
    "refresh",
    "comment",
    "security",
    "explain",
    "begin",
    "commit",
    "rollback",
    "prepare",
    "execute",
    "deallocate",
    "declare",
    "fetch",
    "import",
    "load",
    "dblink",
    "lo_import",
    "pg_sleep",
    "current_setting",
    "set_config",
    "nextval",
    "query_to_xml",
    "generate_series",
    "into",
    "for",
    "share",
    "with",
    "lock",
];

/// The characters the double of the unit tests refuses.
const FORBIDDEN_CHARACTERS: [char; 9] = ['$', '"', ';', '\\', '@', '#', ':', '`', '\u{0}'];

/// The executor that runs the statements of the unit tests, in SQLite.
///
/// The double accepts only the small ANSI subset the tests of the parity use; it is not a
/// translator, and it refuses a statement that leaves the subset.
#[derive(Debug)]
pub struct SqliteExecutor {
    /// The connection of the double.
    connection: Mutex<rusqlite::Connection>,
}

impl SqliteExecutor {
    /// The double of a connection.
    #[must_use]
    pub fn new(connection: rusqlite::Connection) -> Self {
        Self {
            connection: Mutex::new(connection),
        }
    }

    /// The double of a database in the memory.
    ///
    /// # Errors
    ///
    /// Returns [`ExecError`] when the database of the memory does not open.
    pub fn in_memory() -> Result<Self, ExecError> {
        let connection = rusqlite::Connection::open_in_memory()
            .map_err(|error| ExecError::Failed(error.to_string()))?;
        Ok(Self::new(connection))
    }

    /// Check that a statement stays in the subset the double accepts.
    ///
    /// # Errors
    ///
    /// Returns [`ExecError`] when the statement leaves the subset.
    pub fn check_supported(sql: &str) -> Result<(), ExecError> {
        let trimmed = sql.trim();
        if !trimmed.to_ascii_lowercase().starts_with("select") {
            return Err(ExecError::Unsupported(
                "the double runs only a SELECT".to_string(),
            ));
        }
        for character in FORBIDDEN_CHARACTERS {
            if trimmed.contains(character) {
                return Err(ExecError::Unsupported(format!(
                    "the double refuses the character {character:?}"
                )));
            }
        }
        for word in trimmed.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            let lower = word.to_ascii_lowercase();
            if lower.is_empty() {
                continue;
            }
            if lower.starts_with("pg_") {
                return Err(ExecError::Unsupported(format!(
                    "the double refuses the function {lower}"
                )));
            }
            if FORBIDDEN_WORDS.contains(&lower.as_str()) {
                return Err(ExecError::Unsupported(format!(
                    "the double refuses the word {lower}"
                )));
            }
        }
        Ok(())
    }
}

#[async_trait]
impl Executor for SqliteExecutor {
    async fn rows(&self, sql: &str, _database: &str) -> Result<Vec<Row>, ExecError> {
        Self::check_supported(sql)?;
        let connection = self
            .connection
            .lock()
            .map_err(|_| ExecError::Failed("the connection is poisoned".to_string()))?;
        let mut statement = connection
            .prepare(sql)
            .map_err(|error| ExecError::Failed(error.to_string()))?;
        let names: Vec<String> = statement.column_names().map(ToString::to_string).collect();
        let mut rows = statement
            .query([])
            .map_err(|error| ExecError::Failed(error.to_string()))?;
        let mut result: Vec<Row> = Vec::new();
        while let Some(row) = rows
            .next()
            .map_err(|error| ExecError::Failed(error.to_string()))?
        {
            let mut cells: Row = Vec::with_capacity(names.len());
            for at in 0..names.len() {
                let cell = match row.get_ref(at) {
                    Ok(rusqlite::types::ValueRef::Null) => None,
                    Ok(rusqlite::types::ValueRef::Integer(number)) => Some(number.to_string()),
                    Ok(rusqlite::types::ValueRef::Real(number)) => Some(number.to_string()),
                    Ok(rusqlite::types::ValueRef::Text(bytes)) => {
                        Some(String::from_utf8_lossy(bytes).into_owned())
                    }
                    Ok(rusqlite::types::ValueRef::Blob(bytes)) => {
                        let mut hex = String::with_capacity(bytes.len() * 2);
                        for byte in bytes {
                            let _ = write!(hex, "{byte:02x}");
                        }
                        Some(format!("\\x{hex}"))
                    }
                    Err(error) => return Err(ExecError::Failed(error.to_string())),
                };
                cells.push(cell);
            }
            result.push(cells);
        }
        Ok(result)
    }

    async fn explain(&self, sql: &str, _database: &str) -> Result<Value, ExecError> {
        Self::check_supported(sql)?;
        let connection = self
            .connection
            .lock()
            .map_err(|_| ExecError::Failed("the connection is poisoned".to_string()))?;
        let mut statement = connection
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .map_err(|error| ExecError::Failed(error.to_string()))?;
        let mut rows = statement
            .query([])
            .map_err(|error| ExecError::Failed(error.to_string()))?;
        let mut details: Vec<Value> = Vec::new();
        while let Some(row) = rows
            .next()
            .map_err(|error| ExecError::Failed(error.to_string()))?
        {
            let detail: String = row
                .get(3)
                .map_err(|error| ExecError::Failed(error.to_string()))?;
            details.push(Value::String(detail));
        }
        let mut map = serde_json::Map::new();
        map.insert(
            "Node Type".to_string(),
            Value::String("Query Plan".to_string()),
        );
        map.insert(
            "Plans".to_string(),
            Value::Array(
                details
                    .into_iter()
                    .map(|detail| {
                        let mut node = serde_json::Map::new();
                        node.insert("Node Type".to_string(), detail);
                        Value::Object(node)
                    })
                    .collect(),
            ),
        );
        Ok(Value::Object(map))
    }

    async fn ddl(&self, _sql: &str, _database: &str) -> Result<(), ExecError> {
        Err(ExecError::Unsupported(
            "the double builds no index".to_string(),
        ))
    }
}

/// Compare two results (section 8.4 step 5).
///
/// The cells are normalised by the kind of their column, the rows are compared in the order
/// the task defines, and more rows than the limit of the comparison is a mismatch.
#[must_use]
pub fn results_equal(a: &[Row], b: &[Row], columns: &[ColumnSpec], order: ResultOrder) -> bool {
    if a.len() != b.len() {
        return false;
    }
    if a.len() > MAX_COMPARE_ROWS {
        return false;
    }
    let Some(left) = a
        .iter()
        .map(|row| normalize_row(row, columns))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let Some(right) = b
        .iter()
        .map(|row| normalize_row(row, columns))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    match order {
        ResultOrder::Ordered => left == right,
        ResultOrder::Any => {
            let mut left = left;
            let mut right = right;
            left.sort();
            right.sort();
            left == right
        }
    }
}

/// Normalise the cells of a row by the kinds of the columns of the task.
///
/// The answer is `None` when the row does not hold the columns of the task, or when a cell
/// is not the value of its kind.
fn normalize_row(row: &Row, columns: &[ColumnSpec]) -> Option<Vec<Cell>> {
    if row.len() != columns.len() {
        return None;
    }
    let mut cells: Vec<Cell> = Vec::with_capacity(row.len());
    for (cell, column) in row.iter().zip(columns) {
        cells.push(normalize_cell(cell.as_deref(), *column)?);
    }
    Some(cells)
}

/// A normalised cell of a result.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cell {
    /// The cell is null.
    Null,
    /// The cell holds a value.
    Value(String),
}

/// Normalise one cell by the kind of its column.
///
/// The answer is `None` when the cell is not a value of its kind.
fn normalize_cell(cell: Option<&str>, column: ColumnSpec) -> Option<Cell> {
    let Some(text) = cell else {
        return Some(Cell::Null);
    };
    let normalized = match column.kind {
        ColumnKind::Int => text.trim().parse::<i64>().ok()?.to_string(),
        ColumnKind::Numeric => {
            let number = Decimal::parse(text).ok()?;
            number.round(column.round_digits.unwrap_or(2)).to_string()
        }
        ColumnKind::Text => text.to_string(),
        ColumnKind::Date => normalize_date(text)?,
        ColumnKind::Timestamp => normalize_timestamp(text)?,
        ColumnKind::Bool => match text.trim().to_ascii_lowercase().as_str() {
            "t" | "true" => "true".to_string(),
            "f" | "false" => "false".to_string(),
            _ => return None,
        },
    };
    Some(Cell::Value(normalized))
}

/// Normalise a date to the ISO 8601 form.
fn normalize_date(text: &str) -> Option<String> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(at, byte)| matches!(at, 4 | 7) || byte.is_ascii_digit())
    {
        return None;
    }
    Some(text.to_string())
}

/// Normalise a timestamp to the ISO 8601 form.
fn normalize_timestamp(text: &str) -> Option<String> {
    let text = text.trim();
    let (date, rest) = text.split_once([' ', 'T'])?;
    let date = normalize_date(date)?;
    let (time, zone) = match rest.find(['+', '-']) {
        Some(at) => (&rest[..at], Some(&rest[at..])),
        None => (rest, None),
    };
    if time.is_empty() {
        return None;
    }
    let mut parts = time.split(':');
    let hour = parts.next()?;
    let minute = parts.next()?;
    let second = parts.next().unwrap_or("00");
    if parts.next().is_some() {
        return None;
    }
    for part in [hour, minute, second] {
        let digits = part.split('.').next().unwrap_or(part);
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
    }
    let mut normalized = format!("{date}T{hour}:{minute}:{second}");
    if let Some(zone) = zone {
        normalized.push_str(&normalize_zone(zone));
    }
    Some(normalized)
}

/// Normalise the zone of a timestamp to the ISO 8601 form.
fn normalize_zone(zone: &str) -> String {
    let sign = &zone[..1];
    let rest = &zone[1..];
    if rest.contains(':') {
        return zone.to_string();
    }
    if rest.len() == 4 {
        return format!("{sign}{}:{}", &rest[..2], &rest[2..]);
    }
    format!("{sign}{rest}:00")
}

#[cfg(test)]
mod tests {
    use tera_core::types::{ColumnKind, ColumnSpec};

    use super::{ExecError, SqliteExecutor, results_equal};

    /// The columns of a result of one numeric column.
    fn columns() -> Vec<ColumnSpec> {
        vec![ColumnSpec {
            kind: ColumnKind::Numeric,
            round_digits: Some(2),
        }]
    }

    #[test]
    fn two_results_of_the_same_numbers_are_equal() {
        let left = vec![
            vec![Some("1.00".to_string())],
            vec![Some("2.00".to_string())],
        ];
        let right = vec![vec![Some("1".to_string())], vec![Some("2".to_string())]];
        assert!(
            results_equal(
                &left,
                &right,
                &columns(),
                tera_core::wire::ResultOrder::Ordered
            ),
            "the two results hold the same numbers"
        );
    }

    #[test]
    fn two_results_of_different_numbers_are_not_equal() {
        let left = vec![vec![Some("1.00".to_string())]];
        let right = vec![vec![Some("1.01".to_string())]];
        assert!(
            !results_equal(
                &left,
                &right,
                &columns(),
                tera_core::wire::ResultOrder::Ordered
            ),
            "the two results hold other numbers"
        );
    }

    #[test]
    fn a_null_and_an_empty_string_are_not_the_same() {
        let columns = vec![ColumnSpec {
            kind: ColumnKind::Text,
            round_digits: None,
        }];
        let left = vec![vec![None]];
        let right = vec![vec![Some(String::new())]];
        assert!(
            !results_equal(
                &left,
                &right,
                &columns,
                tera_core::wire::ResultOrder::Ordered
            ),
            "the null and the empty string are not the same"
        );
    }

    #[test]
    fn the_rows_of_an_unordered_result_are_compared_as_a_multiset() {
        let left = vec![vec![Some("1".to_string())], vec![Some("2".to_string())]];
        let right = vec![vec![Some("2".to_string())], vec![Some("1".to_string())]];
        assert!(
            results_equal(&left, &right, &columns(), tera_core::wire::ResultOrder::Any),
            "the rows hold the same numbers"
        );
        assert!(
            !results_equal(
                &left,
                &right,
                &columns(),
                tera_core::wire::ResultOrder::Ordered
            ),
            "the rows do not hold the same order"
        );
    }

    #[test]
    fn the_double_refuses_a_statement_out_of_the_subset() {
        for sql in [
            "DELETE FROM t",
            "SELECT pg_sleep(10)",
            "SELECT * FROM t; DROP TABLE t",
            "SELECT $1 FROM t",
            "SELECT * INTO other FROM t",
        ] {
            assert!(
                SqliteExecutor::check_supported(sql).is_err(),
                "the double refuses {sql}"
            );
        }
        assert!(
            SqliteExecutor::check_supported("SELECT id FROM t WHERE amount > 10 ORDER BY id")
                .is_ok(),
            "the double accepts the subset"
        );
    }

    #[test]
    fn the_error_of_a_statement_carries_its_message() {
        let error = ExecError::Failed("the statement failed".to_string());
        assert!(
            error.to_string().contains("the statement failed"),
            "the error carries the message: {error}"
        );
    }
}
