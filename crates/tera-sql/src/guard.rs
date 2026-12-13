//! The static SQL guard (Dokumentasi.md section 6.3).
//!
//! The guard decides on the parse tree of `pg_query`, never on the text of the statement: the
//! rules of section 6.3 are allow-lists, and every rule that the tree does not answer is a
//! refusal.

use std::collections::BTreeSet;

use pg_query::{Context, NodeEnum, NodeRef};
use tera_core::error::RejectReason;
use tera_core::types::TaskSpec;

use crate::types::GuardResult;

/// The functions every task allows (section 6.3).
pub const BASE_FUNCTIONS: [&str; 20] = [
    "count",
    "sum",
    "min",
    "max",
    "avg",
    "coalesce",
    "nullif",
    "lower",
    "upper",
    "extract",
    "date_trunc",
    "round",
    "abs",
    "greatest",
    "least",
    "length",
    "substring",
    "row_number",
    "rank",
    "dense_rank",
];

/// The largest statement the guard accepts, in bytes (section 6.3).
pub const MAX_SQL_BYTES: usize = 32_768;

/// The most rows a `VALUES` list may hold (section 6.3).
pub const MAX_VALUES_ROWS: usize = 20;

/// The nodes of one parse tree, collected once.
struct Tree<'a> {
    selects: Vec<&'a pg_query::protobuf::SelectStmt>,
    range_vars: Vec<&'a pg_query::protobuf::RangeVar>,
    func_calls: Vec<&'a pg_query::protobuf::FuncCall>,
    range_functions: Vec<&'a pg_query::protobuf::RangeFunction>,
    params: Vec<&'a pg_query::protobuf::ParamRef>,
    ctes: Vec<&'a pg_query::protobuf::CommonTableExpr>,
    with_clauses: Vec<&'a pg_query::protobuf::WithClause>,
    identifiers: Vec<String>,
    node_count: u32,
}

