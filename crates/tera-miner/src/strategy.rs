//! The strategies of the miner (Dokumentasi.md section 6.8).
//!
//! The walking skeleton knows one strategy: `echo`, which returns the baseline unchanged.
//! The miner of a 1 GB VM adds two: `llm_loop`, which asks an OpenAI-compatible endpoint and
//! repairs the answer with the local guard of `tera-sql`, and `external`, which runs a
//! command of the operator.

use std::fmt::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use std::process::Stdio;
use tera_core::wire::{IndexSpec, OptimizeRequest, Solution};
use thiserror::Error;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::check;
use crate::config::{MINER_BUDGET_S, MINER_MAX_ITERATIONS, StrategyProfile};
use crate::llm::{LlmClient, LlmError, LlmPrompt};

/// The most characters of the schema the prompt carries.
const MAX_DDL_CHARS: usize = 16_000;

/// The most notes the strategy keeps.
const MAX_NOTES: usize = 256;

/// A failure of a strategy.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StrategyError {
    /// The strategy cannot answer this request.
    #[error("the strategy cannot answer this request: {0}")]
    Unsupported(String),
    /// The strategy failed.
    #[error("the strategy failed: {0}")]
    Failed(String),
}

/// A way to answer a request.
#[async_trait]
pub trait OptimizerStrategy: Send + Sync {
    /// Propose a solution for the request.
    ///
    /// # Errors
    ///
    /// Returns [`StrategyError`] when the strategy cannot answer the request.
    async fn propose(&self, request: &OptimizeRequest) -> Result<Solution, StrategyError>;

    /// The note the strategy attaches to its answer.
    ///
    /// The note is metadata for the operator; the scoring ignores it. The default is no note.
    fn note(&self, _request: &OptimizeRequest, _solution: &Solution) -> Option<String> {
        None
    }
}

/// The strategy of the walking skeleton: the baseline comes back unchanged.
#[derive(Debug, Clone, Copy, Default)]
pub struct EchoStrategy;

#[async_trait]
impl OptimizerStrategy for EchoStrategy {
    async fn propose(&self, request: &OptimizeRequest) -> Result<Solution, StrategyError> {
        Ok(request.baseline.clone())
    }

    fn note(&self, _request: &OptimizeRequest, _solution: &Solution) -> Option<String> {
        Some("echo strategy: the baseline comes back unchanged".to_string())
    }
}

/// The strategy of an operator: a command reads the request and writes the answer.
#[derive(Debug, Clone)]
pub struct ExternalStrategy {
    /// The command that answers.
    command: String,
    /// The time budget of the command.
    budget: Duration,
}

impl ExternalStrategy {
    /// Build the strategy of one command.
    #[must_use]
    pub fn new(command: impl Into<String>, budget: Duration) -> Self {
        Self {
            command: command.into(),
            budget,
        }
    }
}

#[async_trait]
impl OptimizerStrategy for ExternalStrategy {
    async fn propose(&self, request: &OptimizeRequest) -> Result<Solution, StrategyError> {
        let mut parts = self.command.split_whitespace();
        let Some(program) = parts.next() else {
            return Err(StrategyError::Unsupported(
                "the strategy command is empty".to_string(),
            ));
        };
        let arguments: Vec<String> = parts.map(ToString::to_string).collect();
        let payload = serde_json::to_vec(request)
            .map_err(|error| StrategyError::Failed(error.to_string()))?;
        let run = async {
            let mut child = Command::new(program)
                .args(&arguments)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                // The command is killed when the budget of the round is spent, so that no
                // process of the miner outlives the round that started it.
                .kill_on_drop(true)
                .spawn()
                .map_err(|error| {
                    StrategyError::Failed(format!("the strategy command does not start: {error}"))
                })?;
            {
                let mut stdin = child.stdin.take().ok_or_else(|| {
                    StrategyError::Failed("the strategy command has no input".to_string())
                })?;
                stdin.write_all(&payload).await.map_err(|error| {
                    StrategyError::Failed(format!(
                        "the request does not reach the command: {error}"
                    ))
                })?;
                stdin.shutdown().await.map_err(|error| {
                    StrategyError::Failed(format!("the command does not close its input: {error}"))
                })?;
            }
            let output = child.wait_with_output().await.map_err(|error| {
                StrategyError::Failed(format!("the strategy command fails: {error}"))
            })?;
            if !output.status.success() {
                return Err(StrategyError::Failed(format!(
                    "the strategy command answers with {}",
                    output.status
                )));
            }
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            parse_candidate(&text).map_err(StrategyError::Failed)
        };
        match tokio::time::timeout(self.budget, run).await {
            Ok(result) => result,
            Err(_) => Err(StrategyError::Failed(format!(
                "the strategy command does not answer within {} seconds",
                self.budget.as_secs()
            ))),
        }
    }

