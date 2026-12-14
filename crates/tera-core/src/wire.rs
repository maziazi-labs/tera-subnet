//! Wire types of the miner protocol (Dokumentasi.md section 5.3).
//!
//! The types are authoritative: the validator, the miner, and the sidecar client speak them.
//! Structural validation lives here; the policy limits (three indexes, SQL bytes, allowed
//! methods) belong to the SQL guard so that a violation maps to its own reject reason
//! (section 5.5) instead of `RESPONSE_INVALID`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::error::ErrorCode;

/// The only schema version the miner accepts (section 5.1).
pub const SCHEMA_VERSION: &str = "1";

/// The longest rewritten statement, in characters (section 5.3).
pub const MAX_REWRITTEN_SQL_CHARS: usize = 200_000;

/// The longest note of a response, in characters (section 5.3).
pub const MAX_NOTES_CHARS: usize = 500;

/// The longest expression of an index column, in characters (section 5.3).
pub const MAX_INDEX_EXPR_CHARS: usize = 200;

/// The longest predicate of an index, in characters (section 5.3).
pub const MAX_INDEX_WHERE_CHARS: usize = 1_000;

/// The most columns one index may have (section 5.3).
pub const MAX_INDEX_COLUMNS: usize = 16;

/// The most new indexes one solution may carry (section 5.3).
pub const MAX_SOLUTION_INDEXES: usize = 32;

/// The most public parameter sets one request may carry (section 5.3).
pub const MAX_PUBLIC_PARAM_SETS: usize = 5;

/// The operator class of an index column when the request does not name one.
pub const DEFAULT_OPCLASS: &str = "default";

/// Why a name is not a valid SQL name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    /// The name is empty.
    Empty,
    /// The name is longer than 63 characters.
    TooLong {
        /// The length of the rejected name.
        length: usize,
    },
    /// The name does not start with a lowercase letter or an underscore.
    BadStart,
    /// The name holds a character that is not a lowercase letter, a digit, or an underscore.
    BadCharacter,
}

/// A name that is not a valid SQL name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidName {
    /// The rejected value.
    pub value: String,
    /// Why it was rejected.
    pub reason: NameError,
}

impl std::fmt::Display for NameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "the name is empty"),
            Self::TooLong { length } => {
                write!(
                    formatter,
                    "the name has {length} characters, at most 63 are allowed"
                )
            }
            Self::BadStart => write!(
                formatter,
                "the name starts with a character that is not a lowercase letter or an underscore"
            ),
            Self::BadCharacter => write!(
                formatter,
                "the name holds a character that is not a lowercase letter, a digit, or an underscore"
            ),
        }
    }
}

impl std::fmt::Display for InvalidName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{:?} is not a valid name: {}",
            self.value, self.reason
        )
    }
}

impl std::error::Error for InvalidName {}

/// Check a name against the rules of a plain SQL name.
///
/// The rules are the ones of [`Ident`] and of [`Opclass`]; the index rules of the guard read
/// them, so that a name that is not a plain name never reaches a statement.
///
/// # Errors
///
/// Returns [`InvalidName`] when the name is empty, too long, or holds a character that a
/// plain name does not hold.
#[must_use = "the result carries the reason the name is refused"]
pub fn check_name(value: String) -> Result<String, InvalidName> {
    let length = value.chars().count();
    let reason = if value.is_empty() {
        NameError::Empty
    } else if length > 63 {
        NameError::TooLong { length }
    } else if !value
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first == '_')
    {
        NameError::BadStart
    } else if !value.chars().all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
    }) {
        NameError::BadCharacter
    } else {
        return Ok(value);
    };
    Err(InvalidName { value, reason })
}

/// A SQL identifier: a lowercase name of at most 63 characters (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct Ident(String);

impl<'de> Deserialize<'de> for Ident {
    /// Read an identifier from the wire, refusing a name that is not a plain name.
    ///
    /// The name of an index column reaches the DDL of the index, so a name that is not a
    /// plain name is refused here, before it reaches a statement.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        check_name(raw)
            .map(Self)
            .map_err(<D::Error as serde::de::Error>::custom)
    }
}

impl Ident {
    /// The longest identifier PostgreSQL accepts.
    pub const MAX_LEN: usize = 63;

    /// Build an identifier, rejecting a name that is not a plain lowercase name.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidName> {
        check_name(value.into()).map(Self)
    }

    /// The identifier as a string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Ident {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The operator class of an index column, for example `int8_ops` (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct Opclass(String);

