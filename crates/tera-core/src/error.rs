//! Error codes of the HTTP surface and the outcomes of an evaluation
//! (Dokumentasi.md section 5.5).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Whether the client may repeat a request that failed with a code (section 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retryability {
    /// The request must not be repeated.
    No,
    /// The request may be repeated.
    Yes,
    /// The specification leaves it open; the envelope still needs a boolean.
    Maybe,
}

impl Retryability {
    /// The value the `retryable` field of the envelope carries (section 5.1).
    #[must_use]
    pub fn as_bool(self) -> bool {
        !matches!(self, Self::No)
    }
}

/// The code of an HTTP failure, as the miner returns it (section 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The body is not parsable JSON.
    BadRequest,
    /// The `X-Bittensor` headers are missing or invalid.
    AuthMalformed,
    /// The request was signed for another hotkey.
    AuthWrongReceiver,
    /// The nonce is outside the 10 s past and 2 s future window.
    AuthStale,
    /// The hotkey and nonce were already accepted.
    AuthReplayed,
    /// The signature, the scheme, or the sender is wrong.
    AuthBadSignature,
    /// The caller is not a validator with a permit and enough stake.
    CallerNotPermitted,
    /// The body is larger than 256 KiB.
    PayloadTooLarge,
    /// The media type is not `application/json`.
    UnsupportedMediaType,
    /// The body does not match the schema.
    SchemaInvalid,
    /// The body carries a schema version the miner does not accept.
    SchemaVersionUnsupported,
    /// The caller sent too many requests.
    RateLimited,
    /// The miner failed.
    Internal,
    /// The miner is at its concurrency limit.
    Busy,
    /// The sidecar of the miner is down; authentication cannot run.
    SidecarUnavailable,
}

impl ErrorCode {
    /// Every code, in the order of the table in section 5.5.
    pub const ALL: [Self; 15] = [
        Self::BadRequest,
        Self::AuthMalformed,
        Self::AuthWrongReceiver,
        Self::AuthStale,
        Self::AuthReplayed,
        Self::AuthBadSignature,
        Self::CallerNotPermitted,
        Self::PayloadTooLarge,
        Self::UnsupportedMediaType,
        Self::SchemaInvalid,
        Self::SchemaVersionUnsupported,
        Self::RateLimited,
        Self::Internal,
        Self::Busy,
        Self::SidecarUnavailable,
    ];

