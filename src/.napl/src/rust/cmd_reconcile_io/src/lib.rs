//! The `napl reconcile <target>` command over the content-addressed store.
//!
//! The store-backed I/O shell for `napl reconcile`: it folds drifted hand edits
//! back into the prompt, the durable source of truth. For each drifted module it
//! runs the configured coding agent with a reconcile task that amends the prompt
//! so a future regeneration reproduces the edited behavior, then accepts the
//! edited source as the new baseline, commits a store `reconcile` event, and
//! leaves the module stale for the next gen. Every path reads or writes the real
//! filesystem or the store or spawns the agent, so this module declares no
//! given/expect corpus; its behavior is pinned by the conformance suite's
//! reconcile scenarios and by its dedicated tests.

use std::fs;
use std::path::Path;

use discovery_core::find_duplicate_module;
use drift::ModuleDrift;
use incremental::diff_body_lines;
use paths_core::{rel_to, resolve_paths};
use paths_walk::find_prompt_files;
use prompts::build_reconcile_task;
use reconcile_derive::{build_reconcile_files, editable_drifted};
use schemas_frontmatter::{parse_frontmatter, FrontmatterError};
use store_hash::{object_name, ObjectKind};

/// The message for a prompt file with no frontmatter block at all.
const MISSING_FRONTMATTER: &str =
    "missing YAML frontmatter: a prompt file must start with a --- delimited block";

/// The message for a prompt whose `module` field is present but empty.
const EMPTY_MODULE: &str = "module must not be empty";

/// The read-only mode the accepted baseline files are re-locked to.
const READONLY_MODE: u32 = 0o444;

const PROMPT_ALIASES_KEY: &str = "\"promptAliases\"";

const CURATED_PROMPT_ALIASES: [&str; 6] = [
    ".\u{1F9D1}",
    ".\u{1F9D3}",
    ".\u{1F464}",
    ".\u{1F468}",
    ".\u{1F469}",
    ".\u{1F9D2}",
];

/// Everything the reconcile-commit transaction needs to record one module's
/// reconcile as a store `reconcile` event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileCommit {
    /// The module whose prompt was amended.
    pub module: String,
    /// The target whose generated files were accepted.
    pub target: String,
    /// The module's prompt file, relative to the project root.
    pub prompt_file: String,
    /// The accepted files: each relative path in posix form paired with the
    /// current on-disk bytes that become the new baseline.
    pub accepted_files: Vec<(String, String)>,
    /// The drift summary recorded on the event's `driftSummary` field.
    pub drift_summary: String,
    /// The amended prompt text recorded in the event's `amendmentBundle`.
    pub amended_prompt: String,
    /// The unified diff of the prompt body across the amendment, empty when the
    /// body is unchanged.
    pub prompt_diff: String,
    /// The event timestamp, taken from the injected clock.
    pub timestamp: String,
}

/// The store-backed drift-detection seam: a target and an optional module scope
/// mapped to the drifted attributed files over the store's exact head baseline.
pub type DetectDrift<'a> = dyn Fn(&str, Option<&str>) -> Result<Vec<ModuleDrift>, String> + 'a;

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

/// Read a prompt file and return its raw text and body, converting both
/// failures into the bare message strings the CLI surfaces unchanged.
fn read_prompt(path: &Path) -> Result<(String, String), String> {
    let raw = fs::read_to_string(path).map_err(|err| err.to_string())?;
    let parsed = parse_frontmatter(&raw).map_err(|err| frontmatter_message(&err))?;
    Ok((raw, parsed.body))
}

fn default_prompt_aliases() -> Vec<String> {
    CURATED_PROMPT_ALIASES
        .iter()
        .map(|alias| alias.to_string())
        .collect()
}

fn declared_prompt_aliases(raw: &str) -> Option<Vec<String>> {
    let after_key = raw.split_once(PROMPT_ALIASES_KEY)?.1;
    let open = after_key.find('[')?;
    let close = after_key.find(']')?;
    if close < open {
        return None;
    }
    let mut aliases = Vec::new();
    let mut rest = &after_key[open + 1..close];
    while let Some((_, tail)) = rest.split_once('"') {
        let (alias, tail) = tail.split_once('"')?;
        aliases.push(alias.to_string());
        rest = tail;
    }
    Some(aliases)
}

