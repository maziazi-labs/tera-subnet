//! The anonymizer of the SQL (Dokumentasi.md sections 6.4 and 9.1).
//!
//! The anonymizer rewrites the names of a statement and replaces its constants with parameters,
//! so that a statement can leave the machine of the customer without naming its tables, its
//! columns, its comments, or its values.
//!
//! The names are rewritten on the parse tree of `pg_query`, and the statement is written back
//! with `pg_query::deparse`, so that the comments of the statement disappear with the parsing
//! and the structure of the statement stays the structure of the original.
//!
//! The token of one name is the prefix of its class and ten hexadecimal digits of
//! HMAC-SHA256 over the salt of the run and the name (section 9.1). The salt stays on the
//! machine of the customer, so the same name always maps to the same token, and two names of the
//! same class never map to the same token.
//!
//! The invariants of the anonymizer: the canonical hash of the deanonymised statement is the
//! canonical hash of the original statement, and the anonymisation of one statement with one
//! salt always gives the same statement.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use pg_query::NodeEnum;
use pg_query::protobuf::Node;
use sha2::{Digest, Sha256};
use tera_core::wire::{Ident, IndexSpec, ParamSpec, PgType};

use crate::index;
use crate::tree;
use crate::types::{Literal, ParamSet};

/// The location of the tree marks a constant that stays as it is written.
///
/// The location of a node is the offset of the node in the text of the statement, so a negative
/// value that no offset ever takes marks the constant.
const KEPT_LOCATION: i32 = i32::MIN;

/// The number of hexadecimal digits of a token (section 9.1).
const TOKEN_DIGITS: usize = 10;

/// The error of the anonymizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnonError {
    /// The statement does not parse.
    Parse(String),
    /// The tree holds a node the anonymizer does not know.
    Unsupported(String),
    /// The statement calls a function the DDL defines.
    UdfUnsupported(String),
}

impl AnonError {
    /// The code of the error, as the command line prints it.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Parse(_) => "ANON_PARSE_ERROR",
            Self::Unsupported(_) => "ANON_UNSUPPORTED_NODE",
            Self::UdfUnsupported(_) => "ANON_UDF_UNSUPPORTED",
        }
    }
}

impl fmt::Display for AnonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(detail) => write!(formatter, "the statement does not parse: {detail}"),
            Self::Unsupported(detail) => {
                write!(
                    formatter,
                    "the tree holds a node the anonymizer does not know: {detail}"
                )
            }
            Self::UdfUnsupported(name) => {
                write!(
                    formatter,
                    "the statement calls the function {name} of the DDL"
                )
            }
        }
    }
}

impl std::error::Error for AnonError {}

impl From<tree::UnknownNode> for AnonError {
    fn from(node: tree::UnknownNode) -> Self {
        Self::Unsupported(node.to_string())
    }
}

/// The map of the tokens of one run (section 6.4).
///
/// The map never leaves the machine of the customer: it holds the names of the original
/// statement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenMap {
    /// The salt of the run; the tokens are derived from it.
    pub salt: Vec<u8>,
    /// The token of every schema, by name.
    pub schemas: BTreeMap<String, String>,
    /// The token of every table, by name.
    pub tables: BTreeMap<String, String>,
    /// The token of every column, by name.
    pub columns: BTreeMap<String, String>,
    /// The token of every alias, by name.
    pub aliases: BTreeMap<String, String>,
    /// The token of every CTE, by name.
    pub ctes: BTreeMap<String, String>,
    /// The token of every index, by name.
    pub indexes: BTreeMap<String, String>,
    /// The text of every constant of the statement, by parameter.
    pub literals: BTreeMap<String, String>,
}

impl TokenMap {
    /// The map of one class of names.
    fn class(&mut self, class: Class) -> &mut BTreeMap<String, String> {
        match class {
            Class::Schema => &mut self.schemas,
            Class::Table => &mut self.tables,
            Class::Column => &mut self.columns,
            Class::Alias => &mut self.aliases,
            Class::Cte => &mut self.ctes,
            Class::Index => &mut self.indexes,
        }
    }

