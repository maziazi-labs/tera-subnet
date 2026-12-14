//! The evaluator of the candidates (Dokumentasi.md sections 6.5, 8.4, 8.6, 8.7, and 6.10).
//!
//! The evaluator owns the pipeline of section 8.4: the guard of the SQL, the maintainability
//! gate, the container of the sandbox, the equivalence of the rows, and the measurement of the
//! buffers. It is the only module that sequences the guard, the gate, and the sandbox, so no
//! other module may run a statement of a miner outside of it.
//!
//! The order of the steps is the order of the fast failure of section 8.4: the guard and the
//! gate run before a container exists, and the equivalence of the first public and the first
//! hidden set runs before the second database is built, so that a candidate that returns other
//! rows costs no measurement.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tera_core::error::RejectReason;
use tera_core::types::{
    BufferCounts, EvalResult, Measurement, MinerIdentity, SetMeasurement, TaskSpec,
};
use tera_core::wire::{IndexSpec, Solution};
use tera_sandbox::{ExecError, Row, Sandbox, SandboxFailure, SandboxSession};
use tera_scoring::constants::{CANDIDATE_BUDGET_S, INDEX_RATIO_HARD};
use tera_sql::render::RenderError;
use tera_sql::types::{Literal, ParamSet as SqlParamSet};
use tera_sql::{canonical_hash, check_indexes, check_query, gate, render_with_params};
use tera_tasks::sampler::{ParamSet, ParamValue};

/// The name of the database the candidate is measured on.
const MAIN: &str = "main";

/// The name of the second database of the container.
const ALT: &str = "alt";

/// The most times the sandbox is opened for one candidate: the first try and the two retries
/// of section 8.7.
const MAX_SANDBOX_ATTEMPTS: u32 = 3;

/// The most times a set is measured again when it does not repeat (section 8.4 step 6).
const MAX_STABILITY_RETRIES: u32 = 2;

/// The kind of a parameter set (section 8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SetTag {
    /// The two sets the miners see.
    Public,
    /// The four sets the miners never see.
    Hidden,
    /// The four sets that verify a champion.
    Verify,
}

/// The parameter sets of a round (section 6.5).
#[derive(Debug, Clone, Default)]
pub struct ParamSets {
    /// The two public sets.
    pub public: Vec<ParamSet>,
    /// The four hidden sets.
    pub hidden: Vec<ParamSet>,
    /// The four verify sets.
    pub verify: Vec<ParamSet>,
}

impl ParamSets {
    /// The sets of a round.
    #[must_use]
    pub fn new(public: Vec<ParamSet>, hidden: Vec<ParamSet>, verify: Vec<ParamSet>) -> Self {
        Self {
            public,
            hidden,
            verify,
        }
    }

    /// The sets of one kind.
    #[must_use]
    pub fn of(&self, tag: SetTag) -> &[ParamSet] {
        match tag {
            SetTag::Public => &self.public,
            SetTag::Hidden => &self.hidden,
            SetTag::Verify => &self.verify,
        }
    }
}

/// The rows of the anchor, per database and per parameter set (section 6.5).
///
/// The cache holds the rows of the anchor of the round, so that a candidate is compared with
/// the rows the anchor returned and not with the rows of another candidate.
#[derive(Debug, Clone, Default)]
pub struct AnchorRows {
    /// The rows, by database, by kind of set, and by index of the set.
    rows: BTreeMap<(String, SetTag, u32), Vec<Row>>,
}

impl AnchorRows {
    /// The empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Keep the rows of the anchor for one set.
    pub fn insert(&mut self, database: &str, tag: SetTag, set: &ParamSet, rows: Vec<Row>) {
        self.rows
            .insert((database.to_string(), tag, set.set_index), rows);
    }

    /// The rows of the anchor for one set.
    #[must_use]
    pub fn get(&self, database: &str, tag: SetTag, set: &ParamSet) -> Option<&[Row]> {
        self.rows
            .get(&(database.to_string(), tag, set.set_index))
            .map(Vec::as_slice)
    }

    /// The number of the sets the cache holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the cache holds no set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// The key of the memoisation of section 8.4.
///
/// The key is the canonical hash of the statement and the sorted hashes of the structures
/// of the indexes, so that two candidates that write the same statement with the same
/// indexes share one evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MemoKey {
    /// The canonical hash of the statement.
    canonical: String,
    /// The hashes of the structures of the indexes, sorted.
    indexes: Vec<String>,
}

/// The part of a result that two candidates of the same statement share.
///
/// The miner identity and the statement stay with the candidate that was submitted; the
/// measurement and the reason of the refusal are the result of the evaluation.
#[derive(Debug, Clone)]
struct Memoised {
    /// The reason of the refusal, when the candidate was refused.
    reject_reason: Option<RejectReason>,
    /// The measurement of the candidate.
    measurement: Option<Measurement>,
    /// The node count of the statement of the candidate.
    node_count: Option<u32>,
}

/// The evaluator of the candidates (section 6.5).
///
/// The evaluator is created once per round: its cache holds the results of the candidates
/// of the round, so that two candidates that write the same statement with the same
/// indexes share one evaluation (section 8.4).
pub struct Evaluator {
    /// The sandbox that opens the container of every candidate.
    sandbox: Arc<dyn Sandbox>,
    /// The budget of one candidate.
    budget: Duration,
    /// The results of the candidates of the round, by the key of the memoisation.
    memo: Mutex<HashMap<MemoKey, Memoised>>,
}

impl Evaluator {
    /// The evaluator of a sandbox, with the budget of section 8.4.
    #[must_use]
    pub fn new(sandbox: Arc<dyn Sandbox>) -> Self {
        Self {
            sandbox,
            budget: Duration::from_secs(CANDIDATE_BUDGET_S),
            memo: Mutex::new(HashMap::new()),
        }
    }

    /// The evaluator of a sandbox, with a budget of its own.
    #[must_use]
    pub fn with_budget(sandbox: Arc<dyn Sandbox>, budget: Duration) -> Self {
        Self {
            sandbox,
            budget,
            memo: Mutex::new(HashMap::new()),
        }
    }

    /// The budget of one candidate.
    #[must_use]
    pub fn budget(&self) -> Duration {
        self.budget
    }

    /// Measure the anchor of a task and keep its rows (section 8.4).
    ///
    /// The anchor runs in two fresh containers, and the two measurements must agree within the
    /// tolerance of the specification, or the round is skipped.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxFailure`] when the container does not open or when the anchor does not
    /// repeat.
    pub async fn measure_anchor(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        let deadline = Instant::now() + self.budget;
        let (first, rows) = self.anchor_once(task, sets, deadline).await?;
        let (second, _) = self.anchor_once(task, sets, deadline).await?;
        let stable = tera_sandbox::measurement::is_stable(first.r, second.r)
            && tera_sandbox::measurement::is_stable_cost(first.c, second.c);
        if !stable {
            return Err(SandboxFailure::Sandbox(
                "the anchor does not repeat within the tolerance".to_string(),
            ));
        }
        Ok((first, rows))
    }

