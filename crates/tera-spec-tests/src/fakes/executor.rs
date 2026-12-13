//! The executor double: an in-memory database and the comparison of the results.

use rusqlite::Connection;
use tera_scoring::constants::MAX_COMPARE_ROWS;

/// The error of the executor double.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SqliteError {
    /// The database refused the statement.
    Sql(String),
    /// The statement returned a column that is not a value.
    NotAValue,
}

impl From<rusqlite::Error> for SqliteError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error.to_string())
    }
}

/// The order of the rows of a comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// The rows may come in any order (section 8.4 step 5).
    Any,
    /// The rows have to come in the same order.
    Ordered,
}

/// One result: the column names and the rows of a statement.
///
/// Every cell is a text cell, so a comparison never depends on the type of the column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultSet {
    /// The names of the columns, in the order of the statement.
    pub columns: Vec<String>,
    /// The rows, in the order of the statement.
    pub rows: Vec<Vec<String>>,
}

impl ResultSet {
    /// The result of a statement with the given columns and rows.
    #[must_use]
    pub fn new(columns: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        Self { columns, rows }
    }
}

/// Compare two results the way the evaluator of section 8.4 step 5 does.
///
/// The cells are compared as text, a null cell matches a null cell and nothing else, a
/// numeric cell matches a numeric cell with the same value up to two decimals, and a
/// boolean cell matches a boolean cell with the same value. The comparison refuses more
/// rows than `MAX_COMPARE_ROWS`, so a runaway statement cannot be compared.
#[must_use]
pub fn results_equal(expected: &ResultSet, actual: &ResultSet, order: Order) -> bool {
    if expected.columns.len() != actual.columns.len() {
        return false;
    }
    if expected.rows.len() > MAX_COMPARE_ROWS || actual.rows.len() > MAX_COMPARE_ROWS {
        return false;
    }
    if expected.rows.len() != actual.rows.len() {
        return false;
    }
    let left: Vec<Vec<String>> = expected
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| normalise(cell.as_str())).collect())
        .collect();
    let right: Vec<Vec<String>> = actual
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| normalise(cell.as_str())).collect())
        .collect();
    match order {
        Order::Ordered => left == right,
        Order::Any => {
            let mut left = left;
            let mut right = right;
            left.sort();
            right.sort();
            left == right
        }
    }
}

/// The canonical form of one cell.
fn normalise(cell: &str) -> String {
    let trimmed = cell.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return "null".to_owned();
    }
    if let Some(value) = as_boolean(trimmed) {
        return value;
    }
    if let Some(value) = as_number(trimmed) {
        return value;
    }
    trimmed.to_owned()
}

/// The canonical form of a boolean cell, if the cell is one.
fn as_boolean(cell: &str) -> Option<String> {
    match cell.to_ascii_lowercase().as_str() {
        "t" | "true" => Some("true".to_owned()),
        "f" | "false" => Some("false".to_owned()),
        _ => None,
    }
}

/// The canonical form of a numeric cell, if the cell is one.
///
/// The value is rounded to two decimals, the way section 8.4 step 5 rounds a numeric
/// cell before it compares it.
fn as_number(cell: &str) -> Option<String> {
    let bytes = cell.as_bytes();
    let numeric = !bytes.is_empty()
        && bytes[0].is_ascii_digit()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b'.' || *byte == b'-' || *byte == b'+');
    if !numeric {
        return None;
    }
    let value: f64 = cell.parse().ok()?;
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 {
        return Some("0".to_owned());
    }
    let text = format!("{rounded:.2}");
    let text = match text.split_once('.') {
        Some((integer, fraction)) => {
            let fraction = fraction.trim_end_matches('0');
            if fraction.is_empty() {
                integer.to_owned()
            } else {
                format!("{integer}.{fraction}")
            }
        }
        None => text,
    };
    Some(text)
}

/// A database double: an in-memory SQLite database with a toy schema.
///
/// The schema holds a table of customers and a table of orders, which is enough for the
/// queries of the corpus that the evaluator accepts.
#[derive(Debug)]
pub struct SqliteExecutor {
    connection: Connection,
}

impl SqliteExecutor {
    /// A database with the toy schema.
    ///
    /// # Errors
    ///
    /// Returns `SqliteError::Sql` when the schema cannot be created.
    pub fn new() -> Result<Self, SqliteError> {
        let connection = Connection::open_in_memory()?;
        connection.execute_batch(
            "CREATE TABLE customer (
                c_custkey INTEGER PRIMARY KEY,
                c_name TEXT NOT NULL,
                c_regionkey INTEGER NOT NULL
             );
             CREATE TABLE orders (
                o_orderkey INTEGER PRIMARY KEY,
                o_custkey INTEGER NOT NULL,
                o_total REAL NOT NULL,
                o_status TEXT NOT NULL
             );
             INSERT INTO customer (c_custkey, c_name, c_regionkey) VALUES
                (1, 'alpha', 10),
                (2, 'beta', 20),
                (3, 'gamma', 10);
             INSERT INTO orders (o_orderkey, o_custkey, o_total, o_status) VALUES
                (100, 1, 25.5, 'shipped'),
                (200, 2, 40.0, 'open'),
                (300, 1, 12.25, 'shipped');",
        )?;
        Ok(Self { connection })
    }

    /// Run a statement and collect its rows.
    ///
    /// # Errors
    ///
    /// Returns `SqliteError::Sql` when the database refuses the statement.
    pub fn execute(&mut self, sql: &str) -> Result<ResultSet, SqliteError> {
        let mut statement = self.connection.prepare(sql)?;
        let columns: Vec<String> = statement.column_names().map(ToOwned::to_owned).collect();
        let mut rows = Vec::new();
        let mut query = statement.query([])?;
        while let Some(row) = query.next()? {
            let mut cells = Vec::with_capacity(columns.len());
            for index in 0..columns.len() {
                let value = match row.get_ref(index)? {
                    rusqlite::types::ValueRef::Null => "null".to_owned(),
                    rusqlite::types::ValueRef::Integer(value) => value.to_string(),
                    rusqlite::types::ValueRef::Real(value) => format!("{value}"),
                    rusqlite::types::ValueRef::Text(value)
                    | rusqlite::types::ValueRef::Blob(value) => {
                        String::from_utf8_lossy(value).into_owned()
                    }
                };
                cells.push(value);
            }
            rows.push(cells);
        }
        Ok(ResultSet::new(columns, rows))
    }
}
