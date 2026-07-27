//! Outcome codes, exit-code mapping, and the crate error type.
//!
//! Every failure the compiler can report is one of the outcomes named by the
//! deterministic-compiler contract. Four are concurrency outcomes that a caller
//! may retry after regenerating; seven are terminal and must never be retried
//! unchanged.

use serde_json::{json, Value};

/// The complete outcome vocabulary of the compiler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutcomeCode {
    Success,
    // Concurrency outcomes, in decision-table order.
    StaleInput,
    BaseOutputChanged,
    WriteConflict,
    LockContended,
    // Terminal outcomes, in contract order.
    InvalidCandidate,
    InvalidReceipt,
    MappingIntegrity,
    ResourceLimit,
    UnsupportedVersion,
    StoreIntegrity,
    IoError,
}

/// The stable machine-readable slug for an outcome.
pub fn outcome_slug(code: OutcomeCode) -> &'static str {
    match code {
        OutcomeCode::Success => "success",
        OutcomeCode::StaleInput => "stale-input",
        OutcomeCode::BaseOutputChanged => "base-output-changed",
        OutcomeCode::WriteConflict => "write-conflict",
        OutcomeCode::LockContended => "lock-contended",
        OutcomeCode::InvalidCandidate => "invalid-candidate",
        OutcomeCode::InvalidReceipt => "invalid-receipt",
        OutcomeCode::MappingIntegrity => "mapping-integrity",
        OutcomeCode::ResourceLimit => "resource-limit",
        OutcomeCode::UnsupportedVersion => "unsupported-version",
        OutcomeCode::StoreIntegrity => "store-integrity",
        OutcomeCode::IoError => "io-error",
    }
}

/// Process exit code for an outcome: 0 success, 10..=13 concurrency, 20..=26 terminal.
pub fn outcome_exit_code(code: OutcomeCode) -> i32 {
    match code {
        OutcomeCode::Success => 0,
        OutcomeCode::StaleInput => 10,
        OutcomeCode::BaseOutputChanged => 11,
        OutcomeCode::WriteConflict => 12,
        OutcomeCode::LockContended => 13,
        OutcomeCode::InvalidCandidate => 20,
        OutcomeCode::InvalidReceipt => 21,
        OutcomeCode::MappingIntegrity => 22,
        OutcomeCode::ResourceLimit => 23,
        OutcomeCode::UnsupportedVersion => 24,
        OutcomeCode::StoreIntegrity => 25,
        OutcomeCode::IoError => 26,
    }
}

/// True when the outcome may be retried after the caller regenerates its inputs.
pub fn outcome_is_retryable(code: OutcomeCode) -> bool {
    matches!(
        code,
        OutcomeCode::StaleInput
            | OutcomeCode::BaseOutputChanged
            | OutcomeCode::WriteConflict
            | OutcomeCode::LockContended
    )
}

/// A failure carrying the outcome it maps to and a human-readable detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilerError {
    pub code: OutcomeCode,
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, CompilerError>;

/// Build a [`CompilerError`].
pub fn error(code: OutcomeCode, detail: impl Into<String>) -> CompilerError {
    CompilerError {
        code,
        detail: detail.into(),
    }
}

/// Wrap a filesystem failure as an `io-error` outcome, naming the path.
pub fn io_error(context: &str, path: &std::path::Path, err: &std::io::Error) -> CompilerError {
    error(
        OutcomeCode::IoError,
        format!("{context}: {}: {err}", path.display()),
    )
}

/// The canonical JSON body shared by every failing outcome payload.
pub fn error_payload(err: &CompilerError, blobs_published: bool, provenance_published: bool) -> Value {
    json!({
        "blobsPublished": blobs_published,
        "contractVersion": crate::CONTRACT_VERSION,
        "detail": err.detail,
        "outcome": outcome_slug(err.code),
        "retryable": outcome_is_retryable(err.code),
        "provenancePublished": provenance_published,
    })
}
