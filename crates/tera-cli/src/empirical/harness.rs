//! The run of the harness (Dokumentasi.md section 13.3).
//!
//! The run measures the anchor of every task, asks the three arms for their answers,
//! measures the answers, and writes the file of the results. The run is resumable: every
//! task writes its own file, and a run that starts again reads the files it already wrote.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tera_core::types::TaskSpec;
use tera_core::wire::{Limits, OptimizeRequest, SchemaVersion, Solution};
use tera_tasks::prng::{SeedTag, expand_chain_seed};
use tera_tasks::sampler::{ParamSet, sample_sets};
use tera_validator::evaluator::ParamSets;
use thiserror::Error;

use crate::empirical::Config;
use crate::empirical::arms::{self, Budget};
use crate::empirical::measure::{Anchor, FakeMeasurer, Measurer, SandboxMeasurer};
use crate::empirical::model::{FakeModelClient, HttpModelClient, ModelClient};
use crate::empirical::results::{
    AnchorRecord, ArmName, ArmRecord, ArmSummary, BestRecord, Decision, EquivalentOn, Results,
    Summary, TaskResult,
};
use crate::empirical::stats;

/// The failure of the run.
#[derive(Debug, Error)]
pub enum Error {
    /// A file of the run cannot be read or written.
    #[error("the file {0} cannot be read or written: {1}")]
    Io(PathBuf, String),
    /// The spec of a task cannot be used.
    #[error("the task {0} cannot be used: {1}")]
    Task(String, String),
    /// The model of the run cannot be reached.
    #[error("the model of the run cannot be reached: {0}")]
    Model(String),
    /// The measurement of a task failed.
    #[error("the measurement failed: {0}")]
    Measure(String),
    /// The runtime of the harness cannot be built.
    #[error("the runtime of the harness cannot be built: {0}")]
    Runtime(String),
}

/// The run of one task, as the file of the resume holds it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskRun {
    /// The identifier of the task.
    task_id: String,
    /// The provider of the model of the run.
    provider: String,
    /// The model of the run.
    model: String,
    /// The digest of the image of the sandbox.
    image_digest: String,
    /// The version of PostgreSQL of the image.
    postgres_version: String,
    /// The tokens every arm of the run may spend.
    budget_tokens: u64,
    /// The seed of the chain of the run, in hexadecimal.
    chain_seed: String,
    /// The miners of arm 3.
    miners: u32,
    /// The result of the task.
    task: TaskResult,
}

impl TaskRun {
    /// Whether the run is a run of the configuration of the caller.
    ///
    /// A file of the resume of another configuration is never read: the arms of that file
    /// were measured with another budget, another model, or another seed, and the file of
    /// the results would mix the two runs.
    fn matches(&self, config: &Config) -> bool {
        self.provider == config.provider
            && self.model == config.model
            && self.budget_tokens == config.budget_tokens
            && self.chain_seed == seed_hex(config)
            && self.miners == config.miners
    }
}

