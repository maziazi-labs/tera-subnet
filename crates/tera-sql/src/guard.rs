//! The static SQL guard (Dokumentasi.md section 6.3).
//!
//! The guard decides on the parse tree of `pg_query`, never on the text of the statement: the
//! rules of section 6.3 are allow-lists, and every rule that the tree does not answer is a
//! refusal.

use std::collections::BTreeSet;

use pg_query::{NodeEnum, NodeRef};
use tera_core::error::RejectReason;
use tera_core::types::TaskSpec;

use crate::tree;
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

/// A table the statement reads.
struct RangeVar {
    /// The catalog of the table, if it names one.
    catalog: String,
    /// The schema of the table, if it names one.
    schema: String,
    /// The name of the table.
    name: String,
}

/// A CTE of the statement.
struct Cte {
    /// The name of the CTE.
    name: String,
    /// Whether the body of the CTE is a `SELECT`.
    body_is_select: bool,
}

/// The nodes of one parse tree, collected once.
///
/// The tree is walked with the traversal of the crate, which reaches every node of a
/// statement: the rules of section 6.3 ask about every function, every placeholder and every
/// table of the statement.
#[derive(Default)]
struct Tree {
    /// Whether a statement writes into a table.
    writes_into_a_table: bool,
    /// Whether a statement locks a row.
    locks_a_row: bool,
    /// The most rows a `VALUES` list of the tree holds.
    values_rows: usize,
    /// The tables the statement reads.
    range_vars: Vec<RangeVar>,
    /// The names of the functions the statement calls.
    func_calls: Vec<Vec<String>>,
    /// The number of the calls of a function in `FROM`.
    range_functions: usize,
    /// The numbers of the placeholders of the statement.
    params: Vec<i32>,
    /// The CTEs of the statement.
    ctes: Vec<Cte>,
    /// Whether a `WITH` clause of the statement is recursive.
    recursive: bool,
    /// The identifiers of the statement.
    identifiers: Vec<String>,
    /// The number of the nodes of the tree.
    node_count: u32,
}

impl Tree {
    /// Collect the nodes the rules of section 6.3 ask about.
    ///
    /// The walk stops at the first node the traversal does not know: the statement then holds
    /// a node the guard does not understand, and the guard refuses it.
    fn collect(parsed: &mut pg_query::protobuf::ParseResult) -> (Self, Option<tree::UnknownNode>) {
        let mut tree = Self::default();
        let unknown = tree::walk_result(parsed, &mut |node| {
            tree.visit(node);
            Ok::<(), tree::UnknownNode>(())
        })
        .err();
        (tree, unknown)
    }

    /// Collect one node of the tree.
    fn visit(&mut self, node: &pg_query::protobuf::Node) {
        self.node_count = self.node_count.saturating_add(1);
        match node.node.as_ref() {
            Some(NodeEnum::SelectStmt(select)) => {
                if select.into_clause.is_some() {
                    self.writes_into_a_table = true;
                }
                if !select.locking_clause.is_empty() {
                    self.locks_a_row = true;
                }
                self.values_rows = self.values_rows.max(values_rows(select));
            }
            Some(NodeEnum::RangeVar(var)) => {
                self.identifiers.push(var.relname.clone());
                if !var.schemaname.is_empty() {
                    self.identifiers.push(var.schemaname.clone());
                }
                self.range_vars.push(RangeVar {
                    catalog: var.catalogname.clone(),
                    schema: var.schemaname.clone(),
                    name: var.relname.clone(),
                });
            }
            Some(NodeEnum::FuncCall(call)) => {
                let names: Vec<String> = call
                    .funcname
                    .iter()
                    .filter_map(node_string)
                    .map(ToString::to_string)
                    .collect();
                self.identifiers.extend(names.iter().cloned());
                self.func_calls.push(names);
            }
            Some(NodeEnum::RangeFunction(_)) => self.range_functions += 1,
            Some(NodeEnum::ParamRef(param)) => self.params.push(param.number),
            Some(NodeEnum::CommonTableExpr(cte)) => {
                let body = cte.ctequery.as_ref().and_then(|query| query.node.as_ref());
                self.ctes.push(Cte {
                    name: cte.ctename.clone(),
                    body_is_select: matches!(body, Some(NodeEnum::SelectStmt(_))),
                });
            }
            Some(NodeEnum::WithClause(clause)) => {
                if clause.recursive {
                    self.recursive = true;
                }
            }
            Some(NodeEnum::ColumnRef(reference)) => {
                for field in &reference.fields {
                    if let Some(name) = node_string(field) {
                        self.identifiers.push(name.to_string());
                    }
                }
            }
            Some(NodeEnum::Alias(alias)) if !alias.aliasname.is_empty() => {
                self.identifiers.push(alias.aliasname.clone());
            }
            _ => {}
        }
    }

