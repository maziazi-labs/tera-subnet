//! The sandbox and its session (Dokumentasi.md sections 6.5 and 8.1).
//!
//! Every candidate opens its own container, so that no index of one candidate is visible to
//! another one, and so that the memory of one candidate never touches the validator.

use std::time::Instant;

use async_trait::async_trait;
use tera_core::error::RejectReason;
use tera_core::types::TaskSpec;

use crate::executors::{DockerExecExecutor, ExecError, Executor};
use crate::runner::{DockerRunner, Output, Role, container_name};
use crate::settings::BUILDER_STATEMENT_TIMEOUT_MS;

/// The failure of a sandbox (section 8.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxFailure {
    /// The container did not open, or the image is missing.
    Sandbox(String),
    /// The statement of the candidate did not finish in its time.
    ExecTimeout,
    /// The statement of the candidate failed.
    Exec(String),
}

impl SandboxFailure {
    /// The reason of the failure, as the wire of the validator writes it.
    #[must_use]
    pub fn reason(&self) -> RejectReason {
        match self {
            Self::Sandbox(_) => RejectReason::SandboxFailure,
            Self::ExecTimeout => RejectReason::ExecTimeout,
            Self::Exec(_) => RejectReason::ExecError,
        }
    }
}

impl std::fmt::Display for SandboxFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sandbox(message) => write!(formatter, "the sandbox failed: {message}"),
            Self::ExecTimeout => write!(formatter, "the statement did not finish in its time"),
            Self::Exec(message) => write!(formatter, "the statement failed: {message}"),
        }
    }
}

impl std::error::Error for SandboxFailure {}

/// The sandbox of a task (section 6.5).
#[async_trait]
pub trait Sandbox: Send + Sync {
    /// Open a fresh container for a task.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxFailure`] when the container does not open.
    async fn open(&self, task: &TaskSpec) -> Result<Box<dyn SandboxSession>, SandboxFailure>;
}

/// The session of a sandbox (section 6.5).
#[async_trait]
pub trait SandboxSession: Send {
    /// The executor of the session.
    fn executor(&self) -> &dyn Executor;

    /// The name of the container of the session.
    fn container(&self) -> &str;

    /// The size of the indexes and the size of the tables, in bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ExecError`] when the database refuses the query.
    async fn relation_sizes(
        &mut self,
        indexes: &[String],
        tables: &[String],
    ) -> Result<(u64, u64), ExecError>;

    /// Close the session and remove the container.
    async fn close(self: Box<Self>);
}

/// The sandbox that runs the container of PostgreSQL 16.
#[derive(Debug, Clone)]
pub struct DockerSandbox {
    /// The runner of the container.
    runner: DockerRunner,
    /// The image of the family of the task.
    image: String,
    /// The time budget of one statement of the reader, in milliseconds.
    reader_timeout_ms: u32,
}

impl DockerSandbox {
    /// The sandbox of an image.
    #[must_use]
    pub fn new(image: impl Into<String>, reader_timeout_ms: u32) -> Self {
        Self {
            runner: DockerRunner::new(),
            image: image.into(),
            reader_timeout_ms,
        }
    }

    /// The image of the sandbox.
    #[must_use]
    pub fn image(&self) -> &str {
        &self.image
    }

    /// Wait until the container answers.
    async fn wait_until_ready(&self, container: &str) -> Result<(), SandboxFailure> {
        let deadline = Instant::now() + crate::runner::READY_TIMEOUT;
        loop {
            let outcome = self
                .runner
                .exec(
                    container,
                    Role::Reader,
                    "main",
                    "SELECT 1",
                    Output::Text,
                    self.reader_timeout_ms,
                )
                .await;
            match outcome {
                Ok(result) if result.ok() => return Ok(()),
                _ => {}
            }
            if Instant::now() >= deadline {
                return Err(SandboxFailure::Sandbox(
                    "the container did not answer in ten seconds".to_string(),
                ));
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
}

#[async_trait]
impl Sandbox for DockerSandbox {
    async fn open(&self, _task: &TaskSpec) -> Result<Box<dyn SandboxSession>, SandboxFailure> {
        let container = container_name();
        self.runner
            .start(&self.image, &container)
            .await
            .map_err(|error| SandboxFailure::Sandbox(error.to_string()))?;
        self.wait_until_ready(&container).await?;
        Ok(Box::new(DockerSandboxSession {
            runner: self.runner.clone(),
            executor: DockerExecExecutor::new(
                self.runner.clone(),
                container.clone(),
                self.reader_timeout_ms,
            ),
            container,
        }))
    }
}

/// The session of the container of one candidate.
#[derive(Debug)]
pub struct DockerSandboxSession {
    /// The runner of the container.
    runner: DockerRunner,
    /// The name of the container.
    container: String,
    /// The executor of the session.
    executor: DockerExecExecutor,
}

impl DockerSandboxSession {
    /// The size of one relation, in bytes.
    async fn relation_size(&self, name: &str) -> Result<u64, ExecError> {
        let quoted = format!("\"{}\"", name.replace('"', "\"\""));
        let statement = format!("SELECT pg_total_relation_size('{quoted}')");
        let outcome = self
            .runner
            .exec(
                &self.container,
                Role::Builder,
                "main",
                &statement,
                Output::Text,
                BUILDER_STATEMENT_TIMEOUT_MS,
            )
            .await
            .map_err(|error| match error {
                crate::runner::SandboxError::Timeout { .. } => ExecError::Timeout,
                crate::runner::SandboxError::Docker { stderr, .. } => ExecError::Failed(stderr),
            })?;
        if !outcome.ok() {
            return Err(ExecError::Failed(outcome.stderr.trim().to_string()));
        }
        outcome
            .stdout
            .trim()
            .parse::<u64>()
            .map_err(|error| ExecError::Failed(format!("the size is not a number: {error}")))
    }
}

#[async_trait]
impl SandboxSession for DockerSandboxSession {
    fn executor(&self) -> &dyn Executor {
        &self.executor
    }

    fn container(&self) -> &str {
        &self.container
    }

    async fn relation_sizes(
        &mut self,
        indexes: &[String],
        tables: &[String],
    ) -> Result<(u64, u64), ExecError> {
        let mut index_bytes = 0_u64;
        for index in indexes {
            index_bytes = index_bytes.saturating_add(self.relation_size(index).await?);
        }
        let mut table_bytes = 0_u64;
        for table in tables {
            table_bytes = table_bytes.saturating_add(self.relation_size(table).await?);
        }
        Ok((index_bytes, table_bytes))
    }

    async fn close(self: Box<Self>) {
        let _ = self.runner.stop(&self.container).await;
    }
}
