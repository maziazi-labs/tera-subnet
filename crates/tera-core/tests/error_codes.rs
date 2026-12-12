//! Error codes and evaluation outcomes (Dokumentasi.md section 5.5).

use tera_core::error::{ErrorCode, RejectReason, Retryability};

#[test]
fn every_http_code_has_its_status_and_retry_rule() {
    let all = [
        (ErrorCode::BadRequest, 400, Retryability::No),
        (ErrorCode::AuthMalformed, 401, Retryability::No),
        (ErrorCode::AuthWrongReceiver, 401, Retryability::No),
        (ErrorCode::AuthStale, 401, Retryability::Yes),
        (ErrorCode::AuthReplayed, 401, Retryability::No),
        (ErrorCode::AuthBadSignature, 401, Retryability::No),
        (ErrorCode::CallerNotPermitted, 403, Retryability::No),
        (ErrorCode::PayloadTooLarge, 413, Retryability::No),
        (ErrorCode::UnsupportedMediaType, 415, Retryability::No),
        (ErrorCode::SchemaInvalid, 422, Retryability::No),
        (ErrorCode::SchemaVersionUnsupported, 422, Retryability::No),
        (ErrorCode::RateLimited, 429, Retryability::Yes),
        (ErrorCode::Internal, 500, Retryability::Maybe),
        (ErrorCode::Busy, 503, Retryability::Yes),
        (ErrorCode::SidecarUnavailable, 503, Retryability::Yes),
    ];
    for (code, status, retryability) in all {
        assert_eq!(code.http_status(), status, "status of {code:?}");
        assert_eq!(code.retryability(), retryability, "retry rule of {code:?}");
    }
}

#[test]
fn the_code_names_are_the_documented_ones() {
    let all = [
        (ErrorCode::BadRequest, "BAD_REQUEST"),
        (ErrorCode::AuthMalformed, "AUTH_MALFORMED"),
        (ErrorCode::AuthWrongReceiver, "AUTH_WRONG_RECEIVER"),
        (ErrorCode::AuthStale, "AUTH_STALE"),
        (ErrorCode::AuthReplayed, "AUTH_REPLAYED"),
        (ErrorCode::AuthBadSignature, "AUTH_BAD_SIGNATURE"),
        (ErrorCode::CallerNotPermitted, "CALLER_NOT_PERMITTED"),
        (ErrorCode::PayloadTooLarge, "PAYLOAD_TOO_LARGE"),
        (ErrorCode::UnsupportedMediaType, "UNSUPPORTED_MEDIA_TYPE"),
        (ErrorCode::SchemaInvalid, "SCHEMA_INVALID"),
        (
            ErrorCode::SchemaVersionUnsupported,
            "SCHEMA_VERSION_UNSUPPORTED",
        ),
        (ErrorCode::RateLimited, "RATE_LIMITED"),
        (ErrorCode::Internal, "INTERNAL"),
        (ErrorCode::Busy, "BUSY"),
        (ErrorCode::SidecarUnavailable, "SIDECAR_UNAVAILABLE"),
    ];
    for (code, name) in all {
        assert_eq!(code.as_str(), name);
        assert_eq!(
            serde_json::to_value(code).expect("serialise"),
            serde_json::Value::String(name.to_string())
        );
    }
}

#[test]
fn the_reject_reasons_are_the_documented_ones() {
    let all = [
        (RejectReason::MinerUnreachable, "MINER_UNREACHABLE"),
        (RejectReason::MinerTimeout, "MINER_TIMEOUT"),
        (RejectReason::MinerHttpError, "MINER_HTTP_ERROR"),
        (RejectReason::ResponseInvalid, "RESPONSE_INVALID"),
        (RejectReason::SqlParseError, "SQL_PARSE_ERROR"),
        (RejectReason::SqlNotAllowed, "SQL_NOT_ALLOWED"),
        (RejectReason::SqlForbiddenFunction, "SQL_FORBIDDEN_FUNCTION"),
        (RejectReason::SqlMultiStatement, "SQL_MULTI_STATEMENT"),
        (RejectReason::SqlTooLarge, "SQL_TOO_LARGE"),
        (
            RejectReason::ParamSignatureMismatch,
            "PARAM_SIGNATURE_MISMATCH",
        ),
        (RejectReason::IndexNotAllowed, "INDEX_NOT_ALLOWED"),
        (RejectReason::IndexLimitExceeded, "INDEX_LIMIT_EXCEEDED"),
        (RejectReason::IndexBuildFailed, "INDEX_BUILD_FAILED"),
        (RejectReason::IndexSizeHardCap, "INDEX_SIZE_HARD_CAP"),
        (RejectReason::ResultMismatch, "RESULT_MISMATCH"),
        (RejectReason::ExecTimeout, "EXEC_TIMEOUT"),
        (RejectReason::ExecError, "EXEC_ERROR"),
        (RejectReason::MaintainabilityFail, "MAINTAINABILITY_FAIL"),
        (RejectReason::UnstableMeasurement, "UNSTABLE_MEASUREMENT"),
        (RejectReason::SandboxFailure, "SANDBOX_FAILURE"),
        (RejectReason::NoImprovement, "NO_IMPROVEMENT"),
    ];
    for (reason, name) in all {
        assert_eq!(reason.as_str(), name);
        assert_eq!(
            serde_json::to_value(reason).expect("serialise"),
            serde_json::Value::String(name.to_string())
        );
    }
}

#[test]
fn only_the_infrastructure_and_the_no_improvement_case_keep_a_score() {
    assert!(!RejectReason::SandboxFailure.sets_gate_zero());
    assert!(!RejectReason::NoImprovement.sets_gate_zero());
    for reason in [
        RejectReason::MinerUnreachable,
        RejectReason::MinerTimeout,
        RejectReason::MinerHttpError,
        RejectReason::ResponseInvalid,
        RejectReason::SqlParseError,
        RejectReason::SqlNotAllowed,
        RejectReason::SqlForbiddenFunction,
        RejectReason::SqlMultiStatement,
        RejectReason::SqlTooLarge,
        RejectReason::ParamSignatureMismatch,
        RejectReason::IndexNotAllowed,
        RejectReason::IndexLimitExceeded,
        RejectReason::IndexBuildFailed,
        RejectReason::IndexSizeHardCap,
        RejectReason::ResultMismatch,
        RejectReason::ExecTimeout,
        RejectReason::ExecError,
        RejectReason::MaintainabilityFail,
        RejectReason::UnstableMeasurement,
    ] {
        assert!(reason.sets_gate_zero(), "{reason:?} sets the gate to zero");
    }
}

#[test]
fn a_retry_rule_maps_to_the_envelope_flag() {
    assert!(!Retryability::No.as_bool());
    assert!(Retryability::Yes.as_bool());
    assert!(Retryability::Maybe.as_bool());
}