/// The seed of the chain of the run, in hexadecimal.
fn seed_hex(config: &Config) -> String {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(32);
    for byte in config.chain_seed {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The answer of one arm of one task.
#[derive(Debug, Clone)]
struct Answer {
    /// The answer of the arm.
    solution: Solution,
    /// The blocks the answer read.
    buffers: u64,
    /// The cost of the answer.
    cost: f64,
    /// Whether the answer returned the rows of the anchor.
    equivalent: bool,
    /// The reduction of the Buffer I/O of the answer, in percent.
    reduction: f64,
}

/// The outcome of one arm of one task.
struct Outcome {
    /// The record of the arm.
    record: ArmRecord,
    /// The answer of the arm.
    chosen: Option<Answer>,
}

/// Run the harness.
///
/// # Errors
///
/// Returns [`Error`] when a task cannot be measured, when the model cannot be reached, or
/// when a file of the run cannot be written.
pub fn execute(config: &Config) -> Result<(), Error> {
    if config.dry_run {
        print_plan(config);
        return Ok(());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| Error::Runtime(error.to_string()))?;
    runtime.block_on(run_of(config))
}

/// The plan of the run, as the dry run writes it.
fn print_plan(config: &Config) {
    println!("the plan of the run of section 13.3");
    println!("  tasks: {}", config.tasks.join(", "));
    let arms: Vec<&str> = ArmName::all().iter().map(|arm| arm.as_str()).collect();
    println!("  arms: {}", arms.join(", "));
    println!(
        "  runner: {}",
        arch_of().map_or_else(
            |error| {
                eprintln!("tera-finops empirical: {error}");
                "unknown".to_string()
            },
            |arch| arch.as_str().to_string()
        )
    );
    println!("  provider: {}", config.provider);
    println!("  model: {}", config.model);
    println!(
        "  budget: {} tokens for every arm, {} miners of arm 3",
        config.budget_tokens, config.miners
    );
    println!(
        "  price: {} US dollars for a million tokens",
        config.price_per_million
    );
    println!("  results: {}", config.out.display());
    println!("  resume: {}", config.runs_dir.display());
}

/// The run of every task of the plan.
async fn run_of(config: &Config) -> Result<(), Error> {
    std::fs::create_dir_all(&config.runs_dir)
        .map_err(|error| Error::Io(config.runs_dir.clone(), error.to_string()))?;
    let mut runs = Vec::new();
    for task_id in &config.tasks {
        let path = config.runs_dir.join(format!("{task_id}.json"));
        if let Some(run) = read_run(&path)? {
            if run.matches(config) {
                runs.push(run);
                continue;
            }
            eprintln!(
                "the file of the resume {} is a run of another configuration; the task is measured again",
                path.display()
            );
        }
        let run = run_task(config, task_id).await?;
        write_run(&path, &run)?;
        runs.push(run);
    }
    let results = assemble(config, &runs)?;
    write_results(config, &results)?;
    Ok(())
}

/// The run of one task: the anchor, the three arms, and the best answer.
async fn run_task(config: &Config, task_id: &str) -> Result<TaskRun, Error> {
    let spec_path = config.specs_dir.join(format!("{task_id}.toml"));
    let spec = tera_tasks::load_spec(&spec_path)
        .map_err(|error| Error::Task(task_id.to_string(), error.to_string()))?;
    let sets = sets_of(&spec, &config.chain_seed);
    let measurer = measurer_of(config, &spec);
    let client = client_of(config, &spec.query)?;
    let anchor = measurer
        .anchor(&spec, &sets)
        .await
        .map_err(|error| Error::Measure(error.to_string()))?;
    let mut records = Vec::new();
    let mut held: Option<Answer> = None;
    for arm in ArmName::all() {
        let outcome = run_arm(
            config,
            &spec,
            &sets,
            measurer.as_ref(),
            &client,
            &anchor,
            arm,
        )
        .await?;
        if let Some(chosen) = &outcome.chosen
            && better_than(chosen, held.as_ref())
        {
            held = Some(Answer {
                solution: chosen.solution.clone(),
                buffers: chosen.buffers,
                cost: chosen.cost,
                equivalent: chosen.equivalent,
                reduction: chosen.reduction,
            });
        }
        records.push(outcome.record);
    }
    if config.fake {
        println!(
            "the task {task_id}: the measurer of the tests measured {} candidates",
            measurer.measured()
        );
    }
    let best = held.ok_or_else(|| Error::Measure(format!("the task {task_id} has no answer")))?;
    let task = TaskResult {
        task_id: spec.task_id.clone(),
        anchor: AnchorRecord {
            buffers: anchor.buffers,
            cost: anchor.cost,
            sql: anchor.sql.clone(),
        },
        best: BestRecord {
            sql: best.solution.rewritten_sql.clone(),
            indexes: best
                .solution
                .new_indexes
                .iter()
                .map(|index| tera_sql::render_index_ddl(index, index.name.as_str()))
                .collect(),
            buffers: best.buffers,
            cost: best.cost,
            equivalent_on: EquivalentOn {
                param_sets: u32::try_from(sets.public.len() + sets.hidden.len()).unwrap_or(0),
                instances: instances_of(&sets),
            },
        },
        arms: records,
    };
    Ok(TaskRun {
        task_id: spec.task_id.clone(),
        provider: client.provider().to_string(),
        model: client.model().to_string(),
        image_digest: measurer.image_digest(),
        postgres_version: measurer.postgres_version(),
        budget_tokens: config.budget_tokens,
        chain_seed: seed_hex(config),
        miners: config.miners,
        task,
    })
}

/// The run of one arm of one task.
#[allow(clippy::cast_precision_loss)]
async fn run_arm(
    config: &Config,
    spec: &TaskSpec,
    sets: &ParamSets,
    measurer: &dyn Measurer,
    client: &Arc<dyn ModelClient>,
    anchor: &Anchor,
    arm: ArmName,
) -> Result<Outcome, Error> {
    let request = request_of(spec, sets);
    let budget = budget_of(arm, config.budget_tokens);
    let run = arms::run(client, arm, &request, budget, config.miners)
        .await
        .map_err(|error| Error::Model(error.to_string()))?;
    let mut answers = Vec::new();
    for candidate in &run.candidates {
        let result = measurer
            .candidate(spec, &candidate.solution, sets)
            .await
            .map_err(|error| Error::Measure(error.to_string()))?;
        let buffers = result.buffers.unwrap_or(anchor.buffers);
        answers.push(Answer {
            solution: candidate.solution.clone(),
            buffers,
            cost: result.cost.unwrap_or(anchor.cost),
            // The answer of a miner that never passed the guard is the anchor of the task,
            // not the answer of the model, so the report does not count it as equivalent.
            equivalent: result.equivalent && !candidate.fallback,
            reduction: stats::reduction_percent(anchor.buffers, buffers),
        });
    }
    let chosen = choose(&answers);
    let record = record_of(
        arm,
        client.model(),
        &answers,
        run.tokens,
        config.price_per_million,
    );
    Ok(Outcome { record, chosen })
}

/// The record of an arm, from the answers the arm produced.
///
/// The metrics of the arm describe every answer the arm produced, not only the answer the
/// arm chose: the median and the p90 of the reductions are the median and the p90 of the
/// answers, and the interval is the bootstrap interval of that median. The answer the arm
/// chose is the answer of the task, in the record of the task.
#[allow(clippy::cast_precision_loss)]
fn record_of(
    arm: ArmName,
    model: &str,
    answers: &[Answer],
    tokens: u64,
    price_per_million: f64,
) -> ArmRecord {
    let reductions: Vec<f64> = answers.iter().map(|answer| answer.reduction).collect();
    let equivalent = answers.iter().filter(|answer| answer.equivalent).count();
    let share = if answers.is_empty() {
        0.0
    } else {
        equivalent as f64 * 100.0 / answers.len() as f64
    };
    let (low, high) = stats::bootstrap_ci(&reductions);
    ArmRecord {
        arm,
        n: u32::try_from(answers.len()).unwrap_or(0),
        model: model.to_string(),
        pct_equivalent: share,
        median_reduction: stats::median(&reductions),
        p90_reduction: stats::percentile(&reductions, 0.9),
        median_reduction_ci: [low, high],
        cost_usd: cost_of(tokens, price_per_million),
        tokens,
    }
}

/// The answer of an arm: the best of its answers.
///
/// The best answer is the answer that returned the rows of the anchor and read the fewest
/// blocks. An arm whose answers are none of them equivalent keeps its best answer, so that
/// the report shows the truth.
fn choose(answers: &[Answer]) -> Option<Answer> {
    let equivalent: Vec<&Answer> = answers.iter().filter(|answer| answer.equivalent).collect();
    let pool = if equivalent.is_empty() {
        answers.iter().collect::<Vec<&Answer>>()
    } else {
        equivalent
    };
    pool.into_iter()
        .max_by(|left, right| left.reduction.total_cmp(&right.reduction))
        .cloned()
}

/// Whether an answer is better than the answer the run holds.
fn better_than(answer: &Answer, held: Option<&Answer>) -> bool {
    match held {
        None => true,
        Some(held) => {
            answer.equivalent && !held.equivalent
                || answer.equivalent == held.equivalent && answer.reduction > held.reduction
        }
    }
}

/// The budget of one arm of the run.
///
/// The three arms share one budget: the arm of one call spends it in one call, the arm of
/// the loop spends it in the calls of the loop, and the miners of arm 3 share it.
fn budget_of(arm: ArmName, tokens: u64) -> Budget {
    match arm {
        ArmName::OneShotLlm => Budget::of_one_call(tokens),
        ArmName::AgentLoop | ArmName::MinersBestOfN => Budget::of(tokens),
    }
}

/// The cost of the tokens of an arm, in US dollars.
#[allow(clippy::cast_precision_loss)]
fn cost_of(tokens: u64, price_per_million: f64) -> f64 {
    tokens as f64 / 1_000_000.0 * price_per_million
}

/// The sets of the parameters of a task.
///
/// The plan of the run measures the median of the three sets of section 13.3: the first
/// public set and the first two hidden sets.
fn sets_of(spec: &TaskSpec, chain_seed: &[u8; 16]) -> ParamSets {
    let seed = expand_chain_seed(chain_seed);
    let public = vec![sample_sets(spec, SeedTag::Public, &seed, 0)];
    let hidden = vec![
        sample_sets(spec, SeedTag::Hidden, &seed, 0),
        sample_sets(spec, SeedTag::Hidden, &seed, 1),
    ];
    ParamSets::new(public, hidden, Vec::new())
}

/// The number of the pairs of a set and a database that the check of the equivalence runs.
///
/// The evaluator checks the public sets and the hidden sets in the first database, and the
/// first two hidden sets in the second database, so a run with one public set and two
/// hidden sets checks five pairs.
fn instances_of(sets: &ParamSets) -> u32 {
    let public = sets.public.len();
    let hidden = sets.hidden.len();
    u32::try_from(public + hidden + hidden.min(2)).unwrap_or(0)
}

/// The request of a task, as the arms receive it.
fn request_of(spec: &TaskSpec, sets: &ParamSets) -> OptimizeRequest {
    OptimizeRequest {
        schema_version: SchemaVersion::current(),
        request_id: uuid::Uuid::new_v4(),
        task_id: spec.task_id.clone(),
        round_id: 0,
        deadline_unix_ms: 0,
        dataset_id: spec.dataset_id.clone(),
        ddl: spec.ddl.clone(),
        param_specs: spec.param_specs.clone(),
        public_params: public_params_of(spec, sets),
        result_order: spec.result_order,
        baseline: Solution {
            rewritten_sql: spec.query.clone(),
            new_indexes: Vec::new(),
        },
        baseline_plan: None,
        champion: None,
        champion_buffers: None,
        limits: Limits {
            max_new_indexes: 2,
            max_sql_bytes: 100_000,
            statement_timeout_ms: spec.statement_timeout_ms,
        },
    }
}

/// The public set of a task, as the request of the arms carries it.
fn public_params_of(spec: &TaskSpec, sets: &ParamSets) -> Vec<Map<String, Value>> {
    sets.public
        .iter()
        .map(|set: &ParamSet| {
            let mut values = Map::new();
            for (name, value) in &set.values {
                values.insert(name.clone(), Value::String(value.to_text()));
            }
            let _ = spec;
            values
        })
        .collect()
}

/// The measurer of a task.
///
/// The measurer of the tests answers without a container, and the measurer of the run
/// measures in the container of PostgreSQL 16 of the image of the family of the task.
fn measurer_of(config: &Config, spec: &TaskSpec) -> Arc<dyn Measurer> {
    let locked = lock_of(config, spec);
    if config.fake {
        let anchor_buffers = locked.map_or(10_000, |lock| lock.r0);
        let candidate_buffers = anchor_buffers / 2;
        return Arc::new(FakeMeasurer::new(anchor_buffers, candidate_buffers, true));
    }
    let image = if config.image.is_empty() {
        tera_sandbox::image::local_image_ref(
            tera_sandbox::image::family_of_task(&spec.task_id).unwrap_or("tpch"),
        )
    } else {
        config.image.clone()
    };
    let timeout = spec.statement_timeout_ms.max(5_000);
    let family = tera_sandbox::image::family_of_task(&spec.task_id).unwrap_or("tpch");
    let digest = digest_of(config, family).unwrap_or_else(|| {
        locked
            .as_ref()
            .map_or_else(String::new, |lock| lock.image_digest.clone())
    });
    let version = locked.as_ref().map_or_else(
        || tera_sandbox::POSTGRES_VERSION.to_string(),
        |lock| lock.postgres_version.to_string(),
    );
    let measurer = SandboxMeasurer::of_image(image, timeout, digest, version);
    Arc::new(measurer)
}

/// The lock of a task, when the task holds one.
fn lock_of(config: &Config, spec: &TaskSpec) -> Option<tera_tasks::lock::LockedTask> {
    let path = config.specs_dir.join(format!("{}.toml", spec.task_id));
    let lock = tera_tasks::spec::read_lock_of(&path).ok()?;
    lock.tasks.get(&spec.task_id).cloned()
}

/// The digest of the image of one family, when the caller names it.
///
/// The flag holds one digest for every family, or a list of `family=digest` pairs, so that
/// a run of two families records the digest of the image of its own family for every task.
fn digest_of(config: &Config, family: &str) -> Option<String> {
    let mut bare = None;
    for part in config.image_digest.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.split_once('=') {
            Some((name, digest)) if name.trim() == family => {
                return Some(digest.trim().to_string());
            }
            Some(_) => {}
            None => bare = Some(part.to_string()),
        }
    }
    bare
}

/// The client of the model of the run.
fn client_of(config: &Config, anchor: &str) -> Result<Arc<dyn ModelClient>, Error> {
    if config.fake {
        return Ok(Arc::new(FakeModelClient::of_anchor(anchor)));
    }
    let client = HttpModelClient::new(
        config.base_url.clone(),
        config.provider.clone(),
        config.model.clone(),
        config.api_key.clone(),
    )
    .map_err(|error| Error::Model(error.to_string()))?;
    Ok(Arc::new(client))
}

/// The file of the results of the run.
fn assemble(config: &Config, runs: &[TaskRun]) -> Result<Results, Error> {
    let model = runs
        .iter()
        .flat_map(|run| run.task.arms.iter())
        .map(|arm| arm.model.clone())
        .next()
        .unwrap_or_else(|| config.model.clone());
    let provider = runs
        .iter()
        .map(|run| run.provider.clone())
        .find(|provider| !provider.is_empty())
        .unwrap_or_else(|| config.provider.clone());
    let tasks: Vec<TaskResult> = runs.iter().map(|run| run.task.clone()).collect();
    let summary = summary_of(&tasks, &model, config.price_per_million);
    let image_digest = runs
        .iter()
        .map(|run| run.image_digest.clone())
        .find(|digest| !digest.is_empty())
        .unwrap_or_default();
    let postgres_version = runs
        .iter()
        .map(|run| run.postgres_version.clone())
        .find(|version| !version.is_empty())
        .unwrap_or_default();
    let arch = arch_of()?;
    if tasks.is_empty() {
        return Ok(Results::empty(&provider, &model, arch));
    }
    Ok(Results {
        schema_version: crate::empirical::results::SCHEMA_VERSION.to_string(),
        generated_at: now_iso(),
        provider,
        model,
        arch,
        image_digest,
        postgres_version,
        tasks,
        summary,
    })
}

/// The architecture of the runner that measured the run.
///
/// The run refuses an architecture that the file of the results cannot name, so that a run
/// of one family is never published as a run of another one.
fn arch_of() -> Result<crate::empirical::results::Arch, Error> {
    crate::empirical::results::Arch::of_host().ok_or_else(|| {
        Error::Runtime(format!(
            "the architecture of the runner is not known: {}",
            std::env::consts::ARCH
        ))
    })
}

/// The summary of the run, over every task.
fn summary_of(tasks: &[TaskResult], model: &str, price_per_million: f64) -> Summary {
    let mut arms = Vec::new();
    for arm in ArmName::all() {
        arms.push(summary_of_arm(tasks, arm, model, price_per_million));
    }
    let decision = decision_of(&arms);
    Summary { arms, decision }
}

/// The summary of one arm of the run.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn summary_of_arm(
    tasks: &[TaskResult],
    arm: ArmName,
    model: &str,
    price_per_million: f64,
) -> ArmSummary {
    let mut reductions = Vec::new();
    let mut equivalent = 0_u64;
    let mut tokens = 0_u64;
    let mut answers = 0_u32;
    for task in tasks {
        let Some(record) = task.arms.iter().find(|record| record.arm == arm) else {
            continue;
        };
        reductions.push(record.median_reduction);
        // The share of the summary is the share of the answers of the arm, so the shares of
        // the tasks are weighted by the number of the answers of every task.
        equivalent = equivalent
            .saturating_add((record.pct_equivalent * f64::from(record.n) / 100.0).round() as u64);
        tokens = tokens.saturating_add(record.tokens);
        answers = answers.saturating_add(record.n);
    }
    let (low, high) = stats::bootstrap_ci(&reductions);
    let share = if answers == 0 {
        0.0
    } else {
        equivalent as f64 * 100.0 / f64::from(answers)
    };
    ArmSummary {
        arm,
        n: answers,
        model: model.to_string(),
        pct_equivalent: share,
        median_reduction: stats::median(&reductions),
        p90_reduction: stats::percentile(&reductions, 0.9),
        median_reduction_ci: [low, high],
        cost_usd: cost_of(tokens, price_per_million),
        tokens,
    }
}

