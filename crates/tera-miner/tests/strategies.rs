//! The tests of the strategies (Dokumentasi.md section 6.8).
//!
//! The `external` strategy runs a command of the operator, and the `llm_loop` strategy asks
//! a model and repairs its answer with the local guard of `tera-sql`. The model is replaced
//! by a scripted client, so no network is needed.

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;
use tera_core::wire::{OptimizeRequest, Solution};
use tera_miner::config::StrategyProfile;
use tera_miner::llm::{LlmClient, LlmError, LlmPrompt};
use tera_miner::strategy::{ExternalStrategy, LlmLoopStrategy, OptimizerStrategy};

/// A request of the round, with the schema of one table.
fn request() -> OptimizeRequest {
    let body = json!({
        "schema_version": "1",
        "request_id": "00000000-0000-4000-8000-000000000019",
        "task_id": "tpch_q09_profit_measure",
        "round_id": 12,
        "deadline_unix_ms": 1_767_225_600_000_u64,
        "dataset_id": "skeleton",
        "ddl": ["CREATE TABLE t (a int8);"],
        "param_specs": [{"name": "limit", "pg_type": "int8"}],
        "public_params": [{"limit": 10}],
        "result_order": "ordered",
        "baseline": {"rewritten_sql": "SELECT a FROM t LIMIT $1"},
        "limits": {
            "max_new_indexes": 3,
            "max_sql_bytes": 200_000,
            "statement_timeout_ms": 5000
        }
    });
    serde_json::from_value(body).expect("the request is valid")
}

/// A model that answers with the answers of a script.
struct ScriptedModel {
    /// The answers, one per call.
    answers: Vec<String>,
    /// How many times the model was asked.
    calls: AtomicUsize,
    /// The prompts the model received.
    prompts: std::sync::Mutex<Vec<LlmPrompt>>,
}

