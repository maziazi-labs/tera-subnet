//! The three arms of the comparison (Dokumentasi.md section 13.3).
//!
//! Arm 1 is one call of the model. Arm 2 is one agent that runs the loop of section 6.8,
//! and it repairs its answer with the shared guard of `tera-sql` and with the rules of the
//! indexes, the way the `llm_loop` strategy of the miner does. Arm 3 is several miners that
//! run the same loop with the specialist profiles of section 6.8, and the best of their
//! answers is the answer of the arm.
//!
//! The three arms share one token budget: every arm may spend the same number of tokens,
//! and the arm that spends them in one call and the arm that spends them in six calls and
//! the arm that spends them in six calls per miner are compared at the same price.

use std::fmt::Write;
use std::sync::Arc;

use serde_json::Value;
use tera_core::wire::{OptimizeRequest, Solution};
use tera_miner::check::check;
use tera_miner::config::StrategyProfile;
use tera_miner::llm::LlmPrompt;

use crate::empirical::model::{ModelClient, ModelError, TokenLedger};
use crate::empirical::results::ArmName;

/// The most calls one arm may make.
///
/// The cap is the cap of the loop of section 6.8, the loop of the `llm_loop` strategy of the
/// miner.
pub const MAX_CALLS: u32 = 6;

/// The most tokens the answer of one call may carry.
///
/// The cap is the cap of one request of the miner of section 6.8.
pub const MAX_TOKENS_PER_REQUEST: u32 = 4_096;

/// The most characters of the schema the prompt carries.
const MAX_DDL_CHARS: usize = 16_000;

/// The budget of one arm of the run.
///
/// The budget is the number of tokens the arm may spend. The arm divides it into its calls,
/// and every call may carry the share of one call as its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// The most tokens the arm may spend.
    pub tokens: u64,
    /// The most calls the arm may make.
    pub calls: u32,
}

impl Budget {
    /// The budget of an arm that may spend `tokens` tokens in the calls of the loop.
    #[must_use]
    pub fn of(tokens: u64) -> Self {
        Self {
            tokens,
            calls: MAX_CALLS,
        }
    }

    /// The budget of an arm that may spend `tokens` tokens in one call.
    #[must_use]
    pub fn of_one_call(tokens: u64) -> Self {
        Self { tokens, calls: 1 }
    }

    /// The budget of the share of the tokens that are left.
    ///
    /// The miners of arm 3 take the tokens that are left, one share each, so that the arm
    /// spends what the arm of the loop spends and never more.
    #[must_use]
    pub fn of_remaining(tokens: u64, parts: u32) -> Self {
        Self {
            tokens: tokens / u64::from(parts.max(1)),
            calls: MAX_CALLS,
        }
    }

    /// The most tokens one answer of the arm may carry.
    #[must_use]
    pub fn per_call(&self) -> u64 {
        (self.tokens / u64::from(self.calls.max(1))).max(1)
    }
}

/// One answer of one miner.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The answer of the miner.
    pub solution: Solution,
    /// The profile of the miner that answered.
    pub profile: String,
    /// Whether the answer is the fallback of the miner and not the answer of the model.
    ///
    /// The miner that never passed the guard answers the anchor, the way the `llm_loop`
    /// strategy of the miner falls back to the baseline. Such an answer is not the answer
    /// of the model, so the report of the run does not count it as an equivalent answer.
    pub fallback: bool,
}

/// The run of one arm.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmRun {
    /// The arm of the comparison.
    pub arm: ArmName,
    /// The answers of the arm.
    pub candidates: Vec<Candidate>,
    /// The tokens the arm spent.
    pub tokens: u64,
    /// The calls the arm made.
    pub calls: u64,
}

