//! The maintainability gate of a candidate statement (Dokumentasi.md section 9.3).
//!
//! The gate counts on the parse tree of `pg_query`, never on the text of the statement. It
//! applies the objective rules of section 9.3: the size of the tree against `L0`, the depth of
//! the subqueries, the number of the CTEs, the number of the joins, a CTE that is defined and
//! never referenced, and two output columns of the outermost select list that carry the same
//! name.
//!
//! The gate is fail-closed: a statement that does not parse, and a statement that holds a node
//! the traversal of the crate does not know, are both refused. Every refusal of the gate carries
//! the reason `MAINTAINABILITY_FAIL`, as section 8.4 asks for, and the detail says what the gate
//! found.
//!
//! The gate is called after the guard of section 6.3, which refuses a statement that holds more
//! than one statement, so the gate reads the first statement of the input.
//!
//! The depth of the subqueries is read from the tree alone. The traversal of the crate visits the
//! nodes of a subtree one after the other, so the gate measures the size of the subtree of every
//! subquery and knows where the subquery ends: the subqueries the traversal is inside of are the
//! ones the gate counts as the depth of the next subquery.

use std::collections::BTreeSet;

use pg_query::NodeEnum;
use tera_core::error::RejectReason;

use crate::tree;

/// The number of nodes a statement may hold for every unit of `L0` (section 9.3).
pub const NODE_COUNT_PER_L0: u32 = 6;

/// The deepest nesting of subqueries a statement may hold (section 9.3).
pub const MAX_SUBQUERY_DEPTH: u32 = 6;

/// The most CTEs a statement may hold (section 9.3).
pub const MAX_CTE_COUNT: u32 = 8;

/// The most joins a statement may hold (section 9.3).
pub const MAX_JOIN_COUNT: u32 = 12;

/// The name PostgreSQL gives an output column that the statement does not name.
const UNNAMED_COLUMN: &str = "?column?";

/// The outcome of the gate on one statement (section 9.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateResult {
    /// Whether the statement passed the gate.
    pub ok: bool,
    /// The reason the statement was refused, if it was.
    pub reason: Option<RejectReason>,
    /// What the gate found.
    pub detail: Option<String>,
    /// The number of nodes of the parse tree.
    pub node_count: u32,
    /// The deepest nesting of the subqueries of the statement.
    pub max_subquery_depth: u32,
    /// The number of the CTEs of the statement.
    pub cte_count: u32,
    /// The number of the joins of the statement.
    pub join_count: u32,
}

impl GateResult {
    /// The result of a statement that passed the gate.
    fn accepted(facts: &Facts) -> Self {
        Self {
            ok: true,
            reason: None,
            detail: None,
            node_count: facts.node_count,
            max_subquery_depth: facts.max_subquery_depth,
            cte_count: cte_count(facts),
            join_count: facts.join_count,
        }
    }

    /// The result of a statement the gate refused.
    fn rejected(reason: RejectReason, detail: impl Into<String>, facts: &Facts) -> Self {
        Self {
            ok: false,
            reason: Some(reason),
            detail: Some(detail.into()),
            node_count: facts.node_count,
            max_subquery_depth: facts.max_subquery_depth,
            cte_count: cte_count(facts),
            join_count: facts.join_count,
        }
    }
}

/// What the gate reads from the tree of a statement.
#[derive(Default)]
struct Facts {
    /// The number of the nodes of the tree.
    node_count: u32,
    /// The names of the CTEs of the statement.
    cte_names: Vec<String>,
    /// The names of the relations the statement reads.
    referenced: BTreeSet<String>,
    /// The number of the joins of the statement.
    join_count: u32,
    /// The deepest nesting of the subqueries of the statement.
    max_subquery_depth: u32,
}

/// One open subquery of the tree, with the nodes of its subtree that are still to come.
struct Frame {
    /// The nodes of the subtree of the subquery that the traversal has yet to visit.
    remaining: u32,
}

/// The collector of the facts of the tree of a statement.
#[derive(Default)]
struct Collector {
    /// What the collector has read so far.
    facts: Facts,
    /// The subqueries the traversal is inside of.
    open: Vec<Frame>,
}

