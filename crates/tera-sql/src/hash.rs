//! The canonical hash and the plan-shape hash (Dokumentasi.md sections 8.6 and 9.5).
//!
//! The canonical hash is SHA-256 over the parse tree of `pg_query`, after the location of every
//! node is erased, the aliases and the CTE names are renamed positionally, and the operands of
//! `=` and of `AND`/`OR` are sorted. The plan-shape hash is SHA-256 over the plan tree reduced to
//! its node types, its join types, its scan directions, its relation names, its index structure,
//! and the order of its children.

use std::collections::HashMap;
use std::fmt;
use std::hash::BuildHasher;

use pg_query::NodeEnum;
use pg_query::protobuf::Node;
use prost::Message as _;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tera_core::wire::IndexSpec;

use crate::tree;

/// The error of the canonical hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashError {
    /// The statement does not parse.
    Parse(String),
    /// The tree holds a node the traversal does not know.
    Unsupported(String),
}

impl From<tree::UnknownNode> for HashError {
    fn from(node: tree::UnknownNode) -> Self {
        Self::Unsupported(node.to_string())
    }
}

impl fmt::Display for HashError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(detail) => write!(formatter, "the statement does not parse: {detail}"),
            Self::Unsupported(detail) => write!(formatter, "the tree holds {detail}"),
        }
    }
}

impl std::error::Error for HashError {}

/// The canonical hash of one statement (section 9.5).
///
/// # Errors
///
/// Returns [`HashError`] when the statement does not parse or when the tree holds a node the
/// traversal does not know.
pub fn canonical_hash(sql: &str) -> Result<String, HashError> {
    let mut parsed =
        pg_query::parse(sql, 0).map_err(|error| HashError::Parse(error.to_string()))?;
    tree::walk_result(&mut parsed.protobuf, &mut |node| -> Result<(), HashError> {
        if let Some(kind) = node.node.as_mut() {
            zero_location(kind);
            zero_nested_location(kind);
        }
        Ok(())
    })?;
    let renames = alias_renames(&mut parsed.protobuf)?;
    tree::walk_result(&mut parsed.protobuf, &mut |node| -> Result<(), HashError> {
        apply_renames(node, &renames);
        Ok(())
    })?;
    tree::walk_result(&mut parsed.protobuf, &mut |node| -> Result<(), HashError> {
        sort_equality(node);
        Ok(())
    })?;
    tree::walk_result(&mut parsed.protobuf, &mut |node| -> Result<(), HashError> {
        if let Some(NodeEnum::BoolExpr(expression)) = node.node.as_mut() {
            expression
                .args
                .sort_by_cached_key(prost::Message::encode_to_vec);
        }
        Ok(())
    })?;
    for statement in &mut parsed.protobuf.stmts {
        statement.stmt_location = 0;
        statement.stmt_len = 0;
    }
    Ok(hex_sha256(&parsed.protobuf.encode_to_vec()))
}

/// The plan-shape hash of one plan (section 8.6).
///
/// The plan is the value of `EXPLAIN (FORMAT JSON)`; the index names are looked up in the
/// specification of the indexes of the candidate, so that the names of the validator never reach
/// the hash. Literals, costs, row estimates, aliases, and the index names are dropped.
#[must_use]
pub fn plan_shape_hash(
    plan: &Value,
    index_specs: &HashMap<String, IndexSpec, impl BuildHasher>,
) -> String {
    let shape = reduce_plan(plan, index_specs);
    let text = serde_json::to_string(&shape).expect("the shape of a plan is a JSON value");
    hex_sha256(text.as_bytes())
}