impl ScriptedModel {
    fn new(answers: Vec<String>) -> Arc<Self> {
        Arc::new(Self {
            answers,
            calls: AtomicUsize::new(0),
            prompts: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// The prompts the model received.
    fn prompts(&self) -> Vec<LlmPrompt> {
        self.prompts
            .lock()
            .expect("the lock of the prompts is not poisoned")
            .clone()
    }
}

#[async_trait]
impl LlmClient for ScriptedModel {
    async fn complete(&self, prompt: &LlmPrompt) -> Result<String, LlmError> {
        self.prompts
            .lock()
            .expect("the lock of the prompts is not poisoned")
            .push(prompt.clone());
        let number = self.calls.fetch_add(1, Ordering::SeqCst);
        self.answers
            .get(number)
            .cloned()
            .ok_or_else(|| LlmError::Unreachable("the script is over".to_string()))
    }
}

/// A model that takes longer than the budget of the round.
struct SlowModel {
    /// How long the model takes to answer.
    delay: Duration,
}

#[async_trait]
impl LlmClient for SlowModel {
    async fn complete(&self, _prompt: &LlmPrompt) -> Result<String, LlmError> {
        tokio::time::sleep(self.delay).await;
        Ok(good_answer())
    }
}

/// A candidate the guard accepts.
fn good_answer() -> String {
    json!({
        "rewritten_sql": "SELECT a FROM t WHERE a > $1 LIMIT $1",
        "new_indexes": []
    })
    .to_string()
}

/// A candidate the guard refuses: it writes into a table.
fn bad_answer() -> String {
    json!({
        "rewritten_sql": "DELETE FROM t",
        "new_indexes": []
    })
    .to_string()
}

#[tokio::test]
async fn the_llm_loop_answers_with_the_candidate_of_the_model() {
    let model = ScriptedModel::new(vec![good_answer()]);
    let strategy = LlmLoopStrategy::new(
        Arc::clone(&model) as Arc<dyn LlmClient>,
        StrategyProfile::General,
    );

    let solution = strategy
        .propose(&request())
        .await
        .expect("the strategy answers");

    assert_eq!(
        solution.rewritten_sql,
        "SELECT a FROM t WHERE a > $1 LIMIT $1"
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    let note = strategy
        .note(&request(), &solution)
        .expect("the strategy has a note");
    assert!(note.contains("general"));
}

#[tokio::test]
async fn the_llm_loop_repairs_the_answer_with_the_local_guard() {
    let model = ScriptedModel::new(vec![bad_answer(), good_answer()]);
    let strategy = LlmLoopStrategy::new(
        Arc::clone(&model) as Arc<dyn LlmClient>,
        StrategyProfile::General,
    );

    let solution = strategy
        .propose(&request())
        .await
        .expect("the strategy answers");

    assert_eq!(
        solution.rewritten_sql,
        "SELECT a FROM t WHERE a > $1 LIMIT $1"
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 2);

    // The refusal of the guard is the feedback of the second iteration.
    let prompts = model.prompts();
    assert!(prompts[1].user.contains("refused"));
}

#[tokio::test]
async fn the_llm_loop_falls_back_to_the_baseline() {
    let model = ScriptedModel::new(vec![bad_answer(), bad_answer()]);
    let strategy = LlmLoopStrategy::new(
        Arc::clone(&model) as Arc<dyn LlmClient>,
        StrategyProfile::General,
    );

    let solution = strategy
        .propose(&request())
        .await
        .expect("the strategy answers");

    assert_eq!(solution.rewritten_sql, "SELECT a FROM t LIMIT $1");
    let note = strategy
        .note(&request(), &solution)
        .expect("the strategy has a note");
    assert!(note.contains("the baseline comes back"));
}

#[tokio::test]
async fn the_llm_loop_falls_back_when_the_budget_is_spent() {
    let model = SlowModel {
        delay: Duration::from_secs(30),
    };
    let strategy = LlmLoopStrategy::new(
        Arc::new(model) as Arc<dyn LlmClient>,
        StrategyProfile::General,
    )
    .with_budget(Duration::from_millis(50));

    let solution = strategy
        .propose(&request())
        .await
        .expect("the strategy answers");

    assert_eq!(solution.rewritten_sql, "SELECT a FROM t LIMIT $1");
}

#[tokio::test]
async fn the_profiles_are_orthogonal() {
    let profiles = [
        StrategyProfile::IndexSpecialist,
        StrategyProfile::CteRewrite,
        StrategyProfile::SargableFilter,
        StrategyProfile::General,
    ];
    let mut prompts = Vec::new();
    for profile in profiles {
        let model = ScriptedModel::new(vec![good_answer()]);
        let strategy = LlmLoopStrategy::new(Arc::clone(&model) as Arc<dyn LlmClient>, profile);
        strategy
            .propose(&request())
            .await
            .expect("the strategy answers");
        let prompt = model.prompts().remove(0);
        assert!(prompt.system.contains(profile.as_str()));
        prompts.push(prompt.system);
    }

    for (number, prompt) in prompts.iter().enumerate() {
        for (other, other_prompt) in prompts.iter().enumerate() {
            if number != other {
                assert_ne!(prompt, other_prompt);
            }
        }
    }
}

#[tokio::test]
async fn the_external_strategy_runs_the_command_of_the_operator() {
    let directory =
        std::env::temp_dir().join(format!("tera-miner-external-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("the directory is created");
    let script = directory.join("answer.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\ncat > /dev/null\nprintf '%s' '{\"rewritten_sql\": \"SELECT a FROM t LIMIT $1\", \"new_indexes\": []}'\n",
    )
    .expect("the script is written");

    let strategy =
        ExternalStrategy::new(format!("sh {}", script.display()), Duration::from_secs(30));

    let solution = strategy
        .propose(&request())
        .await
        .expect("the strategy answers");

    assert_eq!(solution.rewritten_sql, "SELECT a FROM t LIMIT $1");
    std::fs::remove_dir_all(&directory).ok();
}

#[tokio::test]
async fn the_external_strategy_fails_when_the_command_fails() {
    let strategy = ExternalStrategy::new("false", Duration::from_secs(30));

    let outcome = strategy.propose(&request()).await;

    assert!(outcome.is_err());
}

#[tokio::test]
async fn the_external_strategy_gives_up_after_its_budget() {
    let strategy = ExternalStrategy::new("sleep 30", Duration::from_millis(100));

    let outcome = strategy.propose(&request()).await;

    assert!(outcome.is_err());
}

#[tokio::test]
async fn the_external_strategy_refuses_an_answer_that_is_not_a_solution() {
    let strategy = ExternalStrategy::new("echo not json", Duration::from_secs(30));

    let outcome = strategy.propose(&request()).await;

    assert!(outcome.is_err());
    assert!(!matches!(outcome, Ok(Solution { .. })));
}

#[tokio::test]
async fn the_external_strategy_does_not_publish_the_command_of_the_operator() {
    // The note travels to every validator of the round, so it never carries the command:
    // its arguments may hold a secret.
    let strategy = ExternalStrategy::new("my-tool --token s3cret", Duration::from_secs(30));

    let note = strategy
        .note(&request(), &request().baseline)
        .expect("the strategy has a note");

    assert!(!note.contains("s3cret"));
    assert!(!note.contains("my-tool"));
}

#[tokio::test]
async fn the_external_strategy_kills_the_command_that_outlives_its_budget() {
    let directory =
        std::env::temp_dir().join(format!("tera-miner-external-kill-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("the directory is created");
    let script = directory.join("hang.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\necho $$ > \"$0.pid\"\ncat > /dev/null\nexec sleep 30\n",
    )
    .expect("the script is written");

    let strategy = ExternalStrategy::new(
        format!("sh {}", script.display()),
        Duration::from_millis(200),
    );

    let outcome = strategy.propose(&request()).await;

    assert!(outcome.is_err());
    let mut pid_text = String::new();
    for _ in 0..40 {
        if let Ok(text) = std::fs::read_to_string(format!("{}.pid", script.display())) {
            pid_text = text;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let pid: i32 = pid_text.trim().parse().expect("the command writes its pid");

    // The command is killed, so that no process of the miner outlives its round.
    let mut gone = false;
    for _ in 0..100 {
        if !process_exists(pid) {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    std::fs::remove_dir_all(&directory).ok();

    assert!(gone, "the command of the operator outlived its budget");
}

#[tokio::test]
async fn the_prompt_of_the_model_carries_a_bounded_schema() {
    let mut request = request();
    request.ddl = vec![format!(
        "CREATE TABLE t (a int8, b text DEFAULT '{}');",
        "x".repeat(50_000)
    )];
    let model = ScriptedModel::new(vec![good_answer()]);
    let strategy = LlmLoopStrategy::new(
        Arc::clone(&model) as Arc<dyn LlmClient>,
        StrategyProfile::General,
    );

    strategy
        .propose(&request)
        .await
        .expect("the strategy answers");

    let prompt = model.prompts().remove(0);
    assert!(
        prompt.user.len() < 50_000,
        "the schema of the prompt is bounded"
    );
    assert!(prompt.user.contains("the schema is truncated"));
}

/// Whether a process of the system is still there.
fn process_exists(pid: i32) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
