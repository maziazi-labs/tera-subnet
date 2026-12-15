//! The tasks of the subnet (Dokumentasi.md sections 3.1 and 8.3).
//!
//! The validator needs the specification of the task of the round before it asks a
//! miner. The specifications of the repository are embedded into the binary, so every
//! validator of the subnet draws the same tasks, and no file of the machine of the
//! validator can change a task in the middle of a round.

use tera_core::types::TaskSpec;
use tera_tasks::RawTaskToml;
use thiserror::Error;

/// The specification of every task of the subnet, as the repository holds it.
const SPECS: [(&str, &str); 5] = [
    (
        "tpch_q09_profit_measure",
        include_str!("../../tera-tasks/specs/tpch_q09_profit_measure.toml"),
    ),
    (
        "tpch_q18_large_volume",
        include_str!("../../tera-tasks/specs/tpch_q18_large_volume.toml"),
    ),
    (
        "job_17a_multi_join",
        include_str!("../../tera-tasks/specs/job_17a_multi_join.toml"),
    ),
    (
        "oss_supabase_audit_filter",
        include_str!("../../tera-tasks/specs/oss_supabase_audit_filter.toml"),
    ),
    (
        "oss_django_orm_pagination",
        include_str!("../../tera-tasks/specs/oss_django_orm_pagination.toml"),
    ),
];

/// Why the specification of a task cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TaskError {
    /// The task is not a task of the subnet.
    #[error("the task {0} is not a task of the subnet")]
    Unknown(String),
    /// The specification of the task cannot be read.
    #[error("the task {task_id} cannot be read: {detail}")]
    Invalid {
        /// The task that cannot be read.
        task_id: String,
        /// What happened, in words.
        detail: String,
    },
}

/// The source of the specification of a task.
pub trait TaskRegistry: Send + Sync {
    /// The specification of the task.
    ///
    /// # Errors
    ///
    /// Returns [`TaskError`] when the task is unknown or when its specification cannot
    /// be read.
    fn task(&self, task_id: &str) -> Result<TaskSpec, TaskError>;
}

/// The tasks of the subnet, embedded into the binary.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmbeddedTasks;

impl EmbeddedTasks {
    /// The tasks of the subnet.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl TaskRegistry for EmbeddedTasks {
    fn task(&self, task_id: &str) -> Result<TaskSpec, TaskError> {
        let Some((_, text)) = SPECS.iter().find(|(name, _)| *name == task_id) else {
            return Err(TaskError::Unknown(task_id.to_string()));
        };
        let raw: RawTaskToml = toml::from_str(text).map_err(|error| TaskError::Invalid {
            task_id: task_id.to_string(),
            detail: error.to_string(),
        })?;
        raw.hydrate(None).map_err(|error| TaskError::Invalid {
            task_id: task_id.to_string(),
            detail: error.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{EmbeddedTasks, TaskError, TaskRegistry};
    use tera_core::config::TASK_ORDER;

    #[test]
    fn every_task_of_the_round_order_is_known() {
        let tasks = EmbeddedTasks::new();
        for task_id in TASK_ORDER {
            let task = tasks
                .task(task_id)
                .unwrap_or_else(|error| panic!("the task {task_id} is known: {error}"));
            assert_eq!(task.task_id, task_id);
            assert_ne!(task.query, "");
        }
    }

    #[test]
    fn a_task_that_is_not_of_the_subnet_is_refused() {
        let tasks = EmbeddedTasks::new();
        assert_eq!(
            tasks.task("tpch_q00_nothing"),
            Err(TaskError::Unknown("tpch_q00_nothing".to_string()))
        );
    }
}
