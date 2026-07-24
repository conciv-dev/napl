//! The `napl reconcile <target>` command.
//!
//! The I/O shell for `napl reconcile`: it folds drifted hand edits back into
//! the prompt, the durable source of truth. For each drifted module it runs the
//! configured coding agent with a reconcile task that amends the prompt so a
//! future regeneration reproduces the edited behavior, then accepts the edited
//! source as the new baseline, journals a reconcile entry, and leaves the
//! module stale for the next gen. Every path reads or writes the real
//! filesystem or spawns the agent, so this module declares no given/expect
//! corpus; its behavior is pinned by the conformance suite's reconcile
//! scenarios.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use discovery_core::{find_duplicate_module, module_paths_from};
use drift::ModuleDrift;
use driftdetect_io::detect_gen_drift;
use hash::content_hash;
use incremental::diff_body_lines;
use paths_core::{rel_to, resolve_paths};
use paths_walk::find_prompt_files;
use process_run::acquire_gen_lock;
use prompts::build_reconcile_task;
use reconcile_derive::{build_reconcile_files, editable_drifted};
use schemas_frontmatter::{parse_frontmatter, FrontmatterError};
use schemas_journal::{next_gen_number, JournalEntry, JournalFile, JournalMode};
use schemas_map::NaplMap;
use state_io::{append_journal_entry, load_prompt_aliases, read_journal, read_map, write_map};
use text_diff::unified_diff;

/// The message for a prompt file with no frontmatter block at all.
const MISSING_FRONTMATTER: &str =
    "missing YAML frontmatter: a prompt file must start with a --- delimited block";

/// The message for a prompt whose `module` field is present but empty.
const EMPTY_MODULE: &str = "module must not be empty";

/// Render a frontmatter failure as the exact message the CLI surfaces.
///
/// `FrontmatterError`'s own `Display` rewords these, so it is deliberately not
/// used here: these strings are the pinned observable contract.
fn frontmatter_message(err: &FrontmatterError) -> String {
    match err {
        FrontmatterError::MissingFrontmatter => MISSING_FRONTMATTER.to_string(),
        FrontmatterError::InvalidYaml(inner) => format!("invalid YAML frontmatter: {inner}"),
        FrontmatterError::EmptyModule => EMPTY_MODULE.to_string(),
        FrontmatterError::InvalidTestField { field, .. } => format!("{field} must be a mapping"),
    }
}

/// Read a prompt file and return its body, converting both failures into the
/// bare message strings the CLI surfaces unchanged.
fn read_prompt(path: &Path) -> Result<(String, String), String> {
    let raw = fs::read_to_string(path).map_err(|err| err.to_string())?;
    let parsed = parse_frontmatter(&raw).map_err(|err| frontmatter_message(&err))?;
    Ok((raw, parsed.body))
}

/// Fold one module's drifted files back into its prompt, journalling the
/// reconcile entry and accepting each edited file as the new baseline.
///
/// Returns the number of files reconciled, or zero when nothing was editable.
#[allow(clippy::too_many_arguments)]
fn reconcile_module(
    root: &Path,
    target: &str,
    drift: &ModuleDrift,
    map: &mut NaplMap,
    journal_path: &Path,
    gen: i64,
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    out: &mut dyn FnMut(&str),
) -> Result<usize, String> {
    let editable = editable_drifted(&drift.files);
    let missing = drift.files.len() - editable.len();
    if missing > 0 {
        out(&format!(
            "  note: {missing} file(s) in module {module} were deleted, not edited — skipping them (run 'napl gen {target} --module {module} --force' to restore).",
            module = drift.module,
        ));
    }
    if editable.is_empty() {
        return Ok(0);
    }

    out(&format!(
        "reconcile {module} ({target}) — {count} drifted file(s) from {prompt_file}",
        module = drift.module,
        count = editable.len(),
        prompt_file = drift.prompt_file,
    ));

    let prompt_path = root.join(&drift.prompt_file);
    let (_, before_body) = read_prompt(&prompt_path)?;

    let files = build_reconcile_files(&drift.files);
    let task = build_reconcile_task(&drift.module, &drift.prompt_file, &before_body, &files);

    out(&format!(
        "  amending prompt {} via the coding agent",
        drift.prompt_file
    ));
    run_agent(&task)?;

    let (raw_after, after_body) = read_prompt(&prompt_path)?;
    let prompt_hash = content_hash(&raw_after);
    let prompt_diff = if before_body == after_body {
        String::new()
    } else {
        diff_body_lines(&before_body, &after_body).unified
    };

    let mut journal_files = Vec::new();
    for file in &editable {
        let abs = root.join(&file.file);
        let current = fs::read_to_string(&abs).map_err(|err| err.to_string())?;
        let current_hash = content_hash(&current);
        let patch = unified_diff(file.baseline.as_deref().unwrap_or(""), &current);

        if let Some(record) = map.files.get(&file.file) {
            let mut updated = record.clone();
            updated.hash = current_hash.clone();
            map.files.insert(file.file.clone(), updated);
        }

        fsutil_io::set_mode(&abs, fsutil_io::READONLY_MODE).map_err(|err| err.to_string())?;
        out(&format!(
            "  accepted {} as the new baseline (re-locked 0444)",
            file.file
        ));

        journal_files.push(JournalFile {
            path: file.file.replace(std::path::MAIN_SEPARATOR, "/"),
            patch,
            hash_before: file.expected_hash.clone(),
            hash_after: current_hash,
        });
    }

    let count = journal_files.len();
    let entry = JournalEntry {
        gen,
        timestamp: now(),
        module: drift.module.clone(),
        target: target.to_string(),
        prompt_hash,
        prompt_diff,
        mode: JournalMode::Reconcile,
        files: journal_files,
    };
    append_journal_entry(journal_path, &entry)?;

    out(&format!(
        "  journal: reconcile #{gen} recorded ({count} file patch(es)) -> {journal}",
        journal = rel_to(root, journal_path),
    ));
    out(&format!(
        "  module {module} left stale — run 'napl gen {target}' to regenerate from the amended prompt",
        module = drift.module,
    ));

    Ok(count)
}

