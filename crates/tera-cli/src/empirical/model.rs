//! The client of the model of the harness (Dokumentasi.md section 13.3, decision D28).
//!
//! The harness asks an OpenAI-compatible endpoint, the way the miner of section 6.8 does.
//! The client of the harness is one trait with two implementations: the client of the
//! network, which serves the free tier of Gemini or the free plan of Groq, and the client
//! of the tests, which answers without a key and without a network, so that the harness is
//! verified before the workflow ever runs.
//!
//! The client keeps a ledger of the tokens it spent, because the three arms of the
//! comparison share one budget, and the report of the run states how much every arm spent.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tera_miner::llm::LlmPrompt;
use thiserror::Error;

/// The time one call to the model may take.
const REQUEST_TIMEOUT_S: u64 = 120;

/// The characters of a text that make one token, when the endpoint sends no usage.
const CHARS_PER_TOKEN: u64 = 4;

/// The answer of the model, with the tokens it cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The text of the answer.
    pub text: String,
    /// The tokens the prompt of the call cost.
    pub prompt_tokens: u64,
    /// The tokens the answer of the call cost.
    pub answer_tokens: u64,
}

/// The failure of a call to the model.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ModelError {
    /// The endpoint answered with a body the dialect does not describe.
    #[error("the model answered with something the dialect does not describe: {0}")]
    Protocol(String),
    /// The endpoint is not reachable, or it refused the request.
    #[error("the model is not reachable: {0}")]
    Unreachable(String),
}

/// The tokens a client spent, at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TokenSnapshot {
    /// The tokens the prompts cost.
    pub prompt_tokens: u64,
    /// The tokens the answers cost.
    pub answer_tokens: u64,
    /// The number of calls the client made.
    pub calls: u64,
}

impl TokenSnapshot {
    /// The tokens the calls cost, the prompts and the answers together.
    #[must_use]
    pub fn tokens(&self) -> u64 {
        self.prompt_tokens.saturating_add(self.answer_tokens)
    }
}

/// The ledger of the tokens of one client.
///
/// The ledger is shared by the whole run, so that the harness knows how much every arm
/// spent even when the arms ask the model one after the other.
#[derive(Debug, Default)]
pub struct TokenLedger {
    /// The tokens the client spent.
    spent: Mutex<TokenSnapshot>,
}

impl TokenLedger {
    /// Keep the tokens of one call in the ledger.
    pub fn spend(&self, prompt_tokens: u64, answer_tokens: u64) {
        let mut spent = self
            .spent
            .lock()
            .expect("the lock of the ledger is not poisoned");
        spent.prompt_tokens = spent.prompt_tokens.saturating_add(prompt_tokens);
        spent.answer_tokens = spent.answer_tokens.saturating_add(answer_tokens);
        spent.calls = spent.calls.saturating_add(1);
    }

    /// The tokens the client spent.
    #[must_use]
    pub fn snapshot(&self) -> TokenSnapshot {
        *self
            .spent
            .lock()
            .expect("the lock of the ledger is not poisoned")
    }

    /// The tokens the client spent since the moment of a snapshot.
    #[must_use]
    pub fn since(&self, before: TokenSnapshot) -> TokenSnapshot {
        let now = self.snapshot();
        TokenSnapshot {
            prompt_tokens: now.prompt_tokens.saturating_sub(before.prompt_tokens),
            answer_tokens: now.answer_tokens.saturating_sub(before.answer_tokens),
            calls: now.calls.saturating_sub(before.calls),
        }
    }
}

/// A way to ask a model for an answer.
#[async_trait]
pub trait ModelClient: Send + Sync {
    /// The name of the provider of the model.
    fn provider(&self) -> &str;

    /// The identifier of the model the client asks.
    fn model(&self) -> &str;

    /// Ask the model and return the text of its answer.
    ///
    /// The answer carries at most `max_tokens` tokens, so that the arm that calls the model
    /// stays inside the budget of the run.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError`] when the model is not reachable or answers with something the
    /// dialect does not describe.
    async fn complete(&self, prompt: &LlmPrompt, max_tokens: u32)
    -> Result<Completion, ModelError>;

    /// The ledger of the tokens of the client.
    fn ledger(&self) -> Arc<TokenLedger>;
}

/// The client of one OpenAI-compatible endpoint.
pub struct HttpModelClient {
    /// The HTTP client of the calls.
    client: reqwest::Client,
    /// The URL of the endpoint.
    url: String,
    /// The name of the provider of the endpoint.
    provider: String,
    /// The model the endpoint serves.
    model: String,
    /// The key of the endpoint.
    api_key: String,
    /// The ledger of the tokens of the calls.
    ledger: Arc<TokenLedger>,
}

impl fmt::Debug for HttpModelClient {
    /// The debug output never carries the key of the endpoint.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpModelClient")
            .field("client", &self.client)
            .field("url", &self.url)
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .field("ledger", &self.ledger)
            .finish()
    }
}

