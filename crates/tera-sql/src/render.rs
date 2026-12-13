//! The renderer of the statements (Dokumentasi.md section 6.3).
//!
//! The renderer writes the values of the parameters into the parse tree of the statement, so
//! the text of the statement never carries a value that the miner wrote.

use std::collections::BTreeMap;

use pg_query::protobuf::Node;
use pg_query::{NodeEnum, NodeRef};
use tera_core::wire::{ParamSpec, PgType};

use crate::types::{Literal, ParamSet};

/// The error of the renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// The statement does not parse.
    Parse(String),
    /// A placeholder of the statement has no value.
    MissingValue(i32),
    /// The tree holds a node the renderer does not know.
    Unsupported(String),
}

/// Render a statement with the values of its parameters (section 6.3).
///
/// # Arguments
///
/// * `sql` - the statement of the candidate.
/// * `params` - the values of the parameters.
/// * `specs` - the parameters of the task, in the order of the placeholders.
pub fn render_with_params(
    sql: &str,
    params: &ParamSet,
    specs: &[ParamSpec],
) -> Result<String, RenderError> {
    let parsed = pg_query::parse(sql, 0).map_err(|error| RenderError::Parse(error.to_string()))?;
    let mut values: BTreeMap<i32, (Literal, PgType)> = BTreeMap::new();
    for (node, _, _, _) in parsed.protobuf.nodes() {
        let NodeRef::ParamRef(param) = node else {
            continue;
        };
        let index = usize::try_from(param.number).unwrap_or(0);
        let Some(spec) = specs.get(index.saturating_sub(1)) else {
            return Err(RenderError::MissingValue(param.number));
        };
        let Some(value) = params.values.get(spec.name.as_str()) else {
            return Err(RenderError::MissingValue(param.number));
        };
        values.insert(param.number, (value.clone(), spec.pg_type));
    }
    let mut result = parsed.protobuf.clone();
    for statement in &mut result.stmts {
        let Some(node) = statement.stmt.as_mut() else {
            continue;
        };
        let kind = node.node.take();
        let rebuilt = match kind {
            Some(kind) => substitute(&kind, &values)?,
            None => Node { node: None },
        };
        node.node = rebuilt.node;
    }
    result
        .deparse(pg_query::DeparseOptions::default())
        .map_err(|error| RenderError::Parse(error.to_string()))
}

/// Write the values into the tree of one expression.
fn substitute_expression(
    kind: &NodeEnum,
    values: &BTreeMap<i32, (Literal, PgType)>,
) -> Result<NodeEnum, RenderError> {
    let rebuilt = match kind {
        NodeEnum::AExpr(expression) => {
            let mut expression = expression.clone();
            expression.lexpr = substitute_box(expression.lexpr.as_deref(), values)?;
            expression.rexpr = substitute_box(expression.rexpr.as_deref(), values)?;
            NodeEnum::AExpr(expression)
        }
        NodeEnum::BoolExpr(expression) => {
            let mut expression = expression.clone();
            expression.args = substitute_list(&expression.args, values)?;
            NodeEnum::BoolExpr(expression)
        }
        NodeEnum::NullTest(test) => {
            let mut test = test.clone();
            test.arg = substitute_box(test.arg.as_deref(), values)?;
            NodeEnum::NullTest(test)
        }
        NodeEnum::TypeCast(cast) => {
            let mut cast = cast.clone();
            cast.arg = substitute_box(cast.arg.as_deref(), values)?;
            NodeEnum::TypeCast(cast)
        }
        NodeEnum::FuncCall(call) => {
            let mut call = call.clone();
            call.args = substitute_list(&call.args, values)?;
            call.agg_order = substitute_list(&call.agg_order, values)?;
            NodeEnum::FuncCall(call)
        }
        NodeEnum::CaseExpr(expression) => {
            let mut expression = expression.clone();
            expression.arg = substitute_box(expression.arg.as_deref(), values)?;
            expression.args = substitute_list(&expression.args, values)?;
            expression.defresult = substitute_box(expression.defresult.as_deref(), values)?;
            NodeEnum::CaseExpr(expression)
        }
        NodeEnum::CaseWhen(branch) => {
            let mut branch = branch.clone();
            branch.expr = substitute_box(branch.expr.as_deref(), values)?;
            branch.result = substitute_box(branch.result.as_deref(), values)?;
            NodeEnum::CaseWhen(branch)
        }
        NodeEnum::CoalesceExpr(expression) => {
            let mut expression = expression.clone();
            expression.args = substitute_list(&expression.args, values)?;
            NodeEnum::CoalesceExpr(expression)
        }
        NodeEnum::MinMaxExpr(expression) => {
            let mut expression = expression.clone();
            expression.args = substitute_list(&expression.args, values)?;
            NodeEnum::MinMaxExpr(expression)
        }
        NodeEnum::NullIfExpr(expression) => {
            let mut expression = expression.clone();
            expression.args = substitute_list(&expression.args, values)?;
            NodeEnum::NullIfExpr(expression)
        }
        NodeEnum::AArrayExpr(expression) => {
            let mut expression = expression.clone();
            expression.elements = substitute_list(&expression.elements, values)?;
            NodeEnum::AArrayExpr(expression)
        }
        NodeEnum::RowExpr(expression) => {
            let mut expression = expression.clone();
            expression.args = substitute_list(&expression.args, values)?;
            NodeEnum::RowExpr(expression)
        }
        NodeEnum::CollateExpr(expression) => {
            let mut expression = expression.clone();
            expression.arg = substitute_box(expression.arg.as_deref(), values)?;
            NodeEnum::CollateExpr(expression)
        }
        NodeEnum::FieldSelect(expression) => {
            let mut expression = expression.clone();
            expression.arg = substitute_box(expression.arg.as_deref(), values)?;
            NodeEnum::FieldSelect(expression)
        }
        NodeEnum::NamedArgExpr(expression) => {
            let mut expression = expression.clone();
            expression.arg = substitute_box(expression.arg.as_deref(), values)?;
            NodeEnum::NamedArgExpr(expression)
        }
        NodeEnum::CoerceViaIo(expression) => {
            let mut expression = expression.clone();
            expression.arg = substitute_box(expression.arg.as_deref(), values)?;
            NodeEnum::CoerceViaIo(expression)
        }
        other => other.clone(),
    };
    Ok(rebuilt)
}

