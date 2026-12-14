//! The container runner of the sandbox (Dokumentasi.md section 8.1).
//!
//! One container per candidate, without a network and without a host socket, so that the
//! statement of a miner never leaves the container and macOS and Linux behave the same.
//! The runner drives the `docker` command line, as the verified recipe of the specification
//! does.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::settings::settings_arguments;

/// The role a statement runs as (section 8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The role that owns the tables and builds the indexes.
    Builder,
    /// The role that runs the statement of a miner.
    Reader,
}

impl Role {
    /// The name of the role in PostgreSQL.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Builder => crate::settings::BUILDER_ROLE,
            Self::Reader => crate::settings::READER_ROLE,
        }
    }
}

/// The shape of the output of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// The rows, one per line, in the comma separated format of `psql`.
    Csv,
    /// The text of the statement, as PostgreSQL writes it.
    Text,
}

/// The result of one statement in the container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutcome {
    /// The code the command of the container returned.
    pub status: i32,
    /// What the statement wrote on the standard output.
    pub stdout: String,
    /// What the statement wrote on the standard error.
    pub stderr: String,
}

impl ExecOutcome {
    /// Whether the statement succeeded.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.status == 0
    }
}

/// The error of the runner.
#[derive(Debug)]
pub enum SandboxError {
    /// The `docker` command failed.
    Docker {
        /// The command that failed.
        command: String,
        /// The code the command returned.
        status: Option<i32>,
        /// What the command wrote on the standard error.
        stderr: String,
    },
    /// The statement did not finish in the time it was given.
    Timeout {
        /// The statement that did not finish.
        sql: String,
    },
}

impl std::fmt::Display for SandboxError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Docker {
                command,
                status,
                stderr,
            } => write!(
                formatter,
                "the command {command} failed with the code {status:?}: {stderr}"
            ),
            Self::Timeout { sql } => write!(formatter, "the statement did not finish: {sql}"),
        }
    }
}

impl std::error::Error for SandboxError {}

/// The counter of the names of the containers.
static CONTAINERS: AtomicU64 = AtomicU64::new(0);

/// The name of a container of this process.
#[must_use]
pub fn container_name() -> String {
    let counter = CONTAINERS.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("pgfin-{nanos}-{counter}")
}

/// The runner of the containers.
#[derive(Debug, Clone)]
pub struct DockerRunner {
    /// The command that drives the containers.
    program: String,
}

impl Default for DockerRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl DockerRunner {
    /// The runner that drives the `docker` command of the path of the host.
    #[must_use]
    pub fn new() -> Self {
        Self {
            program: "docker".to_string(),
        }
    }

    /// The runner that drives another command, for the tests.
    #[must_use]
    pub fn with_program(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
        }
    }

    /// The arguments of the command that starts a container (section 8.1).
    ///
    /// The container has no network, one CPU, one gigabyte of memory, no capability, and no
    /// privilege that the container did not ask for.
    #[must_use]
    pub fn run_arguments(image: &str, name: &str) -> Vec<String> {
        let mut arguments = vec![
            "run".to_string(),
            "-d".to_string(),
            "--rm".to_string(),
            "--name".to_string(),
            name.to_string(),
            "--network=none".to_string(),
            "--cpus=1".to_string(),
            "--memory=1g".to_string(),
            "--memory-swap=1g".to_string(),
            "--pids-limit=256".to_string(),
            "--cap-drop=ALL".to_string(),
            "--security-opt=no-new-privileges".to_string(),
            "--tmpfs".to_string(),
            "/tmp:rw,size=256m".to_string(),
            "--tmpfs".to_string(),
            "/var/run/postgresql:rw,mode=1777".to_string(),
            image.to_string(),
            "postgres".to_string(),
            "-c".to_string(),
            "listen_addresses=".to_string(),
            "-c".to_string(),
            "unix_socket_directories=/var/run/postgresql".to_string(),
        ];
        arguments.extend(settings_arguments());
        arguments
    }

    /// Start a container and wait until it answers.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError`] when the `docker` command fails.
    pub async fn start(&self, image: &str, name: &str) -> Result<String, SandboxError> {
        let arguments = Self::run_arguments(image, name);
        let outcome = self.command(&arguments).await?;
        if !outcome.ok() {
            return Err(SandboxError::Docker {
                command: format!("{} {}", self.program, arguments.join(" ")),
                status: Some(outcome.status),
                stderr: outcome.stderr,
            });
        }
        Ok(name.to_string())
    }

    /// Run a statement in a container.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError`] when the `docker` command fails or when the statement does
    /// not finish in the time it is given.
    pub async fn exec(
        &self,
        container: &str,
        role: Role,
        database: &str,
        sql: &str,
        output: Output,
        statement_timeout_ms: u32,
    ) -> Result<ExecOutcome, SandboxError> {
        let mut arguments = vec!["exec".to_string()];
        arguments.push("-e".to_string());
        arguments.push(format!(
            "PGOPTIONS=-c statement_timeout={statement_timeout_ms}"
        ));
        arguments.push(container.to_string());
        arguments.push("psql".to_string());
        arguments.push("-X".to_string());
        arguments.push("-A".to_string());
        arguments.push("-t".to_string());
        if output == Output::Csv {
            arguments.push("--csv".to_string());
        }
        arguments.push("-v".to_string());
        arguments.push("ON_ERROR_STOP=1".to_string());
        arguments.push("-U".to_string());
        arguments.push(role.name().to_string());
        arguments.push("-d".to_string());
        arguments.push(database.to_string());
        arguments.push("-c".to_string());
        arguments.push(sql.to_string());

        let command = self.command(&arguments);
        let budget = Duration::from_millis(u64::from(statement_timeout_ms).saturating_add(2_000));
        match tokio::time::timeout(budget, command).await {
            Ok(Ok(outcome)) => Ok(outcome),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(SandboxError::Timeout {
                sql: sql.to_string(),
            }),
        }
    }

    /// Run a program inside a container.
    ///
    /// The runner uses it for the checks of the sandbox itself, for example for the routes of
    /// the network of the container.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError`] when the `docker` command fails.
    pub async fn exec_program(
        &self,
        container: &str,
        arguments: &[&str],
    ) -> Result<ExecOutcome, SandboxError> {
        let mut command = vec!["exec".to_string(), container.to_string()];
        command.extend(arguments.iter().map(|argument| (*argument).to_string()));
        self.command(&command).await
    }

    /// Remove a container.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxError`] when the `docker` command fails.
    pub async fn stop(&self, container: &str) -> Result<(), SandboxError> {
        let arguments = vec!["rm".to_string(), "-f".to_string(), container.to_string()];
        let outcome = self.command(&arguments).await?;
        if !outcome.ok() {
            return Err(SandboxError::Docker {
                command: format!("{} {}", self.program, arguments.join(" ")),
                status: Some(outcome.status),
                stderr: outcome.stderr,
            });
        }
        Ok(())
    }

    /// Run the `docker` command and wait for it.
    async fn command(&self, arguments: &[String]) -> Result<ExecOutcome, SandboxError> {
        let mut command = tokio::process::Command::new(&self.program);
        command.args(arguments);
        let output = command
            .output()
            .await
            .map_err(|error| SandboxError::Docker {
                command: format!("{} {}", self.program, arguments.join(" ")),
                status: None,
                stderr: error.to_string(),
            })?;
        Ok(ExecOutcome {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// The time a container waits until it is ready (section 8.4 step 3).
pub const READY_TIMEOUT: Duration = Duration::from_secs(10);
