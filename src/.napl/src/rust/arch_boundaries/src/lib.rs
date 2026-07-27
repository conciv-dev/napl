//! Architectural boundary audit: the hard invariant, decided over module facts.
//!
//! Pure decision core of the S0 architectural freeze. It enforces two boundaries:
//!
//! 1. No provider execution, provider launch, model selection, or completion client
//!    lives in a semantic module. Provider and model strings recorded as data are not
//!    covered: the decision runs over behavioral facts only.
//! 2. No process execution lives in any module outside the sanctioned temporary legacy
//!    gen path, whose modules carry the exempt mark.
//!
//! No filesystem, no process spawning, no clock, no randomness, no dependency on any
//! other project module. Fact gathering happens in the hand-written audit harness that
//! calls this core over the facts it has already extracted.

use std::fmt;

/// Behavioral facts the harness extracts about a single module.
///
/// The four behavioral flags describe what the module's code *does*, never what data
/// it stores: a module holding a provider or model name in a field sets none of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModuleFacts {
    /// Short identifying name of the module.
    pub name: String,
    /// Whether the module belongs to the semantic core.
    pub semantic: bool,
    /// Whether the module is exempt as part of the sanctioned legacy gen path.
    pub exempt: bool,
    /// Whether the module executes a process.
    pub executes_process: bool,
    /// Whether the module launches a provider.
    pub launches_provider: bool,
    /// Whether the module selects a model to run.
    pub selects_model: bool,
    /// Whether the module uses a completion client or parses completions.
    pub uses_completion_client: bool,
}

/// The kinds of boundary a module can cross.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViolationKind {
    /// The module executes a process.
    ProcessExecution,
    /// The module launches a provider.
    ProviderLaunch,
    /// The module selects a model to run.
    ModelSelection,
    /// The module uses a completion client or parses completions.
    CompletionClient,
}

impl ViolationKind {
    /// The short lowercase token this kind is reported as.
    pub fn as_str(self) -> &'static str {
        match self {
            ViolationKind::ProcessExecution => "process_execution",
            ViolationKind::ProviderLaunch => "provider_launch",
            ViolationKind::ModelSelection => "model_selection",
            ViolationKind::CompletionClient => "completion_client",
        }
    }
}

impl fmt::Display for ViolationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One crossed boundary, naming the offending module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Name of the module that crosses the boundary.
    pub module: String,
    /// Which boundary it crosses.
    pub kind: ViolationKind,
}

