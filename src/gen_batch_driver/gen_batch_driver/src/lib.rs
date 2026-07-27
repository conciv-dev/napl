//! Batch gen wave driver: the sweep orchestrator over the pure planner.
//!
//! Turns one no-argument `napl gen` into a whole-changeset sweep by planning
//! with `gen_batch_core`, running each wave through an injected per-module
//! runner, halting only the dependents of a module that did not land, and
//! reporting one verdict per module. No filesystem, no clock, no randomness.

use gen_batch_core::{BatchError, ModuleInput};

/// The terminal state a delegated per-module gen reports back to the driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleOutcome {
    /// The gen ran and landed a commit that advanced the module to a new state.
    Generated,
    /// The gen ran and found nothing to change; the module stays clean.
    NoOp,
    /// The gen ran and did not land; the module's state did not advance.
    Failed,
    /// The gen was killed mid-flight and the store recorded an interrupted
    /// event; the module must be retried on a later sweep.
    Interrupted,
}

/// Returns true when the outcome leaves no state its dependents can build on,
/// which is exactly `Failed` and `Interrupted`.
pub fn is_blocking(outcome: ModuleOutcome) -> bool {
    match outcome {
        ModuleOutcome::Failed | ModuleOutcome::Interrupted => true,
        ModuleOutcome::Generated | ModuleOutcome::NoOp => false,
    }
}

/// The verdict a module earned in the sweep report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleVerdict {
    /// The runner reported `Generated`.
    Generated,
    /// The runner reported `NoOp`.
    NoOp,
    /// The runner reported `Failed`.
    Failed,
    /// The runner reported `Interrupted`.
    Interrupted,
    /// The planner halted the module, so it never ran.
    Halted,
}

/// One module's place in the report: its name and the verdict it earned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleReport {
    pub module: String,
    pub verdict: ModuleVerdict,
}

/// The whole sweep report: the plan's waves in order, each carrying its
/// modules in the plan's within-wave order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchReport {
    pub waves: Vec<Vec<ModuleReport>>,
}

/// The per-module facts the binding shell gathers from the store for one
/// candidate module of a sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleFacts {
    pub name: String,
    /// The content hash of the module's current prompt blob on disk.
    pub prompt_blob: String,
    /// The prompt-blob hash recorded at HEAD, or `None` when the module has
    /// never been generated.
    pub head_prompt_blob: Option<String>,
    /// True when the module's machine-layer derivation is recorded and
    /// non-empty at HEAD.
    pub mapl_present: bool,
    /// True when the module's intermediate-representation derivation is
    /// recorded and non-empty at HEAD.
    pub ir_present: bool,
}

/// Plans the sweep with `gen_batch_core`, runs it wave by wave through the
/// injected per-module runner, and returns the full report, or propagates the
/// planner's dependency cycle without running any module.
pub fn drive_batch(
    modules: &[ModuleInput],
    run: &dyn Fn(&str) -> ModuleOutcome,
) -> Result<BatchReport, BatchError> {
    let plan = gen_batch_core::plan_batch(modules)?;
    let mut blocking: Vec<String> = Vec::new();
    let mut waves: Vec<Vec<ModuleReport>> = Vec::new();
    for wave in &plan.waves {
        let mut reports: Vec<ModuleReport> = Vec::new();
        for module in wave {
            let halted = gen_batch_core::halted_modules(modules, &blocking);
            if halted.iter().any(|name| name == module) {
                reports.push(ModuleReport {
                    module: module.clone(),
                    verdict: ModuleVerdict::Halted,
                });
                continue;
            }
            let outcome = run(module);
            if is_blocking(outcome) {
                blocking.push(module.clone());
            }
            reports.push(ModuleReport {
                module: module.clone(),
                verdict: verdict_of(outcome),
            });
        }
        waves.push(reports);
    }
    Ok(BatchReport { waves })
}

