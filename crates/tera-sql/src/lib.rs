//! SQL guard, maintainability gate, index rules, anonymizer, and renderer.
//!
//! Specification: Dokumentasi.md section 6.3. Work lane: lane:sql. Built by CM-12.
//! The canonical hash and the plan-shape hash of CM-13, the maintainability gate of CM-18,
//! and the anonymizer of CM-17 land in the same crate, one module each.

pub mod anonymize;
pub mod gate;
pub mod guard;
pub mod hash;
pub mod index;
pub mod render;
pub mod tree;
pub mod types;

pub use anonymize::{
    AnonError, AnonymizedBundle, TokenMap, anonymize, deanonymize_index, deanonymize_sql,
};
pub use gate::{GateResult, gate};
pub use guard::{BASE_FUNCTIONS, MAX_SQL_BYTES, check_query};
pub use hash::{HashError, canonical_hash, plan_shape_hash};
pub use index::{check_index, check_indexes, render_index_ddl};
pub use render::{RenderError, render_with_params};
pub use types::{GuardResult, Literal, ParamSet};