/// The profiles of the miners of arm 3, in the order of the run.
///
/// The four profiles of section 6.8 are orthogonal: each one asks the model for a different
/// kind of answer, so the miners of the arm show different solvers instead of the same
/// prompt. The miners cycle through the four profiles, so that no two neighbouring miners
/// of the arm share a profile.
pub const PROFILES: [StrategyProfile; 4] = [
    StrategyProfile::IndexSpecialist,
    StrategyProfile::CteRewrite,
    StrategyProfile::SargableFilter,
    StrategyProfile::General,
];

/// The profile of the miner with the number `index`.
///
/// The miners cycle through the four profiles of the arm.
#[must_use]
pub fn profile_of(index: u32) -> StrategyProfile {
    PROFILES[(index as usize) % PROFILES.len()]
}

/// Run one arm of the comparison.
///
/// # Errors
///
/// Returns [`ModelError`] when the model is not reachable or answers with something the
/// dialect does not describe.
pub async fn run(
    client: &Arc<dyn ModelClient>,
    arm: ArmName,
    request: &OptimizeRequest,
    budget: Budget,
    miners: u32,
) -> Result<ArmRun, ModelError> {
    let ledger = client.ledger();
    let before = ledger.snapshot();
    let mut candidates = Vec::new();
    match arm {
        ArmName::OneShotLlm | ArmName::AgentLoop => {
            let answer =
                loop_of(client, request, StrategyProfile::General, budget, &ledger).await?;
            candidates.push(answer);
        }
        ArmName::MinersBestOfN => {
            let count = miners.max(1);
            for index in 0..count {
                let spent = ledger.since(before).tokens();
                if spent >= budget.tokens {
                    break;
                }
                let remaining = budget.tokens - spent;
                let left = count - index;
                let share = Budget::of_remaining(remaining, left);
                // A miner that cannot pay for the prompt of its first call has no answer,
                // so the arm keeps its budget for the miners that can.
                if share.tokens < prompt_cost_of(request, profile_of(index)) {
                    continue;
                }
                let answer = loop_of(client, request, profile_of(index), share, &ledger).await?;
                candidates.push(answer);
            }
        }
    }
    let spent = ledger.since(before);
    Ok(ArmRun {
        arm,
        candidates,
        tokens: spent.tokens(),
        calls: spent.calls,
    })
}

/// The tokens the prompt of one call costs, before the call is made.
///
/// The prompt carries the schema and the anchor of the task, and the harness counts it
/// against the allowance of the arm before the call, so that an arm never spends more than
/// its allowance.
#[must_use]
pub fn prompt_cost_of(request: &OptimizeRequest, profile: StrategyProfile) -> u64 {
    let prompt = prompt_of(request, profile, "");
    crate::empirical::model::estimate_tokens(&prompt.system)
        + crate::empirical::model::estimate_tokens(&prompt.user)
}

/// The loop of one miner: the model answers, and the guard repairs the answer.
///
/// The loop calls the model until the answer passes the local guard, until the budget of
/// the arm is spent, or until the arm made its calls. The answer of a miner that never
/// passed the guard is the anchor of the task, the way the `llm_loop` strategy of the
/// miner falls back to the baseline.
async fn loop_of(
    client: &Arc<dyn ModelClient>,
    request: &OptimizeRequest,
    profile: StrategyProfile,
    budget: Budget,
    ledger: &Arc<TokenLedger>,
) -> Result<Candidate, ModelError> {
    let before = ledger.snapshot();
    let mut feedback = String::new();
    for call in 0..budget.calls {
        let spent = ledger.since(before).tokens();
        if spent >= budget.tokens {
            break;
        }
        let room = budget.tokens.saturating_sub(spent);
        let prompt = prompt_of(request, profile, &feedback);
        let prompt_cost = crate::empirical::model::estimate_tokens(&prompt.system)
            + crate::empirical::model::estimate_tokens(&prompt.user);
        // The arm keeps the tokens of its prompt in mind before it calls the model, so that
        // a call never carries the arm over its allowance. The first call is always made,
        // because an arm that never calls the model has no answer at all.
        if call > 0 && room < prompt_cost {
            break;
        }
        let cap = budget
            .per_call()
            .min(room.saturating_sub(prompt_cost))
            .min(u64::from(MAX_TOKENS_PER_REQUEST))
            .max(1);
        let answer = client
            .complete(&prompt, u32::try_from(cap).unwrap_or(u32::MAX))
            .await?;
        match candidate_of(&answer.text) {
            Ok(candidate) => match check(request, &candidate) {
                Ok(()) => {
                    return Ok(Candidate {
                        solution: candidate,
                        profile: profile.as_str().to_string(),
                        fallback: false,
                    });
                }
                Err(detail) => feedback = detail,
            },
            Err(detail) => feedback = detail,
        }
    }
    Ok(Candidate {
        solution: request.baseline.clone(),
        profile: profile.as_str().to_string(),
        fallback: true,
    })
}