/// Renders the whole report losslessly: each wave its `module=verdict` pairs
/// joined by a comma, the waves joined by a vertical bar, an empty report the
/// empty string.
pub fn render_report(report: &BatchReport) -> String {
    report
        .waves
        .iter()
        .map(|wave| {
            wave.iter()
                .map(|entry| format!("{}={}", entry.module, verdict_word(entry.verdict)))
                .collect::<Vec<String>>()
                .join(",")
        })
        .collect::<Vec<String>>()
        .join("|")
}

/// Formats the sweep summary line, preserving the flat gen loop's line byte
/// for byte when no module failed, was interrupted, or was halted.
pub fn format_batch_summary(report: &BatchReport) -> String {
    let generated = count_verdict(report, ModuleVerdict::Generated);
    let skipped = count_verdict(report, ModuleVerdict::NoOp);
    let failed = count_verdict(report, ModuleVerdict::Failed);
    let interrupted = count_verdict(report, ModuleVerdict::Interrupted);
    let halted = count_verdict(report, ModuleVerdict::Halted);
    if failed == 0 && interrupted == 0 && halted == 0 {
        return format!("generated {generated}, skipped {skipped}");
    }
    format!(
        "generated {generated}, skipped {skipped}, failed {failed}, interrupted {interrupted}, halted {halted}"
    )
}

/// Formats the preserved per-module up-to-date line, with four spaces after
/// `skip`.
pub fn format_skip_line(module: &str, target: &str) -> String {
    format!("skip    {module} ({target}) up to date")
}

/// Returns the names of the modules whose prompt blob differs from the prompt
/// blob recorded at HEAD, sorted ascending.
pub fn resolve_stale(facts: &[ModuleFacts]) -> Vec<String> {
    let mut names: Vec<String> = facts
        .iter()
        .filter(|fact| is_stale(fact))
        .map(|fact| fact.name.clone())
        .collect();
    names.sort();
    names
}

/// Returns the names of the code-clean modules missing a machine-layer or an
/// intermediate-representation derivation, sorted ascending.
pub fn resolve_refill(facts: &[ModuleFacts]) -> Vec<String> {
    let mut names: Vec<String> = facts
        .iter()
        .filter(|fact| !is_stale(fact) && (!fact.mapl_present || !fact.ir_present))
        .map(|fact| fact.name.clone())
        .collect();
    names.sort();
    names
}

fn is_stale(fact: &ModuleFacts) -> bool {
    match &fact.head_prompt_blob {
        None => true,
        Some(head) => head != &fact.prompt_blob,
    }
}

fn verdict_of(outcome: ModuleOutcome) -> ModuleVerdict {
    match outcome {
        ModuleOutcome::Generated => ModuleVerdict::Generated,
        ModuleOutcome::NoOp => ModuleVerdict::NoOp,
        ModuleOutcome::Failed => ModuleVerdict::Failed,
        ModuleOutcome::Interrupted => ModuleVerdict::Interrupted,
    }
}

fn verdict_word(verdict: ModuleVerdict) -> &'static str {
    match verdict {
        ModuleVerdict::Generated => "generated",
        ModuleVerdict::NoOp => "noop",
        ModuleVerdict::Failed => "failed",
        ModuleVerdict::Interrupted => "interrupted",
        ModuleVerdict::Halted => "halted",
    }
}

