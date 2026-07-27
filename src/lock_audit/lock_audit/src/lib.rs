//! Gate 19 lock audit: the pure decision core for the parallelism invariant.

/// How a lock is keyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKeyClass {
    /// The lock names a single module, so disjoint modules never contend.
    ModuleKeyed,
    /// The lock guards a single pointer swap, held only across the swap.
    PointerKeyed,
    /// One lock covers the whole workspace, serializing every writer.
    Global,
}

/// The facts the harness has gathered about a single lock acquisition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockFacts {
    pub name: String,
    pub key_class: LockKeyClass,
    pub holds_compilation: bool,
    pub holds_hashing: bool,
    pub holds_verification: bool,
}

/// The gate 19 verdict for a single lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockVerdict {
    pub compliant: bool,
    pub reasons: Vec<String>,
}

/// Decide whether a single lock satisfies gate 19, and why not if it doesn't.
pub fn audit_lock(facts: &LockFacts) -> LockVerdict {
    let mut reasons = Vec::new();

    if facts.key_class == LockKeyClass::Global {
        reasons.push("global_key".to_string());
    }
    if facts.holds_compilation {
        reasons.push("compilation".to_string());
    }
    if facts.holds_hashing {
        reasons.push("hashing".to_string());
    }
    if facts.holds_verification {
        reasons.push("verification".to_string());
    }

    LockVerdict {
        compliant: reasons.is_empty(),
        reasons,
    }
}

/// A tally of the known violations across a set of locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LockAuditTally {
    pub global_keyed: usize,
    pub holds_compilation: usize,
    pub holds_hashing: usize,
    pub holds_verification: usize,
    pub compliant: usize,
}

/// Tally the known violations across a slice of lock facts.
pub fn audit_tally(locks: &[LockFacts]) -> LockAuditTally {
    let mut tally = LockAuditTally::default();

    for facts in locks {
        if facts.key_class == LockKeyClass::Global {
            tally.global_keyed += 1;
        }
        if facts.holds_compilation {
            tally.holds_compilation += 1;
        }
        if facts.holds_hashing {
            tally.holds_hashing += 1;
        }
        if facts.holds_verification {
            tally.holds_verification += 1;
        }
        if audit_lock(facts).compliant {
            tally.compliant += 1;
        }
    }

    tally
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(
        name: &str,
        key_class: LockKeyClass,
        holds_compilation: bool,
        holds_hashing: bool,
        holds_verification: bool,
    ) -> LockFacts {
        LockFacts {
            name: name.to_string(),
            key_class,
            holds_compilation,
            holds_hashing,
            holds_verification,
        }
    }

    #[test]
    fn pointer_keyed_clean_lock_is_compliant() {
        let verdict = audit_lock(&facts("head_lock", LockKeyClass::PointerKeyed, false, false, false));
        assert!(verdict.compliant);
        assert!(verdict.reasons.is_empty());
    }

    #[test]
    fn module_keyed_clean_lock_is_compliant() {
        let verdict = audit_lock(&facts("module_lock", LockKeyClass::ModuleKeyed, false, false, false));
        assert!(verdict.compliant);
        assert!(verdict.reasons.is_empty());
    }

    #[test]
    fn global_lock_with_all_forbidden_work_reports_all_reasons_in_order() {
        let verdict = audit_lock(&facts("gen_lock", LockKeyClass::Global, true, true, true));
        assert!(!verdict.compliant);
        assert_eq!(
            verdict.reasons,
            vec!["global_key", "compilation", "hashing", "verification"]
        );
    }

    #[test]
    fn global_lock_with_no_forbidden_work_reports_only_global_key() {
        let verdict = audit_lock(&facts("janitor_lock", LockKeyClass::Global, false, false, false));
        assert!(!verdict.compliant);
        assert_eq!(verdict.reasons, vec!["global_key"]);
    }

    #[test]
    fn pointer_keyed_lock_that_hashes_reports_only_hashing() {
        let verdict = audit_lock(&facts("head_lock", LockKeyClass::PointerKeyed, false, true, false));
        assert!(!verdict.compliant);
        assert_eq!(verdict.reasons, vec!["hashing"]);
    }

    #[test]
    fn module_keyed_lock_that_verifies_reports_only_verification() {
        let verdict = audit_lock(&facts("module_lock", LockKeyClass::ModuleKeyed, false, false, true));
        assert!(!verdict.compliant);
        assert_eq!(verdict.reasons, vec!["verification"]);
    }

    #[test]
    fn reason_order_is_fixed_regardless_of_which_axes_apply() {
        let verdict = audit_lock(&facts("x", LockKeyClass::Global, false, true, true));
        assert_eq!(verdict.reasons, vec!["global_key", "hashing", "verification"]);

        let verdict = audit_lock(&facts("y", LockKeyClass::Global, true, false, true));
        assert_eq!(verdict.reasons, vec!["global_key", "compilation", "verification"]);
    }

    fn store_coordination_locks() -> Vec<LockFacts> {
        vec![
            facts("gen_lock", LockKeyClass::Global, true, true, true),
            facts("install_lock", LockKeyClass::Global, false, true, false),
            facts("janitor_lock", LockKeyClass::Global, false, false, true),
            facts("head_lock", LockKeyClass::PointerKeyed, false, false, false),
        ]
    }

    #[test]
    fn tally_over_empty_slice_is_all_zero() {
        let tally = audit_tally(&[]);
        assert_eq!(tally, LockAuditTally::default());
    }

    #[test]
    fn tally_matches_frozen_store_coordination_inventory() {
        let locks = store_coordination_locks();
        let tally = audit_tally(&locks);

        assert_eq!(tally.global_keyed, 3);
        assert_eq!(tally.holds_compilation, 1);
        assert_eq!(tally.holds_hashing, 2);
        assert_eq!(tally.holds_verification, 2);
        assert_eq!(tally.compliant, 1);
    }

    #[test]
    fn each_lock_in_store_inventory_verdicts_as_expected() {
        let locks = store_coordination_locks();

        let gen_verdict = audit_lock(&locks[0]);
        assert!(!gen_verdict.compliant);
        assert_eq!(
            gen_verdict.reasons,
            vec!["global_key", "compilation", "hashing", "verification"]
        );

        let install_verdict = audit_lock(&locks[1]);
        assert!(!install_verdict.compliant);
        assert_eq!(install_verdict.reasons, vec!["global_key", "hashing"]);

        let janitor_verdict = audit_lock(&locks[2]);
        assert!(!janitor_verdict.compliant);
        assert_eq!(janitor_verdict.reasons, vec!["global_key", "verification"]);

        let head_verdict = audit_lock(&locks[3]);
        assert!(head_verdict.compliant);
        assert!(head_verdict.reasons.is_empty());
    }
}