/// Erase the location of every node of the tree (section 9.5, step 1).
///
/// The locations follow the text of the statement, so two texts that differ only in spaces or in
/// comments would hash differently without this step.
fn zero_location(kind: &mut NodeEnum) {
    match kind {
        NodeEnum::AArrayExpr(node) => node.location = 0,
        NodeEnum::AConst(node) => node.location = 0,
        NodeEnum::AExpr(node) => node.location = 0,
        NodeEnum::Aggref(node) => node.location = 0,
        NodeEnum::ArrayCoerceExpr(node) => node.location = 0,
        NodeEnum::ArrayExpr(node) => node.location = 0,
        NodeEnum::BoolExpr(node) => node.location = 0,
        NodeEnum::BooleanTest(node) => node.location = 0,
        NodeEnum::CaseExpr(node) => node.location = 0,
        NodeEnum::CaseWhen(node) => node.location = 0,
        NodeEnum::CoalesceExpr(node) => node.location = 0,
        NodeEnum::CoerceToDomain(node) => node.location = 0,
        NodeEnum::CoerceToDomainValue(node) => node.location = 0,
        NodeEnum::CoerceViaIo(node) => node.location = 0,
        NodeEnum::CollateClause(node) => node.location = 0,
        NodeEnum::CollateExpr(node) => node.location = 0,
        NodeEnum::ColumnDef(node) => node.location = 0,
        NodeEnum::ColumnRef(node) => node.location = 0,
        NodeEnum::CommonTableExpr(node) => node.location = 0,
        NodeEnum::Constraint(node) => node.location = 0,
        NodeEnum::ConvertRowtypeExpr(node) => node.location = 0,
        NodeEnum::CtecycleClause(node) => node.location = 0,
        NodeEnum::CtesearchClause(node) => node.location = 0,
        NodeEnum::DeallocateStmt(node) => node.location = 0,
        NodeEnum::DefElem(node) => node.location = 0,
        NodeEnum::DistinctExpr(node) => node.location = 0,
        NodeEnum::FuncCall(node) => node.location = 0,
        NodeEnum::FuncExpr(node) => node.location = 0,
        NodeEnum::FunctionParameter(node) => node.location = 0,
        NodeEnum::GroupingFunc(node) => node.location = 0,
        NodeEnum::GroupingSet(node) => node.location = 0,
        NodeEnum::InferClause(node) => node.location = 0,
        NodeEnum::JsonAggConstructor(node) => node.location = 0,
        NodeEnum::JsonArrayConstructor(node) => node.location = 0,
        NodeEnum::JsonArrayQueryConstructor(node) => node.location = 0,
        NodeEnum::JsonBehavior(node) => node.location = 0,
        NodeEnum::JsonConstructorExpr(node) => node.location = 0,
        NodeEnum::JsonExpr(node) => node.location = 0,
        NodeEnum::JsonFormat(node) => node.location = 0,
        NodeEnum::JsonFuncExpr(node) => node.location = 0,
        NodeEnum::JsonIsPredicate(node) => node.location = 0,
        NodeEnum::JsonObjectConstructor(node) => node.location = 0,
        NodeEnum::JsonParseExpr(node) => node.location = 0,
        NodeEnum::JsonScalarExpr(node) => node.location = 0,
        NodeEnum::JsonSerializeExpr(node) => node.location = 0,
        NodeEnum::JsonTable(node) => node.location = 0,
        NodeEnum::JsonTableColumn(node) => node.location = 0,
        NodeEnum::JsonTablePathSpec(node) => node.location = 0,
        NodeEnum::MergeSupportFunc(node) => node.location = 0,
        NodeEnum::MinMaxExpr(node) => node.location = 0,
        NodeEnum::NamedArgExpr(node) => node.location = 0,
        NodeEnum::NullIfExpr(node) => node.location = 0,
        NodeEnum::NullTest(node) => node.location = 0,
        NodeEnum::OnConflictClause(node) => node.location = 0,
        NodeEnum::OpExpr(node) => node.location = 0,
        NodeEnum::Param(node) => node.location = 0,
        NodeEnum::ParamRef(node) => node.location = 0,
        NodeEnum::PartitionBoundSpec(node) => node.location = 0,
        NodeEnum::PartitionElem(node) => node.location = 0,
        NodeEnum::PartitionRangeDatum(node) => node.location = 0,
        NodeEnum::PartitionSpec(node) => node.location = 0,
        NodeEnum::PlassignStmt(node) => node.location = 0,
        NodeEnum::PublicationObjSpec(node) => node.location = 0,
        NodeEnum::RangeTableFunc(node) => node.location = 0,
        NodeEnum::RangeTableFuncCol(node) => node.location = 0,
        NodeEnum::RangeTableSample(node) => node.location = 0,
        NodeEnum::RangeVar(node) => node.location = 0,
        NodeEnum::RelabelType(node) => node.location = 0,
        NodeEnum::ResTarget(node) => node.location = 0,
        NodeEnum::ReturningOption(node) => node.location = 0,
        NodeEnum::RoleSpec(node) => node.location = 0,
        NodeEnum::RowExpr(node) => node.location = 0,
        NodeEnum::ScalarArrayOpExpr(node) => node.location = 0,
        NodeEnum::SetToDefault(node) => node.location = 0,
        NodeEnum::SortBy(node) => node.location = 0,
        NodeEnum::SqlvalueFunction(node) => node.location = 0,
        NodeEnum::SubLink(node) => node.location = 0,
        NodeEnum::TableFunc(node) => node.location = 0,
        NodeEnum::TransactionStmt(node) => node.location = 0,
        NodeEnum::TypeCast(node) => node.location = 0,
        NodeEnum::TypeName(node) => node.location = 0,
        NodeEnum::Var(node) => node.location = 0,
        NodeEnum::VariableSetStmt(node) => node.location = 0,
        NodeEnum::WindowDef(node) => node.location = 0,
        NodeEnum::WindowFunc(node) => node.location = 0,
        NodeEnum::WithClause(node) => node.location = 0,
        NodeEnum::XmlExpr(node) => node.location = 0,
        NodeEnum::XmlSerialize(node) => node.location = 0,
        _ => {}
    }
}

