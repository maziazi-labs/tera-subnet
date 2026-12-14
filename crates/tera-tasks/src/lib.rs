//! Task specs, deterministic parameter sampling, and the per-architecture lock files.
//!
//! Specification: Dokumentasi.md section 10, section 8.3, section 8.5, and Appendix A.
//! Work lane: lane:core. Built by CM-14.
//!
//! The crate holds three things:
//!
//! * the spec of every task, read from `crates/tera-tasks/specs/<task_id>.toml`;
//! * the sampler of the parameter sets, the deterministic generator of section 8.3, whose frozen
//!   vectors are `tests/golden/prng_vectors.json`;
//! * the lock file of the tasks, the measurements of the anchors, and the rules of section 8.5
//!   that a lock has to meet.

pub mod dates;
pub mod lock;
pub mod prng;
pub mod sampler;
pub mod spec;

pub use lock::{
    AnchorMeasurement, LockError, LockedTask, TaskLock, lock_task, read_lock, statement_timeout_ms,
    write_lock,
};
pub use prng::{SeedTag, SplitMix64, expand_chain_seed, seed32};
pub use sampler::{
    DomainError, DomainSpec, ParamSet, ParamValue, sample_set_with_anchor, sample_sets,
};
pub use spec::{RawTaskToml, SpecError, load_spec, load_spec_with_lock};
