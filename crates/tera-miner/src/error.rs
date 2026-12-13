//! The error envelope of the HTTP surface (Dokumentasi.md sections 5.1 and 5.5).
//!
//! Every answer that is not a 2xx carries the envelope of section 5.1:
//! `{"error": {"code", "message", "request_id", "retryable", "details"}}`.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value};
use tera_core::error::ErrorCode;
use tera_core::wire::{ErrorBody, ErrorEnvelope};

/// A failure of the HTTP surface of the miner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// The code of the failure.
    code: ErrorCode,
    /// What happened, in words.
    message: String,
    /// The details of the failure, empty when there are none.
    details: Map<String, Value>,
    /// The identifier of the request the envelope carries.
    request_id: Option<String>,
    /// How long the client has to wait, for the codes that carry a `Retry-After`.
    retry_after: Option<u64>,
}

impl ApiError {
    /// A failure with a code and a message.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: Map::new(),
            request_id: None,
            retry_after: None,
        }
    }

    /// The body is not parsable JSON.
    #[must_use]
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadRequest, message)
    }

    /// The signature check failed.
    #[must_use]
    pub fn auth(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::new(code, message)
    }

    /// The caller is not a validator with a permit and enough stake.
    #[must_use]
    pub fn caller_not_permitted() -> Self {
        Self::new(
            ErrorCode::CallerNotPermitted,
            "the caller has no validator permit or not enough stake",
        )
    }

    /// The body is larger than the cap.
    #[must_use]
    pub fn payload_too_large(limit: usize) -> Self {
        Self::new(
            ErrorCode::PayloadTooLarge,
            format!("the body is larger than {limit} bytes"),
        )
    }

    /// The media type is not `application/json`.
    #[must_use]
    pub fn unsupported_media_type(media_type: &str) -> Self {
        Self::new(
            ErrorCode::UnsupportedMediaType,
            format!("the media type {media_type} is not application/json"),
        )
    }

    /// The request does not match the schema.
    #[must_use]
    pub fn schema_invalid(errors: Vec<String>) -> Self {
        let mut details = Map::new();
        details.insert(
            "errors".to_string(),
            Value::Array(errors.into_iter().map(Value::String).collect()),
        );
        Self {
            code: ErrorCode::SchemaInvalid,
            message: "the request does not match the schema".to_string(),
            details,
            request_id: None,
            retry_after: None,
        }
    }

    /// The request carries a schema version the miner does not accept.
    #[must_use]
    pub fn schema_version_unsupported(version: &str) -> Self {
        Self::new(
            ErrorCode::SchemaVersionUnsupported,
            format!("the schema version {version} is not accepted"),
        )
    }

    /// The caller sent too many requests.
    #[must_use]
    pub fn rate_limited(retry_after: u64) -> Self {
        Self {
            code: ErrorCode::RateLimited,
            message: "the caller sent too many requests".to_string(),
            details: Map::new(),
            request_id: None,
            retry_after: Some(retry_after),
        }
    }

    /// The miner failed.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// The miner is at its concurrency limit.
    #[must_use]
    pub fn busy() -> Self {
        Self::new(ErrorCode::Busy, "the miner is at its concurrency limit")
    }

    /// The sidecar of the miner is down.
    #[must_use]
    pub fn sidecar_unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::SidecarUnavailable, message)
    }

    /// The identifier of the request the envelope carries.
    #[must_use]
    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    /// The code of the failure.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// The envelope of the failure.
    #[must_use]
    pub fn envelope(&self) -> ErrorEnvelope {
        ErrorEnvelope {
            error: ErrorBody {
                code: self.code,
                message: self.message.clone(),
                request_id: self.request_id.clone().unwrap_or_default(),
                retryable: self.code.retryability().as_bool(),
                details: self.details.clone(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.code.http_status())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, Json(self.envelope())).into_response();
        if let Some(seconds) = self.retry_after
            && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}
