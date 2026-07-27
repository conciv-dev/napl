//! `napl gen <target>`: resolve the backend/engine and clock seams, then hand off
//! to the NAPL-generated `cmd_gen_io` crate that owns the whole orchestration (the
//! agent loop, test gate, lock, store transaction, and IR + attribution + machine-layer
//! derivation). This shell resolves the agent engine over the lock's schema config,
//! builds the agent-run and LLM-completion closures the generated shell injects, and
//! maps its error string to `CliError`. The unit corpus below rides along as the
//! regression net for the pure decision crates the generated shell composes.

use std::path::Path;

use crate::clock;
use crate::error::{CliError, CliResult};
use crate::process::{
    engine_id, is_alive, llm_complete, require_claude, require_engine, resolve_engine,
    run_coding_agent_capturing, this_host,
};
use crate::state::read_lock;
use paths_core::resolve_paths;

/// Arguments for the gen command.
pub struct GenArgs<'a> {
    /// The target language.
    pub target: &'a str,
    /// Regenerate even when the prompt is up to date.
    pub force: bool,
    /// Force a from-scratch (non-incremental) generation.
    pub full: bool,
    /// Scope to a single module.
    pub module: Option<&'a str>,
    pub model: Option<&'a str>,
}

/// Run gen: resolve the backend and agent engine, build the agent and LLM seams,
/// and delegate to the generated orchestration crate.
pub fn run(root: &Path, args: &GenArgs) -> CliResult<i32> {
    let paths = resolve_paths(root);
    let lock = read_lock(&paths.lock_path)?;
    if matches!(lock.backend, napl_core::schemas::Backend::AnthropicApi) {
        return Err(CliError::new(
            "the anthropic-api backend is not yet supported in the Rust CLI — use the TS CLI or set backend to \"claude-cli\" in .napl/lock.json.",
        ));
    }
    require_claude()?;
    let model = lock.model.clone();
    let check_model = schemas_lock::resolve_check_model(&lock);
    let engine = resolve_engine(&napl_core::schemas::resolve_agent_config(&lock));
    require_engine(&engine)?;
    let engine_name = engine_id(&engine);
    let host = this_host();
    let batch_id = format!("cli-{}-{}", std::process::id(), clock::now());

    let run_agent = |task: &str, cwd: &Path, model: &str, tools: &[String]| {
        run_coding_agent_capturing(&engine, task, cwd, model, tools)
            .map(|(run, usage)| (run.output, usage))
            .map_err(|error| error.0)
    };
    let complete = |system: &str, user: &str| {
        llm_complete(&check_model, system, user).map_err(|error| error.0)
    };

    cmd_gen_io::run(
        root,
        args.target,
        args.force,
        args.full,
        args.module,
        &batch_id,
        engine_name,
        args.model,
        &model,
        &host,
        &run_agent,
        &complete,
        &clock::now,
        &is_alive,
    )
    .map_err(CliError::new)
}

#[cfg(test)]
mod tests {
    use gen_attribution_check::assert_attribution_sane;
    use gen_classify::{first_meaningful_line, is_source_file, split_body_lines};
    use gen_mode::{can_incremental, full_mode_message, incremental_mode_message, FullModeReason};
    use gen_prompt_diff::compute_prompt_diff;
    use napl_core::incremental::diff_body_lines;
    use napl_core::schemas::{Attribution, AttributionEntry, LineRange};

    fn entry(file: &str) -> AttributionEntry {
        AttributionEntry {
            prompt_lines: LineRange::new(1, 1),
            file: file.to_string(),
            lines: LineRange::new(1, 1),
            note: String::new(),
        }
    }

    #[test]
    fn is_source_file_accepts_known_extensions_and_rejects_config_and_others() {
        assert!(is_source_file("src/lib.rs"));
        assert!(is_source_file("app.tsx"));
        assert!(is_source_file("styles.css"));
        assert!(is_source_file("dir/x.jsx"));
        assert!(is_source_file("page.html"));
        assert!(!is_source_file("vite.config.ts"));
        assert!(!is_source_file("tailwind.config.js"));
        assert!(!is_source_file("README.md"));
        assert!(!is_source_file("noext"));
    }