/// The verdict of the decision rule of section 13.3.
///
/// The rule compares the arm of the loop with the arm of the miners.
fn decision_of(arms: &[ArmSummary]) -> Decision {
    let find = |arm: ArmName| arms.iter().find(|summary| summary.arm == arm);
    let first = find(ArmName::AgentLoop);
    let second = find(ArmName::MinersBestOfN);
    let (Some(first), Some(second)) = (first, second) else {
        return Decision {
            rule: crate::empirical::results::DECISION_RULE.to_string(),
            first_arm: ArmName::AgentLoop,
            second_arm: ArmName::MinersBestOfN,
            approximately_equal: false,
            median_gap_points: 0.0,
            ci_overlap: false,
        };
    };
    let verdict = stats::verdict(
        first.median_reduction,
        (first.median_reduction_ci[0], first.median_reduction_ci[1]),
        second.median_reduction,
        (second.median_reduction_ci[0], second.median_reduction_ci[1]),
    );
    Decision {
        rule: crate::empirical::results::DECISION_RULE.to_string(),
        first_arm: ArmName::AgentLoop,
        second_arm: ArmName::MinersBestOfN,
        approximately_equal: verdict.approximately_equal,
        median_gap_points: verdict.gap_points,
        ci_overlap: verdict.ci_overlap,
    }
}