impl<'de> Deserialize<'de> for Opclass {
    /// Read an operator class from the wire, refusing a name that is not a plain name.
    ///
    /// The operator class reaches the DDL of the index, so a name that is not a plain name
    /// is refused here, before it reaches a statement.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        check_name(raw)
            .map(Self)
            .map_err(<D::Error as serde::de::Error>::custom)
    }
}

impl Opclass {
    /// Build an operator class, rejecting a name that is not a plain lowercase name.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidName> {
        check_name(value.into()).map(Self)
    }

    /// The operator class as a string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the operator class is the default one.
    #[must_use]
    pub fn is_default(&self) -> bool {
        is_default_opclass(self)
    }
}

impl std::fmt::Display for Opclass {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The type of a bound parameter (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PgType {
    /// `int4`.
    Int4,
    /// `int8`.
    Int8,
    /// `numeric`.
    Numeric,
    /// `float8`.
    Float8,
    /// `text`.
    Text,
    /// `varchar`.
    Varchar,
    /// `char`.
    Char,
    /// `uuid`.
    Uuid,
    /// `date`.
    Date,
    /// `timestamp`.
    Timestamp,
    /// `timestamptz`.
    Timestamptz,
    /// `bool`.
    Bool,
    /// `jsonb`.
    Jsonb,
}

/// Whether the rows of the result have an order (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ResultOrder {
    /// The rows may come in any order.
    Any,
    /// The rows come in the order the query defines.
    Ordered,
}

/// The method of an index (section 5.3).
///
/// The type accepts every method PostgreSQL knows; the guard allows only `btree`, `gin`, and
/// `brin` (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum IndexMethod {
    /// `btree`.
    Btree,
    /// `gin`.
    Gin,
    /// `brin`.
    Brin,
    /// `gist`.
    Gist,
    /// `hash`.
    Hash,
}

/// The sort order of an index column (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    /// Ascending.
    #[default]
    Asc,
    /// Descending.
    Desc,
}

impl SortOrder {
    /// Whether the order is the default one.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Asc
    }
}

/// Where the null values of an index column go (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum NullsOrder {
    /// Nulls first.
    First,
    /// Nulls last.
    Last,
}

/// The schema version of a request or a response (section 5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SchemaVersion(String);

impl SchemaVersion {
    /// The only version the miner accepts.
    pub const CURRENT: &'static str = SCHEMA_VERSION;

    /// The current schema version.
    #[must_use]
    pub fn current() -> Self {
        Self(Self::CURRENT.to_string())
    }

    /// Build a version; an empty string is not a version.
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if value.is_empty() {
            None
        } else {
            Some(Self(value))
        }
    }

    /// The version as a string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SchemaVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A bound parameter of a task (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParamSpec {
    /// The name of the parameter; the statement refers to it as `$1`, `$2`, and so on.
    pub name: Ident,
    /// The PostgreSQL type of the parameter.
    pub pg_type: PgType,
}

/// One column of an index (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IndexColumn {
    /// The expression the index sorts on.
    pub expr: String,
    /// The operator class of the expression.
    #[serde(
        default = "default_opclass",
        skip_serializing_if = "Opclass::is_default"
    )]
    pub opclass: Opclass,
    /// The sort order of the expression.
    #[serde(default, skip_serializing_if = "SortOrder::is_default")]
    pub order: SortOrder,
    /// Where the null values go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nulls: Option<NullsOrder>,
}

fn default_opclass() -> Opclass {
    Opclass(DEFAULT_OPCLASS.to_string())
}

fn is_default_opclass(opclass: &Opclass) -> bool {
    opclass.as_str() == DEFAULT_OPCLASS
}

impl IndexColumn {
    /// Check the structure of the column (section 5.3).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the expression is empty or too long.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.expr.trim().is_empty() {
            return Err(ValidationError::new("expr", "the expression is empty"));
        }
        if self.expr.chars().count() > MAX_INDEX_EXPR_CHARS {
            return Err(ValidationError::new(
                "expr",
                format!("the expression is longer than {MAX_INDEX_EXPR_CHARS} characters"),
            ));
        }
        Ok(())
    }
}

/// One index of a solution (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IndexSpec {
    /// The name of the index; the validator assigns `px_1`, `px_2`, and so on.
    pub name: Ident,
    /// The table the index belongs to.
    pub table: Ident,
    /// The method of the index.
    pub method: IndexMethod,
    /// The columns of the index, at least one and at most 16.
    pub columns: Vec<IndexColumn>,
    /// The columns the index carries without sorting them.
    #[serde(default)]
    pub include: Vec<Ident>,
    /// The predicate of a partial index.
    #[serde(default)]
    pub r#where: Option<String>,
}