impl Collector {
    /// Collect one node of the tree.
    fn visit(&mut self, node: &mut pg_query::protobuf::Node) -> Result<(), tree::UnknownNode> {
        self.facts.node_count = self.facts.node_count.saturating_add(1);
        for frame in &mut self.open {
            frame.remaining = frame.remaining.saturating_sub(1);
        }
        while self.open.last().is_some_and(|frame| frame.remaining == 0) {
            self.open.pop();
        }
        let mut subquery = false;
        match node.node.as_ref() {
            Some(NodeEnum::SelectStmt(select)) => {
                let relations = select.from_clause.len();
                if relations > 1 {
                    self.facts.join_count = self
                        .facts
                        .join_count
                        .saturating_add(u32::try_from(relations).unwrap_or(u32::MAX));
                }
            }
            Some(NodeEnum::JoinExpr(_)) => {
                self.facts.join_count = self.facts.join_count.saturating_add(1);
            }
            Some(NodeEnum::CommonTableExpr(cte)) => {
                self.facts.cte_names.push(cte.ctename.clone());
            }
            Some(NodeEnum::RangeVar(var)) => {
                self.facts.referenced.insert(var.relname.clone());
            }
            Some(NodeEnum::SubLink(link)) => subquery = link.subselect.is_some(),
            Some(NodeEnum::RangeSubselect(sub)) => subquery = sub.subquery.is_some(),
            _ => {}
        }
        if subquery {
            self.open_subquery(node)?;
        }
        Ok(())
    }

    /// Open one subquery of the tree.
    ///
    /// The depth of the subquery is the number of the subqueries the traversal is inside of, plus
    /// one. The subtree of the subquery is measured, so that the traversal knows when the
    /// subquery is over: the traversal visits the nodes of a subtree one after the other, and the
    /// subtree of the subquery holds a known number of them.
    fn open_subquery(
        &mut self,
        node: &mut pg_query::protobuf::Node,
    ) -> Result<(), tree::UnknownNode> {
        let depth = u32::try_from(self.open.len())
            .unwrap_or(u32::MAX)
            .saturating_add(1);
        self.facts.max_subquery_depth = self.facts.max_subquery_depth.max(depth);
        let size = subtree_size(node)?;
        self.open.push(Frame {
            remaining: size.saturating_sub(1),
        });
        Ok(())
    }
}

/// The number of the CTEs of the tree.
fn cte_count(facts: &Facts) -> u32 {
    u32::try_from(facts.cte_names.len()).unwrap_or(u32::MAX)
}

/// The number of nodes of the subtree of a node.
fn subtree_size(node: &mut pg_query::protobuf::Node) -> Result<u32, tree::UnknownNode> {
    let mut size = 0_u32;
    tree::walk_mut(node, &mut |_| {
        size = size.saturating_add(1);
        Ok::<(), tree::UnknownNode>(())
    })?;
    Ok(size)
}

/// Check a statement against the rules of section 9.3.
///
/// The gate is fail-closed: a statement it does not understand is refused.
///
/// # Arguments
///
/// * `sql` - the statement of the candidate.
/// * `l0` - the number of nodes of the anchor query of the task, which sets the size the
///   statement may reach.
#[must_use]
pub fn gate(sql: &str, l0: u32) -> GateResult {
    let mut parsed = match pg_query::parse(sql, 0) {
        Ok(parsed) => parsed,
        Err(error) => {
            return GateResult::rejected(
                RejectReason::MaintainabilityFail,
                format!("the statement does not parse: {error}"),
                &Facts::default(),
            );
        }
    };
    let columns = output_columns(&parsed.protobuf);
    let mut collector = Collector::default();
    if let Err(unknown) = tree::walk_result(&mut parsed.protobuf, &mut |node| collector.visit(node))
    {
        return GateResult::rejected(
            RejectReason::MaintainabilityFail,
            format!("the statement holds a node the gate does not know: {unknown}"),
            &collector.facts,
        );
    }
    let facts = collector.facts;
    if let Some(detail) = check_size(&facts, l0) {
        return GateResult::rejected(RejectReason::MaintainabilityFail, detail, &facts);
    }
    if let Some(detail) = check_depth(&facts) {
        return GateResult::rejected(RejectReason::MaintainabilityFail, detail, &facts);
    }
    if let Some(detail) = check_ctes(&facts) {
        return GateResult::rejected(RejectReason::MaintainabilityFail, detail, &facts);
    }
    if let Some(detail) = check_joins(&facts) {
        return GateResult::rejected(RejectReason::MaintainabilityFail, detail, &facts);
    }
    if let Some(detail) = check_references(&facts) {
        return GateResult::rejected(RejectReason::MaintainabilityFail, detail, &facts);
    }
    if let Some(detail) = check_columns(&columns) {
        return GateResult::rejected(RejectReason::MaintainabilityFail, detail, &facts);
    }
    GateResult::accepted(&facts)
}