    /// The map as JSON, for the file of the command line.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "salt": hex(&self.salt),
            "schemas": self.schemas,
            "tables": self.tables,
            "columns": self.columns,
            "aliases": self.aliases,
            "ctes": self.ctes,
            "indexes": self.indexes,
            "literals": self.literals,
        })
    }

    /// The map of a JSON file of the command line.
    ///
    /// # Errors
    ///
    /// Returns [`AnonError`] when the file does not hold a map.
    pub fn from_json(value: &serde_json::Value) -> Result<Self, AnonError> {
        let salt = value
            .get("salt")
            .and_then(serde_json::Value::as_str)
            .map_or_else(
                || Err(AnonError::Parse("the map holds no salt".to_string())),
                |text| {
                    unhex(text)
                        .ok_or_else(|| AnonError::Parse("the salt is not hexadecimal".to_string()))
                },
            )?;
        Ok(Self {
            salt,
            schemas: class_of(value, "schemas")?,
            tables: class_of(value, "tables")?,
            columns: class_of(value, "columns")?,
            aliases: class_of(value, "aliases")?,
            ctes: class_of(value, "ctes")?,
            indexes: class_of(value, "indexes")?,
            literals: class_of(value, "literals")?,
        })
    }
}

/// The map of one class of names, read from JSON.
fn class_of(value: &serde_json::Value, name: &str) -> Result<BTreeMap<String, String>, AnonError> {
    let Some(class) = value.get(name) else {
        return Ok(BTreeMap::new());
    };
    let Some(object) = class.as_object() else {
        return Err(AnonError::Parse(format!("the class {name} is not a map")));
    };
    let mut map = BTreeMap::new();
    for (key, item) in object {
        let Some(text) = item.as_str() else {
            return Err(AnonError::Parse(format!(
                "the token of {key} in the class {name} is not a text"
            )));
        };
        map.insert(key.clone(), text.to_string());
    }
    Ok(map)
}

/// The bundle of one anonymised statement (section 6.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnonymizedBundle {
    /// The anonymised DDL.
    pub ddl: Vec<String>,
    /// The anonymised statement.
    pub query: String,
    /// The parameters of the statement.
    pub param_specs: Vec<ParamSpec>,
    /// The values of the parameters; they stay on the machine of the customer.
    pub local_params: Vec<ParamSet>,
    /// The map of the tokens.
    pub mapping: TokenMap,
}

/// The classes of the names of the token scheme (section 9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// The name of a schema.
    Schema,
    /// The name of a table.
    Table,
    /// The name of a column.
    Column,
    /// The name of an alias.
    Alias,
    /// The name of a CTE.
    Cte,
    /// The name of an index.
    Index,
}

impl Class {
    /// The prefix of the tokens of the class.
    fn prefix(self) -> &'static str {
        match self {
            Self::Schema => "sch",
            Self::Table => "tbl",
            Self::Column => "col",
            Self::Alias => "a",
            Self::Cte => "cte",
            Self::Index => "ix",
        }
    }
}

/// Anonymise a statement and its DDL (section 6.4).
///
/// # Arguments
///
/// * `ddl` - the DDL of the statement; a comment statement is dropped.
/// * `query` - the statement of the customer.
/// * `salt` - the salt of the run; it stays on the machine of the customer.
///
/// # Errors
///
/// Returns [`AnonError`] when the statement does not parse, when the tree holds a node the
/// anonymizer does not know, or when the statement calls a function the DDL defines.
pub fn anonymize(ddl: &[String], query: &str, salt: &[u8]) -> Result<AnonymizedBundle, AnonError> {
    let functions = user_defined_functions(ddl)?;
    let mut scrubber = Scrubber::new(salt);
    scrubber.next_param = largest_param(query)? + 1;
    for statement in ddl {
        scrubber.next_param = scrubber.next_param.max(largest_param(statement)? + 1);
    }
    let query_text = scrubber.scrub(query, &functions)?;
    let mut ddl_texts = Vec::new();
    for statement in ddl {
        if let Some(text) = scrubber.scrub_ddl(statement, &functions)? {
            ddl_texts.push(text);
        }
    }
    Ok(AnonymizedBundle {
        ddl: ddl_texts,
        query: query_text,
        param_specs: scrubber.specs,
        local_params: vec![ParamSet {
            values: scrubber.values,
        }],
        mapping: scrubber.map,
    })
}