fn load_prompt_aliases(lock_path: &Path) -> Vec<String> {
    match fs::read_to_string(lock_path) {
        Ok(raw) => declared_prompt_aliases(&raw).unwrap_or_else(default_prompt_aliases),
        Err(_) => default_prompt_aliases(),
    }
}

fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let mut perms = fs::metadata(path)?.permissions();
        perms.set_readonly(mode & 0o222 == 0);
        fs::set_permissions(path, perms)
    }
}

fn drift_summary(accepted: &[(String, String)]) -> String {
    accepted
        .iter()
        .map(|(path, content)| {
            format!(
                "{path} {}",
                object_name(ObjectKind::Blob, content.as_bytes())
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Fold one module's drifted files back into its prompt, committing the
/// reconcile event and accepting each edited file as the new baseline.
///
/// Returns the number of files reconciled, or zero when nothing was editable.
#[allow(clippy::too_many_arguments)]
fn reconcile_module(
    root: &Path,
    target: &str,
    store_root: &Path,
    drift: &ModuleDrift,
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    commit_reconcile: &dyn Fn(&ReconcileCommit) -> Result<u64, String>,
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

    let (amended_prompt, after_body) = read_prompt(&prompt_path)?;
    let prompt_diff = if before_body == after_body {
        String::new()
    } else {
        diff_body_lines(&before_body, &after_body).unified
    };

    let mut accepted_files = Vec::new();
    for file in &editable {
        let abs = root.join(&file.file);
        let current = fs::read_to_string(&abs).map_err(|err| err.to_string())?;

        set_mode(&abs, READONLY_MODE).map_err(|err| err.to_string())?;
        out(&format!(
            "  accepted {} as the new baseline (re-locked 0444)",
            file.file
        ));

        accepted_files.push((file.file.replace(std::path::MAIN_SEPARATOR, "/"), current));
    }

    let count = accepted_files.len();
    let commit = ReconcileCommit {
        module: drift.module.clone(),
        target: target.to_string(),
        prompt_file: drift.prompt_file.clone(),
        drift_summary: drift_summary(&accepted_files),
        accepted_files,
        amended_prompt,
        prompt_diff,
        timestamp: now(),
    };
    let gen = commit_reconcile(&commit)?;

    out(&format!(
        "  journal: reconcile #{gen} recorded ({count} file patch(es)) -> {store}",
        store = rel_to(root, store_root),
    ));
    out(&format!(
        "  module {module} left stale — run 'napl gen {target}' to regenerate from the amended prompt",
        module = drift.module,
    ));

    Ok(count)
}

/// Reconcile every detected drift in order.
///
/// Returns the reconciled module and file totals.
#[allow(clippy::too_many_arguments)]
fn reconcile_all(
    root: &Path,
    target: &str,
    store_root: &Path,
    drifts: &[ModuleDrift],
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    commit_reconcile: &dyn Fn(&ReconcileCommit) -> Result<u64, String>,
    out: &mut dyn FnMut(&str),
) -> Result<(usize, usize), String> {
    let mut modules = 0;
    let mut files = 0;

    for drift in drifts {
        let reconciled = reconcile_module(
            root,
            target,
            store_root,
            drift,
            run_agent,
            now,
            commit_reconcile,
            out,
        )?;
        if reconciled == 0 {
            continue;
        }
        files += reconciled;
        modules += 1;
    }

    Ok((modules, files))
}

/// Run the reconcile command, emitting each line through `out`.
#[allow(clippy::too_many_arguments)]
fn reconcile(
    root: &Path,
    target: &str,
    module: Option<&str>,
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    detect_drift: &DetectDrift<'_>,
    commit_reconcile: &dyn Fn(&ReconcileCommit) -> Result<u64, String>,
    out: &mut dyn FnMut(&str),
) -> Result<i32, String> {
    let paths = resolve_paths(root);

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

    let drifts = detect_drift(target, module)?;
    if drifts.is_empty() {
        out(&format!(
            "nothing to reconcile — no drifted files for target '{target}'."
        ));
        return Ok(0);
    }

    let (modules, files) = reconcile_all(
        root,
        target,
        &paths.store_root,
        &drifts,
        run_agent,
        now,
        commit_reconcile,
        out,
    )?;
    out(&format!("reconciled {modules} module(s), {files} file(s)"));
    Ok(0)
}

/// Run `napl reconcile <target>` against `root`, printing each line to standard
/// output and returning the process exit code.
///
/// `module` narrows the run to one module. `run_agent` drives the configured
/// coding agent over the reconcile task text; `now` is the timestamp source;
/// `detect_drift` maps a target and an optional module scope to the drifted
/// files over the store's exact head baseline; `commit_reconcile` commits one
/// module's reconcile as a store transaction and returns the allocated ordinal.
/// This module resolves neither the engine, the wall clock, nor the store
/// transaction protocol itself.
pub fn run(
    root: &Path,
    target: &str,
    module: Option<&str>,
    run_agent: &dyn Fn(&str) -> Result<(), String>,
    now: &dyn Fn() -> String,
    detect_drift: &DetectDrift<'_>,
    commit_reconcile: &dyn Fn(&ReconcileCommit) -> Result<u64, String>,
) -> Result<i32, String> {
    reconcile(
        root,
        target,
        module,
        run_agent,
        now,
        detect_drift,
        commit_reconcile,
        &mut |line| println!("{line}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use drift::{DriftReason, DriftedFile};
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
            if let Some(parent) = abs.parent() {
                fs::create_dir_all(parent).expect("parent");
            }
            let _ = set_mode(&abs, 0o644);
            fs::write(&abs, content).expect("write");
            set_mode(&abs, 0o644).expect("chmod");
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
    const ORDINAL: u64 = 7;

    fn prompt_text(body: &str) -> String {
        format!("---\nmodule: m\ntargets: [rust]\n---\n\n{body}")
    }

    fn now() -> String {
        "2024-01-01T00:00:00Z".to_string()
    }

    fn edited_file(file: &str, current: &str) -> DriftedFile {
        DriftedFile {
            file: file.to_string(),
            reason: DriftReason::Edited,
            expected_hash: Some("blob-before".to_string()),
            actual_hash: Some("blob-after".to_string()),
            baseline: Some(BASELINE.to_string()),
            current: Some(current.to_string()),
            diff: None,
        }
    }

    fn missing_file(file: &str) -> DriftedFile {
        DriftedFile {
            file: file.to_string(),
            reason: DriftReason::Missing,
            expected_hash: Some("blob-before".to_string()),
            actual_hash: None,
            baseline: Some(BASELINE.to_string()),
            current: None,
            diff: None,
        }
    }

    fn module_drift(module: &str, prompt_file: &str, files: Vec<DriftedFile>) -> ModuleDrift {
        ModuleDrift {
            module: module.to_string(),
            prompt_file: prompt_file.to_string(),
            target: "rust".to_string(),
            files,
        }
    }

    /// A project whose single module has one hand-edited generated file.
    fn drifted_project(tag: &str) -> TmpRoot {
        let tmp = TmpRoot::new(tag);
        tmp.write(PROMPT_FILE, &prompt_text("Return one.\n"));
        tmp.write(SRC, EDITED);
        tmp
    }

    /// The recorded seam interactions of one `run`.
    struct Recorder {
        tasks: RefCell<Vec<String>>,
        scopes: RefCell<Vec<Option<String>>>,
        commits: RefCell<Vec<ReconcileCommit>>,
    }

    impl Recorder {
        fn new() -> Self {
            Recorder {
                tasks: RefCell::new(Vec::new()),
                scopes: RefCell::new(Vec::new()),
                commits: RefCell::new(Vec::new()),
            }
        }
    }

    /// Run reconcile over recording seams, collecting the printed lines.
    fn run_capture(
        root: &Path,
        module: Option<&str>,
        rec: &Recorder,
        drifts: Result<Vec<ModuleDrift>, String>,
        run_agent: &dyn Fn(&str) -> Result<(), String>,
    ) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let detect = |_target: &str, scope: Option<&str>| {
            rec.scopes.borrow_mut().push(scope.map(str::to_string));
            drifts.clone()
        };
        let agent = |task: &str| {
            rec.tasks.borrow_mut().push(task.to_string());
            run_agent(task)
        };
        let commit = |commit: &ReconcileCommit| {
            rec.commits.borrow_mut().push(commit.clone());
            Ok(ORDINAL)
        };
        let result = reconcile(
            root,
            "rust",
            module,
            &agent,
            &now,
            &detect,
            &commit,
            &mut |line| lines.push(line.to_string()),
        );
        (result, lines)
    }

    /// An agent that rewrites the prompt body in place.
    fn amend(tmp: &TmpRoot) -> impl Fn(&str) -> Result<(), String> + '_ {
        move |_task: &str| {
            tmp.write(PROMPT_FILE, &prompt_text("Return two.\n"));
            Ok(())
        }
    }

    #[test]
    fn rc_none_reports_nothing_to_reconcile() {
        let tmp = drifted_project("none");
        let rec = Recorder::new();

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(vec![]), &|_| {
            panic!("the agent must not run with no drift")
        });

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec!["nothing to reconcile — no drifted files for target 'rust'."]
        );
        assert!(rec.tasks.borrow().is_empty());
        assert!(rec.commits.borrow().is_empty());
    }

    #[test]
    fn rc_single_amends_accepts_and_commits_one_module() {
        let tmp = drifted_project("single");
        let rec = Recorder::new();
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED)],
        )];

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(drifts), &amend(&tmp));

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec![
                "reconcile m (rust) — 1 drifted file(s) from m.napl".to_string(),
                "  amending prompt m.napl via the coding agent".to_string(),
                format!("  accepted {SRC} as the new baseline (re-locked 0444)"),
                format!(
                    "  journal: reconcile #{ORDINAL} recorded (1 file patch(es)) -> .napl/store"
                ),
                "  module m left stale — run 'napl gen rust' to regenerate from the amended prompt"
                    .to_string(),
                "reconciled 1 module(s), 1 file(s)".to_string(),
            ]
        );

        let tasks = rec.tasks.borrow();
        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].contains("\"m\""));
        assert!(tasks[0].contains(SRC));

        let commits = rec.commits.borrow();
        assert_eq!(commits.len(), 1);
        let commit = &commits[0];
        assert_eq!(commit.module, "m");
        assert_eq!(commit.target, "rust");
        assert_eq!(commit.prompt_file, PROMPT_FILE);
        assert_eq!(
            commit.accepted_files,
            vec![(SRC.to_string(), EDITED.to_string())]
        );
        assert_eq!(
            commit.drift_summary,
            format!("{SRC} {}", object_name(ObjectKind::Blob, EDITED.as_bytes()))
        );
        assert_eq!(commit.amended_prompt, tmp.read(PROMPT_FILE));
        assert!(commit.prompt_diff.contains("-Return one."));
        assert!(commit.prompt_diff.contains("+Return two."));
        assert_eq!(commit.timestamp, now());
    }

    #[test]
    fn rc_relock_leaves_the_accepted_file_read_only() {
        let tmp = drifted_project("relock");
        let rec = Recorder::new();
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED)],
        )];

        let (result, _) = run_capture(&tmp.path, None, &rec, Ok(drifts), &amend(&tmp));

        assert_eq!(result, Ok(0));
        assert_eq!(tmp.mode(SRC), 0o444);
    }

    #[test]
    fn rc_unchanged_prompt_body_commits_an_empty_diff() {
        let tmp = drifted_project("nodiff");
        let rec = Recorder::new();
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED)],
        )];

        let (result, _) = run_capture(&tmp.path, None, &rec, Ok(drifts), &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert_eq!(rec.commits.borrow()[0].prompt_diff, "");
    }

    #[test]
    fn rc_deleted_note_precedes_the_reconciled_remainder() {
        let tmp = drifted_project("deleted");
        let rec = Recorder::new();
        let gone = ".napl/src/rust/m/src/gone.rs";
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED), missing_file(gone)],
        )];

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(drifts), &amend(&tmp));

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

        let commits = rec.commits.borrow();
        assert_eq!(commits.len(), 1);
        assert_eq!(
            commits[0].accepted_files,
            vec![(SRC.to_string(), EDITED.to_string())]
        );
    }

    #[test]
    fn rc_all_deleted_skips_the_module_entirely() {
        let tmp = drifted_project("alldeleted");
        let rec = Recorder::new();
        let drifts = vec![module_drift("m", PROMPT_FILE, vec![missing_file(SRC)])];

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(drifts), &|_| {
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
        assert!(rec.commits.borrow().is_empty());
    }

    #[test]
    fn rc_multi_reconciles_both_modules_in_order() {
        let tmp = drifted_project("multi");
        let other_prompt = "n.napl";
        let other_src = ".napl/src/rust/n/src/lib.rs";
        tmp.write(
            other_prompt,
            "---\nmodule: n\ntargets: [rust]\n---\n\nReturn one.\n",
        );
        tmp.write(other_src, EDITED);
        let rec = Recorder::new();
        let drifts = vec![
            module_drift("m", PROMPT_FILE, vec![edited_file(SRC, EDITED)]),
            module_drift("n", other_prompt, vec![edited_file(other_src, EDITED)]),
        ];

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(drifts), &|_| Ok(()));

        assert_eq!(result, Ok(0));
        assert_eq!(lines.last().unwrap(), "reconciled 2 module(s), 2 file(s)");

        let commits = rec.commits.borrow();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].module, "m");
        assert_eq!(commits[1].module, "n");
        assert_eq!(tmp.mode(SRC), 0o444);
        assert_eq!(tmp.mode(other_src), 0o444);
    }

    #[test]
    fn rc_module_scope_is_threaded_to_the_seam_unchanged() {
        let tmp = drifted_project("scope");
        let rec = Recorder::new();

        let (result, lines) = run_capture(&tmp.path, Some("other"), &rec, Ok(vec![]), &|_| {
            panic!("the agent must not run outside the scope")
        });

        assert_eq!(result, Ok(0));
        assert_eq!(
            lines,
            vec!["nothing to reconcile — no drifted files for target 'rust'."]
        );
        assert_eq!(*rec.scopes.borrow(), vec![Some("other".to_string())]);
    }

    #[test]
    fn rc_drift_err_returns_the_seam_message_unchanged() {
        let tmp = drifted_project("drifterr");
        let rec = Recorder::new();

        let (result, lines) = run_capture(
            &tmp.path,
            None,
            &rec,
            Err("store baseline verification failed".to_string()),
            &|_| panic!("the agent must not run when detection fails"),
        );

        assert_eq!(
            result,
            Err("store baseline verification failed".to_string())
        );
        assert!(lines.is_empty());
        assert!(rec.commits.borrow().is_empty());
    }

    #[test]
    fn rc_agent_err_returns_its_message_and_commits_nothing() {
        let tmp = drifted_project("agenterr");
        let rec = Recorder::new();
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED)],
        )];

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(drifts), &|_| {
            Err("engine exploded".to_string())
        });

        assert_eq!(result, Err("engine exploded".to_string()));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], "  amending prompt m.napl via the coding agent");
        assert!(rec.commits.borrow().is_empty());
    }

    #[test]
    fn rc_frontmatter_err_returns_the_pinned_message() {
        let tmp = drifted_project("frontmatter");
        let rec = Recorder::new();
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED)],
        )];

        let (result, _) = run_capture(&tmp.path, None, &rec, Ok(drifts), &|_| {
            tmp.write(PROMPT_FILE, "no frontmatter here\n");
            Ok(())
        });

        assert_eq!(result, Err(MISSING_FRONTMATTER.to_string()));
        assert!(rec.commits.borrow().is_empty());
    }

    #[test]
    fn the_pinned_frontmatter_messages_bypass_the_error_display() {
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
    fn rc_duplicate_is_rejected_before_any_drift_detection() {
        let tmp = drifted_project("duplicate");
        tmp.write("dup.napl", &prompt_text("Return one.\n"));
        let rec = Recorder::new();
        let drifts = vec![module_drift(
            "m",
            PROMPT_FILE,
            vec![edited_file(SRC, EDITED)],
        )];

        let (result, lines) = run_capture(&tmp.path, None, &rec, Ok(drifts), &|_| {
            panic!("the agent must not run on a duplicate module")
        });

        let message = result.expect_err("expected a duplicate-module error");
        assert!(message.contains("m"), "unexpected message: {message}");
        assert!(lines.is_empty());
        assert!(rec.scopes.borrow().is_empty());
        assert!(rec.commits.borrow().is_empty());
    }
}
