//! The measurement of the anchors and of the candidates (Dokumentasi.md section 13.3).
//!
//! The measurement is the work of the evaluator of the validator and of the sandbox of the
//! miner: the anchor of a task is measured in the container of PostgreSQL 16, and every
//! candidate of an arm is measured the same way and compared with the rows of the anchor.
//! The harness owns the measurement behind one trait, so that the run of the workflow uses
//! the real evaluator and the tests of the harness use a double that needs no container.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tera_core::error::RejectReason;
use tera_core::types::EvalResult;
use tera_core::types::{MinerIdentity, TaskSpec};
use tera_core::wire::Solution;
use tera_sandbox::{DockerSandbox, Sandbox, SandboxFailure};
use tera_validator::evaluator::{AnchorRows, Evaluator, ParamSets};
use thiserror::Error;

/// The measurement of the anchor of a task.
#[derive(Debug, Clone, PartialEq)]
pub struct Anchor {
    /// The blocks the anchor read.
    pub buffers: u64,
    /// The cost the planner estimated for the anchor.
    pub cost: f64,
    /// The statement of the anchor.
    pub sql: String,
}

/// The measurement of one candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// Whether the candidate returned the rows of the anchor.
    pub equivalent: bool,
    /// The blocks the candidate read.
    pub buffers: Option<u64>,
    /// The cost the planner estimated for the candidate.
    pub cost: Option<f64>,
    /// Why the candidate was refused, when it was refused.
    pub rejected: Option<String>,
}

/// The failure of a measurement.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MeasureError {
    /// The container of the sandbox failed.
    #[error("the sandbox failed: {0}")]
    Sandbox(String),
}

/// A way to measure the anchors and the candidates of a run.
#[async_trait]
pub trait Measurer: Send + Sync {
    /// Measure the anchor of a task.
    ///
    /// # Errors
    ///
    /// Returns [`MeasureError`] when the sandbox does not open or when the anchor does not
    /// repeat.
    async fn anchor(&self, task: &TaskSpec, sets: &ParamSets) -> Result<Anchor, MeasureError>;

    /// Measure one candidate against the anchor of its task.
    ///
    /// # Errors
    ///
    /// Returns [`MeasureError`] when the sandbox does not open.
    async fn candidate(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        sets: &ParamSets,
    ) -> Result<Measured, MeasureError>;

    /// The digest of the image of the sandbox.
    fn image_digest(&self) -> String;

    /// The version of PostgreSQL of the image of the sandbox.
    fn postgres_version(&self) -> String;

    /// The number of the candidates the measurer measured.
    fn measured(&self) -> usize {
        0
    }
}

/// The measurer of the real sandbox: the evaluator of the validator.
pub struct SandboxMeasurer {
    /// The evaluator of the candidates.
    evaluator: Evaluator,
    /// The state of the anchor of the task that is measured.
    anchor: Mutex<Option<AnchorState>>,
    /// The digest of the image of the sandbox.
    image_digest: String,
    /// The version of PostgreSQL of the image.
    postgres_version: String,
}

/// The state of the anchor of the task that is measured.
#[derive(Debug, Clone)]
struct AnchorState {
    /// The measurement of the anchor.
    measurement: tera_core::types::Measurement,
    /// The rows of the anchor, on the sets of the task.
    rows: AnchorRows,
}

impl SandboxMeasurer {
    /// The measurer of one sandbox.
    #[must_use]
    pub fn new(
        sandbox: Arc<dyn Sandbox>,
        image_digest: impl Into<String>,
        postgres_version: impl Into<String>,
    ) -> Self {
        Self {
            evaluator: Evaluator::new(sandbox),
            anchor: Mutex::new(None),
            image_digest: image_digest.into(),
            postgres_version: postgres_version.into(),
        }
    }

    /// The measurer of the container of PostgreSQL 16 of one image.
    #[must_use]
    pub fn of_image(
        image: impl Into<String>,
        reader_timeout_ms: u32,
        image_digest: impl Into<String>,
        postgres_version: impl Into<String>,
    ) -> Self {
        Self::new(
            Arc::new(DockerSandbox::new(image, reader_timeout_ms)),
            image_digest,
            postgres_version,
        )
    }
}