impl<'a> Tree<'a> {
    /// Collect the nodes the rules of section 6.3 ask about.
    fn collect(nodes: &[(NodeRef<'a>, i32, Context, bool)]) -> Self {
        let mut tree = Self {
            selects: Vec::new(),
            range_vars: Vec::new(),
            func_calls: Vec::new(),
            range_functions: Vec::new(),
            params: Vec::new(),
            ctes: Vec::new(),
            with_clauses: Vec::new(),
            identifiers: Vec::new(),
            node_count: u32::try_from(nodes.len()).unwrap_or(u32::MAX),
        };
        for (node, _, _, _) in nodes {
            match node {
                NodeRef::SelectStmt(select) => tree.selects.push(select),
                NodeRef::RangeVar(var) => {
                    tree.range_vars.push(var);
                    tree.identifiers.push(var.relname.clone());
                    if !var.schemaname.is_empty() {
                        tree.identifiers.push(var.schemaname.clone());
                    }
                }
                NodeRef::FuncCall(call) => {
                    tree.func_calls.push(call);
                    for name in call_names(call) {
                        tree.identifiers.push(name.to_string());
                    }
                }
                NodeRef::RangeFunction(function) => tree.range_functions.push(function),
                NodeRef::ParamRef(param) => tree.params.push(param),
                NodeRef::CommonTableExpr(cte) => tree.ctes.push(cte),
                NodeRef::WithClause(clause) => tree.with_clauses.push(clause),
                NodeRef::ColumnRef(reference) => {
                    for field in &reference.fields {
                        if let Some(name) = node_string(field) {
                            tree.identifiers.push(name.to_string());
                        }
                    }
                }
                NodeRef::Alias(alias) if !alias.aliasname.is_empty() => {
                    tree.identifiers.push(alias.aliasname.clone());
                }
                _ => {}
            }
        }
        tree
    }

    /// The tables the statement reads.
    fn tables(&self) -> BTreeSet<String> {
        self.range_vars
            .iter()
            .map(|var| var.relname.clone())
            .collect::<BTreeSet<String>>()
    }

    /// The result of a rule that refused the statement.
    fn reject(&self, reason: RejectReason, detail: impl Into<String>) -> GuardResult {
        GuardResult::rejected(reason, detail, self.node_count, self.tables())
    }
}

/// Check a statement against the rules of section 6.3.
///
/// The guard is fail-closed: a statement it does not understand is refused.
///
/// # Arguments
///
/// * `sql` - the statement of the candidate.
/// * `task` - the task the statement belongs to.
/// * `max_sql_bytes` - the largest statement the task accepts.
#[must_use]
pub fn check_query(sql: &str, task: &TaskSpec, max_sql_bytes: usize) -> GuardResult {
    if sql.len() > max_sql_bytes {
        return GuardResult::rejected(
            RejectReason::SqlTooLarge,
            format!(
                "the statement holds {} bytes and the limit is {max_sql_bytes}",
                sql.len()
            ),
            0,
            BTreeSet::new(),
        );
    }
    let parsed = match pg_query::parse(sql, 0) {
        Ok(parsed) => parsed,
        Err(error) => {
            return GuardResult::rejected(
                RejectReason::SqlParseError,
                error.to_string(),
                0,
                BTreeSet::new(),
            );
        }
    };
    check_tree(&parsed, task)
}

/// The rules of section 6.3, on the tree of one statement.
fn check_tree(parsed: &pg_query::ParseResult, task: &TaskSpec) -> GuardResult {
    let nodes = parsed.protobuf.nodes();
    let tree = Tree::collect(&nodes);
    if parsed.protobuf.stmts.len() > 1 {
        return tree.reject(
            RejectReason::SqlMultiStatement,
            format!(
                "the input holds {} statements and only one is allowed",
                parsed.protobuf.stmts.len()
            ),
        );
    }
    let statement = parsed
        .protobuf
        .stmts
        .first()
        .and_then(|stmt| stmt.stmt.as_ref())
        .and_then(|stmt| stmt.node.as_ref());
    if !matches!(statement, Some(NodeEnum::SelectStmt(_))) {
        return tree.reject(RejectReason::SqlNotAllowed, "the statement is not a SELECT");
    }
    if let Some((reason, detail)) = check_shape(&tree) {
        return tree.reject(reason, detail);
    }
    if let Some((reason, detail)) = check_functions(&tree, task) {
        return tree.reject(reason, detail);
    }
    if let Some((reason, detail)) = check_tables(&tree, &task_tables(task)) {
        return tree.reject(reason, detail);
    }
    if let Some((reason, detail)) = check_parameters(&tree, task) {
        return tree.reject(reason, detail);
    }
    GuardResult::accepted(tree.node_count, tree.tables())
}

/// The rules on the shape of the statement: a recursive CTE, a data-modifying CTE, a locking
/// clause, `SELECT INTO`, and a `VALUES` list.
fn check_shape(tree: &Tree) -> Option<(RejectReason, String)> {
    for clause in &tree.with_clauses {
        if clause.recursive {
            return Some((
                RejectReason::SqlNotAllowed,
                "the statement uses WITH RECURSIVE".to_string(),
            ));
        }
    }
    for cte in &tree.ctes {
        let body = cte.ctequery.as_ref().and_then(|query| query.node.as_ref());
        if !matches!(body, Some(NodeEnum::SelectStmt(_))) {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the CTE {} does not hold a SELECT", cte.ctename),
            ));
        }
    }
    for select in &tree.selects {
        if select.into_clause.is_some() {
            return Some((
                RejectReason::SqlNotAllowed,
                "the statement writes into a table".to_string(),
            ));
        }
        if !select.locking_clause.is_empty() {
            return Some((
                RejectReason::SqlNotAllowed,
                "the statement locks a row".to_string(),
            ));
        }
        let rows = values_rows(select);
        if rows > MAX_VALUES_ROWS {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the VALUES list holds {rows} rows and the limit is {MAX_VALUES_ROWS}"),
            ));
        }
    }
    None
}

/// The rules on the functions: the allow-list of section 6.3, and no function in `FROM`.
fn check_functions(tree: &Tree, task: &TaskSpec) -> Option<(RejectReason, String)> {
    if !tree.range_functions.is_empty() {
        return Some((
            RejectReason::SqlForbiddenFunction,
            "the statement calls a function in FROM".to_string(),
        ));
    }
    for call in &tree.func_calls {
        let names = call_names(call);
        let Some(name) = names.last() else {
            return Some((
                RejectReason::SqlForbiddenFunction,
                "the statement calls a function without a name".to_string(),
            ));
        };
        let qualifier = names[..names.len() - 1].join(".");
        if !qualifier.is_empty() && qualifier != "pg_catalog" {
            return Some((
                RejectReason::SqlForbiddenFunction,
                format!("the function {name} is qualified with {qualifier}"),
            ));
        }
        if !is_allowed_function(name, task) {
            return Some((
                RejectReason::SqlForbiddenFunction,
                format!("the function {name} is not allowed"),
            ));
        }
    }
    None
}