/// The prompt of one call of the model.
///
/// The prompt is the prompt of the loop of section 6.8: the rules of the task and the
/// speciality of the miner, and then the schema, the anchor, the parameters, and the
/// refusal of the last answer. The plan of the run pre-registers the same text.
#[must_use]
pub fn prompt_of(request: &OptimizeRequest, profile: StrategyProfile, feedback: &str) -> LlmPrompt {
    LlmPrompt {
        system: system_prompt(request, profile),
        user: user_prompt(request, feedback),
    }
}

/// The rules of the profile and of the guard.
fn system_prompt(request: &OptimizeRequest, profile: StrategyProfile) -> String {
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
        profile = profile.as_str(),
        count = request.param_specs.len(),
        max_indexes = request.limits.max_new_indexes,
    )
}

/// The task of the round: the schema, the anchor, and the parameters.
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
    if !feedback.is_empty() {
        prompt.push_str("\nYour last answer was refused:\n");
        prompt.push_str(feedback);
        prompt.push_str("\nAnswer with the corrected JSON object.\n");
    }
    prompt
}

/// The schema of the round, as the prompt carries it.
///
/// The schema of a task is long; the prompt carries the first [`MAX_DDL_CHARS`] characters
/// of it, so that the answer of the model stays inside the budget of the round.
fn schema_of(request: &OptimizeRequest) -> String {
    let mut schema = String::new();
    for statement in &request.ddl {
        if schema.len() >= MAX_DDL_CHARS {
            schema.push_str("\n(the schema is truncated)\n");
            break;
        }
        let room = MAX_DDL_CHARS - schema.len();
        if statement.len() > room {
            schema.push_str(&statement[..cut_at(statement, room)]);
            schema.push_str("\n(the schema is truncated)\n");
            break;
        }
        schema.push_str(statement);
        schema.push_str(";\n");
    }
    schema
}

/// The number of the characters of a text that fit in a limit.
fn cut_at(text: &str, limit: usize) -> usize {
    text.char_indices()
        .find(|(index, _)| *index >= limit)
        .map_or(text.len(), |(index, _)| index)
}