fn count_verdict(report: &BatchReport, verdict: ModuleVerdict) -> usize {
    report
        .waves
        .iter()
        .flatten()
        .filter(|entry| entry.verdict == verdict)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn input(name: &str, deps: &[&str], writes: &[&str], stale: bool) -> ModuleInput {
        ModuleInput {
            name: name.to_string(),
            deps: deps.iter().map(|d| d.to_string()).collect(),
            writes: writes.iter().map(|w| w.to_string()).collect(),
            stale,
        }
    }

    fn facts(
        name: &str,
        prompt_blob: &str,
        head_prompt_blob: Option<&str>,
        mapl_present: bool,
        ir_present: bool,
    ) -> ModuleFacts {
        ModuleFacts {
            name: name.to_string(),
            prompt_blob: prompt_blob.to_string(),
            head_prompt_blob: head_prompt_blob.map(|h| h.to_string()),
            mapl_present,
            ir_present,
        }
    }

    fn drive(
        modules: &[ModuleInput],
        outcomes: &[(&str, ModuleOutcome)],
    ) -> (Result<BatchReport, BatchError>, String) {
        let trace: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let result = drive_batch(modules, &|module: &str| {
            trace.borrow_mut().push(module.to_string());
            match outcomes.iter().find(|(name, _)| *name == module) {
                Some((_, outcome)) => *outcome,
                None => panic!("runner asked for unlisted module {module}"),
            }
        });
        let rendered = trace.borrow().join(",");
        (result, rendered)
    }

    fn d_independent() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["a/lib.rs"], true),
            input("b", &[], &["b/lib.rs"], true),
            input("c", &[], &["c/lib.rs"], true),
        ]
    }

    fn d_linear() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["a/lib.rs"], true),
            input("b", &["a"], &["b/lib.rs"], true),
            input("c", &["b"], &["c/lib.rs"], true),
        ]
    }

    fn d_diamond() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["a/lib.rs"], true),
            input("b", &["a"], &["b/lib.rs"], true),
            input("c", &["a"], &["c/lib.rs"], true),
            input("d", &["b", "c"], &["d/lib.rs"], true),
        ]
    }

    fn d_halt() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["a/lib.rs"], true),
            input("b", &["a"], &["b/lib.rs"], true),
            input("c", &["a"], &["c/lib.rs"], true),
            input("d", &[], &["d/lib.rs"], true),
        ]
    }

    fn d_twochain() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["a/lib.rs"], true),
            input("b", &["a"], &["b/lib.rs"], true),
            input("c", &[], &["c/lib.rs"], true),
            input("d", &["c"], &["d/lib.rs"], true),
        ]
    }

    fn d_grouped_dep() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["grp/lib.rs"], true),
            input("b", &[], &["grp/lib.rs"], true),
            input("c", &["a"], &["c/lib.rs"], true),
        ]
    }

    fn d_none() -> Vec<ModuleInput> {
        vec![
            input("a", &[], &["a/lib.rs"], false),
            input("b", &[], &["b/lib.rs"], false),
            input("c", &[], &["c/lib.rs"], false),
        ]
    }

    fn d_cycle() -> Vec<ModuleInput> {
        vec![
            input("a", &["b"], &["a/lib.rs"], true),
            input("b", &["a"], &["b/lib.rs"], true),
        ]
    }

    fn f_fresh() -> Vec<ModuleFacts> {
        vec![
            facts("a", "blob-a", None, false, false),
            facts("b", "blob-b", None, false, false),
            facts("c", "blob-c", None, false, false),
        ]
    }

    fn f_resume() -> Vec<ModuleFacts> {
        vec![
            facts("a", "blob-a", Some("blob-a"), true, true),
            facts("b", "blob-b", Some("blob-b-old"), true, true),
            facts("c", "blob-c", Some("blob-c-old"), true, true),
        ]
    }

    fn f_clean_complete() -> Vec<ModuleFacts> {
        vec![
            facts("a", "blob-a", Some("blob-a"), true, true),
            facts("b", "blob-b", Some("blob-b"), true, true),
        ]
    }

    fn f_refill_mapl() -> Vec<ModuleFacts> {
        vec![
            facts("a", "blob-a", Some("blob-a"), false, true),
            facts("b", "blob-b", Some("blob-b"), false, true),
        ]
    }

    fn f_refill_ir() -> Vec<ModuleFacts> {
        vec![
            facts("a", "blob-a", Some("blob-a"), true, true),
            facts("b", "blob-b", Some("blob-b"), true, false),
        ]
    }

    fn f_stale_no_refill() -> Vec<ModuleFacts> {
        vec![facts("a", "blob-a", Some("blob-a-old"), false, false)]
    }

    #[test]
    fn generated_is_not_blocking() {
        assert!(!is_blocking(ModuleOutcome::Generated));
    }

    #[test]
    fn noop_is_not_blocking() {
        assert!(!is_blocking(ModuleOutcome::NoOp));
    }

    #[test]
    fn failed_is_blocking() {
        assert!(is_blocking(ModuleOutcome::Failed));
    }

    #[test]
    fn interrupted_is_blocking() {
        assert!(is_blocking(ModuleOutcome::Interrupted));
    }

    #[test]
    fn report_all_generating_diamond() {
        let (result, _) = drive(
            &d_diamond(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::Generated),
                ("c", ModuleOutcome::Generated),
                ("d", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=generated|b=generated,c=generated|d=generated"
        );
    }

    #[test]
    fn report_all_noop_single_wave() {
        let (result, _) = drive(
            &d_independent(),
            &[
                ("a", ModuleOutcome::NoOp),
                ("b", ModuleOutcome::NoOp),
                ("c", ModuleOutcome::NoOp),
            ],
        );
        assert_eq!(render_report(&result.unwrap()), "a=noop,b=noop,c=noop");
    }

    #[test]
    fn report_mixed_gen_and_noop_single_wave() {
        let (result, _) = drive(
            &d_independent(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::NoOp),
                ("c", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=generated,b=noop,c=generated"
        );
    }

    #[test]
    fn report_isolated_failure() {
        let (result, _) = drive(
            &d_halt(),
            &[
                ("a", ModuleOutcome::Failed),
                ("d", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=failed,d=generated|b=halted,c=halted"
        );
    }

    #[test]
    fn report_first_module_chain_failure() {
        let (result, _) = drive(&d_linear(), &[("a", ModuleOutcome::Failed)]);
        assert_eq!(render_report(&result.unwrap()), "a=failed|b=halted|c=halted");
    }

    #[test]
    fn report_mid_chain_failure() {
        let (result, _) = drive(
            &d_linear(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::Failed),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=generated|b=failed|c=halted"
        );
    }

    #[test]
    fn report_two_chain_double_failure() {
        let (result, _) = drive(
            &d_twochain(),
            &[("a", ModuleOutcome::Failed), ("c", ModuleOutcome::Failed)],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=failed,c=failed|b=halted,d=halted"
        );
    }

    #[test]
    fn report_interrupted_first_module() {
        let (result, _) = drive(&d_linear(), &[("a", ModuleOutcome::Interrupted)]);
        assert_eq!(
            render_report(&result.unwrap()),
            "a=interrupted|b=halted|c=halted"
        );
    }

    #[test]
    fn report_interrupted_middle_module() {
        let (result, _) = drive(
            &d_diamond(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::Interrupted),
                ("c", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=generated|b=interrupted,c=generated|d=halted"
        );
    }

    #[test]
    fn report_noop_first_module() {
        let (result, _) = drive(
            &d_linear(),
            &[
                ("a", ModuleOutcome::NoOp),
                ("b", ModuleOutcome::Generated),
                ("c", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=noop|b=generated|c=generated"
        );
    }

    #[test]
    fn report_domain_serialized_sibling() {
        let (result, _) = drive(
            &d_grouped_dep(),
            &[
                ("a", ModuleOutcome::Failed),
                ("b", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(
            render_report(&result.unwrap()),
            "a=failed|b=generated,c=halted"
        );
    }

    #[test]
    fn report_empty_sweep() {
        let (result, _) = drive(&d_none(), &[]);
        assert_eq!(render_report(&result.unwrap()), "");
    }

    #[test]
    fn trace_isolated_failure() {
        let (_, trace) = drive(
            &d_halt(),
            &[
                ("a", ModuleOutcome::Failed),
                ("d", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(trace, "a,d");
    }

    #[test]
    fn trace_first_module_chain_failure() {
        let (_, trace) = drive(&d_linear(), &[("a", ModuleOutcome::Failed)]);
        assert_eq!(trace, "a");
    }

    #[test]
    fn trace_mid_chain_failure() {
        let (_, trace) = drive(
            &d_linear(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::Failed),
            ],
        );
        assert_eq!(trace, "a,b");
    }

    #[test]
    fn trace_two_chain_double_failure() {
        let (_, trace) = drive(
            &d_twochain(),
            &[("a", ModuleOutcome::Failed), ("c", ModuleOutcome::Failed)],
        );
        assert_eq!(trace, "a,c");
    }

    #[test]
    fn trace_interrupted_first_module() {
        let (_, trace) = drive(&d_linear(), &[("a", ModuleOutcome::Interrupted)]);
        assert_eq!(trace, "a");
    }

    #[test]
    fn trace_interrupted_middle_module() {
        let (_, trace) = drive(
            &d_diamond(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::Interrupted),
                ("c", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(trace, "a,b,c");
    }

    #[test]
    fn trace_domain_serialized_sibling() {
        let (_, trace) = drive(
            &d_grouped_dep(),
            &[
                ("a", ModuleOutcome::Failed),
                ("b", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(trace, "a,b");
    }

    #[test]
    fn trace_all_generating_diamond() {
        let (_, trace) = drive(
            &d_diamond(),
            &[
                ("a", ModuleOutcome::Generated),
                ("b", ModuleOutcome::Generated),
                ("c", ModuleOutcome::Generated),
                ("d", ModuleOutcome::Generated),
            ],
        );
        assert_eq!(trace, "a,b,c,d");
    }

    #[test]
    fn cycle_aborts_before_any_run() {
        let (result, trace) = drive(&d_cycle(), &[]);
        let members = match result {
            Err(BatchError::DependencyCycle(members)) => members.join(","),
            other => panic!("expected a dependency cycle, got {other:?}"),
        };
        assert_eq!(members, "a,b");
        assert_eq!(trace, "");
    }

    #[test]
    fn fresh_set_is_all_stale_and_no_refill() {
        let fixture = f_fresh();
        assert_eq!(resolve_stale(&fixture).join(","), "a,b,c");
        assert_eq!(resolve_refill(&fixture).join(","), "");
    }

    #[test]
    fn fresh_set_projects_no_refill() {
        assert_eq!(resolve_refill(&f_fresh()).join(","), "");
    }

    #[test]
    fn resumed_sweep_drops_the_committed_module() {
        let fixture = f_resume();
        assert_eq!(resolve_stale(&fixture).join(","), "b,c");
        assert_eq!(resolve_refill(&fixture).join(","), "");
    }

    #[test]
    fn clean_and_complete_snapshot_is_a_no_op_sweep() {
        let fixture = f_clean_complete();
        assert_eq!(resolve_stale(&fixture).join(","), "");
        assert_eq!(resolve_refill(&fixture).join(","), "");
    }

    #[test]
    fn empty_machine_layer_refills_both_modules() {
        let fixture = f_refill_mapl();
        assert_eq!(resolve_stale(&fixture).join(","), "");
        assert_eq!(resolve_refill(&fixture).join(","), "a,b");
    }

    #[test]
    fn absent_intermediate_refills_one_module() {
        let fixture = f_refill_ir();
        assert_eq!(resolve_stale(&fixture).join(","), "");
        assert_eq!(resolve_refill(&fixture).join(","), "b");
    }

    #[test]
    fn code_stale_module_is_never_a_refill() {
        let fixture = f_stale_no_refill();
        assert_eq!(resolve_stale(&fixture).join(","), "a");
        assert_eq!(resolve_refill(&fixture).join(","), "");
    }

    #[test]
    fn clean_sweep_summary_is_preserved() {
        let report = BatchReport {
            waves: vec![vec![
                ModuleReport {
                    module: "a".to_string(),
                    verdict: ModuleVerdict::Generated,
                },
                ModuleReport {
                    module: "b".to_string(),
                    verdict: ModuleVerdict::NoOp,
                },
                ModuleReport {
                    module: "c".to_string(),
                    verdict: ModuleVerdict::Generated,
                },
            ]],
        };
        assert_eq!(format_batch_summary(&report), "generated 2, skipped 1");
    }

    #[test]
    fn up_to_date_skip_line_is_preserved() {
        assert_eq!(
            format_skip_line("greeting", "rust"),
            "skip    greeting (rust) up to date"
        );
    }
}