/// The functions the DDL defines (section 9.1).
///
/// A statement that calls one of them stops the anonymizer, because the body of the function
/// may hold a name the tokens do not hide.
fn user_defined_functions(ddl: &[String]) -> Result<BTreeSet<String>, AnonError> {
    let mut functions = BTreeSet::new();
    for statement in ddl {
        let mut parsed =
            pg_query::parse(statement, 0).map_err(|error| AnonError::Parse(error.to_string()))?;
        tree::walk_result(&mut parsed.protobuf, &mut |node| {
            if let Some(NodeEnum::CreateFunctionStmt(function)) = node.node.as_ref()
                && let Some(name) = function.funcname.last()
                && let Some(NodeEnum::String(text)) = name.node.as_ref()
            {
                functions.insert(text.sval.clone());
            }
            Ok::<(), AnonError>(())
        })?;
    }
    Ok(functions)
}

/// The scrubber of one run.
struct Scrubber<'a> {
    /// The salt of the run.
    salt: &'a [u8],
    /// The map of the tokens.
    map: TokenMap,
    /// The parameters of the statement.
    specs: Vec<ParamSpec>,
    /// The values of the parameters.
    values: BTreeMap<String, Literal>,
    /// The number of the next parameter.
    next_param: i32,
}

impl<'a> Scrubber<'a> {
    /// The scrubber of one run.
    fn new(salt: &'a [u8]) -> Self {
        Self {
            salt,
            map: TokenMap {
                salt: salt.to_vec(),
                ..TokenMap::default()
            },
            specs: Vec::new(),
            values: BTreeMap::new(),
            next_param: 1,
        }
    }

    /// Scrub one statement.
    fn scrub(&mut self, sql: &str, functions: &BTreeSet<String>) -> Result<String, AnonError> {
        let mut parsed =
            pg_query::parse(sql, 0).map_err(|error| AnonError::Parse(error.to_string()))?;
        let ctes = survey(&mut parsed.protobuf)?;
        tree::walk_result(&mut parsed.protobuf, &mut |node| {
            self.visit(node, functions, &ctes)
        })?;
        parsed
            .protobuf
            .deparse(pg_query::DeparseOptions::default())
            .map_err(|error| AnonError::Parse(error.to_string()))
    }

    /// Scrub one statement of the DDL.
    ///
    /// A comment statement is dropped, so the scrubber returns nothing for it.
    fn scrub_ddl(
        &mut self,
        sql: &str,
        functions: &BTreeSet<String>,
    ) -> Result<Option<String>, AnonError> {
        let parsed =
            pg_query::parse(sql, 0).map_err(|error| AnonError::Parse(error.to_string()))?;
        let is_comment = parsed.protobuf.stmts.iter().any(|statement| {
            matches!(
                statement.stmt.as_ref().and_then(|stmt| stmt.node.as_ref()),
                Some(NodeEnum::CommentStmt(_))
            )
        });
        if is_comment {
            return Ok(None);
        }
        Ok(Some(self.scrub(sql, functions)?))
    }

    /// Scrub one node of the tree.
    fn visit(
        &mut self,
        node: &mut Node,
        functions: &BTreeSet<String>,
        ctes: &BTreeSet<String>,
    ) -> Result<(), AnonError> {
        if let Some(replacement) = self.replace_constant(node)? {
            node.node = Some(replacement);
            return Ok(());
        }
        let Some(kind) = node.node.as_mut() else {
            return Ok(());
        };
        match kind {
            NodeEnum::ColumnRef(reference) => self.scrub_reference(reference, ctes),
            NodeEnum::RangeVar(var) => self.scrub_relation(var, ctes),
            NodeEnum::ResTarget(target) => self.scrub_name(Class::Alias, &mut target.name),
            NodeEnum::Alias(alias) => self.scrub_name(Class::Alias, &mut alias.aliasname),
            NodeEnum::CommonTableExpr(cte) => self.scrub_name(Class::Cte, &mut cte.ctename),
            NodeEnum::ColumnDef(def) => {
                self.scrub_name(Class::Column, &mut def.colname);
                def.raw_default = None;
            }
            NodeEnum::CreateStmt(stmt) => {
                if let Some(relation) = stmt.relation.as_mut() {
                    self.scrub_relation(relation, ctes);
                }
            }
            NodeEnum::CreateSchemaStmt(stmt) => {
                self.scrub_name(Class::Schema, &mut stmt.schemaname);
            }
            NodeEnum::IndexStmt(stmt) => {
                self.scrub_name(Class::Index, &mut stmt.idxname);
                if let Some(relation) = stmt.relation.as_mut() {
                    self.scrub_relation(relation, ctes);
                }
            }
            NodeEnum::AlterTableStmt(stmt) => {
                if let Some(relation) = stmt.relation.as_mut() {
                    self.scrub_relation(relation, ctes);
                }
            }
            NodeEnum::Constraint(constraint) => {
                self.scrub_name(Class::Index, &mut constraint.conname);
                constraint.raw_expr = None;
            }
            NodeEnum::CreateEnumStmt(stmt) => Self::scrub_enum(stmt),
            NodeEnum::TypeCast(cast) => self.scrub_cast(cast)?,
            NodeEnum::SelectStmt(select) => Self::keep_limits(select),
            NodeEnum::FuncCall(call) => Self::check_function(call, functions)?,
            _ => {}
        }
        Ok(())
    }