#[async_trait]
impl Measurer for SandboxMeasurer {
    async fn anchor(&self, task: &TaskSpec, sets: &ParamSets) -> Result<Anchor, MeasureError> {
        let (measurement, rows) = self
            .evaluator
            .measure_anchor(task, sets)
            .await
            .map_err(|failure| failure_of(&failure))?;
        let mut held = self
            .anchor
            .lock()
            .expect("the lock of the anchor is not poisoned");
        *held = Some(AnchorState {
            measurement: measurement.clone(),
            rows,
        });
        Ok(Anchor {
            buffers: measurement.r,
            cost: measurement.c,
            sql: task.query.clone(),
        })
    }

    async fn candidate(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        sets: &ParamSets,
    ) -> Result<Measured, MeasureError> {
        let state = {
            let held = self
                .anchor
                .lock()
                .expect("the lock of the anchor is not poisoned");
            held.clone()
        };
        let Some(state) = state else {
            return Err(MeasureError::Sandbox(
                "the anchor of the task was not measured".to_string(),
            ));
        };
        let result = self
            .evaluator
            .evaluate_candidate(
                task,
                solution,
                &miner_identity(),
                sets,
                &state.measurement,
                &state.rows,
            )
            .await;
        Ok(measured_of(&result))
    }

    fn image_digest(&self) -> String {
        self.image_digest.clone()
    }

    fn postgres_version(&self) -> String {
        self.postgres_version.clone()
    }
}

/// The measurer of the tests: it measures without a container.
///
/// The measurer answers the same numbers for every candidate, so that the tests of the
/// harness read the same file twice.
pub struct FakeMeasurer {
    /// The blocks the anchor read.
    anchor_buffers: u64,
    /// The blocks a candidate read.
    candidate_buffers: u64,
    /// Whether a candidate returned the rows of the anchor.
    equivalent: bool,
    /// The number of the times a candidate was measured.
    measured: Mutex<usize>,
}

impl FakeMeasurer {
    /// The measurer of one anchor and one candidate.
    #[must_use]
    pub fn new(anchor_buffers: u64, candidate_buffers: u64, equivalent: bool) -> Self {
        Self {
            anchor_buffers,
            candidate_buffers,
            equivalent,
            measured: Mutex::new(0),
        }
    }
}

#[async_trait]
impl Measurer for FakeMeasurer {
    async fn anchor(&self, task: &TaskSpec, _sets: &ParamSets) -> Result<Anchor, MeasureError> {
        Ok(Anchor {
            buffers: self.anchor_buffers,
            cost: 1_000.0,
            sql: task.query.clone(),
        })
    }

    async fn candidate(
        &self,
        _task: &TaskSpec,
        _solution: &Solution,
        _sets: &ParamSets,
    ) -> Result<Measured, MeasureError> {
        let mut measured = self
            .measured
            .lock()
            .expect("the lock of the counter is not poisoned");
        *measured += 1;
        Ok(Measured {
            equivalent: self.equivalent,
            buffers: Some(self.candidate_buffers),
            cost: Some(500.0),
            rejected: None,
        })
    }

    fn image_digest(&self) -> String {
        "sha256:0000000000000000000000000000000000000000000000000000000000000000".to_string()
    }

    fn postgres_version(&self) -> String {
        tera_sandbox::POSTGRES_VERSION.to_string()
    }

    fn measured(&self) -> usize {
        *self
            .measured
            .lock()
            .expect("the lock of the counter is not poisoned")
    }
}

/// The identity of the miner that answers in the harness.
///
/// The harness is not a round of the subnet, so the identity names the harness itself.
fn miner_identity() -> MinerIdentity {
    MinerIdentity {
        uid: 0,
        hotkey: "empirical".to_string(),
        coldkey: "empirical".to_string(),
    }
}

/// The measurement of the result of the evaluation of a candidate.
///
/// The candidate returned the rows of the anchor only when the evaluation returned a
/// measurement: the refusal of the guard, the timeout of the statement, and the failure of
/// the sandbox never compared the rows of the candidate with the rows of the anchor, so
/// such a candidate is not equivalent. The refusal `NoImprovement` is the one that keeps
/// the rows of the anchor and refuses only the gain.
fn measured_of(result: &EvalResult) -> Measured {
    let equivalent = matches!(
        result.reject_reason,
        None | Some(RejectReason::NoImprovement)
    );
    let rejected = result.reject_reason.map(|reason| reason.to_string());
    let (buffers, cost) = result
        .measurement
        .as_ref()
        .map_or((None, None), |measurement| {
            (Some(measurement.r), Some(measurement.c))
        });
    Measured {
        equivalent,
        buffers,
        cost,
        rejected,
    }
}