/// Erase the location of the nested messages a node holds (section 9.5, step 1).
///
/// The traversal of the crate descends into a nested message and walks its children, but it
/// never visits the message itself, so the location of such a message follows the text of the
/// statement. Two texts that differ only in spaces would then hash differently, and the
/// anonymizer of section 9.1 could not restore the canonical hash of a statement.
///
/// The messages below are the ones a query holds: the canonical hash is computed over the
/// query of a candidate and over the query of a task.
fn zero_nested_location(kind: &mut NodeEnum) {
    match kind {
        NodeEnum::SelectStmt(node) => zero_nested(node.with_clause.as_mut()),
        NodeEnum::InsertStmt(node) => zero_nested(node.with_clause.as_mut()),
        NodeEnum::UpdateStmt(node) => zero_nested(node.with_clause.as_mut()),
        NodeEnum::DeleteStmt(node) => zero_nested(node.with_clause.as_mut()),
        NodeEnum::MergeStmt(node) => zero_nested(node.with_clause.as_mut()),
        NodeEnum::CommonTableExpr(node) => {
            zero_nested(node.search_clause.as_mut());
            zero_nested(node.cycle_clause.as_mut());
        }
        NodeEnum::FuncCall(node) => zero_nested(node.over.as_mut()),
        NodeEnum::JsonAggConstructor(node) => zero_nested(node.over.as_mut()),
        NodeEnum::TypeCast(node) => zero_nested(node.type_name.as_mut()),
        NodeEnum::RangeTableFuncCol(node) => zero_nested(node.type_name.as_mut()),
        NodeEnum::JsonReturning(node) => zero_nested(node.format.as_mut()),
        NodeEnum::JsonValueExpr(node) => zero_nested(node.format.as_mut()),
        NodeEnum::JsonIsPredicate(node) => zero_nested(node.format.as_mut()),
        NodeEnum::JsonExpr(node) => {
            zero_nested(node.format.as_mut());
            zero_nested(node.on_empty.as_mut());
            zero_nested(node.on_error.as_mut());
        }
        NodeEnum::JsonFuncExpr(node) => {
            zero_nested(node.on_empty.as_mut());
            zero_nested(node.on_error.as_mut());
        }
        NodeEnum::JsonArrayQueryConstructor(node) => zero_nested(node.format.as_mut()),
        NodeEnum::JsonTable(node) => {
            zero_nested(node.pathspec.as_mut());
            zero_nested(node.on_error.as_mut());
        }
        NodeEnum::JsonTableColumn(node) => {
            zero_nested(node.type_name.as_mut());
            zero_nested(node.pathspec.as_mut());
            zero_nested(node.format.as_mut());
            zero_nested(node.on_empty.as_mut());
            zero_nested(node.on_error.as_mut());
        }
        _ => {}
    }
}

/// A nested message whose location the canonical hash erases (section 9.5, step 1).
trait ZeroLocation {
    /// Erase the location of the message.
    fn zero_location(&mut self);
}

/// Write the implementation of [`ZeroLocation`] for one message of the protobuf.
macro_rules! zero_location {
    ($name:ident) => {
        impl ZeroLocation for pg_query::protobuf::$name {
            fn zero_location(&mut self) {
                self.location = 0;
            }
        }
    };
}

zero_location!(CteCycleClause);
zero_location!(CteSearchClause);
zero_location!(JsonBehavior);
zero_location!(JsonFormat);
zero_location!(JsonTablePathSpec);
zero_location!(TypeName);
zero_location!(WithClause);
zero_location!(WindowDef);

impl<T: ZeroLocation> ZeroLocation for Box<T> {
    fn zero_location(&mut self) {
        (**self).zero_location();
    }
}

/// Erase the location of one nested message.
fn zero_nested<T: ZeroLocation>(node: Option<&mut T>) {
    if let Some(node) = node {
        node.zero_location();
    }
}