/// The rule on the size of the tree: the statement holds at most six nodes per unit of `L0`.
fn check_size(facts: &Facts, l0: u32) -> Option<String> {
    let limit = NODE_COUNT_PER_L0.saturating_mul(l0);
    if facts.node_count <= limit {
        return None;
    }
    Some(format!(
        "the statement holds {} nodes and the limit is {NODE_COUNT_PER_L0} * L0 = {limit}",
        facts.node_count
    ))
}

/// The rule on the depth of the subqueries.
fn check_depth(facts: &Facts) -> Option<String> {
    if facts.max_subquery_depth <= MAX_SUBQUERY_DEPTH {
        return None;
    }
    Some(format!(
        "the statement nests its subqueries {} levels deep and the limit is {MAX_SUBQUERY_DEPTH}",
        facts.max_subquery_depth
    ))
}

/// The rule on the number of the CTEs.
fn check_ctes(facts: &Facts) -> Option<String> {
    let count = cte_count(facts);
    if count <= MAX_CTE_COUNT {
        return None;
    }
    Some(format!(
        "the statement holds {count} CTEs and the limit is {MAX_CTE_COUNT}"
    ))
}

/// The rule on the number of the joins.
///
/// A `JoinExpr` is one join, and every relation of a comma-joined `FROM` clause is one join.
fn check_joins(facts: &Facts) -> Option<String> {
    if facts.join_count <= MAX_JOIN_COUNT {
        return None;
    }
    Some(format!(
        "the statement holds {} joins and the limit is {MAX_JOIN_COUNT}",
        facts.join_count
    ))
}

/// The rule on the CTEs that are never referenced.
///
/// A CTE is referenced when the statement reads a relation of that name.
fn check_references(facts: &Facts) -> Option<String> {
    let unreferenced = facts
        .cte_names
        .iter()
        .find(|name| !facts.referenced.contains(*name));
    unreferenced.map(|name| format!("the CTE {name} is defined and never referenced"))
}

/// The rule on the output columns of the outermost select list.
///
/// The name of an output column is the name the statement gives it, or the name PostgreSQL
/// derives from the expression it holds. A star names several columns, and the tree does not say
/// how many, so the columns of a star are left out of the rule.
fn check_columns(columns: &[Option<String>]) -> Option<String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for name in columns.iter().flatten() {
        if !seen.insert(name.as_str()) {
            return Some(format!(
                "the output columns of the outermost select list carry the name {name} twice"
            ));
        }
    }
    None
}

/// The names of the output columns of the outermost select list.
///
/// A name that the tree does not carry is `None`.
fn output_columns(parsed: &pg_query::protobuf::ParseResult) -> Vec<Option<String>> {
    let Some(statement) = parsed
        .stmts
        .first()
        .and_then(|stmt| stmt.stmt.as_ref())
        .and_then(|stmt| stmt.node.as_ref())
    else {
        return Vec::new();
    };
    let NodeEnum::SelectStmt(select) = statement else {
        return Vec::new();
    };
    leftmost(select)
        .target_list
        .iter()
        .filter_map(|target| target.node.as_ref())
        .filter_map(|node| match node {
            NodeEnum::ResTarget(target) => Some(output_name(target)),
            _ => None,
        })
        .collect()
}

/// The select that names the output columns of a statement.
///
/// A set operation takes the names of its left arm.
fn leftmost(select: &pg_query::protobuf::SelectStmt) -> &pg_query::protobuf::SelectStmt {
    match select.larg.as_deref() {
        Some(left) => leftmost(left),
        None => select,
    }
}

/// The name of one output column, as PostgreSQL names it.
fn output_name(target: &pg_query::protobuf::ResTarget) -> Option<String> {
    if !target.name.is_empty() {
        return Some(target.name.clone());
    }
    if !target.indirection.is_empty() {
        return None;
    }
    let value = target.val.as_deref()?;
    match value.node.as_ref() {
        Some(NodeEnum::ColumnRef(reference)) => {
            reference
                .fields
                .last()
                .and_then(|field| match field.node.as_ref() {
                    Some(NodeEnum::String(text)) => Some(text.sval.clone()),
                    _ => None,
                })
        }
        Some(NodeEnum::FuncCall(call)) => {
            call.funcname
                .last()
                .and_then(|name| match name.node.as_ref() {
                    Some(NodeEnum::String(text)) => Some(text.sval.clone()),
                    _ => None,
                })
        }
        _ => Some(UNNAMED_COLUMN.to_string()),
    }
}