    /// Replace one constant of the tree with a parameter.
    fn replace_constant(&mut self, node: &mut Node) -> Result<Option<NodeEnum>, AnonError> {
        let Some(NodeEnum::AConst(constant)) = node.node.as_mut() else {
            return Ok(None);
        };
        if constant.location == KEPT_LOCATION {
            return Ok(None);
        }
        let constant = constant_of(constant);
        let kind = constant.kind;
        let number = self.next_param;
        self.next_param += 1;
        self.keep(constant, number, kind)?;
        Ok(Some(NodeEnum::ParamRef(pg_query::protobuf::ParamRef {
            number,
            location: 0,
        })))
    }

    /// Keep the value of one constant in the map of the run.
    fn keep(&mut self, constant: Constant, number: i32, kind: PgType) -> Result<(), AnonError> {
        let name = format!("p{number}");
        self.specs.push(ParamSpec {
            name: Ident::new(&name).map_err(|error| AnonError::Parse(error.to_string()))?,
            pg_type: kind,
        });
        self.values.insert(name, constant.value);
        self.map
            .literals
            .insert(format!("${number}"), constant.text);
        Ok(())
    }

    /// Scrub the names of one reference to a column.
    fn scrub_reference(
        &mut self,
        reference: &mut pg_query::protobuf::ColumnRef,
        ctes: &BTreeSet<String>,
    ) {
        let count = reference.fields.len();
        for (index, field) in reference.fields.iter_mut().enumerate() {
            let Some(NodeEnum::String(text)) = field.node.as_mut() else {
                continue;
            };
            let class = if ctes.contains(&text.sval) {
                Class::Cte
            } else {
                class_of_field(index, count)
            };
            let token = self.token(class, &text.sval);
            text.sval = token;
        }
    }

    /// Scrub the names of one relation.
    fn scrub_relation(&mut self, var: &mut pg_query::protobuf::RangeVar, ctes: &BTreeSet<String>) {
        if !var.schemaname.is_empty() {
            let token = self.token(Class::Schema, &var.schemaname);
            var.schemaname = token;
        }
        if !var.relname.is_empty() {
            let class = if ctes.contains(&var.relname) {
                Class::Cte
            } else {
                Class::Table
            };
            let token = self.token(class, &var.relname);
            var.relname = token;
        }
    }

    /// Scrub one name.
    fn scrub_name(&mut self, class: Class, name: &mut String) {
        if name.is_empty() {
            return;
        }
        let token = self.token(class, name);
        *name = token;
    }

    /// Scrub the labels of one enum.
    fn scrub_enum(stmt: &mut pg_query::protobuf::CreateEnumStmt) {
        for (index, value) in stmt.vals.iter_mut().enumerate() {
            if let Some(NodeEnum::String(text)) = value.node.as_mut() {
                text.sval = format!("enum_{}", index + 1);
            }
        }
    }

