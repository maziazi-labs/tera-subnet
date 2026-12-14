//! The index rules of the guard (Dokumentasi.md section 6.3).
//!
//! A candidate sends the structure of its indexes, never the text of a `CREATE INDEX`
//! statement, so the validator builds the DDL itself and the text of the miner never reaches
//! PostgreSQL.

use std::collections::{BTreeMap, BTreeSet};

use pg_query::{NodeEnum, NodeRef};
use tera_core::error::RejectReason;
use tera_core::types::TaskSpec;
use tera_core::wire::{IndexMethod, IndexSpec};

use crate::types::{GuardResult, Literal, ParamSet};

/// The most indexes a candidate may add (section 6.3).
pub const MAX_NEW_INDEXES: usize = 3;

/// The most key columns an index may hold (section 6.3).
pub const MAX_KEY_COLUMNS: usize = 4;

/// The most columns an index may carry without sorting them (section 6.3).
pub const MAX_INCLUDE_COLUMNS: usize = 4;

/// The name of the key of an index whose expression the rules refuse.
///
/// The rules refuse such an expression before the DDL is built, so the name is never built
/// for an index that passed the check. It keeps the text of the miner out of the statement
/// in every other case, and no column of a task carries it.
const INVALID_KEY: &str = "pgfin_invalid_key";

/// The shape of the key of an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyForm {
    /// A plain column.
    Column,
    /// `lower(col)` on a text column.
    Lower,
    /// `date_trunc('day', col)` on a timestamp column.
    DateTrunc,
}

/// Check every index of a candidate (section 6.3).
///
/// More than three indexes are refused before any sandbox is opened, so the result holds one
/// entry in that case.
///
/// # Arguments
///
/// * `specs` - the indexes of the candidate.
/// * `query_tables` - the tables the query of the candidate reads.
/// * `public_params` - the values of the public parameter sets.
/// * `task` - the task the candidate answers.
#[must_use]
pub fn check_indexes(
    specs: &[IndexSpec],
    query_tables: &BTreeSet<String>,
    public_params: &[ParamSet],
    task: &TaskSpec,
) -> Vec<GuardResult> {
    if specs.len() > MAX_NEW_INDEXES {
        return vec![GuardResult::rejected(
            RejectReason::IndexLimitExceeded,
            format!(
                "the answer adds {} indexes and the limit is {MAX_NEW_INDEXES}",
                specs.len()
            ),
            0,
            BTreeSet::new(),
        )];
    }
    let column_types = column_types(task);
    specs
        .iter()
        .map(|spec| check_index(spec, &column_types, query_tables, public_params))
        .collect()
}

/// Check one index of a candidate (section 6.3).
///
/// # Arguments
///
/// * `spec` - the index of the candidate.
/// * `column_types` - the type of every column of the schema of the task.
/// * `query_tables` - the tables the query of the candidate reads.
/// * `public_params` - the values of the public parameter sets.
#[must_use]
pub fn check_index(
    spec: &IndexSpec,
    column_types: &BTreeMap<String, String>,
    query_tables: &BTreeSet<String>,
    public_params: &[ParamSet],
) -> GuardResult {
    let refused = |detail: String| {
        GuardResult::rejected(RejectReason::IndexNotAllowed, detail, 0, BTreeSet::new())
    };
    if matches!(spec.method, IndexMethod::Gist | IndexMethod::Hash) {
        return refused(format!(
            "the method {} is not allowed",
            method_name(spec.method)
        ));
    }
    if !query_tables.contains(spec.table.as_str()) {
        return refused(format!(
            "the table {} is not a table the query reads",
            spec.table
        ));
    }
    if spec.columns.is_empty() || spec.columns.len() > MAX_KEY_COLUMNS {
        return refused(format!(
            "the index holds {} key columns and the limit is {MAX_KEY_COLUMNS}",
            spec.columns.len()
        ));
    }
    for column in &spec.columns {
        if let Some(detail) = check_key(spec, column, column_types) {
            return refused(detail);
        }
    }
    if let Some(detail) = check_options(spec) {
        return refused(detail);
    }
    if let Some(detail) = check_predicate(spec, public_params) {
        return refused(detail);
    }
    GuardResult::accepted(0, BTreeSet::new())
}

