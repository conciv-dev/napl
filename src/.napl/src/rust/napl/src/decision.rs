//! The commit decision table, as a pure function.
//!
//! Judged per arriving transition against the current head. The order is the
//! contract's order and it matters: a stale input is reported as a stale input
//! even when the base output also moved, so a caller is told the earliest reason
//! its work no longer applies rather than the most dramatic one.

use std::collections::BTreeSet;

use crate::error::{error, CompilerError, OutcomeCode};

/// What the arriving transition claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arriving {
    pub input_key: String,
    pub base_state_key: String,
    pub base_snapshot: Option<String>,
    /// The only conflict-bearing part of the footprint.
    pub write_set: BTreeSet<String>,
}

/// What the store says right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub snapshot: Option<String>,
    /// The arriving module's `inputKey` recomputed at the current head.
    pub input_key: String,
    /// The arriving module's committed state key at the current head.
    pub base_state_key: String,
    /// The union of write sets committed between the arriving transition's base
    /// and the current head.
    pub intervening_write_set: BTreeSet<String>,
}

/// The verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Identities reproduce and the head has not moved.
    Install,
    /// The head moved, identities still reproduce, footprints are disjoint.
    Rebase,
    /// A direct dependency's surface, the source, or the placement moved.
    StaleInput { expected: String, found: String },
    /// The module's own committed output moved underneath the candidate.
    BaseOutputChanged { expected: String, found: String },
    /// Another accepted transition already claimed part of this write set.
    WriteConflict { overlap: Vec<String> },
}

/// Apply the decision table.
pub fn decide(arriving: &Arriving, head: &Head) -> Decision {
    if head.input_key != arriving.input_key {
        return Decision::StaleInput {
            expected: arriving.input_key.clone(),
            found: head.input_key.clone(),
        };
    }
    if head.base_state_key != arriving.base_state_key {
        return Decision::BaseOutputChanged {
            expected: arriving.base_state_key.clone(),
            found: head.base_state_key.clone(),
        };
    }
    let moved = head.snapshot.as_deref() != arriving.base_snapshot.as_deref();
    if moved {
        let overlap: Vec<String> = arriving
            .write_set
            .intersection(&head.intervening_write_set)
            .cloned()
            .collect();
        if !overlap.is_empty() {
            return Decision::WriteConflict { overlap };
        }
        return Decision::Rebase;
    }
    Decision::Install
}

/// True when the decision accepts the transition.
pub fn is_accepted(decision: &Decision) -> bool {
    matches!(decision, Decision::Install | Decision::Rebase)
}

/// The outcome a rejecting decision maps to, or `None` when it accepts.
pub fn rejection(decision: &Decision) -> Option<CompilerError> {
    match decision {
        Decision::Install | Decision::Rebase => None,
        Decision::StaleInput { expected, found } => Some(error(
            OutcomeCode::StaleInput,
            format!("inputKey moved from {expected} to {found} since the receipt was generated"),
        )),
        Decision::BaseOutputChanged { expected, found } => Some(error(
            OutcomeCode::BaseOutputChanged,
            format!("baseStateKey moved from {expected} to {found}"),
        )),
        Decision::WriteConflict { overlap } => Some(error(
            OutcomeCode::WriteConflict,
            format!("semantic write sets overlap on {overlap:?}"),
        )),
    }
}

/// True when two operations conflict under P2: their semantic write sets
/// overlap, or one's accepted write changes a content identity the other read.
pub fn conflicts(
    write_set_a: &BTreeSet<String>,
    read_set_a: &BTreeSet<String>,
    write_set_b: &BTreeSet<String>,
    changed_identities_b: &BTreeSet<String>,
) -> bool {
    write_set_a.intersection(write_set_b).next().is_some()
        || read_set_a.intersection(changed_identities_b).next().is_some()
}
