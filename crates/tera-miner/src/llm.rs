//! The client of the model (Dokumentasi.md section 6.8).
//!
//! The miner talks to an OpenAI-compatible endpoint: the free tier of Gemini and the free tier
//! of Groq both speak that dialect, and neither of them needs a local model on a 1 GB VM.
//! The trait keeps the loop of the strategy testable without a network, the way the `Sidecar`
//! trait keeps the miner testable without Python.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use thiserror::Error;

/// The time one call to the model may take.
const REQUEST_TIMEOUT_S: u64 = 120;

/// The prompt of one call to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmPrompt {
    /// The rules of the task and the profile of the strategy.
    pub system: String,
    /// The schema, the anchor, and the plan of the round.
    pub user: String,
}

/// The failure of a call to the model.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LlmError {
    /// The endpoint answered with a body the dialect does not describe.
    #[error("the model answered with something the dialect does not describe: {0}")]
    Protocol(String),
    /// The endpoint is not reachable, or it refused the request.
    #[error("the model is not reachable: {0}")]
    Unreachable(String),
}

/// A way to ask a model for an answer.
#[async_trait]
pub trait LlmClient: Send + Sync {
    /// Ask the model and return the text of its answer.
    ///
    /// # Errors
    ///
    /// Returns [`LlmError`] when the model is not reachable or answers with something the
    /// dialect does not describe.
    async fn complete(&self, prompt: &LlmPrompt) -> Result<String, LlmError>;
}

/// The client of one OpenAI-compatible endpoint.
#[derive(Clone)]
pub struct HttpLlmClient {
    /// The HTTP client of the calls.
    client: reqwest::Client,
    /// The URL of the endpoint.
    url: String,
    /// The model the endpoint serves.
    model: String,
    /// The key of the endpoint.
    api_key: String,
    /// The most tokens one answer may carry.
    max_tokens: u32,
}

impl fmt::Debug for HttpLlmClient {
    /// The debug output never carries the key of the endpoint.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpLlmClient")
            .field("client", &self.client)
            .field("url", &self.url)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .field("max_tokens", &self.max_tokens)
            .finish()
    }
}

impl HttpLlmClient {
    /// Build the client of one endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`LlmError::Unreachable`] when the HTTP client cannot be built.
    pub fn new(
        url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
        max_tokens: u32,
    ) -> Result<Self, LlmError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_S))
            .build()
            .map_err(|error| LlmError::Unreachable(error.to_string()))?;
        Ok(Self {
            client,
            url: url.into(),
            model: model.into(),
            api_key: api_key.into(),
            max_tokens,
        })
    }

    /// The body of the call, as the dialect describes it.
    fn body(&self, prompt: &LlmPrompt) -> Value {
        json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": prompt.system},
                {"role": "user", "content": prompt.user},
            ],
            "max_tokens": self.max_tokens,
        })
    }
}

#[async_trait]
impl LlmClient for HttpLlmClient {
    async fn complete(&self, prompt: &LlmPrompt) -> Result<String, LlmError> {
        let answer = self
            .client
            .post(&self.url)
            .header("authorization", format!("Bearer {}", self.api_key))
            .header("content-type", "application/json")
            .json(&self.body(prompt))
            .send()
            .await
            .map_err(|error| LlmError::Unreachable(error.to_string()))?;
        let status = answer.status();
        let text = answer
            .text()
            .await
            .map_err(|error| LlmError::Unreachable(error.to_string()))?;
        if !status.is_success() {
            return Err(LlmError::Unreachable(format!(
                "the endpoint answered with {status}"
            )));
        }
        let body: Value =
            serde_json::from_str(&text).map_err(|error| LlmError::Protocol(error.to_string()))?;
        content_of(&body)
    }
}

/// The text of the first choice of an answer.
fn content_of(body: &Value) -> Result<String, LlmError> {
    body.get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| LlmError::Protocol("the answer holds no content".to_string()))
}