/// The rules on the key of an index: the shape of the expression, the type of the column, and
/// the operator class.
fn check_key(
    spec: &IndexSpec,
    column: &tera_core::wire::IndexColumn,
    column_types: &BTreeMap<String, String>,
) -> Option<String> {
    let Some((form, name)) = key_expression(&column.expr) else {
        return Some(format!(
            "the key {} is not a column, lower(), or date_trunc()",
            column.expr
        ));
    };
    let Some(kind) = column_type(spec, &name, column_types) else {
        return Some(format!(
            "the column {name} is not a column of the table {}",
            spec.table
        ));
    };
    match form {
        KeyForm::Lower if !matches!(kind.as_str(), "text" | "varchar") => {
            return Some(format!("lower() needs a text column and {name} is {kind}"));
        }
        KeyForm::DateTrunc if kind != "timestamp" => {
            return Some(format!(
                "date_trunc() needs a timestamp column and {name} is {kind}"
            ));
        }
        _ => {}
    }
    if method_accepts_type(spec.method, &kind, column.opclass.as_str()) {
        None
    } else {
        Some(format!(
            "the method {} does not take a {kind} column with the operator class {}",
            method_name(spec.method),
            column.opclass
        ))
    }
}

/// The rules on the `INCLUDE`, `order`, and `nulls` clauses of an index.
fn check_options(spec: &IndexSpec) -> Option<String> {
    if !matches!(spec.method, IndexMethod::Btree) {
        if !spec.include.is_empty() {
            return Some(format!(
                "the method {} does not take INCLUDE columns",
                method_name(spec.method)
            ));
        }
        if spec.columns.iter().any(|column| !column.order.is_default()) {
            return Some(format!(
                "the method {} does not take an order",
                method_name(spec.method)
            ));
        }
        if spec.columns.iter().any(|column| column.nulls.is_some()) {
            return Some(format!(
                "the method {} does not take a nulls order",
                method_name(spec.method)
            ));
        }
    }
    if spec.include.len() > MAX_INCLUDE_COLUMNS {
        return Some(format!(
            "the index carries {} columns and the limit is {MAX_INCLUDE_COLUMNS}",
            spec.include.len()
        ));
    }
    let names: Vec<&str> = spec
        .include
        .iter()
        .map(tera_core::wire::Ident::as_str)
        .collect();
    check_include_names(&names)
}

/// The names of the `INCLUDE` columns of an index, checked against the rules of a plain name.
///
/// The names of the columns reach the DDL of the index, so a name that is not a plain name
/// is refused before the DDL is built.
///
/// # Arguments
///
/// * `names` - the names of the columns, as the index carries them.
#[must_use]
pub fn check_include_names(names: &[&str]) -> Option<String> {
    for name in names {
        if let Err(error) = tera_core::wire::check_name((*name).to_string()) {
            return Some(format!("the column {name} is not a plain name: {error}"));
        }
    }
    None
}

/// The rules on the predicate of a partial index: only comparisons between a column and a
/// literal, and no literal that repeats a public value.
fn check_predicate(spec: &IndexSpec, public_params: &[ParamSet]) -> Option<String> {
    let predicate = spec.where_clause()?;
    let statement = format!("SELECT 1 FROM {} WHERE {predicate}", spec.table);
    let Ok(parsed) = pg_query::parse(&statement, 0) else {
        return Some("the predicate of the index does not parse".to_string());
    };
    if parsed.protobuf.stmts.len() != 1 {
        return Some("the predicate of the index holds more than one statement".to_string());
    }
    let Some(select) = single_select(&parsed) else {
        return Some("the predicate of the index does not hold a SELECT".to_string());
    };
    let where_clause = select.where_clause.as_ref()?;
    let node = where_clause.node.as_ref()?;
    check_predicate_nodes(&node.nodes(), public_params)
}

