//! Outcome codes, exit-code mapping, and the crate error type.
//!
//! Every failure the compiler can report is one of the outcomes named by the
//! deterministic-compiler contract. Four are concurrency outcomes a caller may
//! retry after regenerating; ten are terminal and must never be retried
//! unchanged. The last three joined the closed table with the capture verbs
//! under contract 4 and continue the pinned exit-code order; none of them reuses
//! `mapping-integrity`, because a refused edit is not a broken mapping.

use serde_json::{json, Value};

/// The complete outcome vocabulary of the compiler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutcomeCode {
    Success,
    /// The invocation did not match the command's declared grammar: an unknown
    /// command, an unknown flag, a missing required flag or positional, a
    /// malformed flag value. It is a grammar failure rather than a compilation
    /// outcome, so it records nothing and carries the pinned code 2.
    Usage,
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
    /// A capture verb's `--old-string` matched nowhere, matched more than once
    /// without `--replace-all`, or equalled `--new-string`.
    EditMismatch,
    /// A capture verb's `--ref` named a line or a path the post-edit bytes and
    /// the owning module's placement cannot carry.
    ReferenceUnresolvable,
    /// A capture verb's result would not parse as the prompt it replaces.
    PromptInvalid,
}

/// The stable machine-readable slug for an outcome.
pub fn outcome_slug(code: OutcomeCode) -> &'static str {
    match code {
        OutcomeCode::Success => "success",
        OutcomeCode::Usage => "usage",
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
        OutcomeCode::EditMismatch => "edit-mismatch",
        OutcomeCode::ReferenceUnresolvable => "reference-unresolvable",
        OutcomeCode::PromptInvalid => "prompt-invalid",
    }
}

/// Process exit code: 0 success, 2 usage, 10..=13 concurrency, 20..=29 terminal.
///
/// Exit 2 is pinned binary-wide for every usage error, so a caller can tell
/// "you spelled the invocation wrong" from "the compiler refused the work"
/// without reading a payload.
pub fn outcome_exit_code(code: OutcomeCode) -> i32 {
    match code {
        OutcomeCode::Success => 0,
        OutcomeCode::Usage => 2,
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
        OutcomeCode::EditMismatch => 27,
        OutcomeCode::ReferenceUnresolvable => 28,
        OutcomeCode::PromptInvalid => 29,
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

/// A failure carrying the outcome it maps to, a human-readable detail, and the
/// structured facts a caller needs to act on it.
///
/// `data` exists because some refusals are lists rather than sentences: an
/// attribution transport that cannot carry three claims has to name those three
/// and the bound each was checked against, and folding that into prose would make
/// a machine reader parse English. Its keys merge into the outcome payload
/// alongside the shared ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilerError {
    pub code: OutcomeCode,
    pub detail: String,
    pub data: Option<Value>,
}

pub type Result<T> = std::result::Result<T, CompilerError>;

/// Build a [`CompilerError`].
pub fn error(code: OutcomeCode, detail: impl Into<String>) -> CompilerError {
    CompilerError {
        code,
        detail: detail.into(),
        data: None,
    }
}

/// Build a [`CompilerError`] that also carries structured facts.
pub fn error_with(code: OutcomeCode, detail: impl Into<String>, data: Value) -> CompilerError {
    CompilerError {
        code,
        detail: detail.into(),
        data: Some(data),
    }
}

/// The canonical JSON body shared by every failing outcome payload.
///
/// A structured detail merges in, and never over: a shared key always wins, so no
/// refusal can restate its own outcome or publication facts.
pub fn error_payload(
    err: &CompilerError,
    blobs_published: bool,
    provenance_published: bool,
) -> Value {
    let mut payload = serde_json::Map::new();
    if let Some(Value::Object(extra)) = &err.data {
        for (key, value) in extra {
            payload.insert(key.clone(), value.clone());
        }
    }
    for (key, value) in [
        ("blobsPublished", json!(blobs_published)),
        (
            "contractVersion",
            json!(crate::version::CONTRACT_VERSION),
        ),
        ("detail", json!(err.detail)),
        ("outcome", json!(outcome_slug(err.code))),
        ("provenancePublished", json!(provenance_published)),
        ("retryable", json!(outcome_is_retryable(err.code))),
        ("semanticStatePublished", json!(false)),
    ] {
        payload.insert(key.to_string(), value);
    }
    Value::Object(payload)
}