/// The failure of the sandbox, as a failure of the measurement.
fn failure_of(failure: &SandboxFailure) -> MeasureError {
    MeasureError::Sandbox(failure.to_string())
}

#[cfg(test)]
mod tests {
    use tera_core::error::RejectReason;
    use tera_core::types::{EvalResult, Measurement, MinerIdentity, TaskSpec, Tier};
    use tera_core::wire::{ResultOrder, Solution};
    use tera_validator::evaluator::ParamSets;

    use super::{FakeMeasurer, Measurer, measured_of};

    /// The task of the tests.
    fn task() -> TaskSpec {
        TaskSpec {
            task_id: "tpch_q18_large_volume".to_string(),
            tier: Tier::Analytical,
            dataset_id: "tpch_sf_0_1".to_string(),
            ddl: Vec::new(),
            query: "SELECT 1".to_string(),
            param_specs: Vec::new(),
            param_domains: Vec::new(),
            result_order: ResultOrder::Any,
            columns: Vec::new(),
            min_result_rows: 0,
            statement_timeout_ms: 5_000,
            allowed_functions: std::collections::BTreeSet::default(),
        }
    }

    #[tokio::test]
    async fn the_empirical_fake_measurer_measures_the_anchor() {
        let measurer = FakeMeasurer::new(10_000, 5_000, true);
        let sets = ParamSets::new(Vec::new(), Vec::new(), Vec::new());
        let anchor = measurer.anchor(&task(), &sets).await.expect("the anchor");
        assert_eq!(anchor.buffers, 10_000, "the anchor read the blocks");
        assert_eq!(anchor.sql, "SELECT 1", "the anchor is the statement");
    }

    #[tokio::test]
    async fn the_empirical_fake_measurer_measures_every_candidate() {
        let measurer = FakeMeasurer::new(10_000, 5_000, true);
        let sets = ParamSets::new(Vec::new(), Vec::new(), Vec::new());
        let solution = Solution {
            rewritten_sql: "SELECT 2".to_string(),
            new_indexes: Vec::new(),
        };
        let result = measurer
            .candidate(&task(), &solution, &sets)
            .await
            .expect("the candidate");
        assert!(result.equivalent, "the candidate is equivalent");
        assert_eq!(result.buffers, Some(5_000), "the candidate read the blocks");
        assert_eq!(measurer.measured(), 1, "the measurer counted the candidate");
    }

    /// The result of an evaluation with a reason and a measurement.
    fn result_of(reason: Option<RejectReason>, measured: bool) -> EvalResult {
        EvalResult {
            miner: MinerIdentity {
                uid: 0,
                hotkey: "empirical".to_string(),
                coldkey: "empirical".to_string(),
            },
            reject_reason: reason,
            solution: None,
            canonical_hash: None,
            node_count: None,
            measurement: measured.then(|| Measurement {
                r: 5_000,
                c: 100.0,
                per_set: Vec::new(),
                plan_shape_hash: String::new(),
                new_index_bytes: 0,
                base_table_bytes: 0,
                index_ratio: 0.0,
                wall_ms: 0.0,
            }),
        }
    }

    #[test]
    fn the_empirical_measurement_calls_a_candidate_equivalent_when_the_rows_matched() {
        let measured = measured_of(&result_of(None, true));
        assert!(measured.equivalent, "the accepted candidate is equivalent");
        let improved = measured_of(&result_of(Some(RejectReason::NoImprovement), true));
        assert!(
            improved.equivalent,
            "the candidate without a gain kept the rows of the anchor"
        );
    }

    #[test]
    fn the_empirical_measurement_calls_a_refused_candidate_not_equivalent() {
        for reason in [
            RejectReason::ResultMismatch,
            RejectReason::ExecTimeout,
            RejectReason::UnstableMeasurement,
            RejectReason::SandboxFailure,
            RejectReason::MaintainabilityFail,
        ] {
            let measured = measured_of(&result_of(Some(reason), false));
            assert!(
                !measured.equivalent,
                "the refused candidate is not equivalent: {reason}"
            );
        }
    }
}