/// The rules on the nodes of a predicate.
fn check_predicate_nodes(
    nodes: &[(NodeRef<'_>, i32, pg_query::Context, bool)],
    public_params: &[ParamSet],
) -> Option<String> {
    for (node, _, _, _) in nodes {
        match node {
            NodeRef::FuncCall(_) => return Some("the predicate calls a function".to_string()),
            NodeRef::SubLink(_) | NodeRef::RangeSubselect(_) => {
                return Some("the predicate holds a subquery".to_string());
            }
            NodeRef::AExpr(expression) => {
                if let Some(detail) = check_expression(expression) {
                    return Some(detail);
                }
            }
            NodeRef::BoolExpr(expression) => {
                for argument in &expression.args {
                    if !is_predicate_node(argument) {
                        return Some(
                            "the predicate holds an expression it does not allow".to_string(),
                        );
                    }
                }
            }
            NodeRef::NullTest(test) => {
                let argument = test.arg.as_ref().and_then(|arg| arg.node.as_ref());
                if !matches!(argument, Some(NodeEnum::ColumnRef(_))) {
                    return Some("the predicate tests a value and not a column".to_string());
                }
            }
            NodeRef::List(list) => {
                for item in &list.items {
                    if literal_of(item).is_none() {
                        return Some(
                            "the predicate holds a list that is not a list of literals".to_string(),
                        );
                    }
                }
            }
            NodeRef::ColumnRef(_)
            | NodeRef::AConst(_)
            | NodeRef::TypeCast(_)
            | NodeRef::Integer(_)
            | NodeRef::Float(_)
            | NodeRef::String(_)
            | NodeRef::Boolean(_) => {}
            _ => return Some("the predicate holds an expression it does not allow".to_string()),
        }
    }
    for (node, _, _, _) in nodes {
        if let NodeRef::AConst(_) = node
            && let Some(value) = literal_of_ref(node)
            && ParamSet::any_holds(public_params, &value)
        {
            return Some(format!(
                "the predicate holds the public value {}",
                value.to_sql()
            ));
        }
    }
    None
}

/// The rules on one comparison of a predicate.
fn check_expression(expression: &pg_query::protobuf::AExpr) -> Option<String> {
    let kind = pg_query::protobuf::AExprKind::try_from(expression.kind).ok()?;
    match kind {
        pg_query::protobuf::AExprKind::AexprOp => {
            let left = expression
                .lexpr
                .as_ref()
                .and_then(|expr| expr.node.as_ref());
            let right = expression
                .rexpr
                .as_ref()
                .and_then(|expr| expr.node.as_ref());
            let column = matches!(left, Some(NodeEnum::ColumnRef(_)))
                || matches!(right, Some(NodeEnum::ColumnRef(_)));
            let literal = left.is_some_and(|kind| literal_of_enum(kind).is_some())
                || right.is_some_and(|kind| literal_of_enum(kind).is_some());
            if column && literal {
                None
            } else {
                Some("the predicate compares a column with a literal".to_string())
            }
        }
        pg_query::protobuf::AExprKind::AexprIn => {
            let left = expression
                .lexpr
                .as_ref()
                .and_then(|expr| expr.node.as_ref());
            if matches!(left, Some(NodeEnum::ColumnRef(_))) {
                None
            } else {
                Some("the predicate compares a column with a list".to_string())
            }
        }
        pg_query::protobuf::AExprKind::AexprBetween
        | pg_query::protobuf::AExprKind::AexprNotBetween => {
            let left = expression
                .lexpr
                .as_ref()
                .and_then(|expr| expr.node.as_ref());
            if matches!(left, Some(NodeEnum::ColumnRef(_))) {
                None
            } else {
                Some("the predicate compares a column with a range".to_string())
            }
        }
        _ => Some("the predicate holds a comparison it does not allow".to_string()),
    }
}

/// Whether a node is one the rules of a predicate allow.
fn is_predicate_node(node: &pg_query::protobuf::Node) -> bool {
    matches!(
        node.node.as_ref(),
        Some(NodeEnum::AExpr(_) | NodeEnum::BoolExpr(_) | NodeEnum::NullTest(_))
    )
}

/// The shape of the key of an index and the column it sorts on.
///
/// The text of the key is parsed as one statement that holds one expression, so that a key
/// cannot carry a second statement or a second column.
fn key_expression(expression: &str) -> Option<(KeyForm, String)> {
    let parsed = pg_query::parse(&format!("SELECT {expression}"), 0).ok()?;
    let select = single_select(&parsed)?;
    if select.target_list.len() != 1 {
        return None;
    }
    let target = select.target_list.first()?;
    let Some(NodeEnum::ResTarget(target)) = target.node.as_ref() else {
        return None;
    };
    let value = target.val.as_ref()?;
    match value.node.as_ref()? {
        NodeEnum::ColumnRef(reference) => {
            let name = reference.fields.last().and_then(node_string)?;
            Some((KeyForm::Column, name.to_string()))
        }
        NodeEnum::FuncCall(call) => {
            let names: Vec<&str> = call
                .funcname
                .iter()
                .filter_map(|node| node_string(node))
                .collect();
            match *names.first()? {
                "lower" if call.args.len() == 1 => {
                    let column = column_of(&call.args[0])?;
                    Some((KeyForm::Lower, column))
                }
                "date_trunc" if call.args.len() == 2 => {
                    let unit = literal_of(&call.args[0])?;
                    if unit != Literal::Text("day".to_string()) {
                        return None;
                    }
                    let column = column_of(&call.args[1])?;
                    Some((KeyForm::DateTrunc, column))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The one statement of a parse, when the text holds exactly one statement and it is a
/// `SELECT`.
fn single_select(parsed: &pg_query::ParseResult) -> Option<&pg_query::protobuf::SelectStmt> {
    if parsed.protobuf.stmts.len() != 1 {
        return None;
    }
    let statement = parsed
        .protobuf
        .stmts
        .first()
        .and_then(|stmt| stmt.stmt.as_ref())
        .and_then(|stmt| stmt.node.as_ref())?;
    match statement {
        NodeEnum::SelectStmt(select) => Some(select),
        _ => None,
    }
}

/// The column a node names.
fn column_of(node: &pg_query::protobuf::Node) -> Option<String> {
    match node.node.as_ref() {
        Some(NodeEnum::ColumnRef(reference)) => {
            let name = reference.fields.last().and_then(node_string)?;
            Some(name.to_string())
        }
        _ => None,
    }
}

/// The literal a node holds.
fn literal_of(node: &pg_query::protobuf::Node) -> Option<Literal> {
    literal_of_node(node)
}

/// The literal a node holds, when it holds one.
fn literal_of_node(node: &pg_query::protobuf::Node) -> Option<Literal> {
    let kind = node.node.as_ref()?;
    literal_of_enum(kind)
}

/// The literal a kind of node holds, when it holds one.
fn literal_of_enum(kind: &NodeEnum) -> Option<Literal> {
    match kind {
        NodeEnum::AConst(constant) => literal_of_const(constant),
        NodeEnum::TypeCast(cast) => {
            let argument = cast.arg.as_ref()?;
            literal_of_node(argument)
        }
        _ => None,
    }
}

/// The literal a constant holds, when it holds one.
fn literal_of_const(constant: &pg_query::protobuf::AConst) -> Option<Literal> {
    if constant.isnull {
        return Some(Literal::Null);
    }
    match constant.val.as_ref()? {
        pg_query::protobuf::a_const::Val::Ival(value) => {
            Some(Literal::Integer(i64::from(value.ival)))
        }
        pg_query::protobuf::a_const::Val::Fval(value) => literal_of_text(&value.fval),
        pg_query::protobuf::a_const::Val::Boolval(value) => Some(Literal::Boolean(value.boolval)),
        pg_query::protobuf::a_const::Val::Sval(value) => Some(Literal::Text(value.sval.clone())),
        pg_query::protobuf::a_const::Val::Bsval(_) => None,
    }
}

/// The literal a node of the tree holds, when it holds one.
fn literal_of_ref(node: &NodeRef<'_>) -> Option<Literal> {
    let NodeRef::AConst(constant) = node else {
        return None;
    };
    literal_of_const(constant)
}

/// The literal a text of a constant holds.
///
/// The tree of the parser holds a 32-bit integer, so a value of 64 bits is written as a
/// numeric constant; such a constant is an integer, and the rules of the guard read it as
/// one, so that a constant is never taken for a name or a text.
#[must_use]
pub fn literal_of_text(text: &str) -> Option<Literal> {
    match text.parse::<i64>() {
        Ok(number) => Some(Literal::Integer(number)),
        Err(_) => Some(Literal::Float(text.to_string())),
    }
}

/// The text of a string node.
fn node_string(node: &pg_query::protobuf::Node) -> Option<&str> {
    match node.node.as_ref() {
        Some(NodeEnum::String(text)) => Some(text.sval.as_str()),
        _ => None,
    }
}

/// Whether a method takes a column of a type with an operator class.
fn method_accepts_type(method: IndexMethod, kind: &str, opclass: &str) -> bool {
    let opclass = if opclass == tera_core::wire::DEFAULT_OPCLASS {
        ""
    } else {
        opclass
    };
    match method {
        IndexMethod::Btree => {
            let types = [
                "int",
                "numeric",
                "float",
                "text",
                "varchar",
                "char",
                "uuid",
                "date",
                "timestamp",
                "timestamptz",
                "bool",
            ];
            let type_ok = types.contains(&kind);
            let opclass_ok = opclass.is_empty()
                || (opclass == "text_pattern_ops" && matches!(kind, "text" | "varchar"));
            type_ok && opclass_ok
        }
        IndexMethod::Gin => {
            let opclass_ok = match kind {
                "jsonb" => matches!(opclass, "jsonb_ops" | "jsonb_path_ops"),
                "text" | "varchar" => opclass == "gin_trgm_ops",
                _ => false,
            };
            !opclass.is_empty() && opclass_ok
        }
        IndexMethod::Brin => {
            let types = ["int", "numeric", "date", "timestamp", "timestamptz"];
            types.contains(&kind) && opclass.is_empty()
        }
        IndexMethod::Gist | IndexMethod::Hash => false,
    }
}

/// The type of a column of the table of an index.
fn column_type(
    spec: &IndexSpec,
    column: &str,
    column_types: &BTreeMap<String, String>,
) -> Option<String> {
    let named = format!("{}.{column}", spec.table);
    let found = column_types
        .get(&named)
        .or_else(|| column_types.get(column))?;
    Some(normalize_type(found).to_string())
}

/// The type of every column of the schema of the task, by name and by table.
fn column_types(task: &TaskSpec) -> BTreeMap<String, String> {
    let mut types = BTreeMap::new();
    for statement in &task.ddl {
        let Ok(parsed) = pg_query::parse(statement, 0) else {
            continue;
        };
        for (node, _, _, _) in parsed.protobuf.nodes() {
            let NodeRef::CreateStmt(create) = node else {
                continue;
            };
            let Some(relation) = &create.relation else {
                continue;
            };
            for element in &create.table_elts {
                let Some(NodeEnum::ColumnDef(column)) = element.node.as_ref() else {
                    continue;
                };
                let kind = column.type_name.as_ref().map(type_name).unwrap_or_default();
                types.insert(column.colname.clone(), kind.clone());
                types.insert(format!("{}.{}", relation.relname, column.colname), kind);
            }
        }
    }
    types
}

/// The name of the type of a column, as the DDL writes it.
fn type_name(name: &pg_query::protobuf::TypeName) -> String {
    name.names
        .iter()
        .filter_map(|node| node_string(node))
        .next_back()
        .unwrap_or_default()
        .to_lowercase()
}

/// The name of a type, as the rules of section 6.3 write it.
fn normalize_type(name: &str) -> &str {
    match name {
        "int4" | "int" | "int2" | "int8" | "integer" | "bigint" | "smallint" => "int",
        "float4" | "float8" | "float" | "real" | "double precision" => "float",
        "numeric" | "decimal" => "numeric",
        "varchar" | "character varying" => "varchar",
        "bpchar" | "char" | "character" => "char",
        "bool" | "boolean" => "bool",
        "timestamp without time zone" => "timestamp",
        "timestamp with time zone" | "timestamptz" => "timestamptz",
        other => other,
    }
}

/// The name of a method, as PostgreSQL writes it.
fn method_name(method: IndexMethod) -> &'static str {
    match method {
        IndexMethod::Btree => "btree",
        IndexMethod::Gin => "gin",
        IndexMethod::Brin => "brin",
        IndexMethod::Gist => "gist",
        IndexMethod::Hash => "hash",
    }
}

/// The DDL of an index, with the name the validator assigns.
///
/// The validator renames every index to `px_1`, `px_2`, and so on, so the name of the miner
/// cannot collide with another one.
///
/// The text of the miner never reaches PostgreSQL: the key is written again from the shape
/// the rules of section 6.3 accept, and the predicate is written again by the parser.
///
/// The index is built concurrently, because this DDL is the one the customer reads in the
/// pull request of the portal.
#[must_use]
pub fn render_index_ddl(spec: &IndexSpec, assigned_name: &str) -> String {
    render_index_ddl_with(spec, assigned_name, true)
}

/// The DDL of an index, as the sandbox of section 8.1 builds it.
///
/// The sandbox holds one session and one container, so the index is built with a plain
/// `CREATE INDEX`: a concurrent build opens a second session and waits for the transactions
/// of the first one, which the sandbox does not have.
#[must_use]
pub fn render_index_ddl_in_sandbox(spec: &IndexSpec, assigned_name: &str) -> String {
    render_index_ddl_with(spec, assigned_name, false)
}

/// The DDL of an index, concurrent or not.
fn render_index_ddl_with(spec: &IndexSpec, assigned_name: &str, concurrent: bool) -> String {
    let keys: Vec<String> = spec.columns.iter().map(render_key).collect();
    let verb = if concurrent {
        "CREATE INDEX CONCURRENTLY"
    } else {
        "CREATE INDEX"
    };
    let mut ddl = format!(
        "{verb} {assigned_name} ON {} USING {} ({})",
        spec.table,
        method_name(spec.method),
        keys.join(", ")
    );
    if !spec.include.is_empty() {
        let carried: Vec<String> = spec
            .include
            .iter()
            .map(|column| quote_identifier(column.as_str()))
            .collect();
        ddl.push_str(" INCLUDE (");
        ddl.push_str(&carried.join(", "));
        ddl.push(')');
    }
    if let Some(predicate) = render_predicate(spec) {
        ddl.push_str(" WHERE ");
        ddl.push_str(&predicate);
    }
    ddl
}

/// The key of an index, as the DDL writes it.
///
/// The expression of the miner is parsed, and the key is written from the shape it holds, so
/// that no character of the miner can end the statement.
fn render_key(column: &tera_core::wire::IndexColumn) -> String {
    let mut key = match key_expression(&column.expr) {
        Some((KeyForm::Column, name)) => quote_identifier(&name),
        Some((KeyForm::Lower, name)) => format!("lower({})", quote_identifier(&name)),
        Some((KeyForm::DateTrunc, name)) => {
            format!("date_trunc('day', {})", quote_identifier(&name))
        }
        // The rules refuse a key that has no such shape, so this text is not built for an
        // index that passed the check. The name keeps the text of the miner out of the
        // statement in every other case, and PostgreSQL refuses it as an unknown column.
        None => quote_identifier(INVALID_KEY),
    };
    if !column.opclass.is_default() {
        key.push(' ');
        key.push_str(column.opclass.as_str());
    }
    if !column.order.is_default() {
        key.push_str(" DESC");
    }
    match column.nulls {
        Some(tera_core::wire::NullsOrder::First) => key.push_str(" NULLS FIRST"),
        Some(tera_core::wire::NullsOrder::Last) => key.push_str(" NULLS LAST"),
        None => {}
    }
    key
}

/// The predicate of an index, as the parser writes it.
///
/// The predicate of the miner is parsed as one statement and written again by the parser, so
/// that no text of the miner reaches PostgreSQL. A predicate that holds more than one
/// statement, or that the parser cannot write again, has no text here, and the index is built
/// without it. The rules refuse such a predicate before the DDL is built.
fn render_predicate(spec: &IndexSpec) -> Option<String> {
    let predicate = spec.where_clause()?;
    let statement = format!("SELECT 1 FROM {} WHERE {predicate}", spec.table);
    let parsed = pg_query::parse(&statement, 0).ok()?;
    if parsed.protobuf.stmts.len() != 1 {
        return None;
    }
    let text = parsed.deparse(pg_query::DeparseOptions::default()).ok()?;
    let prefix = format!("SELECT 1 FROM {} WHERE ", spec.table);
    text.strip_prefix(&prefix).map(ToString::to_string)
}

/// An identifier, quoted so that no character of it can end the statement.
fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use tera_core::wire::{Ident, IndexColumn, IndexMethod, IndexSpec, Opclass};

    use super::{
        check_include_names, literal_of_text, render_index_ddl, render_index_ddl_in_sandbox,
    };
    use crate::types::Literal;

    /// An index of one column, with the columns it carries.
    fn spec(include: &[&str]) -> IndexSpec {
        IndexSpec {
            name: Ident::new("px_1").expect("the name of the index"),
            table: Ident::new("app_txn").expect("the name of the table"),
            method: IndexMethod::Btree,
            columns: vec![IndexColumn {
                expr: "tenant_id".to_string(),
                opclass: Opclass::new("default").expect("the operator class"),
                order: tera_core::wire::SortOrder::Asc,
                nulls: None,
            }],
            include: include
                .iter()
                .map(|name| Ident::new(*name).expect("the name of the column"))
                .collect(),
            r#where: None,
        }
    }

    #[test]
    fn an_include_column_that_is_not_a_name_is_refused() {
        let refused = check_include_names(&["amount) ; drop table app_txn ; --"]);
        assert!(
            refused.is_some(),
            "the column that is not a plain name is refused"
        );
        assert!(
            check_include_names(&["amount"]).is_none(),
            "the column that is a plain name is accepted"
        );
    }

    #[test]
    fn the_include_columns_of_the_ddl_are_quoted() {
        let ddl = render_index_ddl(&spec(&["amount"]), "px_1");
        assert!(
            ddl.contains("INCLUDE (\"amount\")"),
            "the include is quoted: {ddl}"
        );
    }

    #[test]
    fn the_ddl_of_the_sandbox_is_a_plain_create_index() {
        let ddl = render_index_ddl_in_sandbox(&spec(&[]), "px_1");
        assert!(
            ddl.starts_with("CREATE INDEX px_1 ON app_txn USING btree "),
            "the sandbox builds a plain index: {ddl}"
        );
        assert!(
            !ddl.contains("CONCURRENTLY"),
            "the sandbox never builds a concurrent index: {ddl}"
        );
    }

    #[test]
    fn a_float_literal_of_an_integer_is_read_as_an_integer() {
        assert_eq!(
            literal_of_text("9007199254740993"),
            Some(Literal::Integer(9_007_199_254_740_993)),
            "the text of the constant is an integer"
        );
        assert_eq!(
            literal_of_text("1.5"),
            Some(Literal::Float("1.5".to_string())),
            "the text of the constant is not an integer"
        );
    }
}