    /// Scrub the constant of one cast.
    ///
    /// The cast stays, so the type of the parameter is the type of the cast. An interval
    /// constant stays as it is written (section 9.1).
    fn scrub_cast(&mut self, cast: &mut pg_query::protobuf::TypeCast) -> Result<(), AnonError> {
        let name = cast_type_name(cast);
        let kind = name.as_deref().map_or(PgType::Text, pg_type_of);
        let Some(arg) = cast.arg.as_deref_mut() else {
            return Ok(());
        };
        let Some(NodeEnum::AConst(constant)) = arg.node.as_mut() else {
            return Ok(());
        };
        if name.as_deref() == Some("interval") {
            constant.location = KEPT_LOCATION;
            return Ok(());
        }
        let constant = constant_of(constant);
        let number = self.next_param;
        self.next_param += 1;
        self.keep(constant, number, kind)?;
        cast.arg = Some(Box::new(Node {
            node: Some(NodeEnum::ParamRef(pg_query::protobuf::ParamRef {
                number,
                location: 0,
            })),
        }));
        Ok(())
    }

    /// Keep the integer constants of the limit and of the offset as they are written.
    fn keep_limits(select: &mut pg_query::protobuf::SelectStmt) {
        keep_limit(select.limit_offset.as_deref_mut());
        keep_limit(select.limit_count.as_deref_mut());
    }

    /// Check the function one node calls.
    fn check_function(
        call: &mut pg_query::protobuf::FuncCall,
        functions: &BTreeSet<String>,
    ) -> Result<(), AnonError> {
        let Some(name) = call.funcname.last() else {
            return Ok(());
        };
        let Some(NodeEnum::String(text)) = name.node.as_ref() else {
            return Ok(());
        };
        if functions.contains(&text.sval) {
            return Err(AnonError::UdfUnsupported(text.sval.clone()));
        }
        Ok(())
    }

    /// The token of one name.
    fn token(&mut self, class: Class, name: &str) -> String {
        let salt = self.salt;
        let map = self.map.class(class);
        if let Some(token) = map.get(name) {
            return token.clone();
        }
        let mut attempt = 0_u32;
        loop {
            let candidate = derive_token(salt, class, name, attempt);
            if !map.values().any(|token| token == &candidate) {
                map.insert(name.to_string(), candidate.clone());
                return candidate;
            }
            attempt += 1;
        }
    }
}

/// The class of the name of one field of a reference.
///
/// The last field of a reference is the column, the field before it is the relation the
/// reference names, and the fields before that are the schemas.
fn class_of_field(index: usize, count: usize) -> Class {
    if index + 1 == count {
        Class::Column
    } else if index + 2 == count {
        Class::Alias
    } else if index + 3 == count {
        Class::Table
    } else {
        Class::Schema
    }
}

/// The names of the CTEs of a statement.
fn survey(parsed: &mut pg_query::protobuf::ParseResult) -> Result<BTreeSet<String>, AnonError> {
    let mut ctes = BTreeSet::new();
    tree::walk_result(parsed, &mut |node| {
        if let Some(NodeEnum::CommonTableExpr(cte)) = node.node.as_ref() {
            ctes.insert(cte.ctename.clone());
        }
        Ok::<(), AnonError>(())
    })?;
    Ok(ctes)
}

/// The largest number of a parameter that a statement uses.
///
/// The parameters of a run are numbered above that number, so that the parameter of the query
/// and the parameter of the DDL of the same run never take the same number.
fn largest_param(sql: &str) -> Result<i32, AnonError> {
    let mut parsed =
        pg_query::parse(sql, 0).map_err(|error| AnonError::Parse(error.to_string()))?;
    let mut largest = 0_i32;
    tree::walk_result(&mut parsed.protobuf, &mut |node| {
        if let Some(NodeEnum::ParamRef(param)) = node.node.as_ref() {
            largest = largest.max(param.number);
        }
        Ok::<(), AnonError>(())
    })?;
    Ok(largest)
}

/// Keep one integer constant of a limit as it is written.
fn keep_limit(node: Option<&mut Node>) {
    let Some(node) = node else {
        return;
    };
    let Some(NodeEnum::AConst(constant)) = node.node.as_mut() else {
        return;
    };
    if matches!(
        constant.val.as_ref(),
        Some(pg_query::protobuf::a_const::Val::Ival(_))
    ) {
        constant.location = KEPT_LOCATION;
    }
}