/// The node of a literal, cast to the type of its parameter.
fn literal_node(value: &Literal, kind: PgType) -> Node {
    let constant = match value {
        Literal::Integer(number) => pg_query::protobuf::AConst {
            isnull: false,
            location: 0,
            val: Some(pg_query::protobuf::a_const::Val::Ival(
                pg_query::protobuf::Integer {
                    ival: i32::try_from(*number).unwrap_or(i32::MAX),
                },
            )),
        },
        Literal::Float(number) => pg_query::protobuf::AConst {
            isnull: false,
            location: 0,
            val: Some(pg_query::protobuf::a_const::Val::Fval(
                pg_query::protobuf::Float {
                    fval: number.clone(),
                },
            )),
        },
        Literal::Boolean(flag) => pg_query::protobuf::AConst {
            isnull: false,
            location: 0,
            val: Some(pg_query::protobuf::a_const::Val::Boolval(
                pg_query::protobuf::Boolean { boolval: *flag },
            )),
        },
        Literal::Text(text) => pg_query::protobuf::AConst {
            isnull: false,
            location: 0,
            val: Some(pg_query::protobuf::a_const::Val::Sval(
                pg_query::protobuf::String { sval: text.clone() },
            )),
        },
        Literal::Null => pg_query::protobuf::AConst {
            isnull: true,
            location: 0,
            val: None,
        },
    };
    Node {
        node: Some(NodeEnum::TypeCast(Box::new(pg_query::protobuf::TypeCast {
            arg: Some(Box::new(Node {
                node: Some(NodeEnum::AConst(constant)),
            })),
            type_name: Some(pg_query::protobuf::TypeName {
                names: vec![Node {
                    node: Some(NodeEnum::String(pg_query::protobuf::String {
                        sval: type_name(kind).to_string(),
                    })),
                }],
                ..Default::default()
            }),
            location: 0,
        }))),
    }
}

/// The name of a type, as PostgreSQL writes it.
fn type_name(kind: PgType) -> &'static str {
    match kind {
        PgType::Int4 => "int4",
        PgType::Int8 => "int8",
        PgType::Numeric => "numeric",
        PgType::Float8 => "float8",
        PgType::Text => "text",
        PgType::Varchar => "varchar",
        PgType::Char => "char",
        PgType::Uuid => "uuid",
        PgType::Date => "date",
        PgType::Timestamp => "timestamp",
        PgType::Timestamptz => "timestamptz",
        PgType::Bool => "bool",
        PgType::Jsonb => "jsonb",
    }
}