    fn note(&self, _request: &OptimizeRequest, _solution: &Solution) -> Option<String> {
        // The note travels to every validator of the round, so it never carries the command
        // of the operator: its arguments may hold a secret.
        Some("external strategy: the command of the operator answered".to_string())
    }
}

/// The strategy that asks a model and repairs its answer with the local guard.
pub struct LlmLoopStrategy {
    /// The client of the model.
    client: Arc<dyn LlmClient>,
    /// The specialist profile of the strategy.
    profile: StrategyProfile,
    /// The most iterations of the loop.
    max_iterations: usize,
    /// The time budget of the answer.
    budget: Duration,
    /// The note of every answer, by the task and the round it belongs to.
    notes: Mutex<std::collections::HashMap<(String, u64), String>>,
}

impl std::fmt::Debug for LlmLoopStrategy {
    /// The debug output never carries the key of the model.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LlmLoopStrategy")
            .field("client", &"<the client of the model>")
            .field("profile", &self.profile)
            .field("max_iterations", &self.max_iterations)
            .field("budget", &self.budget)
            .field("notes", &self.notes)
            .finish()
    }
}

impl LlmLoopStrategy {
    /// Build the strategy of one client and one profile.
    #[must_use]
    pub fn new(client: Arc<dyn LlmClient>, profile: StrategyProfile) -> Self {
        Self {
            client,
            profile,
            max_iterations: MINER_MAX_ITERATIONS,
            budget: Duration::from_secs(MINER_BUDGET_S),
            notes: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// The time budget of the answer.
    #[must_use]
    pub fn with_budget(mut self, budget: Duration) -> Self {
        self.budget = budget;
        self
    }

    /// The most iterations of the loop.
    #[must_use]
    pub fn with_max_iterations(mut self, max_iterations: usize) -> Self {
        self.max_iterations = max_iterations;
        self
    }

    /// The prompt of one iteration: the rules of the profile, and the task of the round.
    fn prompt(&self, request: &OptimizeRequest, feedback: &str) -> LlmPrompt {
        LlmPrompt {
            system: self.system_prompt(request),
            user: Self::user_prompt(request, feedback),
        }
    }

    /// The rules of the profile and of the guard.
    fn system_prompt(&self, request: &OptimizeRequest) -> String {
        let max_indexes = request.limits.max_new_indexes;
        format!(
            "You rewrite one PostgreSQL query for a database administrator. \
Your speciality is {profile}.\n\
The rules are:\n\
- answer with one JSON object: {{\"rewritten_sql\": \"...\", \"new_indexes\": [{{\"name\": \"px_1\", \
\"table\": \"...\", \"method\": \"btree\", \"columns\": [{{\"expr\": \"...\"}}]}}]}}\n\
- the statement is one SELECT; it writes into no table, it locks no row, it uses no WITH RECURSIVE, \
and its CTE bodies are SELECTs\n\
- the functions are count, sum, min, max, avg, coalesce, nullif, lower, upper, extract, date_trunc, \
round, abs, greatest, least, length, substring, row_number, rank, dense_rank\n\
- the placeholders are $1 to ${count} and they keep the order of the parameters\n\
- at most {max_indexes} indexes, with the method btree, gin, or brin, and plain column names\n\
- the result of the statement is the result of the anchor, in the same order when the task asks for one",
            profile = self.profile.as_str(),
            count = request.param_specs.len(),
            max_indexes = max_indexes,
        )
    }

    /// The task of the round: the schema, the anchor, and the feedback of the last answer.
    fn user_prompt(request: &OptimizeRequest, feedback: &str) -> String {
        let mut prompt = String::new();
        prompt.push_str("The schema of the round:\n");
        prompt.push_str(&schema_of(request));
        prompt.push_str("\nThe anchor:\n");
        prompt.push_str(&request.baseline.rewritten_sql);
        prompt.push_str("\n\nThe parameters:\n");
        for (number, spec) in request.param_specs.iter().enumerate() {
            let _ = writeln!(
                prompt,
                "- ${}: {} {}",
                number + 1,
                spec.name.as_str(),
                format!("{:?}", spec.pg_type).to_lowercase()
            );
        }
        if let Some(plan) = &request.baseline_plan {
            prompt.push_str("\nThe plan of the anchor:\n");
            prompt.push_str(&plan.to_string());
            prompt.push('\n');
        }
        if let Some(champion) = &request.champion {
            prompt.push_str("\nThe champion of the task:\n");
            prompt.push_str(&champion.rewritten_sql);
            prompt.push('\n');
        }
        if !feedback.is_empty() {
            prompt.push_str("\nYour last answer was refused:\n");
            prompt.push_str(feedback);
            prompt.push_str("\nAnswer with the corrected JSON object.\n");
        }
        prompt
    }

    /// The note of the answer of one round.
    ///
    /// The note is kept by the task and the round, so that the answers of two rounds that
    /// run at the same time do not mix.
    fn set_note(&self, request: &OptimizeRequest, note: String) {
        let mut held = self
            .notes
            .lock()
            .expect("the lock of the note is not poisoned");
        if held.len() >= MAX_NOTES {
            held.clear();
        }
        held.insert((request.task_id.clone(), request.round_id), note);
    }
}

#[async_trait]
impl OptimizerStrategy for LlmLoopStrategy {
    async fn propose(&self, request: &OptimizeRequest) -> Result<Solution, StrategyError> {
        let deadline = tokio::time::Instant::now() + self.budget;
        let mut feedback = String::new();
        let mut refusals = 0_usize;
        let mut last_refusal = String::new();
        for iteration in 1..=self.max_iterations {
            let prompt = self.prompt(request, &feedback);
            let answer =
                match tokio::time::timeout_at(deadline, self.client.complete(&prompt)).await {
                    Ok(Ok(answer)) => answer,
                    Ok(Err(error)) => return Err(failure_of(&error)),
                    Err(_) => {
                        return Ok(self.fallback(
                            request,
                            "the time budget of the round is spent before the model answered",
                        ));
                    }
                };
            let candidate = match parse_candidate(&answer) {
                Ok(candidate) => candidate,
                Err(detail) => {
                    feedback = format!("your answer is not a solution: {detail}");
                    refusals += 1;
                    if refusals >= 2 {
                        break;
                    }
                    continue;
                }
            };
            match check::check(request, &candidate) {
                Ok(()) => {
                    self.set_note(
                        request,
                        format!(
                            "llm_loop: the profile {} answered on iteration {iteration}",
                            self.profile.as_str()
                        ),
                    );
                    return Ok(candidate);
                }
                Err(detail) => {
                    feedback = detail;
                    if feedback == last_refusal {
                        refusals += 1;
                    } else {
                        refusals = 1;
                        last_refusal = feedback.clone();
                    }
                    if refusals >= 2 {
                        break;
                    }
                }
            }
        }
        Ok(self.fallback(request, "no candidate of the model passed the local guard"))
    }

    fn note(&self, request: &OptimizeRequest, _solution: &Solution) -> Option<String> {
        self.notes
            .lock()
            .expect("the lock of the note is not poisoned")
            .get(&(request.task_id.clone(), request.round_id))
            .cloned()
    }
}

impl LlmLoopStrategy {
    /// The safe fallback of the strategy: the baseline of the request.
    fn fallback(&self, request: &OptimizeRequest, reason: &str) -> Solution {
        self.set_note(
            request,
            format!("llm_loop: {reason}; the baseline comes back"),
        );
        request.baseline.clone()
    }
}

/// The schema of the round, as the prompt carries it.
///
/// The schema of a task is long; the prompt carries the first [`MAX_DDL_CHARS`] characters of
/// it, so that the answer of the model stays inside the budget of the round. A statement
/// that does not fit is cut as well, so that the bound holds for every schema.
fn schema_of(request: &OptimizeRequest) -> String {
    let mut schema = String::new();
    for statement in &request.ddl {
        if schema.len() >= MAX_DDL_CHARS {
            schema.push_str("\n(the schema is truncated)\n");
            break;
        }
        let room = MAX_DDL_CHARS - schema.len();
        if statement.len() > room {
            schema.push_str(cut_at(statement, room));
            schema.push_str("\n(the schema is truncated)\n");
            break;
        }
        schema.push_str(statement);
        schema.push_str(";\n");
    }
    schema
}

/// The first characters of a text, cut on a boundary of a character.
fn cut_at(text: &str, limit: usize) -> &str {
    match text.char_indices().find(|(index, _)| *index >= limit) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

/// The failure of a call to the model, as a failure of the strategy.
fn failure_of(error: &LlmError) -> StrategyError {
    StrategyError::Failed(error.to_string())
}

/// Read the solution of an answer of the model.
///
/// The model may answer with the JSON object inside a text; the object is read from the first
/// brace to the last one.
fn parse_candidate(text: &str) -> Result<Solution, String> {
    let start = text
        .find('{')
        .ok_or_else(|| "the answer holds no object".to_string())?;
    let end = text
        .rfind('}')
        .ok_or_else(|| "the answer holds no object".to_string())?;
    if end < start {
        return Err("the answer holds no object".to_string());
    }
    let body: Value = serde_json::from_str(&text[start..=end])
        .map_err(|error| format!("the answer is not JSON: {error}"))?;
    let rewritten_sql = body
        .get("rewritten_sql")
        .and_then(Value::as_str)
        .ok_or_else(|| "the answer holds no rewritten_sql".to_string())?
        .to_string();
    let indexes = body
        .get("new_indexes")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let new_indexes: Vec<IndexSpec> = serde_json::from_value(indexes)
        .map_err(|error| format!("the answer holds no valid new_indexes: {error}"))?;
    Ok(Solution {
        rewritten_sql,
        new_indexes,
    })
}