    /// The name of the code as it appears on the wire (section 5.5).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BadRequest => "BAD_REQUEST",
            Self::AuthMalformed => "AUTH_MALFORMED",
            Self::AuthWrongReceiver => "AUTH_WRONG_RECEIVER",
            Self::AuthStale => "AUTH_STALE",
            Self::AuthReplayed => "AUTH_REPLAYED",
            Self::AuthBadSignature => "AUTH_BAD_SIGNATURE",
            Self::CallerNotPermitted => "CALLER_NOT_PERMITTED",
            Self::PayloadTooLarge => "PAYLOAD_TOO_LARGE",
            Self::UnsupportedMediaType => "UNSUPPORTED_MEDIA_TYPE",
            Self::SchemaInvalid => "SCHEMA_INVALID",
            Self::SchemaVersionUnsupported => "SCHEMA_VERSION_UNSUPPORTED",
            Self::RateLimited => "RATE_LIMITED",
            Self::Internal => "INTERNAL",
            Self::Busy => "BUSY",
            Self::SidecarUnavailable => "SIDECAR_UNAVAILABLE",
        }
    }

    /// The HTTP status the code is returned with (section 5.5).
    #[must_use]
    pub fn http_status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::AuthMalformed
            | Self::AuthWrongReceiver
            | Self::AuthStale
            | Self::AuthReplayed
            | Self::AuthBadSignature => 401,
            Self::CallerNotPermitted => 403,
            Self::PayloadTooLarge => 413,
            Self::UnsupportedMediaType => 415,
            Self::SchemaInvalid | Self::SchemaVersionUnsupported => 422,
            Self::RateLimited => 429,
            Self::Internal => 500,
            Self::Busy | Self::SidecarUnavailable => 503,
        }
    }

    /// Whether the client may repeat the request (section 5.5).
    #[must_use]
    pub fn retryability(self) -> Retryability {
        match self {
            Self::AuthStale | Self::RateLimited | Self::Busy | Self::SidecarUnavailable => {
                Retryability::Yes
            }
            Self::Internal => Retryability::Maybe,
            _ => Retryability::No,
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The outcome of an evaluation, stored in the round record as `reject_reason` (section 5.5).
///
/// `None` means the answer was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RejectReason {
    /// The miner did not answer.
    MinerUnreachable,
    /// The miner did not answer in time.
    MinerTimeout,
    /// The miner answered with an HTTP failure.
    MinerHttpError,
    /// The answer does not match the schema or the round.
    ResponseInvalid,
    /// The statement does not parse.
    SqlParseError,
    /// The statement uses something the guard does not allow.
    SqlNotAllowed,
    /// The statement calls a function the guard does not allow.
    SqlForbiddenFunction,
    /// The statement holds more than one statement.
    SqlMultiStatement,
    /// The statement is too large.
    SqlTooLarge,
    /// The placeholders do not match the parameter specs.
    ParamSignatureMismatch,
    /// The index uses a method or a shape the guard does not allow.
    IndexNotAllowed,
    /// The answer carries more indexes than the limit allows.
    IndexLimitExceeded,
    /// The index did not build.
    IndexBuildFailed,
    /// The index is larger than the schema it belongs to.
    IndexSizeHardCap,
    /// The answer does not return the same rows as the anchor.
    ResultMismatch,
    /// The statement ran out of time.
    ExecTimeout,
    /// The statement failed.
    ExecError,
    /// The statement fails the maintainability gate.
    MaintainabilityFail,
    /// The measurement did not repeat within the tolerance.
    UnstableMeasurement,
    /// The infrastructure failed; the candidate is not scored this round.
    SandboxFailure,
    /// The answer is no better than the anchor; the round keeps `G=1` and `I=0`.
    NoImprovement,
}

impl RejectReason {
    /// Every reason, in the order of the table in section 5.5.
    pub const ALL: [Self; 21] = [
        Self::MinerUnreachable,
        Self::MinerTimeout,
        Self::MinerHttpError,
        Self::ResponseInvalid,
        Self::SqlParseError,
        Self::SqlNotAllowed,
        Self::SqlForbiddenFunction,
        Self::SqlMultiStatement,
        Self::SqlTooLarge,
        Self::ParamSignatureMismatch,
        Self::IndexNotAllowed,
        Self::IndexLimitExceeded,
        Self::IndexBuildFailed,
        Self::IndexSizeHardCap,
        Self::ResultMismatch,
        Self::ExecTimeout,
        Self::ExecError,
        Self::MaintainabilityFail,
        Self::UnstableMeasurement,
        Self::SandboxFailure,
        Self::NoImprovement,
    ];

    /// The name of the reason as it appears on the wire (section 5.5).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MinerUnreachable => "MINER_UNREACHABLE",
            Self::MinerTimeout => "MINER_TIMEOUT",
            Self::MinerHttpError => "MINER_HTTP_ERROR",
            Self::ResponseInvalid => "RESPONSE_INVALID",
            Self::SqlParseError => "SQL_PARSE_ERROR",
            Self::SqlNotAllowed => "SQL_NOT_ALLOWED",
            Self::SqlForbiddenFunction => "SQL_FORBIDDEN_FUNCTION",
            Self::SqlMultiStatement => "SQL_MULTI_STATEMENT",
            Self::SqlTooLarge => "SQL_TOO_LARGE",
            Self::ParamSignatureMismatch => "PARAM_SIGNATURE_MISMATCH",
            Self::IndexNotAllowed => "INDEX_NOT_ALLOWED",
            Self::IndexLimitExceeded => "INDEX_LIMIT_EXCEEDED",
            Self::IndexBuildFailed => "INDEX_BUILD_FAILED",
            Self::IndexSizeHardCap => "INDEX_SIZE_HARD_CAP",
            Self::ResultMismatch => "RESULT_MISMATCH",
            Self::ExecTimeout => "EXEC_TIMEOUT",
            Self::ExecError => "EXEC_ERROR",
            Self::MaintainabilityFail => "MAINTAINABILITY_FAIL",
            Self::UnstableMeasurement => "UNSTABLE_MEASUREMENT",
            Self::SandboxFailure => "SANDBOX_FAILURE",
            Self::NoImprovement => "NO_IMPROVEMENT",
        }
    }

    /// Whether the reason sets the gate of the entry to zero (section 5.5).
    ///
    /// Only `SANDBOX_FAILURE` and `NO_IMPROVEMENT` keep the gate at one.
    #[must_use]
    pub fn sets_gate_zero(self) -> bool {
        !matches!(self, Self::SandboxFailure | Self::NoImprovement)
    }
}

impl std::fmt::Display for RejectReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