/// The name of the type of one cast.
fn cast_type_name(cast: &pg_query::protobuf::TypeCast) -> Option<String> {
    let names = &cast.type_name.as_ref()?.names;
    let name = names.last()?;
    let NodeEnum::String(text) = name.node.as_ref()? else {
        return None;
    };
    Some(text.sval.clone())
}

/// The type of one name of a type.
fn pg_type_of(name: &str) -> PgType {
    match name {
        "int2" | "int4" | "int" | "integer" | "smallint" => PgType::Int4,
        "int8" | "bigint" => PgType::Int8,
        "numeric" | "decimal" => PgType::Numeric,
        "float4" | "float8" | "real" | "double precision" => PgType::Float8,
        "varchar" => PgType::Varchar,
        "char" => PgType::Char,
        "uuid" => PgType::Uuid,
        "date" => PgType::Date,
        "timestamp" => PgType::Timestamp,
        "timestamptz" => PgType::Timestamptz,
        "bool" | "boolean" => PgType::Bool,
        "jsonb" => PgType::Jsonb,
        _ => PgType::Text,
    }
}

/// One constant of a statement.
struct Constant {
    /// The value of the constant.
    value: Literal,
    /// The type of the value.
    kind: PgType,
    /// The text of the constant, as it is written.
    text: String,
}

/// The constant of one node of the tree.
fn constant_of(constant: &pg_query::protobuf::AConst) -> Constant {
    match constant.val.as_ref() {
        Some(pg_query::protobuf::a_const::Val::Ival(number)) => Constant {
            value: Literal::Integer(i64::from(number.ival)),
            kind: PgType::Int4,
            text: number.ival.to_string(),
        },
        Some(pg_query::protobuf::a_const::Val::Fval(number)) => Constant {
            value: Literal::Float(number.fval.clone()),
            kind: PgType::Float8,
            text: number.fval.clone(),
        },
        Some(pg_query::protobuf::a_const::Val::Boolval(flag)) => Constant {
            value: Literal::Boolean(flag.boolval),
            kind: PgType::Bool,
            text: flag.boolval.to_string(),
        },
        Some(pg_query::protobuf::a_const::Val::Sval(text)) => Constant {
            value: Literal::Text(text.sval.clone()),
            kind: PgType::Text,
            text: quoted(&text.sval),
        },
        Some(pg_query::protobuf::a_const::Val::Bsval(_)) | None => Constant {
            value: Literal::Null,
            kind: PgType::Text,
            text: "null".to_string(),
        },
    }
}

/// One text of SQL as a quoted text.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The token of one name (section 9.1).
fn derive_token(salt: &[u8], class: Class, name: &str, attempt: u32) -> String {
    let message = if attempt == 0 {
        format!("{}:{name}", class.prefix())
    } else {
        format!("{}:{name}:{attempt}", class.prefix())
    };
    let digest = hmac_sha256(salt, message.as_bytes());
    format!("{}_{}", class.prefix(), hex_of(&digest, TOKEN_DIGITS))
}

/// The HMAC-SHA256 of a message, with the key of the run.
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0_u8; 64];
    if key.len() > block.len() {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner_pad = [0x36_u8; 64];
    let mut outer_pad = [0x5c_u8; 64];
    for index in 0..block.len() {
        inner_pad[index] ^= block[index];
        outer_pad[index] ^= block[index];
    }
    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_digest);
    let mut digest = [0_u8; 32];
    digest.copy_from_slice(&outer.finalize());
    digest
}

/// The hexadecimal text of the first digits of a digest.
fn hex_of(digest: &[u8], digits: usize) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(digits);
    for byte in digest {
        if out.len() >= digits {
            break;
        }
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// The hexadecimal text of the bytes.
fn hex(bytes: &[u8]) -> String {
    hex_of(bytes, bytes.len().saturating_mul(2))
}

/// The bytes of a hexadecimal text.
fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let text = std::str::from_utf8(pair).ok()?;
        bytes.push(u8::from_str_radix(text, 16).ok()?);
    }
    Some(bytes)
}

/// The text of one name, as the statement of the customer writes it.
///
/// A name with a capital letter was written between quotes, so it is written between quotes
/// again, or the parser folds it to lower case.
fn restore_text(name: &str) -> String {
    if name.chars().any(char::is_uppercase) {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_string()
    }
}