/// The file of the resume of a task, when the run already wrote it.
///
/// A file that the run cannot read is a file that the run measures again: the runner of
/// GitHub Actions can stop in the middle of a write, and a half file must not stop every
/// run that comes after it.
fn read_run(path: &Path) -> Result<Option<TaskRun>, Error> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| Error::Io(path.to_path_buf(), error.to_string()))?;
    match serde_json::from_str(&text) {
        Ok(run) => Ok(Some(run)),
        Err(error) => {
            eprintln!(
                "the file of the resume {} is not a run ({error}); the task is measured again",
                path.display()
            );
            Ok(None)
        }
    }
}

/// The file of the resume of a task.
///
/// The file is written under another name and renamed, so that a runner that stops in the
/// middle of the write leaves the file of the last run and never a half file.
fn write_run(path: &Path, run: &TaskRun) -> Result<(), Error> {
    let text = serde_json::to_string_pretty(run)
        .map_err(|error| Error::Io(path.to_path_buf(), error.to_string()))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)
        .map_err(|error| Error::Io(temporary.clone(), error.to_string()))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| Error::Io(path.to_path_buf(), error.to_string()))
}

/// The file of the results of the run.
fn write_results(config: &Config, results: &Results) -> Result<(), Error> {
    if let Some(parent) = config.out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| Error::Io(parent.to_path_buf(), error.to_string()))?;
    }
    let text = serde_json::to_string_pretty(results)
        .map_err(|error| Error::Io(config.out.clone(), error.to_string()))?;
    std::fs::write(&config.out, text)
        .map_err(|error| Error::Io(config.out.clone(), error.to_string()))
}

