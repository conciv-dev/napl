//! `napl reconcile <target>`: fold drifted hand edits back into the prompt. The
//! whole detect-amend-accept flow is the NAPL-generated `cmd_reconcile_io` crate;
//! this shell resolves the agent engine over the lock's schema config, builds the
//! agent-run closure and the clock the generated shell injects, and maps its error
//! string to `CliError`. The unit corpus below rides along as the regression net.

use std::path::Path;

use napl_core::schemas::{resolve_agent_config, Backend};
use napl_core::targets::get_adapter;

use crate::clock::now;
use crate::error::{CliError, CliResult};
use crate::paths::resolve_paths;
use crate::process::{require_engine, resolve_engine, run_coding_agent};
use crate::state::read_lock;

/// Arguments for the reconcile command.
pub struct ReconcileArgs<'a> {
    /// The target language.
    pub target: &'a str,
    /// Scope to a single module by name.
    pub module: Option<&'a str>,
}

/// Run reconcile: detect drift, amend prompts, accept edits, clear drift.
pub fn run(root: &Path, args: &ReconcileArgs) -> CliResult<i32> {
    let paths = resolve_paths(root);
    let lock = read_lock(&paths.lock_path)?;
    if matches!(lock.backend, Backend::AnthropicApi) {
        return Err(CliError::new(
            "the anthropic-api backend is not yet supported in the Rust CLI — use the TS CLI or set backend to \"claude-cli\" in .napl/lock.json.",
        ));
    }
    let adapter = get_adapter(args.target).map_err(CliError::new)?;
    let model = lock.model.clone();
    let engine = resolve_engine(&resolve_agent_config(&lock));
    require_engine(&engine)?;
    let agent_tools = adapter.agent_tools.clone();
    let run_agent = |task: &str| -> Result<(), String> {
        run_coding_agent(&engine, task, root, &model, &agent_tools)
            .map(|_| ())
            .map_err(|error| error.0)
    };
    cmd_reconcile_io::run(root, args.target, args.module, &run_agent, &now).map_err(CliError::new)
}

#[cfg(test)]
mod tests {
    use napl_core::drift::{DriftReason, DriftedFile};
    use napl_core::text_diff::unified_diff;
    use reconcile_derive::{build_reconcile_files, editable_drifted};

    fn drifted(file: &str, reason: DriftReason, current: Option<&str>, diff: Option<&str>) -> DriftedFile {
        DriftedFile {
            file: file.to_string(),
            reason,
            expected_hash: None,
            actual_hash: None,
            baseline: None,
            current: current.map(str::to_string),
            diff: diff.map(str::to_string),
        }
    }

    #[test]
    fn editable_drifted_keeps_only_edited_files_with_current_content() {
        let files = vec![
            drifted("a.ts", DriftReason::Edited, Some("a"), None),
            drifted("b.ts", DriftReason::Missing, None, None),
            drifted("c.ts", DriftReason::Edited, None, None),
            drifted("d.ts", DriftReason::Edited, Some("d"), None),
        ];
        let editable = editable_drifted(&files);
        let names: Vec<&str> = editable.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(names, vec!["a.ts", "d.ts"]);
    }

    #[test]
    fn build_reconcile_files_uses_recorded_diff_when_present() {
        let files = vec![drifted("a.ts", DriftReason::Edited, Some("hand edit"), Some("PRERECORDED DIFF"))];
        let built = build_reconcile_files(&files);
        assert_eq!(built.len(), 1);
        assert_eq!(built[0].file, "a.ts");
        assert_eq!(built[0].diff, "PRERECORDED DIFF");
    }

    #[test]
    fn build_reconcile_files_falls_back_to_added_from_empty_diff() {
        let files = vec![drifted("a.ts", DriftReason::Edited, Some("new content"), None)];
        let built = build_reconcile_files(&files);
        assert_eq!(built.len(), 1);
        assert_eq!(built[0].diff, unified_diff("", "new content"));
    }

    #[test]
    fn build_reconcile_files_skips_deleted_and_contentless_files() {
        let files = vec![
            drifted("gone.ts", DriftReason::Missing, None, None),
            drifted("empty.ts", DriftReason::Edited, None, None),
        ];
        assert!(build_reconcile_files(&files).is_empty());
    }
}