/// Decide the boundary violations across a whole set of modules.
///
/// Violations follow the input module order; within one module they are emitted in the
/// fixed order `process_execution`, `provider_launch`, `model_selection`,
/// `completion_client`. A module marked exempt produces no violation of any kind.
pub fn find_violations(modules: &[ModuleFacts]) -> Vec<Violation> {
    let mut violations = Vec::new();

    for module in modules {
        if module.exempt {
            continue;
        }

        // Process execution is forbidden everywhere outside the legacy gen path.
        if module.executes_process {
            violations.push(Violation {
                module: module.name.clone(),
                kind: ViolationKind::ProcessExecution,
            });
        }

        // The remaining three rules are scoped to the semantic core: a non-semantic glue
        // module outside the exemption may legitimately resolve or parse.
        if module.semantic {
            let semantic_rules = [
                (module.launches_provider, ViolationKind::ProviderLaunch),
                (module.selects_model, ViolationKind::ModelSelection),
                (module.uses_completion_client, ViolationKind::CompletionClient),
            ];
            for (crossed, kind) in semantic_rules {
                if crossed {
                    violations.push(Violation {
                        module: module.name.clone(),
                        kind,
                    });
                }
            }
        }
    }

    violations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn semantic(name: &str) -> ModuleFacts {
        ModuleFacts {
            name: name.to_string(),
            semantic: true,
            ..ModuleFacts::default()
        }
    }

    fn plain(name: &str) -> ModuleFacts {
        ModuleFacts {
            name: name.to_string(),
            ..ModuleFacts::default()
        }
    }

    fn all_flags(name: &str) -> ModuleFacts {
        ModuleFacts {
            name: name.to_string(),
            semantic: false,
            exempt: false,
            executes_process: true,
            launches_provider: true,
            selects_model: true,
            uses_completion_client: true,
        }
    }

    fn kinds(violations: &[Violation]) -> Vec<ViolationKind> {
        violations.iter().map(|v| v.kind).collect()
    }

    fn pairs(violations: &[Violation]) -> Vec<(&str, &str)> {
        violations
            .iter()
            .map(|v| (v.module.as_str(), v.kind.as_str()))
            .collect()
    }

    #[test]
    fn empty_input_yields_no_violations() {
        assert!(find_violations(&[]).is_empty());
    }

    #[test]
    fn clean_semantic_module_yields_no_violations() {
        assert!(find_violations(&[semantic("store")]).is_empty());
    }

    #[test]
    fn clean_non_semantic_module_yields_no_violations() {
        assert!(find_violations(&[plain("text_diff")]).is_empty());
    }

    #[test]
    fn semantic_provider_launch_is_a_violation() {
        let m = ModuleFacts {
            launches_provider: true,
            ..semantic("attribution")
        };
        assert_eq!(
            find_violations(&[m]),
            vec![Violation {
                module: "attribution".to_string(),
                kind: ViolationKind::ProviderLaunch,
            }]
        );
    }

    #[test]
    fn semantic_model_selection_is_a_violation() {
        let m = ModuleFacts {
            selects_model: true,
            ..semantic("blame")
        };
        assert_eq!(kinds(&find_violations(&[m])), vec![ViolationKind::ModelSelection]);
    }

    #[test]
    fn semantic_completion_client_is_a_violation() {
        let m = ModuleFacts {
            uses_completion_client: true,
            ..semantic("drift")
        };
        assert_eq!(
            kinds(&find_violations(&[m])),
            vec![ViolationKind::CompletionClient]
        );
    }

    #[test]
    fn semantic_process_execution_is_a_violation() {
        let m = ModuleFacts {
            executes_process: true,
            ..semantic("store")
        };
        assert_eq!(
            kinds(&find_violations(&[m])),
            vec![ViolationKind::ProcessExecution]
        );
    }

    #[test]
    fn semantic_module_crossing_everything_reports_in_fixed_order() {
        let m = ModuleFacts {
            semantic: true,
            ..all_flags("store")
        };
        assert_eq!(
            kinds(&find_violations(&[m])),
            vec![
                ViolationKind::ProcessExecution,
                ViolationKind::ProviderLaunch,
                ViolationKind::ModelSelection,
                ViolationKind::CompletionClient,
            ]
        );
    }

    #[test]
    fn semantic_module_with_two_boundaries_keeps_fixed_order() {
        let m = ModuleFacts {
            uses_completion_client: true,
            launches_provider: true,
            ..semantic("blame")
        };
        assert_eq!(
            kinds(&find_violations(&[m])),
            vec![ViolationKind::ProviderLaunch, ViolationKind::CompletionClient]
        );
    }

    #[test]
    fn exempt_module_with_every_flag_yields_no_violations() {
        let exempt_semantic = ModuleFacts {
            semantic: true,
            exempt: true,
            ..all_flags("cmd_gen_io")
        };
        let exempt_plain = ModuleFacts {
            exempt: true,
            ..all_flags("process_run")
        };
        assert!(find_violations(&[exempt_semantic, exempt_plain]).is_empty());
    }

    #[test]
    fn non_semantic_process_execution_is_a_violation() {
        let m = ModuleFacts {
            executes_process: true,
            ..plain("healing_io")
        };
        assert_eq!(
            pairs(&find_violations(&[m])),
            vec![("healing_io", "process_execution")]
        );
    }

    #[test]
    fn non_semantic_model_selection_and_completions_are_not_violations() {
        let m = ModuleFacts {
            selects_model: true,
            uses_completion_client: true,
            ..plain("parse_output")
        };
        assert!(find_violations(&[m]).is_empty());
    }

    #[test]
    fn non_semantic_provider_launch_is_not_a_violation() {
        let m = ModuleFacts {
            launches_provider: true,
            ..plain("gen_batch_driver")
        };
        assert!(find_violations(&[m]).is_empty());
    }

    #[test]
    fn violations_follow_input_module_order() {
        let modules = vec![
            ModuleFacts {
                selects_model: true,
                ..semantic("drift")
            },
            ModuleFacts {
                exempt: true,
                ..all_flags("process_run")
            },
            ModuleFacts {
                executes_process: true,
                launches_provider: true,
                ..semantic("store")
            },
            plain("text_diff"),
            ModuleFacts {
                executes_process: true,
                selects_model: true,
                ..plain("healing_io")
            },
        ];

        assert_eq!(
            pairs(&find_violations(&modules)),
            vec![
                ("drift", "model_selection"),
                ("store", "process_execution"),
                ("store", "provider_launch"),
                ("healing_io", "process_execution"),
            ]
        );
    }

    #[test]
    fn kind_tokens_are_short_lowercase_strings() {
        assert_eq!(ViolationKind::ProcessExecution.to_string(), "process_execution");
        assert_eq!(ViolationKind::ProviderLaunch.to_string(), "provider_launch");
        assert_eq!(ViolationKind::ModelSelection.to_string(), "model_selection");
        assert_eq!(ViolationKind::CompletionClient.to_string(), "completion_client");
    }
}
