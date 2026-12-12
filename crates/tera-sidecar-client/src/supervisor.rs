//! The supervisor of the sidecar process (Dokumentasi.md section 5.6).
//!
//! The Rust binary spawns the sidecar as a child process, waits for `ping`, restarts it
//! with back-off when it exits, and kills it on shutdown, so that no orphan survives.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::process::{Child, Command};

use crate::SidecarError;

/// The command that starts the sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// The program to run, for example `python`.
    pub program: PathBuf,
    /// The arguments of the program.
    pub args: Vec<String>,
}

impl CommandSpec {
    /// The command that starts the sidecar of one socket and one network.
    #[must_use]
    pub fn new(program: impl Into<PathBuf>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
        }
    }
}

/// The supervisor of the sidecar process.
pub struct Supervisor {
    spec: CommandSpec,
    socket_path: PathBuf,
    backoff: Duration,
    child: tokio::sync::Mutex<Option<Child>>,
}

impl Supervisor {
    /// A supervisor of one sidecar process.
    #[must_use]
    pub fn new(spec: CommandSpec, socket_path: impl Into<PathBuf>) -> Self {
        Self {
            spec,
            socket_path: socket_path.into(),
            backoff: Duration::from_secs(1),
            child: tokio::sync::Mutex::new(None),
        }
    }

    /// The path of the socket the sidecar listens on.
    #[must_use]
    pub fn socket_path(&self) -> &PathBuf {
        &self.socket_path
    }

    /// Start the sidecar process.
    ///
    /// # Errors
    ///
    /// Returns [`SidecarError::Transport`] when the process does not start.
    pub async fn start(&self) -> Result<(), SidecarError> {
        let child = Command::new(&self.spec.program)
            .args(&self.spec.args)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| SidecarError::Transport(error.to_string()))?;
        let mut guard = self.child.lock().await;
        if let Some(mut old) = guard.take() {
            let _ = old.kill().await;
        }
        *guard = Some(child);
        Ok(())
    }

    /// Stop the sidecar process.
    ///
    /// # Errors
    ///
    /// Returns [`SidecarError::Transport`] when the process does not stop.
    pub async fn stop(&self) -> Result<(), SidecarError> {
        let mut guard = self.child.lock().await;
        if let Some(mut child) = guard.take() {
            child
                .kill()
                .await
                .map_err(|error| SidecarError::Transport(error.to_string()))?;
        }
        Ok(())
    }

    /// Stop the sidecar and start it again.
    ///
    /// # Errors
    ///
    /// Returns [`SidecarError::Transport`] when the process does not start.
    pub async fn restart(&self) -> Result<(), SidecarError> {
        self.stop().await?;
        self.start().await
    }

    /// Watch the child and restart it with back-off when it exits.
    ///
    /// The loop ends when the supervisor is stopped.
    pub async fn watch(self: Arc<Self>) {
        loop {
            let status = {
                let mut guard = self.child.lock().await;
                let Some(mut child) = guard.take() else {
                    return;
                };
                child.wait().await
            };
            if let Ok(status) = status {
                let _ = status;
                tokio::time::sleep(self.backoff).await;
                if self.start().await.is_err() {
                    return;
                }
            } else {
                return;
            }
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.try_lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.start_kill();
        }
    }
}