/// The moment of the run, as the file of the results carries it.
fn now_iso() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        (rest % 3_600) / 60,
        rest % 60
    )
}

/// The date of a number of days since the epoch.
///
/// The calendar of the epoch is the one of the Gregorian calendar, and the days of the
/// epoch are the ones of the Unix clock.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_of_year = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_of_year + 2) / 5 + 1;
    let month = if month_of_year < 10 {
        month_of_year + 3
    } else {
        month_of_year - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use tera_core::wire::Solution;
    use tera_tasks::sampler::ParamSet;
    use tera_validator::evaluator::ParamSets;

    use super::{Answer, ArmName, execute, instances_of, record_of};
    use crate::empirical::Config;

    /// The directory of the specs of the tasks of the tests.
    fn specs_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tera-tasks/specs")
    }

    /// The directory of the files of the tests.
    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("tera-empirical-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    /// The run of the tests: two tasks, no key, and no container.
    fn config_of(root: &Path) -> Config {
        Config {
            tasks: vec!["tpch_q18_large_volume".to_string()],
            specs_dir: specs_dir(),
            out: root.join("results.json"),
            runs_dir: root.join("runs"),
            budget_tokens: 24_000,
            miners: 5,
            provider: "fake".to_string(),
            model: "fake-model".to_string(),
            base_url: String::new(),
            api_key: String::new(),
            price_per_million: 0.0,
            chain_seed: crate::empirical::DEFAULT_CHAIN_SEED,
            image: String::new(),
            image_digest: String::new(),
            fake: true,
            dry_run: false,
        }
    }

    /// The file of the results of a run.
    fn results_of(path: &PathBuf) -> serde_json::Value {
        let text = std::fs::read_to_string(path).expect("the file of the results");
        serde_json::from_str(&text).expect("the file of the results is JSON")
    }

    #[test]
    fn the_empirical_run_of_the_tests_writes_the_file_of_the_results() {
        let root = scratch("write");
        let config = config_of(&root);
        execute(&config).expect("the run of the tests");
        let results = results_of(&config.out);
        assert_eq!(results["provider"], "fake", "the provider is named");
        assert_eq!(results["model"], "fake-model", "the model is named");
        assert_eq!(
            results["arch"],
            crate::empirical::results::Arch::of_host()
                .expect("the host is known")
                .as_str(),
            "the runner is named"
        );
        assert_eq!(results["schema_version"], "1", "the version is named");
        let arms = results["summary"]["arms"]
            .as_array()
            .expect("the arms of the run");
        assert_eq!(arms.len(), 3, "the run holds the three arms");
        let names: Vec<&str> = arms
            .iter()
            .map(|arm| arm["arm"].as_str().expect("the name of the arm"))
            .collect();
        assert_eq!(
            names,
            vec!["one_shot_llm", "agent_loop", "miners_best_of_n"],
            "the arms are the arms of the section"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_empirical_run_of_the_tests_resumes_the_tasks_it_already_measured() {
        let root = scratch("resume");
        let config = config_of(&root);
        execute(&config).expect("the run of the tests");
        let run_path = config.runs_dir.join("tpch_q18_large_volume.json");
        let mut run = results_of(&run_path);
        run["task"]["anchor"]["buffers"] = serde_json::json!(12_345);
        std::fs::write(
            &run_path,
            serde_json::to_string_pretty(&run).expect("the run is JSON"),
        )
        .expect("the file of the resume");
        std::fs::remove_file(&config.out).expect("the file of the results");
        execute(&config).expect("the second run of the tests");
        let results = results_of(&config.out);
        assert_eq!(
            results["tasks"][0]["anchor"]["buffers"],
            serde_json::json!(12_345),
            "the run read the task of the file of the resume"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_empirical_decision_of_the_run_compares_the_loop_and_the_miners() {
        let root = scratch("decision");
        let config = config_of(&root);
        execute(&config).expect("the run of the tests");
        let results = results_of(&config.out);
        let decision = &results["summary"]["decision"];
        assert_eq!(
            decision["first_arm"], "agent_loop",
            "the first arm of the rule is the loop"
        );
        assert_eq!(
            decision["second_arm"], "miners_best_of_n",
            "the second arm of the rule is the miners"
        );
        assert_eq!(
            decision["approximately_equal"], true,
            "the arms of the tests read the same blocks"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_empirical_plan_of_the_run_names_the_three_arms() {
        let root = scratch("plan");
        let mut config = config_of(&root);
        config.dry_run = true;
        execute(&config).expect("the plan of the run");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// One answer of an arm, with a reduction and an equivalence.
    fn answer_of(reduction: f64, equivalent: bool) -> Answer {
        Answer {
            solution: Solution {
                rewritten_sql: "SELECT 1".to_string(),
                new_indexes: Vec::new(),
            },
            buffers: 1_000,
            cost: 100.0,
            equivalent,
            reduction,
        }
    }

    #[test]
    fn the_empirical_record_of_an_arm_holds_the_median_and_the_p90_of_its_answers() {
        let answers = vec![
            answer_of(10.0, true),
            answer_of(20.0, false),
            answer_of(30.0, true),
        ];
        let record = record_of(ArmName::MinersBestOfN, "fake-model", &answers, 100, 0.0);
        assert_eq!(record.n, 3, "the arm produced three answers");
        assert!(
            (record.pct_equivalent - (200.0 / 3.0)).abs() < 1e-9,
            "the share counts the equivalent answers: {}",
            record.pct_equivalent
        );
        assert_eq!(record.median_reduction, 20.0, "the median of the answers");
        assert_eq!(record.p90_reduction, 30.0, "the p90 of the answers");
        assert!(
            record.median_reduction_ci[0] <= 20.0 && record.median_reduction_ci[1] >= 20.0,
            "the interval holds the median: {:?}",
            record.median_reduction_ci
        );
    }

    #[test]
    fn the_empirical_record_of_an_arm_of_one_answer_holds_that_answer() {
        let answers = vec![answer_of(42.0, true)];
        let record = record_of(ArmName::OneShotLlm, "fake-model", &answers, 100, 0.0);
        assert_eq!(record.median_reduction, 42.0, "the median of one answer");
        assert_eq!(record.p90_reduction, 42.0, "the p90 of one answer");
        assert_eq!(
            record.median_reduction_ci,
            [42.0, 42.0],
            "the interval of one answer is that answer"
        );
    }

    #[test]
    fn the_empirical_instances_of_the_check_count_the_pairs_of_a_set_and_a_database() {
        let set = ParamSet {
            set_index: 0,
            values: std::collections::BTreeMap::new(),
        };
        let sets = ParamSets::new(vec![set.clone()], vec![set.clone(), set], Vec::new());
        assert_eq!(instances_of(&sets), 5, "the check runs five pairs");
    }
}
