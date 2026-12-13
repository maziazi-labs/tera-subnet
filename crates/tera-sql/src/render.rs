//! The renderer of the statements (Dokumentasi.md section 6.3).
//!
//! The renderer writes the values of the parameters into the parse tree of the statement, so
//! the text of the statement never carries a value that the miner wrote.

use pg_query::NodeEnum;
use pg_query::protobuf::Node;
use tera_core::wire::{ParamSpec, PgType};

use crate::tree;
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

impl From<tree::UnknownNode> for RenderError {
    fn from(node: tree::UnknownNode) -> Self {
        Self::Unsupported(node.to_string())
    }
}

/// Render a statement with the values of its parameters (section 6.3).
///
/// The traversal of the crate reaches every placeholder of the statement, so every value is
/// written into the tree, in every shape a statement may have.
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
    let mut parsed =
        pg_query::parse(sql, 0).map_err(|error| RenderError::Parse(error.to_string()))?;
    tree::walk_result(&mut parsed.protobuf, &mut |node| {
        let Some(NodeEnum::ParamRef(param)) = node.node.as_ref() else {
            return Ok(());
        };
        let index = usize::try_from(param.number).unwrap_or(0).saturating_sub(1);
        let Some(spec) = specs.get(index) else {
            return Err(RenderError::MissingValue(param.number));
        };
        let Some(value) = params.values.get(spec.name.as_str()) else {
            return Err(RenderError::MissingValue(param.number));
        };
        let literal = literal_node(value, spec.pg_type);
        node.node = literal.node;
        Ok(())
    })?;
    parsed
        .protobuf
        .deparse(pg_query::DeparseOptions::default())
        .map_err(|error| RenderError::Parse(error.to_string()))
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