/// Reconcile every detected drift in order, persisting the mutated map.
///
/// Returns the reconciled module and file totals.
#[allow(clippy::too_many_arguments)]
fn reconcile_all(
    root: &Path,
    target: &str,
    drifts: &[ModuleDrift],
    map: &mut NaplMap,
    map_path: &Path,
    journal_path: &Path,
    journal: &[JournalEntry],
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    out: &mut dyn FnMut(&str),
) -> Result<(usize, usize), String> {
    let mut gen = next_gen_number(journal);
    let mut modules = 0;
    let mut files = 0;

    for drift in drifts {
        let reconciled = reconcile_module(
            root,
            target,
            drift,
            map,
            journal_path,
            gen,
            run_agent,
            now,
            out,
        )?;
        if reconciled == 0 {
            continue;
        }
        files += reconciled;
        gen += 1;
        modules += 1;
    }

    write_map(map_path, map)?;
    Ok((modules, files))
}

/// Run the reconcile command, emitting each line through `out`.
fn reconcile(
    root: &Path,
    target: &str,
    module: Option<&str>,
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    out: &mut dyn FnMut(&str),
) -> Result<i32, String> {
    let paths = resolve_paths(root);
    let mut map = read_map(&paths.map_path)?;
    let (journal, warnings) = read_journal(&paths.journal_path)?;
    for warning in &warnings {
        out(warning);
    }

    let aliases = load_prompt_aliases(&paths.lock_path);
    let prompt_files = find_prompt_files(root, &aliases).map_err(|err| err.to_string())?;

    let pairs: Vec<(String, String)> = prompt_files
        .iter()
        .filter_map(|path| {
            let raw = fs::read_to_string(path).ok()?;
            Some((raw, rel_to(root, path)))
        })
        .collect();
    if let Some(message) = find_duplicate_module(&pairs) {
        return Err(message);
    }
    let prompt_paths: BTreeMap<String, String> = module_paths_from(&pairs);

    let drifts = detect_gen_drift(root, target, &map, &journal, module, &prompt_paths)?;
    if drifts.is_empty() {
        out(&format!(
            "nothing to reconcile — no drifted files for target '{target}'."
        ));
        return Ok(0);
    }

    let lock = acquire_gen_lock(&paths.gen_lock_path)?;
    let result = reconcile_all(
        root,
        target,
        &drifts,
        &mut map,
        &paths.map_path,
        &paths.journal_path,
        &journal,
        run_agent,
        now,
        out,
    );
    lock.release();

    let (modules, files) = result?;
    out(&format!("reconciled {modules} module(s), {files} file(s)"));
    Ok(0)
}

