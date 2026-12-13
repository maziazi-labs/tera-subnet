//! The test doubles of the spec tests (Dokumentasi.md section 11).
//!
//! `FakeSandbox` answers with the scripted measurements of a parameter set, `FakeChain`
//! holds the state of the chain that a round needs, and `SqliteExecutor` runs the ANSI
//! subset of the queries on an in-memory database with a toy schema. `results_equal` is
//! the comparison of section 8.4 step 5, and every executor uses it.
//!
//! The doubles stand in for the code that CM-09 to CM-21 still have to write. They are
//! the seams the pending tests of `tests/adversarial_sim.rs` are written against.

pub mod chain;
pub mod executor;
pub mod sandbox;

pub use chain::{FakeChain, SeedError};
pub use executor::{Order, ResultSet, SqliteExecutor, results_equal};
pub use sandbox::{FakeSandbox, Measurement};