/// Rename the aliases and the CTE names positionally, in the order they appear (section 9.5,
/// step 2).
///
/// The first name that appears becomes `a0`, the second new name `a1`, and so on; a name that
/// appears again keeps its first canonical name. The map covers the table aliases and the CTE
/// names, because the prototype of section 9.5 treats both as a table alias.
fn alias_renames(
    parsed: &mut pg_query::protobuf::ParseResult,
) -> Result<HashMap<String, String>, HashError> {
    let mut names: Vec<String> = Vec::new();
    tree::walk_result(parsed, &mut |node| -> Result<(), HashError> {
        match node.node.as_ref() {
            Some(NodeEnum::CommonTableExpr(cte)) => names.push(cte.ctename.clone()),
            Some(NodeEnum::RangeVar(range)) => {
                if let Some(alias) = &range.alias {
                    names.push(alias.aliasname.clone());
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    let mut renames: HashMap<String, String> = HashMap::new();
    for name in names {
        let next = format!("a{}", renames.len());
        renames.entry(name).or_insert(next);
    }
    Ok(renames)
}

/// Write the canonical names of the aliases and the CTE names into the tree (section 9.5, step 2).
fn apply_renames(node: &mut Node, renames: &HashMap<String, String>) {
    match node.node.as_mut() {
        Some(NodeEnum::CommonTableExpr(cte)) => rename(&mut cte.ctename, renames),
        Some(NodeEnum::RangeVar(range)) => {
            if let Some(alias) = range.alias.as_mut() {
                rename(&mut alias.aliasname, renames);
            }
            if range.schemaname.is_empty() {
                rename(&mut range.relname, renames);
            }
        }
        Some(NodeEnum::ColumnRef(column)) => {
            if let [qualifier, _] = column.fields.as_mut_slice()
                && let Some(NodeEnum::String(name)) = qualifier.node.as_mut()
            {
                rename(&mut name.sval, renames);
            }
        }
        _ => {}
    }
}

/// Write the canonical name of one name, if the map holds it.
fn rename(name: &mut String, renames: &HashMap<String, String>) {
    if let Some(canonical) = renames.get(name.as_str()).cloned() {
        *name = canonical;
    }
}

/// Sort the operands of `=` after the renaming (section 9.5, step 3).
fn sort_equality(node: &mut Node) {
    let Some(NodeEnum::AExpr(expression)) = node.node.as_mut() else {
        return;
    };
    let equal = expression.name.iter().any(|operator| {
        matches!(
            operator.node.as_ref(),
            Some(NodeEnum::String(name)) if name.sval == "="
        )
    });
    if !equal {
        return;
    }
    if let (Some(left), Some(right)) = (expression.lexpr.as_mut(), expression.rexpr.as_mut())
        && left.encode_to_vec() > right.encode_to_vec()
    {
        std::mem::swap(left, right);
    }
}

/// The plan tree reduced to the shape of section 8.6.
fn reduce_plan(plan: &Value, index_specs: &HashMap<String, IndexSpec, impl BuildHasher>) -> Value {
    match plan {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| reduce_plan(item, index_specs))
                .collect(),
        ),
        Value::Object(object) => {
            if let Some(inner) = object.get("Plan") {
                return reduce_plan(inner, index_specs);
            }
            let mut shape = Map::new();
            for key in ["Node Type", "Join Type", "Scan Direction", "Relation Name"] {
                if let Some(value) = object.get(key) {
                    shape.insert(key.to_string(), value.clone());
                }
            }
            if let Some(name) = object.get("Index Name").and_then(Value::as_str)
                && let Some(spec) = index_specs.get(name)
            {
                shape.insert("Index Structure".to_string(), index_structure(spec));
            }
            if let Some(children) = object.get("Plans").and_then(Value::as_array) {
                shape.insert(
                    "Plans".to_string(),
                    Value::Array(
                        children
                            .iter()
                            .map(|child| reduce_plan(child, index_specs))
                            .collect(),
                    ),
                );
            }
            Value::Object(shape)
        }
        _ => Value::Null,
    }
}

/// The structure of one index, as section 8.6 reduces it.
fn index_structure(spec: &IndexSpec) -> Value {
    let columns: Vec<Value> = spec
        .columns
        .iter()
        .map(|column| {
            json!({
                "expression": normalise(&column.expr),
                "opclass": column.opclass.as_str(),
                "order": column.order,
                "nulls": column.nulls,
            })
        })
        .collect();
    json!({
        "method": spec.method,
        "columns": columns,
        "include": spec.include.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "where": spec.r#where.as_deref().map(normalise),
    })
}

/// The text of an expression with the case folded and the whitespace erased.
fn normalise(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Lowercase hex SHA-256 of `bytes`.
fn hex_sha256(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in &digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