/// Write the values into the tree of one node.
fn substitute(
    kind: &NodeEnum,
    values: &BTreeMap<i32, (Literal, PgType)>,
) -> Result<Node, RenderError> {
    let rebuilt = match kind {
        NodeEnum::ParamRef(param) => {
            let Some((value, kind)) = values.get(&param.number) else {
                return Err(RenderError::MissingValue(param.number));
            };
            let node = literal_node(value, *kind);
            node.node.unwrap_or(NodeEnum::ParamRef(*param))
        }
        NodeEnum::ResTarget(target) => {
            let mut target = target.clone();
            target.val = substitute_box(target.val.as_deref(), values)?;
            NodeEnum::ResTarget(target)
        }
        NodeEnum::SortBy(sort) => {
            let mut sort = sort.clone();
            sort.node = substitute_box(sort.node.as_deref(), values)?;
            NodeEnum::SortBy(sort)
        }
        NodeEnum::SubLink(link) => {
            let mut link = link.clone();
            link.testexpr = substitute_box(link.testexpr.as_deref(), values)?;
            NodeEnum::SubLink(link)
        }
        NodeEnum::SelectStmt(select) => {
            let mut select = select.clone();
            select.target_list = substitute_list(&select.target_list, values)?;
            select.from_clause = substitute_list(&select.from_clause, values)?;
            select.where_clause = substitute_box(select.where_clause.as_deref(), values)?;
            select.group_clause = substitute_list(&select.group_clause, values)?;
            select.having_clause = substitute_box(select.having_clause.as_deref(), values)?;
            select.sort_clause = substitute_list(&select.sort_clause, values)?;
            select.limit_offset = substitute_box(select.limit_offset.as_deref(), values)?;
            select.limit_count = substitute_box(select.limit_count.as_deref(), values)?;
            select.values_lists = substitute_list(&select.values_lists, values)?;
            select.with_clause = substitute_with(select.with_clause.clone(), values)?;
            NodeEnum::SelectStmt(select)
        }
        NodeEnum::RangeSubselect(sub) => {
            let mut sub = sub.clone();
            sub.subquery = substitute_box(sub.subquery.as_deref(), values)?;
            NodeEnum::RangeSubselect(sub)
        }
        NodeEnum::JoinExpr(join) => {
            let mut join = join.clone();
            join.larg = substitute_box(join.larg.as_deref(), values)?;
            join.rarg = substitute_box(join.rarg.as_deref(), values)?;
            join.quals = substitute_box(join.quals.as_deref(), values)?;
            NodeEnum::JoinExpr(join)
        }
        NodeEnum::FromExpr(from) => {
            let mut from = from.clone();
            from.fromlist = substitute_list(&from.fromlist, values)?;
            from.quals = substitute_box(from.quals.as_deref(), values)?;
            NodeEnum::FromExpr(from)
        }
        NodeEnum::CommonTableExpr(cte) => {
            let mut cte = cte.clone();
            cte.ctequery = substitute_box(cte.ctequery.as_deref(), values)?;
            NodeEnum::CommonTableExpr(cte)
        }
        other => substitute_expression(other, values)?,
    };
    Ok(Node {
        node: Some(rebuilt),
    })
}

/// Write the values into the CTEs of a statement.
fn substitute_with(
    mut clause: Option<pg_query::protobuf::WithClause>,
    values: &BTreeMap<i32, (Literal, PgType)>,
) -> Result<Option<pg_query::protobuf::WithClause>, RenderError> {
    let Some(clause) = clause.as_mut() else {
        return Ok(None);
    };
    clause.ctes = substitute_list(&clause.ctes, values)?;
    Ok(Some(clause.clone()))
}

/// Write the values into a list of nodes.
fn substitute_list(
    nodes: &[Node],
    values: &BTreeMap<i32, (Literal, PgType)>,
) -> Result<Vec<Node>, RenderError> {
    let mut rebuilt = Vec::with_capacity(nodes.len());
    for node in nodes {
        rebuilt.push(substitute_node(node, values)?);
    }
    Ok(rebuilt)
}

/// Write the values into one node.
fn substitute_node(
    node: &Node,
    values: &BTreeMap<i32, (Literal, PgType)>,
) -> Result<Node, RenderError> {
    let Some(kind) = node.node.as_ref() else {
        return Ok(node.clone());
    };
    substitute(kind, values)
}

/// Write the values into an optional node.
fn substitute_box(
    node: Option<&Node>,
    values: &BTreeMap<i32, (Literal, PgType)>,
) -> Result<Option<Box<Node>>, RenderError> {
    match node {
        Some(node) => Ok(Some(Box::new(substitute_node(node, values)?))),
        None => Ok(None),
    }
}