    #[test]
    fn first_meaningful_line_strips_headings_and_caps_length() {
        assert_eq!(first_meaningful_line("# Title\n\nBody line"), "Title");
        assert_eq!(first_meaningful_line("\n\n  hello world  \n"), "hello world");
        assert_eq!(first_meaningful_line("### Deep\nmore"), "Deep");
        assert_eq!(first_meaningful_line(""), "(no description)");
        assert_eq!(first_meaningful_line("   \n\t\n"), "(no description)");
        let long = "x".repeat(200);
        assert_eq!(first_meaningful_line(&long).chars().count(), 120);
    }

    #[test]
    fn split_body_lines_splits_and_strips_cr() {
        assert_eq!(split_body_lines("a\r\nb\nc"), vec!["a", "b", "c"]);
        assert_eq!(split_body_lines(""), vec![""]);
        assert_eq!(split_body_lines("x\r\n"), vec!["x", ""]);
    }

    #[test]
    fn compute_prompt_diff_empty_when_no_prior_or_unchanged() {
        assert_eq!(compute_prompt_diff(None, "body"), "");
        assert_eq!(compute_prompt_diff(Some("body"), "body"), "");
    }

    #[test]
    fn compute_prompt_diff_uses_body_line_diff_when_changed() {
        assert_eq!(
            compute_prompt_diff(Some("old line"), "new line"),
            diff_body_lines("old line", "new line").unified
        );
    }

    fn attribution(entries: Vec<AttributionEntry>) -> Attribution {
        Attribution {
            module: "m".to_string(),
            target: "rust".to_string(),
            entries,
            generated_by: None,
        }
    }

    #[test]
    fn assert_attribution_sane_ok_when_no_files_and_no_entries() {
        assert_eq!(assert_attribution_sane(&attribution(vec![]), &[]), Ok(()));
    }

    #[test]
    fn assert_attribution_sane_rejects_empty_entries_with_attributed_files() {
        assert_eq!(
            assert_attribution_sane(&attribution(vec![]), &["a.ts".to_string()]),
            Err("attribution has no entries but the module has attributed source files".to_string())
        );
    }

    #[test]
    fn assert_attribution_sane_ok_when_entry_in_allowed_set() {
        assert_eq!(
            assert_attribution_sane(&attribution(vec![entry("a.ts")]), &["a.ts".to_string()]),
            Ok(())
        );
    }

    #[test]
    fn assert_attribution_sane_rejects_entry_outside_allowed_set() {
        assert_eq!(
            assert_attribution_sane(&attribution(vec![entry("b.ts")]), &["a.ts".to_string()]),
            Err("attribution entry references file \"b.ts\" which is outside the attributed file set".to_string())
        );
    }

    #[test]
    fn can_incremental_requires_record_hash_not_full_not_unattributed() {
        assert!(can_incremental(false, true, false, true));
        assert!(!can_incremental(true, true, false, true));
        assert!(!can_incremental(false, false, false, true));
        assert!(!can_incremental(false, true, true, true));
        assert!(!can_incremental(false, true, false, false));
    }

    #[test]
    fn mode_messages_render_exact_strings() {
        assert_eq!(
            incremental_mode_message(3, 2),
            "  mode: INCREMENTAL — 3 changed prompt line(s), 2 owned region(s) affected"
        );
        assert_eq!(
            full_mode_message(FullModeReason::NoPriorOnDisk),
            "  mode: full (no prior prompt body or attribution on disk to diff against)"
        );
        assert_eq!(
            full_mode_message(FullModeReason::ForcedFull),
            "  mode: full (forced --full)"
        );
        assert_eq!(
            full_mode_message(FullModeReason::NoPriorGen),
            "  mode: full (no prior successful gen for this target)"
        );
    }
}
