//! The types of the guard and of the index rules (Dokumentasi.md section 6.3).

use std::collections::{BTreeMap, BTreeSet};

use tera_core::error::RejectReason;

/// The outcome of one check of the guard (section 6.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardResult {
    /// Whether the statement passed the check.
    pub ok: bool,
    /// The reason the statement was refused, if it was.
    pub reason: Option<RejectReason>,
    /// What the check found.
    pub detail: Option<String>,
    /// The number of nodes of the parse tree.
    pub node_count: u32,
    /// The tables the statement reads.
    pub tables: BTreeSet<String>,
}

impl GuardResult {
    /// The result of a check that passed.
    #[must_use]
    pub fn accepted(node_count: u32, tables: BTreeSet<String>) -> Self {
        Self {
            ok: true,
            reason: None,
            detail: None,
            node_count,
            tables,
        }
    }

    /// The result of a check that refused the statement.
    #[must_use]
    pub fn rejected(
        reason: RejectReason,
        detail: impl Into<String>,
        node_count: u32,
        tables: BTreeSet<String>,
    ) -> Self {
        Self {
            ok: false,
            reason: Some(reason),
            detail: Some(detail.into()),
            node_count,
            tables,
        }
    }
}

/// One literal value of a parameter set (section 8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    /// An integer.
    Integer(i64),
    /// A number that is not an integer.
    Float(String),
    /// A text value.
    Text(String),
    /// A boolean.
    Boolean(bool),
    /// The null value.
    Null,
}

impl Literal {
    /// The value as it appears in SQL.
    #[must_use]
    pub fn to_sql(&self) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => value.clone(),
            Self::Boolean(value) => value.to_string(),
            Self::Text(value) => format!("'{}'", value.replace('\'', "''")),
            Self::Null => "NULL".to_string(),
        }
    }
}

/// One set of values of the parameters of a task (section 8.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParamSet {
    /// The value of every parameter, by name.
    pub values: BTreeMap<String, Literal>,
}

impl ParamSet {
    /// An empty set of values.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The set with one more value, for the tests.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: Literal) -> Self {
        self.values.insert(name.into(), value);
        self
    }

    /// Whether any set holds the value.
    #[must_use]
    pub fn any_holds(sets: &[Self], value: &Literal) -> bool {
        sets.iter()
            .any(|set| set.values.values().any(|held| held == value))
    }
}