impl IndexSpec {
    /// The predicate of the index, if it has one.
    #[must_use]
    pub fn where_clause(&self) -> Option<&str> {
        self.r#where.as_deref()
    }

    /// Check the structure of the index (section 5.3).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the index has no column, too many columns, or a
    /// predicate that is too long.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.columns.is_empty() {
            return Err(ValidationError::new("columns", "the index has no column"));
        }
        if self.columns.len() > MAX_INDEX_COLUMNS {
            return Err(ValidationError::new(
                "columns",
                format!("the index has more than {MAX_INDEX_COLUMNS} columns"),
            ));
        }
        for column in &self.columns {
            column.validate()?;
        }
        if let Some(predicate) = &self.r#where
            && predicate.chars().count() > MAX_INDEX_WHERE_CHARS
        {
            return Err(ValidationError::new(
                "where",
                format!("the predicate is longer than {MAX_INDEX_WHERE_CHARS} characters"),
            ));
        }
        Ok(())
    }
}

/// The answer of a miner: a statement and the indexes it adds (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Solution {
    /// The rewritten statement.
    pub rewritten_sql: String,
    /// The complete set of indexes added to the original schema.
    #[serde(default)]
    pub new_indexes: Vec<IndexSpec>,
}

impl Solution {
    /// Check the structure of the solution (section 5.3).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the statement is empty or too long, when the solution
    /// carries too many indexes, or when one index is malformed.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.rewritten_sql.trim().is_empty() {
            return Err(ValidationError::new(
                "rewritten_sql",
                "the statement is empty",
            ));
        }
        if self.rewritten_sql.chars().count() > MAX_REWRITTEN_SQL_CHARS {
            return Err(ValidationError::new(
                "rewritten_sql",
                format!("the statement is longer than {MAX_REWRITTEN_SQL_CHARS} characters"),
            ));
        }
        if self.new_indexes.len() > MAX_SOLUTION_INDEXES {
            return Err(ValidationError::new(
                "new_indexes",
                format!("the solution carries more than {MAX_SOLUTION_INDEXES} indexes"),
            ));
        }
        for index in &self.new_indexes {
            index.validate()?;
        }
        Ok(())
    }
}

/// The limits of the task; the values are an echo of the constants (section 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// The most indexes the validator accepts.
    pub max_new_indexes: u32,
    /// The most bytes the statement may have.
    pub max_sql_bytes: u32,
    /// The time budget of one statement, in milliseconds.
    pub statement_timeout_ms: u32,
}

/// The request the validator sends to a miner (section 5.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptimizeRequest {
    /// The version of the wire format.
    pub schema_version: SchemaVersion,
    /// The identifier of the request; the answer repeats it.
    pub request_id: Uuid,
    /// The task of the round.
    pub task_id: String,
    /// The round of the task.
    pub round_id: u64,
    /// The deadline of the round, in milliseconds since the epoch.
    pub deadline_unix_ms: u64,
    /// The dataset image, pinned by digest.
    pub dataset_id: String,
    /// The DDL of the original schema.
    pub ddl: Vec<String>,
    /// The parameters of the task; the statement refers to them as `$1`, `$2`, and so on.
    pub param_specs: Vec<ParamSpec>,
    /// The public parameter sets; at most five, the MVP sends two.
    pub public_params: Vec<Map<String, Value>>,
    /// Whether the rows of the result have an order.
    pub result_order: ResultOrder,
    /// The anchor: the original query without new indexes.
    pub baseline: Solution,
    /// The plan of the anchor on the first public parameter set.
    #[serde(default)]
    pub baseline_plan: Option<Value>,
    /// The champion of the task, as a reference only (section 7.7).
    #[serde(default)]
    pub champion: Option<Solution>,
    /// The buffers of the champion, as a reference only (section 7.7).
    #[serde(default)]
    pub champion_buffers: Option<u64>,
    /// The limits of the task.
    pub limits: Limits,
}