/// The solution of an answer of the model.
///
/// The model may answer with the JSON object inside a text; the object is read from the
/// first brace to the last one.
fn candidate_of(text: &str) -> Result<Solution, String> {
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
    let new_indexes = serde_json::from_value(indexes)
        .map_err(|error| format!("the answer holds no valid new_indexes: {error}"))?;
    Ok(Solution {
        rewritten_sql,
        new_indexes,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use tera_core::wire::{
        IndexSpec, Limits, OptimizeRequest, ResultOrder, SchemaVersion, Solution,
    };
    use tera_miner::config::StrategyProfile;

    use super::{ArmName, Budget, PROFILES, candidate_of, profile_of, prompt_of, run};
    use crate::empirical::model::{FakeModelClient, ModelClient};

    /// The request of a task of the tests.
    fn request() -> OptimizeRequest {
        OptimizeRequest {
            schema_version: SchemaVersion::current(),
            request_id: uuid::Uuid::nil(),
            task_id: "tpch_q18_large_volume".to_string(),
            round_id: 0,
            deadline_unix_ms: 0,
            dataset_id: "tpch_sf_0_1".to_string(),
            ddl: vec!["CREATE TABLE lineitem (l_orderkey bigint);".to_string()],
            param_specs: Vec::new(),
            public_params: Vec::new(),
            result_order: ResultOrder::Any,
            baseline: Solution {
                rewritten_sql: "SELECT l_orderkey FROM lineitem".to_string(),
                new_indexes: Vec::new(),
            },
            baseline_plan: None,
            champion: None,
            champion_buffers: None,
            limits: Limits {
                max_new_indexes: 2,
                max_sql_bytes: 100_000,
                statement_timeout_ms: 5_000,
            },
        }
    }

    #[test]
    fn the_empirical_budget_of_an_arm_splits_its_tokens_into_its_calls() {
        let budget = Budget::of(6_000);
        assert_eq!(budget.per_call(), 1_000, "the answer of one call is capped");
        assert_eq!(budget.calls, 6, "the loop of section 6.8 makes six calls");
    }

    #[test]
    fn the_empirical_budget_of_one_call_is_the_whole_budget() {
        let budget = Budget::of_one_call(6_000);
        assert_eq!(budget.per_call(), 6_000, "the one call carries the budget");
        assert_eq!(budget.calls, 1, "the arm makes one call");
    }

    #[test]
    fn the_empirical_budget_of_a_part_is_a_share_of_the_budget() {
        let budget = Budget::of(6_000);
        let share = Budget::of_remaining(budget.tokens, 4);
        assert_eq!(share.tokens, 1_500, "the four miners share the budget");
        assert_eq!(
            share.tokens * 4,
            budget.tokens,
            "the shares of the miners add up to the budget"
        );
    }

    #[test]
    fn the_empirical_profiles_of_the_miners_are_the_four_of_the_section() {
        let names: Vec<&str> = PROFILES.iter().map(|profile| profile.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "index_specialist",
                "cte_rewrite",
                "sargable_filter",
                "general"
            ],
            "the four profiles are the profiles of the miner"
        );
        assert_eq!(
            profile_of(4),
            StrategyProfile::IndexSpecialist,
            "the miners cycle through the profiles"
        );
    }

    #[test]
    fn the_empirical_prompt_names_the_speciality_of_the_miner() {
        let prompt = prompt_of(&request(), StrategyProfile::CteRewrite, "");
        assert!(
            prompt.system.contains("Your speciality is cte_rewrite."),
            "the prompt names the profile"
        );
        assert!(
            prompt.user.contains("SELECT l_orderkey FROM lineitem"),
            "the prompt carries the anchor"
        );
    }

    #[test]
    fn the_empirical_prompt_carries_the_refusal_of_the_last_answer() {
        let prompt = prompt_of(
            &request(),
            StrategyProfile::General,
            "the guard refused the statement",
        );
        assert!(
            prompt.user.contains("the guard refused the statement"),
            "the prompt carries the refusal"
        );
    }

    #[test]
    fn the_empirical_answer_of_the_model_is_read_from_the_text() {
        let answer = json!({
            "rewritten_sql": "SELECT 1",
            "new_indexes": [{"name": "px_1", "table": "lineitem", "method": "btree",
                             "columns": [{"expr": "l_orderkey"}]}],
        })
        .to_string();
        let candidate = candidate_of(&answer).expect("the answer is a solution");
        assert_eq!(candidate.rewritten_sql, "SELECT 1", "the statement is read");
        assert_eq!(candidate.new_indexes.len(), 1, "the index is read");
        let index: &IndexSpec = &candidate.new_indexes[0];
        assert_eq!(index.columns.len(), 1, "the column of the index is read");
    }

    #[test]
    fn the_empirical_answer_without_an_object_is_refused() {
        assert!(
            candidate_of("no object here").is_err(),
            "the answer without an object is refused"
        );
    }

    #[tokio::test]
    async fn the_empirical_one_shot_arm_makes_one_call() {
        let client: Arc<dyn ModelClient> = Arc::new(FakeModelClient::of_anchor(
            "SELECT l_orderkey FROM lineitem",
        ));
        let outcome = run(
            &client,
            ArmName::OneShotLlm,
            &request(),
            Budget::of_one_call(4_000),
            1,
        )
        .await
        .expect("the arm runs");
        assert_eq!(outcome.candidates.len(), 1, "the arm holds one answer");
        assert_eq!(outcome.calls, 1, "the arm made one call");
        assert!(outcome.tokens > 0, "the arm spent tokens");
    }

    #[tokio::test]
    async fn the_empirical_agent_loop_repeats_its_call_until_the_guard_refuses_twice() {
        let client: Arc<dyn ModelClient> = Arc::new(FakeModelClient::new(
            "fake",
            "fake-model",
            json!({"rewritten_sql": "SELECT 1 FROM nowhere", "new_indexes": []}).to_string(),
        ));
        let outcome = run(
            &client,
            ArmName::AgentLoop,
            &request(),
            Budget::of(4_000),
            1,
        )
        .await
        .expect("the arm runs");
        assert_eq!(outcome.candidates.len(), 1, "the arm holds one answer");
        assert!(
            outcome.calls > 1,
            "the loop asked the model again after the refusal"
        );
        assert_eq!(
            outcome.candidates[0].solution.rewritten_sql, "SELECT l_orderkey FROM lineitem",
            "the answer of a miner that never passed the guard is the anchor"
        );
    }

    #[tokio::test]
    async fn the_empirical_miners_arm_asks_every_miner() {
        let client: Arc<dyn ModelClient> = Arc::new(FakeModelClient::of_anchor(
            "SELECT l_orderkey FROM lineitem",
        ));
        let outcome = run(
            &client,
            ArmName::MinersBestOfN,
            &request(),
            Budget::of(4_000),
            4,
        )
        .await
        .expect("the arm runs");
        assert_eq!(outcome.candidates.len(), 4, "every miner answered");
        let profiles: Vec<&str> = outcome
            .candidates
            .iter()
            .map(|candidate| candidate.profile.as_str())
            .collect();
        assert_eq!(
            profiles,
            vec![
                "index_specialist",
                "cte_rewrite",
                "sargable_filter",
                "general"
            ],
            "the miners of the arm are the four specialists"
        );
    }

    #[tokio::test]
    async fn the_empirical_miners_arm_spends_the_budget_of_the_agent_loop() {
        let anchor = "SELECT l_orderkey FROM lineitem";
        let one: Arc<dyn ModelClient> = Arc::new(FakeModelClient::of_anchor(anchor));
        let loop_client: Arc<dyn ModelClient> = Arc::new(FakeModelClient::of_anchor(anchor));
        let miners: Arc<dyn ModelClient> = Arc::new(FakeModelClient::of_anchor(anchor));
        let budget = Budget::of(4_000);
        let first = run(
            &one,
            ArmName::OneShotLlm,
            &request(),
            Budget::of_one_call(budget.tokens),
            1,
        )
        .await
        .expect("the arm runs");
        let second = run(&loop_client, ArmName::AgentLoop, &request(), budget, 1)
            .await
            .expect("the arm runs");
        let third = run(&miners, ArmName::MinersBestOfN, &request(), budget, 4)
            .await
            .expect("the arm runs");
        assert!(
            first.tokens <= budget.tokens,
            "the one shot arm stays inside the budget"
        );
        assert!(
            second.tokens <= budget.tokens,
            "the agent loop stays inside the budget"
        );
        assert!(
            third.tokens <= budget.tokens,
            "the miners arm stays inside the budget"
        );
    }

    #[test]
    fn the_empirical_client_of_the_tests_names_its_provider_and_its_model() {
        let client = FakeModelClient::of_anchor("SELECT 1");
        assert_eq!(client.provider(), "fake", "the provider is named");
        assert_eq!(client.model(), "fake-model", "the model is named");
    }
}