/// The tokens of the map, and the names they stand for.
fn reverse_map(mapping: &TokenMap) -> BTreeMap<String, String> {
    let mut reverse = BTreeMap::new();
    for class in [
        &mapping.schemas,
        &mapping.tables,
        &mapping.columns,
        &mapping.aliases,
        &mapping.ctes,
        &mapping.indexes,
    ] {
        for (name, token) in class {
            reverse.insert(token.clone(), restore_text(name));
        }
    }
    reverse
}

/// Write the original text of a statement back (section 6.4).
///
/// The tokens of the names and the parameters of the constants are written back, so that the
/// canonical hash of the statement is the canonical hash of the original one.
///
/// # Errors
///
/// Returns [`AnonError`] when the statement holds a token the map does not know.
pub fn deanonymize_sql(sql: &str, mapping: &TokenMap) -> Result<String, AnonError> {
    let reverse = reverse_map(mapping);
    let mut out = String::with_capacity(sql.len());
    let mut rest = sql;
    while !rest.is_empty() {
        if rest.starts_with('$') {
            let digits = rest[1..].chars().take_while(char::is_ascii_digit).count();
            if digits > 0 {
                let key = &rest[..=digits];
                if let Some(text) = mapping.literals.get(key) {
                    out.push_str(text);
                    rest = &rest[digits + 1..];
                    continue;
                }
            }
        }
        let first = rest.chars().next().unwrap_or_default();
        if is_word_char(first) {
            let length = rest.chars().take_while(|char| is_word_char(*char)).count();
            let word = &rest[..length];
            match reverse.get(word) {
                Some(original) => out.push_str(original),
                None => out.push_str(word),
            }
            rest = &rest[length..];
            continue;
        }
        out.push(first);
        rest = &rest[first.len_utf8()..];
    }
    Ok(out)
}

/// Whether one character is a character of a name.
fn is_word_char(char: char) -> bool {
    char.is_ascii_alphanumeric() || char == '_'
}

/// Write the DDL of an index with the names of the customer back (section 6.4).
///
/// # Errors
///
/// Returns [`AnonError`] when a name of the index is not a plain lowercase name.
pub fn deanonymize_index(spec: &IndexSpec, mapping: &TokenMap) -> Result<String, AnonError> {
    let reverse = reverse_map(mapping);
    let restored = IndexSpec {
        name: ident_of(&reverse, spec.name.as_str())?,
        table: ident_of(&reverse, spec.table.as_str())?,
        method: spec.method,
        columns: spec
            .columns
            .iter()
            .map(|column| tera_core::wire::IndexColumn {
                expr: restore_words(&column.expr, &reverse),
                opclass: column.opclass.clone(),
                order: column.order,
                nulls: column.nulls,
            })
            .collect(),
        include: spec
            .include
            .iter()
            .map(|name| ident_of(&reverse, name.as_str()))
            .collect::<Result<Vec<_>, _>>()?,
        r#where: spec
            .r#where
            .as_deref()
            .map(|text| restore_words(text, &reverse)),
    };
    Ok(index::render_index_ddl(&restored, restored.name.as_str()))
}

/// The identifier of one name of an index, with the name of the customer back.
fn ident_of(reverse: &BTreeMap<String, String>, name: &str) -> Result<Ident, AnonError> {
    let original = reverse.get(name).map_or(name, String::as_str);
    Ident::new(original).map_err(|error| AnonError::Parse(error.to_string()))
}

/// The text of one expression, with the names of the customer back.
fn restore_words(text: &str, reverse: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let first = rest.chars().next().unwrap_or_default();
        if is_word_char(first) {
            let length = rest.chars().take_while(|char| is_word_char(*char)).count();
            let word = &rest[..length];
            match reverse.get(word) {
                Some(original) => out.push_str(original),
                None => out.push_str(word),
            }
            rest = &rest[length..];
            continue;
        }
        out.push(first);
        rest = &rest[first.len_utf8()..];
    }
    out
}

/// The statements of a text of SQL.
#[must_use]
pub fn split_statements(sql: &str) -> Vec<String> {
    pg_query::split_with_parser(sql)
        .unwrap_or_default()
        .into_iter()
        .map(|statement| statement.trim().to_string())
        .filter(|statement| !statement.is_empty())
        .collect()
}