impl OptimizeRequest {
    /// Check the structure of the request (section 5.3).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the schema version is not the current one, when the
    /// request carries no public parameter set or more than five, or when the baseline is
    /// malformed.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.schema_version.as_str() != SCHEMA_VERSION {
            return Err(ValidationError::new(
                "schema_version",
                format!(
                    "the schema version is {}, it must be {SCHEMA_VERSION}",
                    self.schema_version
                ),
            ));
        }
        if self.public_params.is_empty() {
            return Err(ValidationError::new(
                "public_params",
                "the request carries no public parameter set",
            ));
        }
        if self.public_params.len() > MAX_PUBLIC_PARAM_SETS {
            return Err(ValidationError::new(
                "public_params",
                format!(
                    "the request carries more than {MAX_PUBLIC_PARAM_SETS} public parameter sets"
                ),
            ));
        }
        self.baseline.validate()?;
        if let Some(champion) = &self.champion {
            champion.validate()?;
        }
        Ok(())
    }
}

/// The answer of a miner (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptimizeResponse {
    /// The version of the wire format.
    pub schema_version: SchemaVersion,
    /// The identifier of the request this answers.
    pub request_id: Uuid,
    /// The task of the round.
    pub task_id: String,
    /// The round of the task.
    pub round_id: u64,
    /// The answer.
    pub solution: Solution,
    /// A note for the operator; the scoring ignores it.
    #[serde(default)]
    pub notes: Option<String>,
}

impl OptimizeResponse {
    /// Check the structure of the response (section 5.3).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the schema version is not the current one, when the
    /// solution is malformed, or when the note is too long.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.schema_version.as_str() != SCHEMA_VERSION {
            return Err(ValidationError::new(
                "schema_version",
                format!(
                    "the schema version is {}, it must be {SCHEMA_VERSION}",
                    self.schema_version
                ),
            ));
        }
        self.solution.validate()?;
        if let Some(notes) = &self.notes
            && notes.chars().count() > MAX_NOTES_CHARS
        {
            return Err(ValidationError::new(
                "notes",
                format!("the note is longer than {MAX_NOTES_CHARS} characters"),
            ));
        }
        Ok(())
    }
}

/// The body of an error envelope (section 5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorBody {
    /// The code of the failure.
    pub code: ErrorCode,
    /// A human readable message.
    pub message: String,
    /// The identifier of the request.
    pub request_id: String,
    /// Whether the client may repeat the request.
    pub retryable: bool,
    /// The details of the failure, empty when there are none.
    #[serde(default)]
    pub details: Map<String, Value>,
}

/// The envelope every non-2xx answer carries (section 5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorEnvelope {
    /// The failure.
    pub error: ErrorBody,
}

/// A structural validation failure of a wire type (section 5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    /// The field that failed.
    pub field: String,
    /// Why it failed.
    pub message: String,
}

impl ValidationError {
    /// A failure of one field.
    #[must_use]
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.field, self.message)
    }
}

impl std::error::Error for ValidationError {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Ident, IndexSpec, Opclass};

    #[test]
    fn an_identifier_that_is_not_a_name_is_refused() {
        for name in [
            "",
            "Bad Name",
            "1tenant",
            "tenant-id",
            "tenant;drop",
            "tenant\"",
            &"a".repeat(64),
        ] {
            let refused = serde_json::from_value::<Ident>(json!(name));
            assert!(
                refused.is_err(),
                "the identifier {name:?} is refused when it is read from the wire"
            );
        }
    }

    #[test]
    fn an_operator_class_that_is_not_a_name_is_refused() {
        for name in ["", "Int8 Ops", "ops;", "1ops"] {
            let refused = serde_json::from_value::<Opclass>(json!(name));
            assert!(
                refused.is_err(),
                "the operator class {name:?} is refused when it is read from the wire"
            );
        }
    }

    #[test]
    fn a_plain_name_is_read_from_the_wire() {
        let ident: Ident = serde_json::from_value(json!("tenant_id")).expect("the identifier");
        assert_eq!(ident.as_str(), "tenant_id");
        let opclass: Opclass =
            serde_json::from_value(json!("int8_ops")).expect("the operator class");
        assert_eq!(opclass.as_str(), "int8_ops");
    }

    #[test]
    fn an_index_with_a_hostile_include_column_is_refused() {
        let spec = json!({
            "name": "px_1",
            "table": "app_txn",
            "method": "btree",
            "columns": [{ "expr": "tenant_id" }],
            "include": ["amount) ; drop table app_txn ; --"]
        });
        let refused = serde_json::from_value::<IndexSpec>(spec);
        assert!(
            refused.is_err(),
            "the index with a hostile include column is refused when it is read from the wire"
        );
    }
}