/// The rules on the tables: the schema of the task, the `public` schema, and the CTEs of the
/// statement.
fn check_tables(tree: &Tree, task_tables: &BTreeSet<String>) -> Option<(RejectReason, String)> {
    let cte_names: BTreeSet<&str> = tree.ctes.iter().map(|cte| cte.ctename.as_str()).collect();
    let mut reads_a_task_table = false;
    for var in &tree.range_vars {
        if !var.catalogname.is_empty() {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the table {} names a catalog", var.relname),
            ));
        }
        if !var.schemaname.is_empty() && var.schemaname != "public" {
            return Some((
                RejectReason::SqlNotAllowed,
                format!(
                    "the table {} names the schema {}",
                    var.relname, var.schemaname
                ),
            ));
        }
        if cte_names.contains(var.relname.as_str()) {
            continue;
        }
        if !task_tables.contains(&var.relname) {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the table {} is not a table of the task", var.relname),
            ));
        }
        reads_a_task_table = true;
    }
    if !reads_a_task_table {
        return Some((
            RejectReason::SqlNotAllowed,
            "the statement reads no table of the task".to_string(),
        ));
    }
    for identifier in &tree.identifiers {
        if !identifier.is_ascii() {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the identifier {identifier} is not ASCII"),
            ));
        }
    }
    None
}

/// The rule on the placeholders: they must be the parameters of the task.
fn check_parameters(tree: &Tree, task: &TaskSpec) -> Option<(RejectReason, String)> {
    let count = task.param_specs.len();
    for param in &tree.params {
        if param.number < 1 || usize::try_from(param.number).is_ok_and(|number| number > count) {
            return Some((
                RejectReason::ParamSignatureMismatch,
                format!(
                    "the placeholder ${} is not a parameter of the task, which has {count}",
                    param.number
                ),
            ));
        }
    }
    None
}

/// The tables of the task: the tables its DDL creates, and the tables its anchor query reads.
fn task_tables(task: &TaskSpec) -> BTreeSet<String> {
    let mut tables = BTreeSet::new();
    for statement in &task.ddl {
        let Ok(parsed) = pg_query::parse(statement, 0) else {
            continue;
        };
        for (node, _, _, _) in parsed.protobuf.nodes() {
            if let NodeRef::CreateStmt(create) = node
                && let Some(relation) = &create.relation
            {
                tables.insert(relation.relname.clone());
            }
        }
    }
    if let Ok(parsed) = pg_query::parse(&task.query, 0) {
        for (node, _, _, _) in parsed.protobuf.nodes() {
            if let NodeRef::RangeVar(var) = node {
                tables.insert(var.relname.clone());
            }
        }
    }
    tables
}

/// The names of the function of a call, from the parsed identifier list.
fn call_names(call: &pg_query::protobuf::FuncCall) -> Vec<&str> {
    call.funcname
        .iter()
        .filter_map(|node| node_string(node))
        .collect()
}

/// The text of a string node.
fn node_string(node: &pg_query::protobuf::Node) -> Option<&str> {
    match node.node.as_ref() {
        Some(NodeEnum::String(text)) => Some(text.sval.as_str()),
        _ => None,
    }
}

/// Whether a function is on the allow-list of the task.
fn is_allowed_function(name: &str, task: &TaskSpec) -> bool {
    BASE_FUNCTIONS.contains(&name) || task.allowed_functions.contains(name)
}

/// The rows of the `VALUES` lists of a select.
fn values_rows(select: &pg_query::protobuf::SelectStmt) -> usize {
    select
        .values_lists
        .iter()
        .filter_map(|node| match node.node.as_ref() {
            Some(NodeEnum::List(list)) => Some(list.items.len()),
            _ => None,
        })
        .sum()
}