impl HttpModelClient {
    /// Build the client of one endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::Unreachable`] when the HTTP client cannot be built.
    pub fn new(
        url: impl Into<String>,
        provider: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Result<Self, ModelError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_S))
            .build()
            .map_err(|error| ModelError::Unreachable(error.to_string()))?;
        Ok(Self {
            client,
            url: url.into(),
            provider: provider.into(),
            model: model.into(),
            api_key: api_key.into(),
            ledger: Arc::new(TokenLedger::default()),
        })
    }

    /// The body of the call, as the dialect describes it.
    fn body(&self, prompt: &LlmPrompt, max_tokens: u32) -> Value {
        json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": prompt.system},
                {"role": "user", "content": prompt.user},
            ],
            "max_tokens": max_tokens,
        })
    }
}

#[async_trait]
impl ModelClient for HttpModelClient {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn complete(
        &self,
        prompt: &LlmPrompt,
        max_tokens: u32,
    ) -> Result<Completion, ModelError> {
        let answer = self
            .client
            .post(&self.url)
            .header("authorization", format!("Bearer {}", self.api_key))
            .header("content-type", "application/json")
            .json(&self.body(prompt, max_tokens))
            .send()
            .await
            .map_err(|error| ModelError::Unreachable(error.to_string()))?;
        let status = answer.status();
        let text = answer
            .text()
            .await
            .map_err(|error| ModelError::Unreachable(error.to_string()))?;
        if !status.is_success() {
            return Err(ModelError::Unreachable(format!(
                "the endpoint answered with {status}"
            )));
        }
        let body: Value =
            serde_json::from_str(&text).map_err(|error| ModelError::Protocol(error.to_string()))?;
        let completion = completion_of(&body, prompt);
        self.ledger
            .spend(completion.prompt_tokens, completion.answer_tokens);
        Ok(completion)
    }

    fn ledger(&self) -> Arc<TokenLedger> {
        Arc::clone(&self.ledger)
    }
}

/// The answer of the endpoint, with the tokens it cost.
///
/// The endpoint sends a usage block when it has one, and the harness reads it. An endpoint
/// that sends none is counted with the estimate of four characters per token, and the
/// estimate is named in the report of the run.
fn completion_of(body: &Value, prompt: &LlmPrompt) -> Completion {
    let text = body
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let usage = body.get("usage");
    let prompt_tokens = usage
        .and_then(|usage| usage.get("prompt_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or_else(|| estimate_tokens(&prompt.system) + estimate_tokens(&prompt.user));
    let answer_tokens = usage
        .and_then(|usage| usage.get("completion_tokens"))
        .or_else(|| usage.and_then(|usage| usage.get("answer_tokens")))
        .and_then(Value::as_u64)
        .unwrap_or_else(|| estimate_tokens(&text));
    Completion {
        text,
        prompt_tokens,
        answer_tokens,
    }
}

/// The tokens a text costs, when the endpoint sends no usage.
#[must_use]
pub fn estimate_tokens(text: &str) -> u64 {
    let characters = text.chars().count() as u64;
    characters.div_ceil(CHARS_PER_TOKEN)
}

/// The client of the tests: it answers without a key and without a network.
///
/// The client returns the anchor of the task as the answer of the model, so that the
/// candidate passes the local guard of the miner and the harness runs the whole path of a
/// task. The answers of the client are the same for every call, so the tests of the harness
/// are deterministic.
#[derive(Debug)]
pub struct FakeModelClient {
    /// The provider the client names.
    provider: String,
    /// The model the client names.
    model: String,
    /// The answer of the client.
    answer: String,
    /// The ledger of the tokens of the calls.
    ledger: Arc<TokenLedger>,
}

impl FakeModelClient {
    /// Build the client of one answer.
    #[must_use]
    pub fn new(
        provider: impl Into<String>,
        model: impl Into<String>,
        answer: impl Into<String>,
    ) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            answer: answer.into(),
            ledger: Arc::new(TokenLedger::default()),
        }
    }

    /// The client of the tests that answers with the anchor of the task.
    #[must_use]
    pub fn of_anchor(anchor: &str) -> Self {
        let answer = json!({"rewritten_sql": anchor, "new_indexes": []}).to_string();
        Self::new("fake", "fake-model", answer)
    }
}

#[async_trait]
impl ModelClient for FakeModelClient {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn complete(
        &self,
        prompt: &LlmPrompt,
        max_tokens: u32,
    ) -> Result<Completion, ModelError> {
        let prompt_tokens = estimate_tokens(&prompt.system) + estimate_tokens(&prompt.user);
        let answer_tokens = estimate_tokens(&self.answer).min(u64::from(max_tokens));
        self.ledger.spend(prompt_tokens, answer_tokens);
        Ok(Completion {
            text: self.answer.clone(),
            prompt_tokens,
            answer_tokens,
        })
    }

