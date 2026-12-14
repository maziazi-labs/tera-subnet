//! Sandbox image helpers, container runner, executors, and buffer and cost measurement.
//!
//! Specification: Dokumentasi.md sections 6.5 and 8. Work lane: lane:sandbox. Built by
//! CM-15.
//!
//! The crate holds the pieces the evaluator of section 8.4 sequences:
//!
//! * [`image`] and [`settings`] hold the image of a family and the settings of the
//!   container, so that the container and the specification cannot drift apart;
//! * [`runner`] drives the `docker` command of the container;
//! * [`executors`] runs the statements and compares two results;
//! * [`measurement`] reads the buffers and the cost of a plan;
//! * [`sandbox`] opens the container of one candidate and closes it again.

pub mod csv;
pub mod decimal;
pub mod executors;
pub mod image;
pub mod measurement;
pub mod runner;
pub mod sandbox;
pub mod settings;

pub use decimal::{Decimal, DecimalError};
pub use executors::{DockerExecExecutor, ExecError, Executor, Row, SqliteExecutor, results_equal};
pub use image::{IMAGE_FAMILIES, IMAGE_REGISTRY, ImageError, SandboxImage, family_of_task};
pub use measurement::Measurement;
pub use runner::{DockerRunner, ExecOutcome, Output, Role, SandboxError};
pub use sandbox::{DockerSandbox, Sandbox, SandboxFailure, SandboxSession};
pub use settings::{
    BUILDER_ROLE, BUILDER_STATEMENT_TIMEOUT_MS, POSTGRES_SETTINGS, POSTGRES_VERSION, READER_ROLE,
};