    /// The tables the statement reads.
    fn tables(&self) -> BTreeSet<String> {
        self.range_vars
            .iter()
            .map(|var| var.name.clone())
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
    let mut parsed = match pg_query::parse(sql, 0) {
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
    check_tree(&mut parsed, task)
}

/// The rules of section 6.3, on the tree of one statement.
fn check_tree(parsed: &mut pg_query::ParseResult, task: &TaskSpec) -> GuardResult {
    let (tree, unknown) = Tree::collect(&mut parsed.protobuf);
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
    if let Some(unknown) = unknown {
        return tree.reject(
            RejectReason::SqlNotAllowed,
            format!("the statement holds a node the guard does not know: {unknown}"),
        );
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
    if tree.recursive {
        return Some((
            RejectReason::SqlNotAllowed,
            "the statement uses WITH RECURSIVE".to_string(),
        ));
    }
    for cte in &tree.ctes {
        if !cte.body_is_select {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the CTE {} does not hold a SELECT", cte.name),
            ));
        }
    }
    if tree.writes_into_a_table {
        return Some((
            RejectReason::SqlNotAllowed,
            "the statement writes into a table".to_string(),
        ));
    }
    if tree.locks_a_row {
        return Some((
            RejectReason::SqlNotAllowed,
            "the statement locks a row".to_string(),
        ));
    }
    if tree.values_rows > MAX_VALUES_ROWS {
        return Some((
            RejectReason::SqlNotAllowed,
            format!(
                "the VALUES list holds {} rows and the limit is {MAX_VALUES_ROWS}",
                tree.values_rows
            ),
        ));
    }
    None
}

/// The rules on the functions: the allow-list of section 6.3, and no function in `FROM`.
fn check_functions(tree: &Tree, task: &TaskSpec) -> Option<(RejectReason, String)> {
    if tree.range_functions > 0 {
        return Some((
            RejectReason::SqlForbiddenFunction,
            "the statement calls a function in FROM".to_string(),
        ));
    }
    for names in &tree.func_calls {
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
    let cte_names: BTreeSet<&str> = tree.ctes.iter().map(|cte| cte.name.as_str()).collect();
    let mut reads_a_task_table = false;
    for var in &tree.range_vars {
        if !var.catalog.is_empty() {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the table {} names a catalog", var.name),
            ));
        }
        if !var.schema.is_empty() && var.schema != "public" {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the table {} names the schema {}", var.name, var.schema),
            ));
        }
        if cte_names.contains(var.name.as_str()) {
            continue;
        }
        if !task_tables.contains(&var.name) {
            return Some((
                RejectReason::SqlNotAllowed,
                format!("the table {} is not a table of the task", var.name),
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
    for number in &tree.params {
        if *number < 1 || usize::try_from(*number).is_ok_and(|number| number > count) {
            return Some((
                RejectReason::ParamSignatureMismatch,
                format!(
                    "the placeholder ${number} is not a parameter of the task, which has {count}"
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