    fn ledger(&self) -> Arc<TokenLedger> {
        Arc::clone(&self.ledger)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use tera_miner::llm::LlmPrompt;

    use super::{
        Completion, FakeModelClient, HttpModelClient, ModelClient, ModelError, TokenLedger,
        completion_of, estimate_tokens,
    };

    #[test]
    fn the_empirical_ledger_keeps_the_tokens_of_the_calls() {
        let ledger = TokenLedger::default();
        ledger.spend(100, 40);
        ledger.spend(60, 20);
        let snapshot = ledger.snapshot();
        assert_eq!(snapshot.prompt_tokens, 160, "the prompts are counted");
        assert_eq!(snapshot.answer_tokens, 60, "the answers are counted");
        assert_eq!(snapshot.tokens(), 220, "the tokens are counted together");
        assert_eq!(snapshot.calls, 2, "the calls are counted");
    }

    #[test]
    fn the_empirical_ledger_reports_the_spend_since_a_snapshot() {
        let ledger = TokenLedger::default();
        ledger.spend(10, 5);
        let before = ledger.snapshot();
        ledger.spend(7, 3);
        let spent = ledger.since(before);
        assert_eq!(
            spent.tokens(),
            10,
            "the spend since the snapshot is the difference"
        );
        assert_eq!(spent.calls, 1, "the calls since the snapshot are counted");
    }

    #[test]
    fn the_empirical_estimate_of_the_tokens_is_four_characters_each() {
        assert_eq!(estimate_tokens(""), 0, "an empty text costs no token");
        assert_eq!(estimate_tokens("abcd"), 1, "four characters cost one token");
        assert_eq!(
            estimate_tokens("abcde"),
            2,
            "five characters cost two tokens"
        );
    }

    #[tokio::test]
    async fn the_empirical_fake_client_answers_without_a_key() {
        let client = FakeModelClient::of_anchor("SELECT 1");
        let prompt = LlmPrompt {
            system: "the rules".to_string(),
            user: "the task".to_string(),
        };
        let answer = client
            .complete(&prompt, 1_000)
            .await
            .expect("the fake answers");
        assert!(
            answer.text.contains("SELECT 1"),
            "the answer holds the anchor"
        );
        assert!(
            answer.prompt_tokens + answer.answer_tokens > 0,
            "the answer costs tokens"
        );
        assert_eq!(
            client.ledger().snapshot().calls,
            1,
            "the ledger knows the call"
        );
    }

    #[tokio::test]
    async fn the_empirical_fake_client_never_answers_more_than_the_cap() {
        let client = FakeModelClient::new("fake", "fake-model", "a".repeat(4_000));
        let prompt = LlmPrompt {
            system: "the rules".to_string(),
            user: "the task".to_string(),
        };
        let answer = client
            .complete(&prompt, 10)
            .await
            .expect("the fake answers");
        assert!(
            answer.answer_tokens <= 10,
            "the answer stays inside the cap of the call"
        );
    }

    #[test]
    fn the_empirical_http_client_never_shows_the_key() {
        let client = HttpModelClient::new(
            "https://example.invalid/v1/chat/completions",
            "gemini",
            "gemini-2.5-flash",
            "secret-key",
        )
        .expect("the client builds");
        let text = format!("{client:?}");
        assert!(
            !text.contains("secret-key"),
            "the debug output never carries the key"
        );
        assert!(text.contains("<redacted>"), "the key is redacted");
    }

    #[test]
    fn the_empirical_error_of_the_model_carries_the_reason() {
        let error = ModelError::Unreachable("the endpoint answered with 429".to_string());
        assert!(
            error.to_string().contains("429"),
            "the error names the answer of the endpoint"
        );
    }

    #[test]
    fn the_empirical_completion_counts_the_tokens_of_the_call() {
        let completion = Completion {
            text: "answer".to_string(),
            prompt_tokens: 10,
            answer_tokens: 5,
        };
        assert_eq!(
            completion.prompt_tokens + completion.answer_tokens,
            15,
            "the tokens are counted together"
        );
    }

    #[test]
    fn the_empirical_completion_reads_the_usage_of_the_dialect() {
        let prompt = LlmPrompt {
            system: "rules".to_string(),
            user: "question".to_string(),
        };
        let body: Value = serde_json::from_str(
            r#"{"choices":[{"message":{"content":"answer"}}],
                "usage":{"prompt_tokens":11,"completion_tokens":7,"total_tokens":18}}"#,
        )
        .expect("the body is JSON");
        let completion = completion_of(&body, &prompt);
        assert_eq!(completion.prompt_tokens, 11, "the prompt is counted");
        assert_eq!(
            completion.answer_tokens, 7,
            "the answer is counted with the usage of the dialect"
        );
    }
}