/// Run `napl reconcile <target>` against `root`, printing each line to standard
/// output and returning the process exit code.
///
/// `module` narrows the run to one module. `run_agent` drives the configured
/// coding agent over the reconcile task text; `now` is the timestamp source.
/// This module resolves neither the engine nor the wall clock itself.
pub fn run(
    root: &Path,
    target: &str,
    module: Option<&str>,
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
) -> Result<i32, String> {
    reconcile(root, target, module, run_agent, now, &mut |line| {
        println!("{line}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_map::{map_to_json, FileRecord, PromptRecord, PromptTargetRecord};
    use schemas_ordered_map::OrderedMap;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// A unique temporary project root, removed on drop.
    struct TmpRoot {
        path: PathBuf,
    }

    impl TmpRoot {
        fn new(tag: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "cmd_reconcile_io-{}-{}-{}",
                std::process::id(),
                tag,
                unique
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("temp root");
            TmpRoot { path }
        }

        fn write(&self, rel: &str, content: &str) {
            let abs = self.path.join(rel);
            fsutil_io::write(&abs, content).expect("write");
            fsutil_io::set_mode(&abs, fsutil_io::WRITABLE_MODE).expect("chmod");
        }

        fn read(&self, rel: &str) -> String {
            fs::read_to_string(self.path.join(rel)).expect("read")
        }

        fn mode(&self, rel: &str) -> u32 {
            fs::metadata(self.path.join(rel))
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777
        }
    }

    impl Drop for TmpRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    const PROMPT_FILE: &str = "m.napl";
    const SRC: &str = ".napl/src/rust/m/src/lib.rs";
    const BASELINE: &str = "pub fn f() -> u32 {\n    1\n}\n";
    const EDITED: &str = "pub fn f() -> u32 {\n    2\n}\n";

    fn prompt_text(body: &str) -> String {
        format!("---\nmodule: m\ntargets: [rust]\n---\n\n{body}")
    }

    fn now() -> String {
        "2024-01-01T00:00:00Z".to_string()
    }

    /// A map tracking one attributed rust file at its baseline hash.
    fn map_with(file: &str, hash: &str) -> NaplMap {
        let mut targets = OrderedMap::new();
        targets.insert(
            "rust".to_string(),
            PromptTargetRecord {
                prompt_hash_at_gen: None,
                files: vec![file.to_string()],
                unattributed: None,
            },
        );
        let mut prompts = OrderedMap::new();
        prompts.insert(
            PROMPT_FILE.to_string(),
            PromptRecord {
                module: "m".to_string(),
                prompt_hash: "ph".to_string(),
                declared_targets: vec!["rust".to_string()],
                targets,
            },
        );
        let mut files = OrderedMap::new();
        files.insert(
            file.to_string(),
            FileRecord {
                target: "rust".to_string(),
                hash: hash.to_string(),
                prompts: vec![PROMPT_FILE.to_string()],
            },
        );
        NaplMap {
            version: 2,
            prompts,
            files,
        }
    }

    /// A journal recording the baseline generation of `SRC`.
    fn baseline_journal() -> Vec<JournalEntry> {
        vec![JournalEntry {
            gen: 1,
            timestamp: "t".to_string(),
            module: "m".to_string(),
            target: "rust".to_string(),
            prompt_hash: "ph".to_string(),
            prompt_diff: String::new(),
            mode: JournalMode::Full,
            files: vec![JournalFile {
                path: SRC.to_string(),
                patch: schemas_journal::file_patch(None, BASELINE),
                hash_before: None,
                hash_after: content_hash(BASELINE),
            }],
        }]
    }

    /// A project whose single module has one hand-edited generated file.
    fn drifted_project(tag: &str) -> TmpRoot {
        let tmp = TmpRoot::new(tag);
        tmp.write(PROMPT_FILE, &prompt_text("Return one.\n"));
        tmp.write(SRC, EDITED);
        tmp.write(
            ".napl/map.json",
            &map_to_json(&map_with(SRC, &content_hash(BASELINE))),
        );
        for entry in baseline_journal() {
            append_journal_entry(&tmp.path.join(".napl/journal.jsonl"), &entry).expect("journal");
        }
        tmp
    }

    /// Run reconcile, collecting the printed lines alongside the result.
    fn run_capture(
        root: &Path,
        module: Option<&str>,
        run_agent: &dyn Fn(&str) -> Result<(), String>,
    ) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let result = reconcile(root, "rust", module, run_agent, &now, &mut |line| {
            lines.push(line.to_string())
        });
        (result, lines)
    }

    fn journal_entries(root: &Path) -> Vec<JournalEntry> {
        let (entries, warnings) =
            read_journal(&root.join(".napl/journal.jsonl")).expect("read journal");
        assert!(warnings.is_empty(), "journal warnings: {warnings:?}");
        entries
    }

    /// An agent that rewrites the prompt body, recording the task it was given.
    fn amending_agent<'a>(
        tmp: &'a TmpRoot,
        tasks: &'a RefCell<Vec<String>>,
    ) -> impl Fn(&str) -> Result<(), String> + 'a {
        move |task: &str| {
            tasks.borrow_mut().push(task.to_string());
            tmp.write(PROMPT_FILE, &prompt_text("Return two.\n"));
            Ok(())
        }
    }

    #[test]
    fn a_clean_project_reports_nothing_to_reconcile() {
        let tmp = TmpRoot::new("clean");
        tmp.write(PROMPT_FILE, &prompt_text("Return one.\n"));
        tmp.write(SRC, BASELINE);
        tmp.write(
            ".napl/map.json",
            &map_to_json(&map_with(SRC, &content_hash(BASELINE))),
        );

        let (result, lines) = run_capture(&tmp.path, None, &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec!["nothing to reconcile — no drifted files for target 'rust'."]
        );
        // No drift means no lock and no journal were ever touched.
        assert!(!fsutil_io::exists(&tmp.path.join(".napl/gen.lock")));
        assert!(!fsutil_io::exists(&tmp.path.join(".napl/journal.jsonl")));
    }

    #[test]
    fn an_edited_file_is_amended_accepted_journalled_and_relocked() {
        let tmp = drifted_project("edited");
        let tasks = RefCell::new(Vec::new());

        let (result, lines) = run_capture(&tmp.path, None, &amending_agent(&tmp, &tasks));

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec![
                "reconcile m (rust) — 1 drifted file(s) from m.napl".to_string(),
                "  amending prompt m.napl via the coding agent".to_string(),
                format!("  accepted {SRC} as the new baseline (re-locked 0444)"),
                "  journal: reconcile #2 recorded (1 file patch(es)) -> .napl/journal.jsonl"
                    .to_string(),
                "  module m left stale — run 'napl gen rust' to regenerate from the amended prompt"
                    .to_string(),
                "reconciled 1 module(s), 1 file(s)".to_string(),
            ]
        );

        // The agent saw the reconcile task naming the module and the file.
        let tasks = tasks.into_inner();
        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].contains("\"m\""));
        assert!(tasks[0].contains(SRC));

        // The edited file is the new baseline in the map, and locked again.
        let map = read_map(&tmp.path.join(".napl/map.json")).expect("map");
        assert_eq!(map.files.get(SRC).unwrap().hash, content_hash(EDITED));
        assert_eq!(map.files.get(SRC).unwrap().prompts, vec!["m.napl"]);
        assert_eq!(tmp.mode(SRC), fsutil_io::READONLY_MODE);

        // The reconcile entry continues the gen sequence and carries the patch.
        let entries = journal_entries(&tmp.path);
        assert_eq!(entries.len(), 2);
        let entry = &entries[1];
        assert_eq!(entry.gen, 2);
        assert_eq!(entry.timestamp, now());
        assert_eq!(entry.module, "m");
        assert_eq!(entry.target, "rust");
        assert_eq!(entry.mode, JournalMode::Reconcile);
        assert_eq!(entry.prompt_hash, content_hash(&tmp.read(PROMPT_FILE)));
        assert!(entry.prompt_diff.contains("-Return one."));
        assert!(entry.prompt_diff.contains("+Return two."));
        assert_eq!(entry.files.len(), 1);
        assert_eq!(entry.files[0].path, SRC);
        assert_eq!(entry.files[0].hash_before, Some(content_hash(BASELINE)));
        assert_eq!(entry.files[0].hash_after, content_hash(EDITED));
        assert_eq!(entry.files[0].patch, unified_diff(BASELINE, EDITED));

        // The lock is released whatever the outcome.
        assert!(!fsutil_io::exists(&tmp.path.join(".napl/gen.lock")));
    }

    #[test]
    fn an_unchanged_prompt_body_journals_an_empty_diff() {
        let tmp = drifted_project("nodiff");

        let (result, _) = run_capture(&tmp.path, None, &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert_eq!(journal_entries(&tmp.path)[1].prompt_diff, "");
    }

    #[test]
    fn a_deleted_file_is_noted_and_skipped() {
        let tmp = drifted_project("deleted");
        // A second tracked file that no longer exists on disk.
        let gone = ".napl/src/rust/m/src/gone.rs";
        let mut map = map_with(SRC, &content_hash(BASELINE));
        map.prompts
            .get_mut(PROMPT_FILE)
            .unwrap()
            .targets
            .get_mut("rust")
            .unwrap()
            .files
            .push(gone.to_string());
        map.files.insert(
            gone.to_string(),
            FileRecord {
                target: "rust".to_string(),
                hash: content_hash(BASELINE),
                prompts: vec![PROMPT_FILE.to_string()],
            },
        );
        tmp.write(".napl/map.json", &map_to_json(&map));

        let (result, lines) = run_capture(&tmp.path, None, &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines[0],
            "  note: 1 file(s) in module m were deleted, not edited — skipping them (run 'napl gen rust --module m --force' to restore)."
        );
        assert_eq!(
            lines[1],
            "reconcile m (rust) — 1 drifted file(s) from m.napl"
        );
        assert_eq!(lines.last().unwrap(), "reconciled 1 module(s), 1 file(s)");

        // Only the edited file was journalled.
        let entry = &journal_entries(&tmp.path)[1];
        assert_eq!(entry.files.len(), 1);
        assert_eq!(entry.files[0].path, SRC);
    }

    #[test]
    fn a_module_with_only_deleted_files_is_skipped_entirely() {
        let tmp = TmpRoot::new("alldeleted");
        tmp.write(PROMPT_FILE, &prompt_text("Return one.\n"));
        tmp.write(
            ".napl/map.json",
            &map_to_json(&map_with(SRC, &content_hash(BASELINE))),
        );
        for entry in baseline_journal() {
            append_journal_entry(&tmp.path.join(".napl/journal.jsonl"), &entry).expect("journal");
        }

        let (result, lines) = run_capture(&tmp.path, None, &|_| {
            panic!("the agent must not run for a module with nothing editable")
        });

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec![
                "  note: 1 file(s) in module m were deleted, not edited — skipping them (run 'napl gen rust --module m --force' to restore).".to_string(),
                "reconciled 0 module(s), 0 file(s)".to_string(),
            ]
        );
        // Nothing was journalled beyond the baseline generation.
        assert_eq!(journal_entries(&tmp.path).len(), 1);
    }

    #[test]
    fn a_module_scope_that_matches_nothing_reconciles_nothing() {
        let tmp = drifted_project("scope");

        let (result, lines) = run_capture(&tmp.path, Some("other"), &|_| {
            panic!("the agent must not run outside the scope")
        });

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec!["nothing to reconcile — no drifted files for target 'rust'."]
        );
    }

    #[test]
    fn an_agent_failure_returns_its_message_and_releases_the_lock() {
        let tmp = drifted_project("agentfail");

        let (result, lines) = run_capture(&tmp.path, None, &|_| Err("engine exploded".to_string()));

        assert_eq!(result, Err("engine exploded".to_string()));
        // The failure lands after the amend line and before any acceptance.
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], "  amending prompt m.napl via the coding agent");
        assert!(!fsutil_io::exists(&tmp.path.join(".napl/gen.lock")));
        // Neither the map nor the journal were touched.
        let map = read_map(&tmp.path.join(".napl/map.json")).expect("map");
        assert_eq!(map.files.get(SRC).unwrap().hash, content_hash(BASELINE));
        assert_eq!(journal_entries(&tmp.path).len(), 1);
    }

    #[test]
    fn an_agent_that_breaks_the_prompt_returns_the_pinned_frontmatter_message() {
        let tmp = drifted_project("frontmatter");

        let (result, _) = run_capture(&tmp.path, None, &|_| {
            tmp.write(PROMPT_FILE, "no frontmatter here\n");
            Ok(())
        });

        assert_eq!(result, Err(MISSING_FRONTMATTER.to_string()));
        // The break is caught before anything is accepted or journalled.
        assert_eq!(journal_entries(&tmp.path).len(), 1);
    }

    #[test]
    fn an_empty_module_declaration_returns_the_pinned_message() {
        assert_eq!(
            frontmatter_message(&FrontmatterError::EmptyModule),
            "module must not be empty"
        );
        assert_eq!(
            frontmatter_message(&FrontmatterError::InvalidTestField {
                test_name: "t".to_string(),
                field: "given",
            }),
            "given must be a mapping"
        );
        let inner = parse_frontmatter("---\nmodule: [\n---\n").unwrap_err();
        assert!(frontmatter_message(&inner).starts_with("invalid YAML frontmatter: "));
    }

    #[test]
    fn a_duplicate_module_declaration_is_rejected_before_any_work() {
        let tmp = drifted_project("duplicate");
        tmp.write("dup.napl", &prompt_text("Return one.\n"));

        let (result, lines) = run_capture(&tmp.path, None, &|_| {
            panic!("the agent must not run on a duplicate module")
        });

        let message = result.expect_err("expected a duplicate-module error");
        assert!(message.contains("m"), "unexpected message: {message}");
        assert!(lines.is_empty());
    }

    #[test]
    fn an_unreadable_map_returns_its_error_unchanged() {
        let tmp = TmpRoot::new("badmap");
        tmp.write(".napl/map.json", "{not json");

        let (result, lines) = run_capture(&tmp.path, None, &|_| Ok(()));

        assert_eq!(
            result,
            read_map(&tmp.path.join(".napl/map.json")).map(|_| 0)
        );
        assert!(result.is_err());
        assert!(lines.is_empty());
    }

    #[test]
    fn journal_skip_warnings_are_printed_first() {
        let tmp = drifted_project("warnings");
        let journal_path = tmp.path.join(".napl/journal.jsonl");
        let mut raw = fs::read_to_string(&journal_path).expect("journal");
        raw.push_str("{ not a journal entry }\n");
        fsutil_io::write(&journal_path, &raw).expect("write journal");

        let (result, lines) = run_capture(&tmp.path, None, &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert!(
            lines[0].contains("skip"),
            "expected a skip warning first, got: {}",
            lines[0]
        );
    }

    #[test]
    fn two_drifted_modules_are_reconciled_with_consecutive_gens() {
        let tmp = drifted_project("two");
        let other_src = ".napl/src/rust/n/src/lib.rs";
        tmp.write(
            "n.napl",
            "---\nmodule: n\ntargets: [rust]\n---\n\nReturn one.\n",
        );
        tmp.write(other_src, EDITED);

        let mut map = map_with(SRC, &content_hash(BASELINE));
        let mut targets = OrderedMap::new();
        targets.insert(
            "rust".to_string(),
            PromptTargetRecord {
                prompt_hash_at_gen: None,
                files: vec![other_src.to_string()],
                unattributed: None,
            },
        );
        map.prompts.insert(
            "n.napl".to_string(),
            PromptRecord {
                module: "n".to_string(),
                prompt_hash: "ph".to_string(),
                declared_targets: vec!["rust".to_string()],
                targets,
            },
        );
        map.files.insert(
            other_src.to_string(),
            FileRecord {
                target: "rust".to_string(),
                hash: content_hash(BASELINE),
                prompts: vec!["n.napl".to_string()],
            },
        );
        tmp.write(".napl/map.json", &map_to_json(&map));
        append_journal_entry(
            &tmp.path.join(".napl/journal.jsonl"),
            &JournalEntry {
                gen: 2,
                timestamp: "t".to_string(),
                module: "n".to_string(),
                target: "rust".to_string(),
                prompt_hash: "ph".to_string(),
                prompt_diff: String::new(),
                mode: JournalMode::Full,
                files: vec![JournalFile {
                    path: other_src.to_string(),
                    patch: schemas_journal::file_patch(None, BASELINE),
                    hash_before: None,
                    hash_after: content_hash(BASELINE),
                }],
            },
        )
        .expect("journal");

        let (result, lines) = run_capture(&tmp.path, None, &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert_eq!(lines.last().unwrap(), "reconciled 2 module(s), 2 file(s)");

        let entries = journal_entries(&tmp.path);
        let reconciles: Vec<&JournalEntry> = entries
            .iter()
            .filter(|e| e.mode == JournalMode::Reconcile)
            .collect();
        assert_eq!(reconciles.len(), 2);
        assert_eq!(reconciles[0].gen, 3);
        assert_eq!(reconciles[1].gen, 4);
        assert_eq!(reconciles[0].module, "m");
        assert_eq!(reconciles[1].module, "n");

        // Both files are relocked and rebaselined.
        assert_eq!(tmp.mode(SRC), fsutil_io::READONLY_MODE);
        assert_eq!(tmp.mode(other_src), fsutil_io::READONLY_MODE);
        let map = read_map(&tmp.path.join(".napl/map.json")).expect("map");
        assert_eq!(map.files.get(SRC).unwrap().hash, content_hash(EDITED));
        assert_eq!(map.files.get(other_src).unwrap().hash, content_hash(EDITED));
    }
}