    /// Measure the anchor in one container and keep its rows.
    async fn anchor_once(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
        deadline: Instant,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        let mut session = self.open_session(task, deadline).await?;
        let outcome = self
            .anchor_in_session(task, sets, &mut session, deadline)
            .await;
        session.close().await;
        outcome
    }

    /// The rows and the measurement of the anchor in one container.
    async fn anchor_in_session(
        &self,
        task: &TaskSpec,
        sets: &ParamSets,
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<(Measurement, AnchorRows), SandboxFailure> {
        let mut rows = AnchorRows::new();
        for (tag, database, sets_of_tag) in [
            (SetTag::Public, MAIN, &sets.public),
            (SetTag::Hidden, MAIN, &sets.hidden),
            (SetTag::Hidden, ALT, &sets.hidden),
            (SetTag::Verify, ALT, &sets.verify),
        ] {
            for set in sets_of_tag {
                if Instant::now() >= deadline {
                    return Err(SandboxFailure::ExecTimeout);
                }
                let sql = render_for_set(&task.query, task, set)
                    .map_err(|error| SandboxFailure::Sandbox(format!("{error:?}")))?;
                let answer = session
                    .executor()
                    .rows(&sql, database)
                    .await
                    .map_err(failure_of)?;
                rows.insert(database, tag, set, answer);
            }
        }
        let measurement = self
            .measure_sets(
                task,
                &task.query,
                &[],
                &sets.public,
                &sets.hidden,
                session,
                deadline,
            )
            .await
            .map_err(|reason| SandboxFailure::Sandbox(reason.as_str().to_string()))?;
        Ok((measurement, rows))
    }

    /// Evaluate one candidate (section 8.4).
    ///
    /// Two candidates of the round that write the same statement with the same indexes
    /// share one evaluation: the second candidate reads the result of the first and keeps
    /// its own miner identity (section 8.4, memoisation).
    ///
    /// The answer is the result of the evaluation; a candidate that is refused carries the
    /// reason of the refusal and no measurement.
    pub async fn evaluate_candidate(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        miner: &MinerIdentity,
        sets: &ParamSets,
        anchor: &Measurement,
        rows: &AnchorRows,
    ) -> EvalResult {
        let canonical = canonical_hash(&solution.rewritten_sql).ok();
        let key = memo_key(canonical.as_deref(), &solution.new_indexes);
        if let Some(shared) = self.shared(key.as_ref()) {
            return EvalResult {
                miner: miner.clone(),
                reject_reason: shared.reject_reason,
                solution: Some(solution.clone()),
                canonical_hash: canonical,
                node_count: shared.node_count,
                measurement: shared.measurement,
            };
        }
        let result = self
            .evaluate_once(task, solution, miner, sets, anchor, rows, canonical.clone())
            .await;
        self.remember(key.as_ref(), &result);
        result
    }

    /// The result of the candidate that the round already holds.
    fn shared(&self, key: Option<&MemoKey>) -> Option<Memoised> {
        let key = key?;
        let memo = self
            .memo
            .lock()
            .expect("the lock of the memo is not poisoned");
        memo.get(key).cloned()
    }

    /// Keep the result of a candidate for the next candidate that writes the same
    /// statement with the same indexes.
    ///
    /// The failures of the sandbox, of a statement, and of a measurement belong to the
    /// candidate that ran them: the same statement may run again in another container, so
    /// they are not shared.
    fn remember(&self, key: Option<&MemoKey>, result: &EvalResult) {
        let Some(key) = key else {
            return;
        };
        if !shareable(result.reject_reason) {
            return;
        }
        let mut memo = self
            .memo
            .lock()
            .expect("the lock of the memo is not poisoned");
        memo.insert(
            key.clone(),
            Memoised {
                reject_reason: result.reject_reason,
                measurement: result.measurement.clone(),
                node_count: result.node_count,
            },
        );
    }

    /// Evaluate one candidate without the memoisation of the round.
    #[allow(clippy::too_many_arguments)]
    async fn evaluate_once(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        miner: &MinerIdentity,
        sets: &ParamSets,
        anchor: &Measurement,
        rows: &AnchorRows,
        canonical: Option<String>,
    ) -> EvalResult {
        // Step 1: the guard. No container exists yet.
        let guard = check_query(&solution.rewritten_sql, task, tera_sql::MAX_SQL_BYTES);
        if !guard.ok {
            return refused(miner, solution, canonical, guard.reason, guard.node_count);
        }
        let public: Vec<SqlParamSet> = sets
            .public
            .iter()
            .map(|set| sql_params(set, task))
            .collect();
        for result in check_indexes(&solution.new_indexes, &guard.tables, &public, task) {
            if !result.ok {
                return refused(miner, solution, canonical, result.reason, guard.node_count);
            }
        }

        // Step 2: the maintainability gate.
        let l0 = check_query(&task.query, task, tera_sql::MAX_SQL_BYTES).node_count;
        let gated = gate(&solution.rewritten_sql, l0);
        if !gated.ok {
            return refused(
                miner,
                solution,
                canonical,
                Some(RejectReason::MaintainabilityFail),
                gated.node_count,
            );
        }

        // Step 3: the container.
        let deadline = Instant::now() + self.budget;
        let mut session = match self.open_session(task, deadline).await {
            Ok(session) => session,
            Err(failure) => {
                return refused(
                    miner,
                    solution,
                    canonical,
                    Some(failure.reason()),
                    gated.node_count,
                );
            }
        };

        let outcome = self
            .candidate_in_session(task, solution, sets, rows, &mut session, deadline)
            .await;
        session.close().await;

        match outcome {
            Ok(measurement) => {
                let reason = if is_no_improvement(anchor, &measurement) {
                    Some(RejectReason::NoImprovement)
                } else {
                    None
                };
                EvalResult {
                    miner: miner.clone(),
                    reject_reason: reason,
                    solution: Some(solution.clone()),
                    canonical_hash: canonical,
                    node_count: Some(gated.node_count),
                    measurement: Some(measurement),
                }
            }
            Err(reason) => refused(miner, solution, canonical, Some(reason), gated.node_count),
        }
    }

    /// The steps of the evaluation that need a container.
    #[allow(clippy::too_many_arguments)]
    async fn candidate_in_session(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        sets: &ParamSets,
        rows: &AnchorRows,
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<Measurement, RejectReason> {
        // Step 4: the indexes of the candidate in the first database.
        let build = self
            .build_indexes(solution, MAIN, session, deadline)
            .await?;
        if build.ratio > INDEX_RATIO_HARD {
            return Err(RejectReason::IndexSizeHardCap);
        }

        // Step 5, fast part: the equivalence of the first public and the first hidden set.
        for (tag, sets_of_tag) in [
            (SetTag::Public, &sets.public),
            (SetTag::Hidden, &sets.hidden),
        ] {
            let Some(set) = sets_of_tag.first() else {
                continue;
            };
            if !self
                .equivalent(task, solution, set, tag, MAIN, rows, session, deadline)
                .await?
            {
                return Err(RejectReason::ResultMismatch);
            }
        }

        // The same indexes in the second database, and the rest of the equivalence.
        self.build_indexes(solution, ALT, session, deadline).await?;
        for set in sets.public.iter().skip(1) {
            if !self
                .equivalent(
                    task,
                    solution,
                    set,
                    SetTag::Public,
                    MAIN,
                    rows,
                    session,
                    deadline,
                )
                .await?
            {
                return Err(RejectReason::ResultMismatch);
            }
        }
        for set in sets.hidden.iter().skip(1) {
            if !self
                .equivalent(
                    task,
                    solution,
                    set,
                    SetTag::Hidden,
                    MAIN,
                    rows,
                    session,
                    deadline,
                )
                .await?
            {
                return Err(RejectReason::ResultMismatch);
            }
        }
        for set in sets.hidden.iter().take(2) {
            if !self
                .equivalent(
                    task,
                    solution,
                    set,
                    SetTag::Hidden,
                    ALT,
                    rows,
                    session,
                    deadline,
                )
                .await?
            {
                return Err(RejectReason::ResultMismatch);
            }
        }

        // Step 6: the measurement of the three sets.
        if Instant::now() >= deadline {
            return Err(RejectReason::ExecTimeout);
        }
        let measurement = self
            .measure_sets(
                task,
                &solution.rewritten_sql,
                &solution.new_indexes,
                &sets.public,
                &sets.hidden,
                session,
                deadline,
            )
            .await?;
        Ok(Measurement {
            new_index_bytes: build.index_bytes,
            base_table_bytes: build.table_bytes,
            index_ratio: build.ratio,
            wall_ms: 0.0,
            ..measurement
        })
    }

    /// Verify a champion on the verify sets (section 6.10).
    ///
    /// The verify sets run on the second database, in a fresh container, and the rows of the
    /// anchor of the round are the rows the candidate is compared with.
    ///
    /// # Errors
    ///
    /// Returns [`SandboxFailure`] when the container does not open or when a statement of the
    /// candidate fails.
    pub async fn verify_champion(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[ParamSet],
        rows: &AnchorRows,
    ) -> Result<bool, SandboxFailure> {
        let deadline = Instant::now() + self.budget;
        let mut session = self.open_session(task, deadline).await?;
        let outcome = self
            .verify_in_session(task, solution, verify_sets, rows, &mut session, deadline)
            .await;
        session.close().await;
        outcome
    }

    /// The verification of a champion in one container.
    async fn verify_in_session(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        verify_sets: &[ParamSet],
        rows: &AnchorRows,
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<bool, SandboxFailure> {
        for database in [MAIN, ALT] {
            self.build_indexes(solution, database, session, deadline)
                .await
                .map_err(|reason| SandboxFailure::Exec(reason.as_str().to_string()))?;
        }
        for set in verify_sets {
            if Instant::now() >= deadline {
                return Err(SandboxFailure::ExecTimeout);
            }
            let sql = render_for_set(&solution.rewritten_sql, task, set)
                .map_err(|error| SandboxFailure::Exec(format!("{error:?}")))?;
            let answer = session
                .executor()
                .rows(&sql, ALT)
                .await
                .map_err(failure_of)?;
            let anchor = rows.get(ALT, SetTag::Verify, set).ok_or_else(|| {
                SandboxFailure::Sandbox("the cache holds no rows of the anchor".to_string())
            })?;
            if !tera_sandbox::results_equal(&answer, anchor, &task.columns, task.result_order) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Open the container of a candidate, and retry it when the sandbox fails (section 8.7).
    async fn open_session(
        &self,
        task: &TaskSpec,
        deadline: Instant,
    ) -> Result<Box<dyn SandboxSession>, SandboxFailure> {
        let mut last = SandboxFailure::Sandbox("the container did not open".to_string());
        for _ in 0..MAX_SANDBOX_ATTEMPTS {
            if Instant::now() >= deadline {
                return Err(SandboxFailure::Sandbox(
                    "the budget of the candidate is spent".to_string(),
                ));
            }
            match self.sandbox.open(task).await {
                Ok(session) => return Ok(session),
                Err(SandboxFailure::Sandbox(message)) => {
                    last = SandboxFailure::Sandbox(message);
                }
                Err(other) => return Err(other),
            }
        }
        Err(last)
    }

    /// The indexes of the candidate in one database (section 8.4 step 4).
    async fn build_indexes(
        &self,
        solution: &Solution,
        database: &str,
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<IndexBuild, RejectReason> {
        let mut names = Vec::new();
        let mut tables = BTreeSet::new();
        let mut analyzed = BTreeSet::new();
        for (at, spec) in solution.new_indexes.iter().enumerate() {
            if Instant::now() >= deadline {
                return Err(RejectReason::ExecTimeout);
            }
            let name = format!("px_{}", at + 1);
            let ddl = tera_sql::index::render_index_ddl_in_sandbox(spec, &name);
            session
                .executor()
                .ddl(&ddl, database)
                .await
                .map_err(|_| RejectReason::IndexBuildFailed)?;
            names.push(name);
            tables.insert(spec.table.as_str().to_string());
            if needs_statistics(spec) {
                analyzed.insert(spec.table.as_str().to_string());
            }
        }
        for table in &analyzed {
            if Instant::now() >= deadline {
                return Err(RejectReason::ExecTimeout);
            }
            session
                .executor()
                .ddl(&format!("ANALYZE {table}"), database)
                .await
                .map_err(|_| RejectReason::IndexBuildFailed)?;
        }
        let (index_bytes, table_bytes) = session
            .relation_sizes(&names, &tables.iter().cloned().collect::<Vec<String>>())
            .await
            .map_err(|_| RejectReason::IndexBuildFailed)?;
        let ratio = if table_bytes == 0 {
            0.0
        } else {
            #[allow(clippy::cast_precision_loss)]
            let ratio = index_bytes as f64 / table_bytes as f64;
            ratio
        };
        Ok(IndexBuild {
            index_bytes,
            table_bytes,
            ratio,
        })
    }

    /// Whether the candidate returns the rows of the anchor for one set (section 8.4 step 5).
    #[allow(clippy::too_many_arguments)]
    async fn equivalent(
        &self,
        task: &TaskSpec,
        solution: &Solution,
        set: &ParamSet,
        tag: SetTag,
        database: &str,
        rows: &AnchorRows,
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<bool, RejectReason> {
        if Instant::now() >= deadline {
            return Err(RejectReason::ExecTimeout);
        }
        let sql = render_for_set(&solution.rewritten_sql, task, set)
            .map_err(|_| RejectReason::ResultMismatch)?;
        let answer = session
            .executor()
            .rows(&sql, database)
            .await
            .map_err(|error| failure_reason(&error))?;
        let anchor = rows
            .get(database, tag, set)
            .ok_or(RejectReason::SandboxFailure)?;
        Ok(tera_sandbox::results_equal(
            &answer,
            anchor,
            &task.columns,
            task.result_order,
        ))
    }

    /// Measure a statement over the three sets (section 8.4 step 6).
    #[allow(clippy::too_many_arguments)]
    async fn measure_sets(
        &self,
        task: &TaskSpec,
        sql: &str,
        indexes: &[IndexSpec],
        public: &[ParamSet],
        hidden: &[ParamSet],
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<Measurement, RejectReason> {
        let chosen = [
            public.first().ok_or(RejectReason::UnstableMeasurement)?,
            hidden.first().ok_or(RejectReason::UnstableMeasurement)?,
            hidden.get(1).ok_or(RejectReason::UnstableMeasurement)?,
        ];
        let mut per_set = Vec::new();
        let mut buffers = Vec::new();
        let mut costs = Vec::new();
        let mut plan_shape_hash = String::new();
        let mut names = HashMap::new();
        for (at, spec) in indexes.iter().enumerate() {
            names.insert(format!("px_{}", at + 1), spec.clone());
        }
        for (at, set) in chosen.iter().enumerate() {
            if Instant::now() >= deadline {
                return Err(RejectReason::ExecTimeout);
            }
            let rendered =
                render_for_set(sql, task, set).map_err(|_| RejectReason::UnstableMeasurement)?;
            let (measurement, plan) = self.measure_set(&rendered, session, deadline).await?;
            if at == 0 {
                plan_shape_hash = tera_sql::plan_shape_hash(&plan, &names);
            }
            buffers.push(measurement.buffers);
            costs.push(measurement.cost);
            per_set.push(SetMeasurement {
                buffers: counters_of(&plan),
                planner_total_cost: measurement.cost,
                plan_json: plan,
                stable: true,
            });
        }
        Ok(Measurement {
            r: tera_sandbox::measurement::median_u64(&buffers),
            c: tera_sandbox::measurement::median_f64(&costs),
            per_set,
            plan_shape_hash,
            new_index_bytes: 0,
            base_table_bytes: 0,
            index_ratio: 0.0,
            wall_ms: 0.0,
        })
    }

    /// Measure one set: one warm-up and two measured runs (section 8.4 step 6).
    ///
    /// The set is stable iff the buffers and the cost of the two runs agree within the
    /// tolerance of the specification; the second run is the value of the set.
    async fn measure_set(
        &self,
        sql: &str,
        session: &mut Box<dyn SandboxSession>,
        deadline: Instant,
    ) -> Result<(tera_sandbox::measurement::Measurement, Value), RejectReason> {
        for _ in 0..=MAX_STABILITY_RETRIES {
            if Instant::now() >= deadline {
                return Err(RejectReason::ExecTimeout);
            }
            session
                .executor()
                .explain(sql, MAIN)
                .await
                .map_err(|error| failure_reason(&error))?;
            let first = session
                .executor()
                .explain(sql, MAIN)
                .await
                .map_err(|error| failure_reason(&error))?;
            let second = session
                .executor()
                .explain(sql, MAIN)
                .await
                .map_err(|error| failure_reason(&error))?;
            let one = tera_sandbox::measurement::Measurement::of_plan(&first);
            let two = tera_sandbox::measurement::Measurement::of_plan(&second);
            if tera_sandbox::measurement::is_stable(one.buffers, two.buffers)
                && tera_sandbox::measurement::is_stable_cost(one.cost, two.cost)
            {
                return Ok((two, second));
            }
        }
        Err(RejectReason::UnstableMeasurement)
    }
}

/// The indexes the candidate built, and their size.
struct IndexBuild {
    /// The bytes the indexes take.
    index_bytes: u64,
    /// The bytes of the tables.
    table_bytes: u64,
    /// The size of the indexes over the size of the tables.
    ratio: f64,
}

/// The result of a refused candidate.
fn refused(
    miner: &MinerIdentity,
    solution: &Solution,
    canonical: Option<String>,
    reason: Option<RejectReason>,
    node_count: u32,
) -> EvalResult {
    EvalResult {
        miner: miner.clone(),
        reject_reason: reason,
        solution: Some(solution.clone()),
        canonical_hash: canonical,
        node_count: Some(node_count),
        measurement: None,
    }
}

/// The reason of a failure of a statement (section 8.7).
///
/// A statement that does not finish in its time is an `EXEC_TIMEOUT`, and every other
/// failure of a statement is an `EXEC_ERROR` (section 8.4 step 5).
fn failure_reason(error: &ExecError) -> RejectReason {
    match error {
        ExecError::Timeout => RejectReason::ExecTimeout,
        ExecError::Failed(message) if is_timeout(message) => RejectReason::ExecTimeout,
        _ => RejectReason::ExecError,
    }
}

/// Whether the message of a failure names the timeout of the statement.
///
/// The database cancels a statement that outlives its budget, and the message of the
/// cancellation names the timeout, so the failure of the statement is an `EXEC_TIMEOUT` and
/// not an `EXEC_ERROR`.
fn is_timeout(message: &str) -> bool {
    let text = message.to_lowercase();
    text.contains("statement timeout") || text.contains("57014")
}

/// The failure of a statement, as the failure of the sandbox.
fn failure_of(error: ExecError) -> SandboxFailure {
    match error {
        ExecError::Timeout => SandboxFailure::ExecTimeout,
        other => SandboxFailure::Exec(other.to_string()),
    }
}

/// Whether an index needs the statistics of the table (section 8.4 step 4).
fn needs_statistics(spec: &IndexSpec) -> bool {
    if spec.where_clause().is_some() {
        return true;
    }
    spec.columns
        .iter()
        .any(|column| !is_identifier(column.expr.as_str()))
}

/// Whether a text is the name of a column and not an expression.
fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// The counters of the buffers of a plan (section 6.1).
fn counters_of(plan: &Value) -> BufferCounts {
    let counter = |name: &str| plan.get(name).and_then(Value::as_u64).unwrap_or_default();
    BufferCounts {
        shared_hit: counter("Shared Hit Blocks"),
        shared_read: counter("Shared Read Blocks"),
        temp_read: counter("Temp Read Blocks"),
        temp_written: counter("Temp Written Blocks"),
    }
}

/// Whether a candidate is no better than the anchor (section 6.1).
///
/// The answer of a candidate that is no better than the anchor keeps the gate of the round and
/// holds no improvement, so it is not a refusal.
fn is_no_improvement(anchor: &Measurement, candidate: &Measurement) -> bool {
    candidate.r >= anchor.r && candidate.c >= anchor.c
}

/// Render a statement with the values of one set (section 6.3).
///
/// # Errors
///
/// Returns [`RenderError`] when the statement does not parse or when a placeholder has no
/// value.
pub fn render_for_set(sql: &str, task: &TaskSpec, set: &ParamSet) -> Result<String, RenderError> {
    render_with_params(sql, &sql_params(set, task), &task.param_specs)
}

/// The values of one set, as the values of the parameters of the task.
///
/// The values are bound by the name of the parameter: the window of two dates fills the two
/// parameters it names, and a set that misses the value of a domain leaves the parameter of
/// that domain without a value, so that the renderer refuses the statement instead of
/// binding the values of the other domains to the wrong parameters.
#[must_use]
pub fn sql_params(set: &ParamSet, task: &TaskSpec) -> SqlParamSet {
    let mut values: BTreeMap<&str, ParamValue> = BTreeMap::new();
    for domain in &task.param_domains {
        let Some(value) = set.value(&domain.name) else {
            continue;
        };
        match value {
            ParamValue::DateWindow { start, end } => {
                let mut names = domain.name.split('+');
                if let (Some(first), Some(second)) = (names.next(), names.next()) {
                    values.insert(first, ParamValue::Date(start.clone()));
                    values.insert(second, ParamValue::Date(end.clone()));
                }
            }
            other => {
                values.insert(domain.name.as_str(), other.clone());
            }
        }
    }
    let mut params = SqlParamSet::new();
    for spec in &task.param_specs {
        let Some(value) = values.get(spec.name.as_str()) else {
            continue;
        };
        params
            .values
            .insert(spec.name.as_str().to_string(), literal_of(value));
    }
    params
}

/// The key of the memoisation of a candidate (section 8.4).
///
/// The key holds the canonical hash of the statement and the sorted hashes of the
/// structures of the indexes, so that two candidates that write the same statement with the
/// same indexes share one evaluation.
fn memo_key(canonical: Option<&str>, indexes: &[IndexSpec]) -> Option<MemoKey> {
    let canonical = canonical?.to_string();
    let mut structures: Vec<String> = indexes.iter().map(index_structure_hash).collect();
    structures.sort();
    Some(MemoKey {
        canonical,
        indexes: structures,
    })
}

/// Whether the result of a candidate may be shared with an identical candidate.
///
/// The failures of the sandbox, of a statement, and of a measurement belong to the
/// candidate that ran them: the same statement may run again in another container, and a
/// timeout of one container is not the timeout of the next.
fn shareable(reason: Option<RejectReason>) -> bool {
    !matches!(
        reason,
        Some(
            RejectReason::SandboxFailure
                | RejectReason::ExecTimeout
                | RejectReason::ExecError
                | RejectReason::UnstableMeasurement
        )
    )
}

/// The hash of the structure of one index (section 8.6).
///
/// The structure is the method, the key expressions with their order, the include list, and
/// the predicate of the index; the name of the index is not part of it, because the
/// validator assigns the names of the indexes.
fn index_structure_hash(spec: &IndexSpec) -> String {
    let columns: Vec<Value> = spec
        .columns
        .iter()
        .map(|column| {
            json!({
                "expression": normalise(column.expr.as_str()),
                "opclass": column.opclass.as_str(),
                "order": column.order,
                "nulls": column.nulls,
            })
        })
        .collect();
    let structure = json!({
        "method": spec.method,
        "columns": columns,
        "include": spec.include.iter().map(ToString::to_string).collect::<Vec<String>>(),
        "where": spec.r#where.as_deref().map(normalise),
    });
    hex_sha256(
        serde_json::to_string(&structure)
            .expect("the structure of an index is a JSON value")
            .as_bytes(),
    )
}

/// The text of an expression with the case folded and the whitespace erased.
fn normalise(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Lowercase hex SHA-256 of `bytes`.
fn hex_sha256(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in &digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// One value of a set, as a literal of the guard.
fn literal_of(value: &ParamValue) -> Literal {
    match value {
        ParamValue::Integer(number) => Literal::Integer(*number),
        ParamValue::Text(text) | ParamValue::Date(text) => Literal::Text(text.clone()),
        ParamValue::DateWindow { start, end } => Literal::Text(format!("{start}/{end}")),
    }
}

#[cfg(test)]
mod tests {
    //! The tests of the evaluator (Dokumentasi.md section 8.4).
    //!
    //! The tests run against a scripted sandbox, so that no container is needed and so that
    //! every step of the pipeline is observed: the guard, the gate, the equivalence, the
    //! measurement, and the attribution of the failures.

    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use async_trait::async_trait;
    use serde_json::{Value, json};
    use tera_core::error::RejectReason;
    use tera_core::types::{Measurement, MinerIdentity, TaskSpec};
    use tera_core::wire::{
        DEFAULT_OPCLASS, Ident, IndexColumn, IndexMethod, IndexSpec, Opclass, Solution, SortOrder,
    };
    use tera_sandbox::{ExecError, Executor, Row, Sandbox, SandboxFailure, SandboxSession};
    use tera_tasks::sampler::{ParamSet, ParamValue};

    use super::{AnchorRows, Evaluator, ParamSets, SetTag, render_for_set, sql_params};

    /// The root of the repository, so that the tests read the spec of a task.
    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// The task of the tests: the pagination task of Appendix A.5.
    fn task() -> TaskSpec {
        tera_tasks::spec::load_spec(
            &repo_root().join("crates/tera-tasks/specs/oss_django_orm_pagination.toml"),
        )
        .expect("the spec of the task")
    }

    /// One set of the parameters of the task.
    fn set(index: u32, tenant: i64) -> ParamSet {
        let mut values = BTreeMap::new();
        values.insert("tenant".to_string(), ParamValue::Integer(tenant));
        values.insert("offset".to_string(), ParamValue::Integer(50));
        ParamSet {
            set_index: index,
            values,
        }
    }

    /// The sets of a round: two public, four hidden, and four verify.
    fn sets() -> ParamSets {
        ParamSets::new(
            vec![set(0, 100), set(1, 101)],
            vec![set(0, 200), set(1, 201), set(2, 202), set(3, 203)],
            vec![set(4, 300), set(5, 301), set(6, 302), set(7, 303)],
        )
    }

    /// The rows of the anchor of a task: one row of the four columns of the task.
    fn anchor_row() -> Vec<Row> {
        vec![vec![
            Some("1".to_string()),
            Some("2024-01-01 00:00:00+00".to_string()),
            Some("1.00".to_string()),
            Some("1".to_string()),
        ]]
    }

    /// The rows of the anchor, per database and per set.
    fn anchor_rows(sets: &ParamSets) -> AnchorRows {
        let mut rows = AnchorRows::new();
        for (tag, database, list) in [
            (SetTag::Public, "main", &sets.public),
            (SetTag::Hidden, "main", &sets.hidden),
            (SetTag::Hidden, "alt", &sets.hidden),
            (SetTag::Verify, "alt", &sets.verify),
        ] {
            for set in list {
                rows.insert(database, tag, set, anchor_row());
            }
        }
        rows
    }

    /// The measurement of the anchor: more buffers and a higher cost than a candidate.
    fn anchor_measurement() -> Measurement {
        Measurement {
            r: 10_000,
            c: 1_000.0,
            per_set: Vec::new(),
            plan_shape_hash: String::new(),
            new_index_bytes: 0,
            base_table_bytes: 0,
            index_ratio: 0.0,
            wall_ms: 0.0,
        }
    }

    /// The miner of the round.
    fn miner() -> MinerIdentity {
        MinerIdentity {
            uid: 1,
            hotkey: "hotkey".to_string(),
            coldkey: "coldkey".to_string(),
        }
    }

    /// The second miner of the round.
    fn other_miner() -> MinerIdentity {
        MinerIdentity {
            uid: 2,
            hotkey: "other".to_string(),
            coldkey: "coldkey".to_string(),
        }
    }

    /// One answer of a miner.
    fn solution(sql: &str) -> Solution {
        Solution {
            rewritten_sql: sql.to_string(),
            new_indexes: Vec::new(),
        }
    }

    /// One index of a candidate.
    fn index() -> IndexSpec {
        IndexSpec {
            name: Ident::new("idx_tenant").expect("the name of the index"),
            table: Ident::new("app_txn").expect("the name of the table"),
            method: IndexMethod::Btree,
            columns: vec![IndexColumn {
                expr: "tenant_id".to_string(),
                opclass: Opclass::new(DEFAULT_OPCLASS).expect("the opclass"),
                order: SortOrder::Asc,
                nulls: None,
            }],
            include: Vec::new(),
            r#where: None,
        }
    }

    /// A plan with a number of buffers and a cost.
    fn plan(buffers: u64, cost: f64) -> Value {
        json!({
            "Node Type": "Index Scan",
            "Relation Name": "app_txn",
            "Shared Hit Blocks": buffers,
            "Shared Read Blocks": 0,
            "Temp Read Blocks": 0,
            "Temp Written Blocks": 0,
            "Total Cost": cost,
        })
    }

    /// The executor of the tests: the scripted rows and the scripted plans.
    struct ScriptedExecutor {
        /// The rows of every statement, by the text of the statement.
        rows: Mutex<BTreeMap<String, Vec<Row>>>,
        /// The plan of every statement, by the text of the statement.
        plans: Mutex<BTreeMap<String, Value>>,
        /// The error every statement fails with.
        error: Mutex<Option<ExecError>>,
        /// Whether the plans of the statements alternate between two values.
        unstable: AtomicBool,
        /// Whether the cost of the plans alternates while the buffers stay the same.
        unstable_cost: AtomicBool,
        /// The number of the plans the executor answered.
        plans_answered: AtomicUsize,
        /// The time every statement of the miner takes.
        delay: Mutex<Duration>,
        /// The statements that ran.
        calls: Mutex<Vec<String>>,
    }

    impl ScriptedExecutor {
        /// The executor of the tests.
        fn new() -> Self {
            Self {
                rows: Mutex::new(BTreeMap::new()),
                plans: Mutex::new(BTreeMap::new()),
                error: Mutex::new(None),
                unstable: AtomicBool::new(false),
                unstable_cost: AtomicBool::new(false),
                plans_answered: AtomicUsize::new(0),
                delay: Mutex::new(Duration::ZERO),
                calls: Mutex::new(Vec::new()),
            }
        }

        /// The rows of one statement.
        fn script_rows(&self, sql: &str, rows: Vec<Row>) {
            self.rows
                .lock()
                .expect("the lock is not poisoned")
                .insert(sql.to_string(), rows);
        }

        /// The plan of one statement.
        fn script_plan(&self, sql: &str, plan: Value) {
            self.plans
                .lock()
                .expect("the lock is not poisoned")
                .insert(sql.to_string(), plan);
        }

        /// The error every statement fails with.
        fn fail_with(&self, error: ExecError) {
            *self.error.lock().expect("the lock is not poisoned") = Some(error);
        }

        /// The time every statement of the miner takes.
        fn set_delay(&self, delay: Duration) {
            *self.delay.lock().expect("the lock is not poisoned") = delay;
        }

        /// The number of the statements that ran.
        fn calls(&self) -> usize {
            self.calls.lock().expect("the lock is not poisoned").len()
        }
    }

    #[async_trait]
    impl Executor for ScriptedExecutor {
        async fn rows(&self, sql: &str, _database: &str) -> Result<Vec<Row>, ExecError> {
            self.calls
                .lock()
                .expect("the lock is not poisoned")
                .push(sql.to_string());
            let error = self.error.lock().expect("the lock is not poisoned").clone();
            if let Some(error) = error {
                return Err(error);
            }
            let delay = *self.delay.lock().expect("the lock is not poisoned");
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            Ok(self
                .rows
                .lock()
                .expect("the lock is not poisoned")
                .get(sql)
                .cloned()
                .unwrap_or_default())
        }

        async fn explain(&self, sql: &str, _database: &str) -> Result<Value, ExecError> {
            self.calls
                .lock()
                .expect("the lock is not poisoned")
                .push(sql.to_string());
            let error = self.error.lock().expect("the lock is not poisoned").clone();
            if let Some(error) = error {
                return Err(error);
            }
            if self.unstable.load(Ordering::SeqCst) {
                let number = self.plans_answered.fetch_add(1, Ordering::SeqCst);
                return Ok(if number.is_multiple_of(2) {
                    plan(1_000, 100.0)
                } else {
                    plan(9_000, 900.0)
                });
            }
            if self.unstable_cost.load(Ordering::SeqCst) {
                let number = self.plans_answered.fetch_add(1, Ordering::SeqCst);
                return Ok(if number.is_multiple_of(2) {
                    plan(1_000, 100.0)
                } else {
                    plan(1_000, 900.0)
                });
            }
            Ok(self
                .plans
                .lock()
                .expect("the lock is not poisoned")
                .get(sql)
                .cloned()
                .unwrap_or_else(|| plan(1_000, 100.0)))
        }

        async fn ddl(&self, sql: &str, _database: &str) -> Result<(), ExecError> {
            self.calls
                .lock()
                .expect("the lock is not poisoned")
                .push(sql.to_string());
            Ok(())
        }
    }

    /// The sandbox of the tests: it opens a container that runs the scripted executor.
    struct ScriptedSandbox {
        /// The executor of the sessions.
        executor: Arc<ScriptedExecutor>,
        /// The number of the opens that fail before one succeeds.
        failures: usize,
        /// The number of the opens.
        opens: AtomicUsize,
        /// The size of the indexes and of the tables.
        sizes: (u64, u64),
    }

    impl ScriptedSandbox {
        /// The sandbox of the tests.
        fn new(executor: Arc<ScriptedExecutor>) -> Self {
            Self {
                executor,
                failures: 0,
                opens: AtomicUsize::new(0),
                sizes: (0, 1_000),
            }
        }

        /// The number of the opens.
        fn opens(&self) -> usize {
            self.opens.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl Sandbox for ScriptedSandbox {
        async fn open(&self, _task: &TaskSpec) -> Result<Box<dyn SandboxSession>, SandboxFailure> {
            let number = self.opens.fetch_add(1, Ordering::SeqCst);
            if number < self.failures {
                return Err(SandboxFailure::Sandbox(
                    "the daemon of the container is not there".to_string(),
                ));
            }
            Ok(Box::new(ScriptedSession {
                executor: Arc::clone(&self.executor),
                sizes: self.sizes,
            }))
        }
    }

    /// The session of the scripted sandbox.
    struct ScriptedSession {
        /// The executor of the session.
        executor: Arc<ScriptedExecutor>,
        /// The size of the indexes and of the tables.
        sizes: (u64, u64),
    }

    #[async_trait]
    impl SandboxSession for ScriptedSession {
        fn executor(&self) -> &dyn Executor {
            &*self.executor
        }

        fn container(&self) -> &'static str {
            "scripted"
        }

        async fn relation_sizes(
            &mut self,
            _indexes: &[String],
            _tables: &[String],
        ) -> Result<(u64, u64), ExecError> {
            Ok(self.sizes)
        }

        async fn close(self: Box<Self>) {}
    }

    /// The sandbox of the tests and its executor.
    fn sandbox() -> (ScriptedSandbox, Arc<ScriptedExecutor>) {
        let executor = Arc::new(ScriptedExecutor::new());
        (ScriptedSandbox::new(Arc::clone(&executor)), executor)
    }

    /// The evaluator of the scripted sandbox.
    fn evaluator(sandbox: &Arc<ScriptedSandbox>) -> Evaluator {
        Evaluator::new(Arc::clone(sandbox) as Arc<dyn Sandbox>)
    }

    /// The script of the executor: the rows and the plan of every set of the round.
    fn script(executor: &ScriptedExecutor, task: &TaskSpec, sets: &ParamSets) {
        for list in [&sets.public, &sets.hidden, &sets.verify] {
            for set in list {
                let rendered = render_for_set(&task.query, task, set)
                    .expect("the statement of the anchor renders");
                executor.script_rows(&rendered, anchor_row());
                executor.script_plan(&rendered, plan(1_000, 100.0));
            }
        }
    }

    /// The evaluation of one candidate against the scripted sandbox.
    async fn evaluate(
        evaluator: &Evaluator,
        task: &TaskSpec,
        solution: &Solution,
        sets: &ParamSets,
    ) -> tera_core::types::EvalResult {
        evaluator
            .evaluate_candidate(
                task,
                solution,
                &miner(),
                sets,
                &anchor_measurement(),
                &anchor_rows(sets),
            )
            .await
    }

    #[tokio::test]
    async fn the_guard_refuses_a_candidate_before_the_container_opens() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);

        let result = evaluate(
            &evaluator(&sandbox),
            &task,
            &solution("DELETE FROM app_txn"),
            &sets,
        )
        .await;

        assert!(
            result.reject_reason.is_some(),
            "the statement that writes into a table is refused"
        );
        assert_eq!(sandbox.opens(), 0, "no container was opened");
    }

    #[tokio::test]
    async fn the_maintainability_gate_refuses_a_statement_with_too_many_nodes() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);
        let nested = "SELECT id FROM (SELECT id FROM (SELECT id FROM (SELECT id FROM (SELECT id FROM (SELECT id FROM (SELECT id FROM (SELECT id FROM app_txn WHERE tenant_id = $1) a) b) c) d) e) f) g";

        let result = evaluate(&evaluator(&sandbox), &task, &solution(nested), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::MaintainabilityFail),
            "the statement that nests its subqueries too deep is refused"
        );
        assert_eq!(sandbox.opens(), 0, "no container was opened");
    }

    #[tokio::test]
    async fn the_candidate_that_returns_other_rows_is_a_mismatch() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);
        let rendered =
            render_for_set(&task.query, &task, &sets.public[0]).expect("the statement renders");
        executor.script_rows(&rendered, vec![vec![Some("2".to_string())]]);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::ResultMismatch),
            "the candidate that returns other rows is refused"
        );
        assert!(
            executor.calls() > 0,
            "the statement of the candidate ran in the container"
        );
    }

    #[tokio::test]
    async fn the_timeout_of_a_statement_is_an_exec_timeout() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        executor.fail_with(ExecError::Timeout);
        let sandbox = Arc::new(sandbox);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::ExecTimeout),
            "the statement that ran out of time is refused"
        );
    }

    #[tokio::test]
    async fn the_cancellation_of_the_database_is_an_exec_timeout() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        executor.fail_with(ExecError::Failed(
            "the statement failed with the code 3: ERROR:  canceling statement due to statement timeout".to_string(),
        ));
        let sandbox = Arc::new(sandbox);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::ExecTimeout),
            "the statement the database cancelled is refused"
        );
    }

    #[tokio::test]
    async fn the_index_that_is_bigger_than_the_table_is_refused() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let mut sandbox = sandbox;
        sandbox.sizes = (2_000, 1_000);
        let sandbox = Arc::new(sandbox);
        let mut answer = solution(&task.query);
        answer.new_indexes = vec![index()];

        let result = evaluate(&evaluator(&sandbox), &task, &answer, &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::IndexSizeHardCap),
            "the index that is bigger than the table is refused"
        );
    }

    #[tokio::test]
    async fn the_measurement_is_the_median_of_the_three_sets() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);
        for (set, buffers) in [
            (&sets.public[0], 100_u64),
            (&sets.hidden[0], 5_000),
            (&sets.hidden[1], 900),
        ] {
            let rendered = render_for_set(&task.query, &task, set).expect("the statement renders");
            executor.script_plan(&rendered, plan(buffers, 10.0));
        }

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        let measurement = result.measurement.expect("the candidate is measured");
        assert_eq!(
            measurement.r, 900,
            "the median of the three sets is the middle one"
        );
        assert_eq!(measurement.per_set.len(), 3, "the three sets are measured");
    }

    #[tokio::test]
    async fn the_set_that_does_not_repeat_is_an_unstable_measurement() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        executor.unstable.store(true, Ordering::SeqCst);
        let sandbox = Arc::new(sandbox);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::UnstableMeasurement),
            "the set that does not repeat is refused"
        );
    }

    #[tokio::test]
    async fn the_sandbox_failure_is_retried_twice() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let mut sandbox = sandbox;
        sandbox.failures = 2;
        let sandbox = Arc::new(sandbox);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(sandbox.opens(), 3, "the container is opened three times");
        assert!(
            result.reject_reason.is_none(),
            "the candidate is measured after the retries"
        );
    }

    #[tokio::test]
    async fn the_sandbox_that_never_opens_is_a_sandbox_failure() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let mut sandbox = sandbox;
        sandbox.failures = 9;
        let sandbox = Arc::new(sandbox);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::SandboxFailure),
            "the container that never opens is a failure of the sandbox"
        );
        assert_eq!(sandbox.opens(), 3, "the container is opened three times");
    }

    #[tokio::test]
    async fn the_verification_of_a_champion_holds_the_rows_of_the_anchor() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);

        let verified = evaluator(&sandbox)
            .verify_champion(
                &task,
                &solution(&task.query),
                &sets.verify,
                &anchor_rows(&sets),
            )
            .await
            .expect("the verification runs");

        assert!(verified, "the champion returns the rows of the anchor");
    }

    #[tokio::test]
    async fn the_verification_of_a_champion_that_returns_other_rows_fails() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);
        let rendered =
            render_for_set(&task.query, &task, &sets.verify[0]).expect("the statement renders");
        executor.script_rows(&rendered, vec![vec![Some("2".to_string())]]);

        let verified = evaluator(&sandbox)
            .verify_champion(
                &task,
                &solution(&task.query),
                &sets.verify,
                &anchor_rows(&sets),
            )
            .await
            .expect("the verification runs");

        assert!(
            !verified,
            "the champion that returns other rows is not verified"
        );
    }

    #[tokio::test]
    async fn the_candidates_that_write_the_same_statement_share_one_evaluation() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);
        let evaluator = evaluator(&sandbox);

        let first = evaluator
            .evaluate_candidate(
                &task,
                &solution(&task.query),
                &miner(),
                &sets,
                &anchor_measurement(),
                &anchor_rows(&sets),
            )
            .await;
        let second = evaluator
            .evaluate_candidate(
                &task,
                &solution(&task.query),
                &other_miner(),
                &sets,
                &anchor_measurement(),
                &anchor_rows(&sets),
            )
            .await;

        assert_eq!(
            sandbox.opens(),
            1,
            "the second candidate reads the result of the first"
        );
        assert_eq!(
            first.measurement, second.measurement,
            "the two candidates share the measurement"
        );
        assert_eq!(
            second.miner.uid, 2,
            "the second candidate keeps its own miner identity"
        );
    }

    #[tokio::test]
    async fn the_budget_that_is_spent_before_the_container_is_a_sandbox_failure() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        let sandbox = Arc::new(sandbox);
        let evaluator = Evaluator::with_budget(
            Arc::clone(&sandbox) as Arc<dyn Sandbox>,
            Duration::from_millis(0),
        );

        let result = evaluator
            .evaluate_candidate(
                &task,
                &solution(&task.query),
                &miner(),
                &sets,
                &anchor_measurement(),
                &anchor_rows(&sets),
            )
            .await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::SandboxFailure),
            "the budget that is spent before the container opens is a failure of the sandbox"
        );
        assert_eq!(sandbox.opens(), 0, "no container was opened");
        assert_eq!(executor.calls(), 0, "no statement of the miner ran");
    }

    #[tokio::test]
    async fn the_budget_that_is_spent_during_the_equivalence_is_an_exec_timeout() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        executor.set_delay(Duration::from_millis(500));
        let sandbox = Arc::new(sandbox);
        let evaluator = Evaluator::with_budget(
            Arc::clone(&sandbox) as Arc<dyn Sandbox>,
            Duration::from_millis(100),
        );

        let result = evaluator
            .evaluate_candidate(
                &task,
                &solution(&task.query),
                &miner(),
                &sets,
                &anchor_measurement(),
                &anchor_rows(&sets),
            )
            .await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::ExecTimeout),
            "the statement that runs after the budget is spent is a timeout"
        );
    }

    #[tokio::test]
    async fn the_cost_that_does_not_repeat_is_an_unstable_measurement() {
        let (sandbox, executor) = sandbox();
        let task = task();
        let sets = sets();
        script(&executor, &task, &sets);
        executor.unstable_cost.store(true, Ordering::SeqCst);
        let sandbox = Arc::new(sandbox);

        let result = evaluate(&evaluator(&sandbox), &task, &solution(&task.query), &sets).await;

        assert_eq!(
            result.reject_reason,
            Some(RejectReason::UnstableMeasurement),
            "the cost that does not repeat is an unstable measurement"
        );
    }

    #[tokio::test]
    async fn the_set_that_misses_a_value_does_not_bind_the_other_values() {
        let task = task();
        let mut values = BTreeMap::new();
        values.insert("tenant".to_string(), ParamValue::Integer(100));
        let incomplete = ParamSet {
            set_index: 0,
            values,
        };

        let params = sql_params(&incomplete, &task);

        assert!(
            !params.values.contains_key("offset"),
            "the parameter of the domain without a value holds no value"
        );
        assert!(
            render_for_set(&task.query, &task, &incomplete).is_err(),
            "the statement of a set without a value does not render"
        );
    }
}
