//! The `napl gen <target>` command.
//!
//! The I/O skeleton of the generator: it runs the coding agent that writes
//! target code from prompts, gates each module on its test command, locks the
//! accepted files, and derives the IR, the span attribution, and the machine
//! layer. Every path reads or writes the real filesystem, spawns a subprocess,
//! or drives the coding agent, so this module declares no given/expect corpus;
//! its behavior is pinned by the conformance suite's gen scenarios.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use body_lines::{number_lines, prompt_body_lines};
use discovery_core::{declared_crate, find_duplicate_module, module_paths_from};
use drift::format_gen_drift_report;
use driftdetect_io::detect_gen_drift;
use extensions::machine_extension_for_prompt;
use gen_attribution_check::assert_attribution_sane;
use gen_classify::{first_meaningful_line, is_source_file, split_body_lines};
use gen_mode::{can_incremental, full_mode_message, incremental_mode_message, FullModeReason};
use gen_prompt_diff::compute_prompt_diff;
use guard::{GUARD_DOC, GUARD_FILE_NAMES};
use hash::content_hash;
use healing_io::heal_moved_files;
use incremental::{diff_body_lines, incremental_unlock_list, select_intersecting_entries};
use parse_output::extract_yaml;
use paths_core::{rel_to, resolve_paths, NaplPaths};
use paths_walk::find_prompt_files;
use process_run::{acquire_gen_lock, run_command, RunOutput};
use prompts::{
    build_agent_task, build_attribution_repair, build_attribution_user, build_change_required_retry,
    build_incremental_task, build_ir_derivation_user, build_ml_derivation_user, DepSummary,
    IncrementalTaskInput, ATTRIBUTION_SYSTEM, IR_DERIVATION_SYSTEM, ML_DERIVATION_SYSTEM,
    YAML_STRICTNESS,
};
use schemas_attribution::{parse_attribution_entries, validate_attribution, Attribution};
use schemas_frontmatter::{parse_frontmatter, Frontmatter, FrontmatterError};
use schemas_ir::validate_ir;
use schemas_journal::{file_patch, next_gen_number, JournalEntry, JournalFile, JournalMode};
use schemas_map::{
    is_prompt_gen_stale, record_attribution, record_unattributed, AttributionInput, FileInput,
    NaplMap, UnattributedInput,
};
use schemas_ml::{parse_ml_entries, validate_ml, Ml, MlEntry, MlKind};
use snapshot_filter::{make_filter, SnapshotFilter};
use snapshot_io::{snapshot_contents, snapshot_hashes};
use state_io::{append_journal_entry, load_prompt_aliases, read_journal, read_map, write_map};
use targets::{get_adapter, workspace_manifest_toml, TargetAdapter};
use yaml::{attribution_to_yaml, ir_to_yaml, ml_to_yaml};

/// The maximum number of code-generation attempts per module, and the maximum
/// number of attribution derivation attempts.
const MAX_ATTEMPTS: usize = 3;

/// The maximum number of source files fed to attribution and IR derivation.
const MAX_ATTRIBUTION_FILES: usize = 24;

/// The maximum number of lines taken from any one source file when numbering it.
const MAX_FILE_LINES: usize = 500;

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

/// The injected coding-agent run: the task text, the working directory the
/// agent runs in, and the agent's allowed-tools list.
type RunAgent<'a> = &'a dyn Fn(&str, &Path, &[String]) -> Result<String, String>;

/// The three behaviors this command cannot reach from its own crate, plus the
/// test-command runner the CLI wires to a real subprocess.
struct Seams<'a> {
    run_agent: RunAgent<'a>,
    complete: &'a dyn Fn(&str, &str) -> Result<String, String>,
    now: &'a dyn Fn() -> String,
    run_tests: &'a dyn Fn(&str, &[String], &Path) -> RunOutput,
}

/// Everything the per-prompt loop needs that does not change between prompts.
struct GenRun<'a> {
    root: &'a Path,
    target: &'a str,
    force: bool,
    full: bool,
    scope: Option<&'a str>,
    paths: NaplPaths,
    adapter: TargetAdapter,
    target_dir: PathBuf,
    filter: SnapshotFilter,
    seams: Seams<'a>,
}

/// Render an absolute path relative to `base` in posix form.
fn posix_rel(base: &Path, path: &Path) -> String {
    rel_to(base, path).replace(MAIN_SEPARATOR, "/")
}

/// Parse a YAML document into a `serde_json::Value`.
fn yaml_to_json(text: &str) -> Result<serde_json::Value, String> {
    let value: serde_yaml::Value = serde_yaml::from_str(text).map_err(|err| err.to_string())?;
    serde_json::to_value(value).map_err(|err| err.to_string())
}

/// Rewrite the toolchain-owned workspace root manifest of a Cargo-workspace
/// target, listing every member directory plus `current_module`.
fn refresh_workspace_manifest(
    adapter: &TargetAdapter,
    target_dir: &Path,
    current_module: Option<&str>,
) -> Result<(), String> {
    if !adapter.workspace_layout {
        return Ok(());
    }

    let mut members: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(target_dir) {
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            if !is_dir {
                continue;
            }
            if entry.path().join("Cargo.toml").is_file() {
                members.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    if let Some(module) = current_module {
        if !members.iter().any(|member| member == module) {
            members.push(module.to_string());
        }
    }
    members.sort();
    members.dedup();

    fsutil_io::write(&target_dir.join("Cargo.toml"), &workspace_manifest_toml(&members))
        .map_err(|err| err.to_string())
}

/// Rewrite the toolchain-owned `Cargo.toml` and `src/lib.rs` of a shared member
/// crate, declaring every grouped module and every sibling path dependency.
fn refresh_declared_crate(
    target_dir: &Path,
    crate_name: &str,
    module: &str,
    path_deps: &BTreeSet<String>,
) -> Result<(), String> {
    let crate_dir = target_dir.join(crate_name);
    let src_dir = crate_dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|err| err.to_string())?;

    let mut modules: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&src_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if stem == "lib" {
                continue;
            }
            modules.push(stem.to_string());
        }
    }
    if !modules.iter().any(|existing| existing == module) {
        modules.push(module.to_string());
    }
    modules.sort();
    modules.dedup();

    let lib_rs: String = modules
        .iter()
        .map(|module| format!("pub mod {module};\n"))
        .collect();
    write_toolchain_owned(&src_dir.join("lib.rs"), &lib_rs)?;

    let mut manifest = format!(
        "[package]\nname = \"{crate_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n"
    );
    for dep in path_deps {
        manifest.push_str(&format!("{dep} = {{ path = \"../{dep}\" }}\n"));
    }
    write_toolchain_owned(&crate_dir.join("Cargo.toml"), &manifest)
}

/// Write a toolchain-owned generated file, unlocking any previously locked copy
/// first and re-locking it read-only afterwards.
fn write_toolchain_owned(path: &Path, content: &str) -> Result<(), String> {
    if path.exists() {
        let _ = fsutil_io::set_mode(path, fsutil_io::WRITABLE_MODE);
    }
    fsutil_io::write(path, content).map_err(|err| err.to_string())?;
    fsutil_io::set_mode(path, fsutil_io::READONLY_MODE).map_err(|err| err.to_string())
}

/// Merge every module's declared `deps:` into its member crate's sibling
/// path-dependency set, keyed by crate name.
fn crate_assignment(
    prompt_files: &[PathBuf],
    target: &str,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut crate_of: BTreeMap<String, String> = BTreeMap::new();
    let mut deps_of: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for path in prompt_files {
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(parsed) = parse_frontmatter(&raw) else {
            continue;
        };
        if !parsed.frontmatter.targets.iter().any(|it| it == target) {
            continue;
        }
        let module = parsed.frontmatter.module.clone();
        let member = declared_crate(&raw).unwrap_or_else(|| module.clone());
        crate_of.insert(module.clone(), member);
        deps_of.insert(module, parsed.frontmatter.deps.clone());
    }

    let mut assignment: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (module, member) in &crate_of {
        let entry = assignment.entry(member.clone()).or_default();
        let Some(deps) = deps_of.get(module) else {
            continue;
        };
        for dep in deps {
            let dep_crate = crate_of.get(dep).cloned().unwrap_or_else(|| dep.clone());
            if &dep_crate != member {
                entry.insert(dep_crate);
            }
        }
    }
    assignment
}

/// The shape of the task handed to the coding agent.
enum TaskPlan {
    Full(Vec<DepSummary>),
    Incremental(IncrementalTaskInput),
}

/// The decisions mode selection yields: the journal mode, the task plan, and
/// the files to unlock before the agent runs.
struct ModeChoice {
    mode: JournalMode,
    plan: TaskPlan,
    unlock: Vec<String>,
}

/// Load the prompt body captured at the module's last generation.
fn load_prior_body(paths: &NaplPaths, module: &str) -> Option<String> {
    fs::read_to_string(paths.prompts_at_gen_dir.join(format!("{module}.md"))).ok()
}

/// Load the attribution written at the module's last generation, but only when
/// it belongs to the target being generated.
fn load_prior_attribution(paths: &NaplPaths, module: &str, target: &str) -> Option<Attribution> {
    let raw = fs::read_to_string(paths.attribution_dir.join(format!("{module}.yaml"))).ok()?;
    let json = yaml_to_json(&raw).ok()?;
    let attribution = validate_attribution(json).ok()?;
    (attribution.target == target).then_some(attribution)
}

/// Choose between an incremental and a full generation, printing the `mode:`
/// line the choice implies.
fn select_mode(
    run: &GenRun,
    module: &str,
    body: &str,
    deps: Vec<DepSummary>,
    map: &NaplMap,
    out: &mut dyn FnMut(&str),
) -> ModeChoice {
    let record = map
        .prompts
        .get(module)
        .and_then(|prompt| prompt.targets.get(run.target));
    let owned_files: Vec<String> = record.map(|it| it.files.clone()).unwrap_or_default();

    let incremental_possible = can_incremental(
        run.full,
        record.is_some(),
        record.and_then(|it| it.unattributed) == Some(true),
        record.and_then(|it| it.prompt_hash_at_gen.as_ref()).is_some(),
    );

    if incremental_possible {
        let prior_body = load_prior_body(&run.paths, module);
        let prior_attribution = load_prior_attribution(&run.paths, module, run.target);
        if let (Some(prior_body), Some(prior_attribution)) = (prior_body, prior_attribution) {
            let diff = diff_body_lines(&prior_body, body);
            let intersecting =
                select_intersecting_entries(&prior_attribution.entries, &diff.changed_old_lines);
            let target_rel_to_root = rel_to(run.root, &run.paths.src_dir.join(run.target));
            let unlock =
                incremental_unlock_list(&owned_files, &intersecting, &target_rel_to_root);

            out(&incremental_mode_message(
                diff.changed_old_lines.len() + diff.changed_new_lines.len(),
                intersecting.len(),
            ));

            let owned_relative: Vec<String> = owned_files
                .iter()
                .map(|file| posix_rel(&run.target_dir, &run.root.join(file)))
                .collect();

            return ModeChoice {
                mode: JournalMode::Incremental,
                plan: TaskPlan::Incremental(IncrementalTaskInput {
                    module: module.to_string(),
                    diff: diff.unified,
                    intersecting_entries: intersecting,
                    owned_files: owned_relative,
                }),
                unlock,
            };
        }
        out(&full_mode_message(FullModeReason::NoPriorOnDisk));
    } else if run.full {
        out(&full_mode_message(FullModeReason::ForcedFull));
    } else {
        out(&full_mode_message(FullModeReason::NoPriorGen));
    }

    ModeChoice {
        mode: JournalMode::Full,
        plan: TaskPlan::Full(deps),
        unlock: owned_files,
    }
}

/// Render the coding-agent task for a plan and an optional prior failure.
fn build_task(
    adapter: &TargetAdapter,
    frontmatter: &Frontmatter,
    body: &str,
    plan: &TaskPlan,
    failure: Option<&str>,
) -> String {
    match plan {
        TaskPlan::Full(deps) => build_agent_task(adapter, frontmatter, body, deps, failure),
        TaskPlan::Incremental(input) => {
            build_incremental_task(adapter, frontmatter, body, input, failure)
        }
    }
}

/// The undeclared-sibling-dependency gate for a workspace member crate.
struct DepsGate {
    declared: BTreeSet<String>,
    manifest: PathBuf,
    module: String,
    target: String,
}

/// The path-dependency crate names declared in a Cargo manifest's runtime
/// `[dependencies]` table, sorted and deduped.
fn path_dependency_names(manifest: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut in_dependencies = false;

    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_dependencies = trimmed == "[dependencies]";
            continue;
        }
        if !in_dependencies || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim_start();
        if value.starts_with('{') && value.contains("path") {
            names.push(name.trim().to_string());
        }
    }

    names.sort();
    names.dedup();
    names
}

/// The first path dependency the generated manifest declares that the prompt's
/// `deps:` frontmatter does not, if any.
fn deps_gate_error(gate: &DepsGate) -> Option<String> {
    let manifest = fs::read_to_string(&gate.manifest).unwrap_or_default();
    for dep in path_dependency_names(&manifest) {
        if !gate.declared.contains(&dep) {
            return Some(format!(
                "gen failed for module '{module}' ({target}): the generated Cargo.toml declares a path dependency on the sibling crate '{dep}', which is not declared in the prompt's `deps:` frontmatter \u{2014} declare it in `deps:` or remove the dependency.",
                module = gate.module,
                target = gate.target,
            ));
        }
    }
    None
}

/// What the attempt loop produced: whether the gated tests passed, the last
/// agent output, and the last dependency-gate failure.
struct AttemptOutcome {
    succeeded: bool,
    output: String,
    gate_error: Option<String>,
}

/// Run the coding agent up to `MAX_ATTEMPTS` times, gating each run on the
/// target's test command and on the dependency gate.
fn run_attempts(
    run: &GenRun,
    frontmatter: &Frontmatter,
    body: &str,
    plan: &TaskPlan,
    crate_note: &str,
    gate: Option<&DepsGate>,
    out: &mut dyn FnMut(&str),
) -> Result<AttemptOutcome, String> {
    let mut failure: Option<String> = None;
    let mut last_output = String::new();
    let mut gate_error: Option<String> = None;

    for attempt in 1..=MAX_ATTEMPTS {
        out(&format!(
            "  attempt {attempt}/{MAX_ATTEMPTS}: running coding agent"
        ));

        let mut task = build_task(&run.adapter, frontmatter, body, plan, failure.as_deref());
        task.push_str(crate_note);
        last_output = (run.seams.run_agent)(&task, &run.target_dir, &run.adapter.agent_tools)?;

        let command = run.adapter.test_command(&run.target_dir.to_string_lossy());
        let result = (run.seams.run_tests)(&command.command, &command.args, &run.target_dir);

        if result.code == 0 {
            match gate.and_then(deps_gate_error) {
                Some(error) => {
                    out(&format!(
                        "  attempt {attempt}/{MAX_ATTEMPTS}: undeclared sibling dependency in Cargo.toml"
                    ));
                    failure = Some(error.clone());
                    gate_error = Some(error);
                }
                None => {
                    out(&format!("  attempt {attempt}/{MAX_ATTEMPTS}: tests passed"));
                    return Ok(AttemptOutcome {
                        succeeded: true,
                        output: last_output,
                        gate_error: None,
                    });
                }
            }
        } else {
            gate_error = None;
            failure = Some(result.output);
            out(&format!("  attempt {attempt}/{MAX_ATTEMPTS}: tests failed"));
        }
    }

    Ok(AttemptOutcome {
        succeeded: false,
        output: last_output,
        gate_error,
    })
}

/// Re-run the agent once with an explicit change-required instruction, and
/// report its output and whether its tests passed.
fn change_required_retry(run: &GenRun, base_task: &str) -> Result<(String, bool), String> {
    let task = build_change_required_retry(base_task);
    let output = (run.seams.run_agent)(&task, &run.target_dir, &run.adapter.agent_tools)?;
    let command = run.adapter.test_command(&run.target_dir.to_string_lossy());
    let result = (run.seams.run_tests)(&command.command, &command.args, &run.target_dir);
    Ok((output, result.code == 0))
}

/// One attributed file: its absolute path and its path relative to the target
/// directory, in posix form.
struct AttributedFile {
    absolute: String,
    target_rel: String,
}

/// Render the numbered source blocks fed to attribution and IR derivation, plus
/// the file labels the attribution gate allows.
fn numbered_files(files: &[AttributedFile]) -> (String, Vec<String>) {
    let mut blocks: Vec<String> = Vec::new();
    let mut labels: Vec<String> = Vec::new();

    for file in files {
        if labels.len() >= MAX_ATTRIBUTION_FILES {
            break;
        }
        if !is_source_file(&file.target_rel) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&file.absolute) else {
            continue;
        };
        let lines: Vec<String> = split_body_lines(&content)
            .into_iter()
            .take(MAX_FILE_LINES)
            .collect();
        blocks.push(format!(
            "=== FILE: {rel} ===\n{numbered}",
            rel = file.target_rel,
            numbered = number_lines(&lines),
        ));
        labels.push(file.target_rel.clone());
    }

    (blocks.join("\n\n"), labels)
}

/// Derive the module's IR and write it, best-effort: two failed attempts warn
/// and let the generation continue.
fn derive_ir(
    run: &GenRun,
    module: &str,
    body: &str,
    files_text: &str,
    out: &mut dyn FnMut(&str),
) -> Result<(), String> {
    if files_text.trim().is_empty() {
        return Ok(());
    }

    let mut last_error = String::new();
    for attempt in 1..=2 {
        let system = if attempt == 1 {
            IR_DERIVATION_SYSTEM.to_string()
        } else {
            format!("{IR_DERIVATION_SYSTEM}{YAML_STRICTNESS}")
        };
        let user = build_ir_derivation_user(module, body, files_text);

        match (run.seams.complete)(&system, &user) {
            Err(error) => last_error = error,
            Ok(response) => match yaml_to_json(&extract_yaml(&response)) {
                Err(error) => last_error = error,
                Ok(value) => {
                    let mut object = match value {
                        serde_json::Value::Object(map) => map,
                        _ => serde_json::Map::new(),
                    };
                    object.insert(
                        "module".to_string(),
                        serde_json::Value::String(module.to_string()),
                    );
                    match validate_ir(serde_json::Value::Object(object)) {
                        Err(error) => last_error = error.to_string(),
                        Ok(ir) => {
                            let path = run.paths.ir_dir.join(format!("{module}.yaml"));
                            fsutil_io::write(&path, &ir_to_yaml(&ir))
                                .map_err(|err| err.to_string())?;
                            return Ok(());
                        }
                    }
                }
            },
        }
    }

    out(&format!(
        "  warn: IR derivation for '{module}' failed (best-effort, IR skipped, gen continues): {last_error}"
    ));
    Ok(())
}

/// Derive the module's span attribution, repairing across `MAX_ATTEMPTS`.
fn derive_attribution(
    run: &GenRun,
    module: &str,
    numbered_body: &str,
    files_text: &str,
    labels: &[String],
    out: &mut dyn FnMut(&str),
) -> Result<Attribution, String> {
    let mut last_error = String::new();
    let mut last_output = String::new();

    for attempt in 1..=MAX_ATTEMPTS {
        let repair = if attempt == 1 {
            String::new()
        } else {
            build_attribution_repair(&last_output, &last_error)
        };
        let system = if attempt == 1 {
            ATTRIBUTION_SYSTEM.to_string()
        } else {
            format!("{ATTRIBUTION_SYSTEM}{YAML_STRICTNESS}")
        };
        let user = format!(
            "{}{repair}",
            build_attribution_user(module, numbered_body, files_text)
        );

        let message = match (run.seams.complete)(&system, &user) {
            Err(error) => error,
            Ok(response) => {
                last_output = response;
                let attempted = yaml_to_json(&extract_yaml(&last_output))
                    .and_then(|json| {
                        parse_attribution_entries(json).map_err(|err| err.to_string())
                    })
                    .and_then(|entries| {
                        let attribution = Attribution {
                            module: module.to_string(),
                            target: run.target.to_string(),
                            entries,
                        };
                        assert_attribution_sane(&attribution, labels)?;
                        Ok(attribution)
                    });
                match attempted {
                    Ok(attribution) => {
                        out(&format!(
                            "  attribution attempt {attempt}/{MAX_ATTEMPTS}: {mappings} mapping(s) valid",
                            mappings = attribution.entries.len(),
                        ));
                        return Ok(attribution);
                    }
                    Err(error) => error,
                }
            }
        };

        out(&format!(
            "  attribution attempt {attempt}/{MAX_ATTEMPTS} failed: {message}"
        ));
        last_error = message;
    }

    Err(format!(
        "attribution derivation failed for module '{module}' ({target}) after {MAX_ATTEMPTS} attempts; last validation error: {last_error}",
        target = run.target,
    ))
}

/// Derive the module's machine layer, capturing rather than propagating any
/// failure.
fn derive_ml(
    run: &GenRun,
    module: &str,
    numbered_body: &str,
    change_summary: &str,
    agent_output: &str,
    out: &mut dyn FnMut(&str),
) -> (Vec<MlEntry>, Option<String>) {
    let mut last_error = String::new();

    for attempt in 1..=2 {
        let system = if attempt == 1 {
            ML_DERIVATION_SYSTEM.to_string()
        } else {
            format!("{ML_DERIVATION_SYSTEM}{YAML_STRICTNESS}")
        };
        let user = build_ml_derivation_user(module, numbered_body, change_summary, agent_output);

        let message = match (run.seams.complete)(&system, &user) {
            Err(error) => error,
            Ok(response) => {
                let attempted = yaml_to_json(&extract_yaml(&response))
                    .and_then(|json| parse_ml_entries(json).map_err(|err| err.to_string()))
                    .and_then(|entries| {
                        validate_ml(serde_json::json!({
                            "module": module,
                            "target": run.target,
                            "entries": [],
                        }))
                        .map_err(|err| err.to_string())?;
                        Ok(entries)
                    });
                match attempted {
                    Ok(entries) => {
                        out(&format!(
                            "  machine-layer attempt {attempt}/2: {count} entr(ies) valid",
                            count = entries.len(),
                        ));
                        return (entries, None);
                    }
                    Err(error) => error,
                }
            }
        };

        out(&format!(
            "  machine-layer attempt {attempt}/2 failed: {message}"
        ));
        last_error = message;
    }

    (
        Vec::new(),
        Some(format!(
            "machine-layer derivation failed for module '{module}' ({target}) after 2 attempts: {last_error}",
            target = run.target,
        )),
    )
}

/// Write the module's machine-layer document.
fn write_ml(
    run: &GenRun,
    module: &str,
    machine_ext: &str,
    entries: &[MlEntry],
) -> Result<(), String> {
    fs::create_dir_all(&run.paths.ml_dir).map_err(|err| err.to_string())?;
    let ml = Ml {
        module: module.to_string(),
        target: run.target.to_string(),
        entries: entries.to_vec(),
    };
    let path = run.paths.ml_dir.join(format!("{module}{machine_ext}"));
    fsutil_io::write(&path, &ml_to_yaml(&ml)).map_err(|err| err.to_string())
}

/// Accept a no-op only when the machine layer explains it; otherwise leave the
/// module stale and fail.
#[allow(clippy::too_many_arguments)]
fn enforce_no_op(
    run: &GenRun,
    module: &str,
    machine_ext: &str,
    entries: &[MlEntry],
    ml_error: Option<&str>,
    map: &NaplMap,
    out: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let genuine = ml_error.is_none() && entries.iter().any(|entry| entry.kind == MlKind::NoOp);
    if genuine {
        out("  no-op: prompt changed but the agent produced no edits; the machine layer recorded a no-op note (module stays clean, squiggle surfaces)");
        return Ok(());
    }

    if !entries.is_empty() {
        write_ml(run, module, machine_ext, entries)?;
    }
    write_map(&run.paths.map_path, map)?;

    let reason = match ml_error {
        Some(error) => format!("the machine-layer derivation failed ({error})"),
        None => "the machine layer produced no \"no-op\" entry explaining why nothing changed"
            .to_string(),
    };
    out(&format!(
        "  FAILED no-op check for '{module}' ({target}); module left stale, promptHashAtGen not updated",
        target = run.target,
    ));
    Err(format!(
        "gen failed for module '{module}' ({target}): the prompt changed but the coding agent made no source edits, and {reason}. The requested change was NOT applied and the module is left stale; refine the prompt and re-run 'napl gen {target} --module {module} --force'.",
        target = run.target,
    ))
}

/// The absolute paths whose content changed (or first appeared) between the two
/// hash snapshots, sorted.
fn changed_paths(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut changed: Vec<String> = after
        .iter()
        .filter(|(path, hash)| before.get(*path) != Some(hash))
        .map(|(path, _)| path.clone())
        .collect();
    changed.sort();
    changed
}

/// Build one journal file record per changed path.
fn build_journal_files(
    root: &Path,
    changed: &[String],
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
    prior_contents: &BTreeMap<String, String>,
    journaled: &BTreeSet<String>,
) -> Vec<JournalFile> {
    let mut files = Vec::new();

    for absolute in changed {
        let Ok(content) = fs::read_to_string(absolute) else {
            continue;
        };
        let rel = posix_rel(root, Path::new(absolute));
        let prior = if journaled.contains(&rel) {
            prior_contents.get(absolute).map(String::as_str)
        } else {
            None
        };
        files.push(JournalFile {
            path: rel,
            patch: file_patch(prior, &content),
            hash_before: before.get(absolute).cloned(),
            hash_after: after
                .get(absolute)
                .cloned()
                .unwrap_or_else(|| content_hash(&content)),
        });
    }

    files
}

/// Append one generation entry to the journal and record its files as seen.
#[allow(clippy::too_many_arguments)]
fn record_journal(
    run: &GenRun,
    module: &str,
    prompt_hash: &str,
    prompt_diff: String,
    mode: JournalMode,
    files: Vec<JournalFile>,
    journaled: &mut BTreeSet<String>,
    next_gen: &mut i64,
    out: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let count = files.len();
    let entry = JournalEntry {
        gen: *next_gen,
        timestamp: (run.seams.now)(),
        module: module.to_string(),
        target: run.target.to_string(),
        prompt_hash: prompt_hash.to_string(),
        prompt_diff,
        mode,
        files,
    };
    append_journal_entry(&run.paths.journal_path, &entry)?;

    for file in &entry.files {
        journaled.insert(file.path.clone());
    }

    out(&format!(
        "  journal: gen #{gen} recorded ({count} file patch(es)) -> {path}",
        gen = *next_gen,
        path = rel_to(run.root, &run.paths.journal_path),
    ));
    *next_gen += 1;
    Ok(())
}

/// What one prompt file contributed to the run's two lists.
enum PromptOutcome {
    Ignored,
    Skipped(String),
    Generated(String),
}

/// Generate one prompt's module for the run's target.
#[allow(clippy::too_many_arguments)]
fn generate_prompt(
    run: &GenRun,
    prompt_path: &Path,
    summaries: &BTreeMap<String, DepSummary>,
    crate_deps: &BTreeMap<String, BTreeSet<String>>,
    map: &mut NaplMap,
    journaled: &mut BTreeSet<String>,
    next_gen: &mut i64,
    out: &mut dyn FnMut(&str),
) -> Result<PromptOutcome, String> {
    let raw = fs::read_to_string(prompt_path).map_err(|err| err.to_string())?;
    let prompt_rel = rel_to(run.root, prompt_path);
    let parsed = parse_frontmatter(&raw).map_err(|err| frontmatter_message(&err))?;
    let frontmatter = parsed.frontmatter;
    let body = parsed.body;

    if !frontmatter.targets.iter().any(|it| it == run.target) {
        return Ok(PromptOutcome::Ignored);
    }
    let module = frontmatter.module.clone();
    if let Some(scope) = run.scope {
        if module != scope {
            return Ok(PromptOutcome::Ignored);
        }
    }

    let machine_ext = machine_extension_for_prompt(&prompt_rel);
    let prompt_hash = content_hash(&raw);
    if !is_prompt_gen_stale(map.prompts.get(&module), run.target, &prompt_hash, run.force) {
        out(&format!(
            "skip    {module} ({target}) up to date",
            target = run.target
        ));
        return Ok(PromptOutcome::Skipped(module));
    }

    let deps: Vec<DepSummary> = summaries
        .iter()
        .filter(|(rel, _)| *rel != &prompt_rel)
        .map(|(_, summary)| summary.clone())
        .collect();

    out(&format!(
        "gen     {module} ({target})",
        target = run.target
    ));

    let crate_name = declared_crate(&raw);
    let member_dir = crate_name.clone().unwrap_or_else(|| module.clone());
    let mut crate_note = String::new();
    if let Some(crate_name) = &crate_name {
        let deps = crate_deps.get(crate_name).cloned().unwrap_or_default();
        refresh_declared_crate(&run.target_dir, crate_name, &module, &deps)?;
        out(&format!(
            "  crate: {module} grouped into member crate '{crate_name}' as src/{module}.rs (Cargo.toml + lib.rs toolchain-owned)"
        ));
        crate_note = format!(
            "\n\nCRATE GROUPING: this module groups into the shared member crate `{crate_name}`. Write your implementation ONLY to `{crate_name}/src/{module}.rs`. The crate's `{crate_name}/Cargo.toml` and `{crate_name}/src/lib.rs` are written and owned by the toolchain \u{2014} do not create, edit, or delete them."
        );
    }

    refresh_workspace_manifest(&run.adapter, &run.target_dir, Some(&member_dir))?;

    let choice = select_mode(run, &module, &body, deps, map, out);
    for file in &choice.unlock {
        let absolute = run.root.join(file);
        if absolute.exists() {
            let _ = fsutil_io::set_mode(&absolute, fsutil_io::WRITABLE_MODE);
        }
    }

    let prior_prompt_hash = map
        .prompts
        .get(&module)
        .and_then(|prompt| prompt.targets.get(run.target))
        .and_then(|record| record.prompt_hash_at_gen.clone());
    let prompt_changed = prior_prompt_hash
        .map(|prior| prior != prompt_hash)
        .unwrap_or(false);

    let gate = (run.adapter.workspace_layout && crate_name.is_none()).then(|| DepsGate {
        declared: crate_deps
            .get(&member_dir)
            .cloned()
            .unwrap_or_default(),
        manifest: run.target_dir.join(&member_dir).join("Cargo.toml"),
        module: module.clone(),
        target: run.target.to_string(),
    });

    let before = snapshot_hashes(&run.target_dir, &run.filter)?;
    let prior_contents = snapshot_contents(&run.target_dir, &run.filter)?;

    let attempt = run_attempts(
        run,
        &frontmatter,
        &body,
        &choice.plan,
        &crate_note,
        gate.as_ref(),
        out,
    )?;
    if !attempt.succeeded {
        if let Some(error) = attempt.gate_error {
            return Err(error);
        }
        return Err(format!(
            "code generation failed for module '{module}' ({target}) after {MAX_ATTEMPTS} attempts.",
            target = run.target,
        ));
    }
    let mut agent_output = attempt.output;

    let mut after = snapshot_hashes(&run.target_dir, &run.filter)?;
    let mut changed = changed_paths(&before, &after);

    if prompt_changed && changed.is_empty() {
        let mut base_task = build_task(&run.adapter, &frontmatter, &body, &choice.plan, None);
        base_task.push_str(&crate_note);
        out("  prompt changed but the agent made no source edits \u{2014} retrying once with an explicit change-required instruction");

        let (output, tests_passed) = change_required_retry(run, &base_task)?;
        after = snapshot_hashes(&run.target_dir, &run.filter)?;
        changed = changed_paths(&before, &after);

        if !changed.is_empty() && !tests_passed {
            return Err(format!(
                "code generation failed for module '{module}' ({target}): the change-required retry produced edits but its tests did not pass.",
                target = run.target,
            ));
        }
        agent_output = output;
    }

    let is_no_op = prompt_changed && changed.is_empty();

    let journal_files = build_journal_files(
        run.root,
        &changed,
        &before,
        &after,
        &prior_contents,
        journaled,
    );
    let prior_body = load_prior_body(&run.paths, &module);
    let prompt_diff = compute_prompt_diff(prior_body.as_deref(), &body);

    let mut rels: Vec<String> = changed
        .iter()
        .map(|absolute| rel_to(run.root, Path::new(absolute)))
        .collect();
    if let Some(record) = map
        .prompts
        .get(&module)
        .and_then(|prompt| prompt.targets.get(run.target))
    {
        for file in &record.files {
            if run.root.join(file).exists() && !rels.contains(file) {
                rels.push(file.clone());
            }
        }
    }
    rels.sort();
    rels.dedup();

    let mut attributed: Vec<AttributedFile> = Vec::new();
    let mut file_inputs: Vec<FileInput> = Vec::new();
    for rel in &rels {
        let absolute = run.root.join(rel);
        if !absolute.exists() {
            continue;
        }
        let absolute_string = absolute.to_string_lossy().into_owned();
        let hash = match after.get(&absolute_string) {
            Some(hash) => hash.clone(),
            None => content_hash(&fs::read_to_string(&absolute).unwrap_or_default()),
        };
        attributed.push(AttributedFile {
            target_rel: posix_rel(&run.target_dir, &absolute),
            absolute: absolute_string,
        });
        file_inputs.push(FileInput {
            file_path: rel.clone(),
            hash,
        });
    }

    let (files_text, labels) = numbered_files(&attributed);
    let numbered_body = number_lines(&prompt_body_lines(&raw).lines);
    derive_ir(run, &module, &body, &files_text, out)?;

    let change_summary = if changed.is_empty() || files_text.trim().is_empty() {
        "NO CHANGES".to_string()
    } else {
        files_text.clone()
    };

    let attribution_input = AttributionInput {
        rel: module.clone(),
        module: module.clone(),
        prompt_hash: prompt_hash.clone(),
        target: run.target.to_string(),
        declared_targets: frontmatter.targets.clone(),
        files: file_inputs.clone(),
    };

    if files_text.trim().is_empty() {
        let (entries, ml_error) = derive_ml(
            run,
            &module,
            &numbered_body,
            &change_summary,
            &agent_output,
            out,
        );
        if is_no_op {
            enforce_no_op(
                run,
                &module,
                machine_ext,
                &entries,
                ml_error.as_deref(),
                map,
                out,
            )?;
        }

        for file in &attributed {
            fsutil_io::set_mode(Path::new(&file.absolute), fsutil_io::READONLY_MODE)
                .map_err(|err| err.to_string())?;
        }

        record_attribution(map, &attribution_input);
        write_prior_body(run, &module, &body)?;
        write_ml(run, &module, machine_ext, &entries)?;

        out(&format!(
            "  attributed {count} file(s) to {module}",
            count = file_inputs.len()
        ));
        out("  attribution: no source files to map; span attribution skipped");
        out(&format!(
            "  machine layer: {count} entr(ies) -> {path}",
            count = entries.len(),
            path = rel_to(
                run.root,
                &run.paths.ml_dir.join(format!("{module}{machine_ext}"))
            ),
        ));

        record_journal(
            run,
            &module,
            &prompt_hash,
            prompt_diff,
            choice.mode,
            journal_files,
            journaled,
            next_gen,
            out,
        )?;
        return Ok(PromptOutcome::Generated(module));
    }

    let attribution = match derive_attribution(
        run,
        &module,
        &numbered_body,
        &files_text,
        &labels,
        out,
    ) {
        Ok(attribution) => attribution,
        Err(cause) => {
            record_unattributed(
                map,
                &UnattributedInput {
                    rel: module.clone(),
                    module: module.clone(),
                    prompt_hash: prompt_hash.clone(),
                    target: run.target.to_string(),
                    declared_targets: frontmatter.targets.clone(),
                    files: file_inputs.iter().map(|it| it.file_path.clone()).collect(),
                },
            );
            write_map(&run.paths.map_path, map)?;
            out(&format!(
                "  FAILED attribution for '{module}' ({target}); files left unlocked, target marked unattributed",
                target = run.target,
            ));
            return Err(format!(
                "gen failed for module '{module}' ({target}): required prompt attribution could not be derived after {MAX_ATTEMPTS} attempts. The generated files were left unlocked and the target is marked unattributed; re-run 'napl gen {target} --force' after resolving the issue. {cause}",
                target = run.target,
            ));
        }
    };

    let (entries, ml_error) = derive_ml(
        run,
        &module,
        &numbered_body,
        &change_summary,
        &agent_output,
        out,
    );
    if is_no_op {
        enforce_no_op(
            run,
            &module,
            machine_ext,
            &entries,
            ml_error.as_deref(),
            map,
            out,
        )?;
    }

    for file in &attributed {
        fsutil_io::set_mode(Path::new(&file.absolute), fsutil_io::READONLY_MODE)
            .map_err(|err| err.to_string())?;
    }

    record_attribution(map, &attribution_input);
    write_prior_body(run, &module, &body)?;

    fs::create_dir_all(&run.paths.attribution_dir).map_err(|err| err.to_string())?;
    let attribution_path = run.paths.attribution_dir.join(format!("{module}.yaml"));
    fsutil_io::write(&attribution_path, &attribution_to_yaml(&attribution))
        .map_err(|err| err.to_string())?;
    write_ml(run, &module, machine_ext, &entries)?;

    out(&format!(
        "  attributed {count} file(s) to {module}",
        count = file_inputs.len()
    ));
    out(&format!(
        "  attribution: {mappings} mapping(s) -> {path}",
        mappings = attribution.entries.len(),
        path = rel_to(run.root, &attribution_path),
    ));
    match &ml_error {
        Some(error) => out(&format!(
            "  warn: machine-layer derivation failed (non-fatal, empty {machine_ext} written): {error}"
        )),
        None => out(&format!(
            "  machine layer: {count} entr(ies) -> {path}",
            count = entries.len(),
            path = rel_to(
                run.root,
                &run.paths.ml_dir.join(format!("{module}{machine_ext}"))
            ),
        )),
    }

    record_journal(
        run,
        &module,
        &prompt_hash,
        prompt_diff,
        choice.mode,
        journal_files,
        journaled,
        next_gen,
        out,
    )?;
    Ok(PromptOutcome::Generated(module))
}

/// Capture the prompt body this generation was produced from.
fn write_prior_body(run: &GenRun, module: &str, body: &str) -> Result<(), String> {
    let path = run.paths.prompts_at_gen_dir.join(format!("{module}.md"));
    fsutil_io::write(&path, body).map_err(|err| err.to_string())
}

/// Generate every stale prompt of the target, returning the generated and the
/// skipped module names.
#[allow(clippy::too_many_arguments)]
fn locked_body(
    root: &Path,
    target: &str,
    force: bool,
    full: bool,
    scope: Option<&str>,
    paths: NaplPaths,
    seams: Seams,
    out: &mut dyn FnMut(&str),
) -> Result<(Vec<String>, Vec<String>), String> {
    let adapter = get_adapter(target)?;
    let target_dir = paths.src_dir.join(target);
    fs::create_dir_all(&target_dir).map_err(|err| err.to_string())?;

    for name in GUARD_FILE_NAMES {
        fsutil_io::write(&target_dir.join(name), GUARD_DOC).map_err(|err| err.to_string())?;
    }
    refresh_workspace_manifest(&adapter, &target_dir, None)?;

    let filter = make_filter(
        &adapter.attribution_exclude_dirs,
        &adapter.attribution_exclude_files,
        &adapter.attribution_exclude_root_files,
        &adapter.attribution_exclude_suffixes,
    );

    let mut map = read_map(&paths.map_path)?;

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

    let mut summaries: BTreeMap<String, DepSummary> = BTreeMap::new();
    for path in &prompt_files {
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(parsed) = parse_frontmatter(&raw) else {
            continue;
        };
        summaries.insert(
            rel_to(root, path),
            DepSummary {
                module: parsed.frontmatter.module,
                summary: first_meaningful_line(&parsed.body),
            },
        );
    }

    let crate_deps = crate_assignment(&prompt_files, target);

    let (mut journal, warnings) = read_journal(&paths.journal_path)?;
    for warning in &warnings {
        out(warning);
    }

    let heals = heal_moved_files(root, &paths, &mut map, &journal, seams.now)?;
    if !heals.is_empty() {
        write_map(&paths.map_path, &map)?;
        journal = read_journal(&paths.journal_path)?.0;
    }

    let mut next_gen = next_gen_number(&journal);
    let mut journaled: BTreeSet<String> = journal
        .iter()
        .flat_map(|entry| entry.files.iter().map(|file| file.path.clone()))
        .collect();

    if !force {
        let prompt_paths = module_paths_from(&pairs);
        let drifts = detect_gen_drift(root, target, &map, &journal, scope, &prompt_paths)?;
        if !drifts.is_empty() {
            out(&format_gen_drift_report(&drifts, target));
            let count: usize = drifts.iter().map(|drift| drift.files.len()).sum();
            return Err(format!(
                "gen blocked: {count} generated file(s) across {modules} module(s) have drifted from their prompts for target '{target}'. Resolve the drift shown above, or pass --force to discard the edits and regenerate.",
                modules = drifts.len(),
            ));
        }
    }

    let run = GenRun {
        root,
        target,
        force,
        full,
        scope,
        paths,
        adapter,
        target_dir,
        filter,
        seams,
    };

    let mut generated: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for prompt_path in &prompt_files {
        let outcome = generate_prompt(
            &run,
            prompt_path,
            &summaries,
            &crate_deps,
            &mut map,
            &mut journaled,
            &mut next_gen,
            out,
        )?;
        match outcome {
            PromptOutcome::Ignored => {}
            PromptOutcome::Skipped(module) => skipped.push(module),
            PromptOutcome::Generated(module) => generated.push(module),
        }
    }

    write_map(&run.paths.map_path, &map)?;
    Ok((generated, skipped))
}

/// Run the generator under the gen lock, emitting each line through `out`.
#[allow(clippy::too_many_arguments)]
fn gen(
    root: &Path,
    target: &str,
    force: bool,
    full: bool,
    module: Option<&str>,
    seams: Seams,
    out: &mut dyn FnMut(&str),
) -> Result<i32, String> {
    let paths = resolve_paths(root);
    let lock = acquire_gen_lock(&paths.gen_lock_path)?;
    let result = locked_body(root, target, force, full, module, paths, seams, out);
    lock.release();

    let (generated, skipped) = result?;
    out(&format!(
        "generated {generated}, skipped {skipped}",
        generated = generated.len(),
        skipped = skipped.len(),
    ));
    Ok(0)
}

/// Run `napl gen <target>` against `root`, printing each line to standard
/// output and returning the process exit code.
///
/// `force` regenerates every module and discards drift; `full` forbids
/// incremental mode; `module` narrows the run to one module. `run_agent` drives
/// the configured coding agent, `complete` drives the derivation model, and
/// `now` is the timestamp source: this module resolves neither the engine, the
/// model, nor the wall clock itself.
#[allow(clippy::too_many_arguments)]
pub fn run(
    root: &Path,
    target: &str,
    force: bool,
    full: bool,
    module: Option<&str>,
    run_agent: RunAgent,
    complete: &dyn Fn(&str, &str) -> Result<String, String>,
    now: &dyn Fn() -> String,
) -> Result<i32, String> {
    let seams = Seams {
        run_agent,
        complete,
        now,
        run_tests: &run_command,
    };
    gen(root, target, force, full, module, seams, &mut |line| {
        println!("{line}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_attribution::AttributionEntry;
    use schemas_line_range::LineRange;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;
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
                "cmd_gen_io-{}-{}-{}",
                std::process::id(),
                tag,
                unique
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("temp root");
            TmpRoot { path }
        }

        fn write(&self, rel: &str, content: &str) {
            write_writable(&self.path.join(rel), content);
        }

        fn read(&self, rel: &str) -> String {
            fs::read_to_string(self.path.join(rel)).expect("read")
        }

        fn exists(&self, rel: &str) -> bool {
            self.path.join(rel).exists()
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

    /// Write `content`, first unlocking any read-only file already there.
    fn write_writable(path: &Path, content: &str) {
        if path.exists() {
            let _ = fsutil_io::set_mode(path, fsutil_io::WRITABLE_MODE);
        }
        fsutil_io::write(path, content).expect("write");
        fsutil_io::set_mode(path, fsutil_io::WRITABLE_MODE).expect("chmod");
    }

    const PROMPT: &str = "m.napl";
    const TARGET_DIR: &str = ".napl/src/rust";
    const LIB_RS: &str = ".napl/src/rust/m/src/lib.rs";
    const CARGO: &str = ".napl/src/rust/m/Cargo.toml";
    const CODE: &str = "pub fn f() -> u32 {\n    1\n}\n";
    const EDITED_CODE: &str = "pub fn f() -> u32 {\n    2\n}\n";
    const MANIFEST: &str = "[package]\nname = \"m\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";

    fn prompt_text(body: &str) -> String {
        format!("---\nmodule: m\ntargets: [rust]\n---\n\n{body}")
    }

    fn now() -> String {
        "2024-01-01T00:00:00Z".to_string()
    }

    fn passing_tests(_: &str, _: &[String], _: &Path) -> RunOutput {
        RunOutput {
            code: 0,
            output: String::new(),
        }
    }

    fn failing_tests(_: &str, _: &[String], _: &Path) -> RunOutput {
        RunOutput {
            code: 1,
            output: "assertion failed".to_string(),
        }
    }

    const ATTRIBUTION_YAML: &str = "```yaml\n- promptLines: [1, 1]\n  file: \"m/src/lib.rs\"\n  lines: [1, 1]\n  note: \"the function\"\n```";
    const IR_YAML: &str = "```yaml\ndeps: []\ntypes: []\nfunctions: []\ntests: []\n```";
    const EMPTY_ML_YAML: &str = "```yaml\n[]\n```";
    const NO_OP_ML_YAML: &str = "```yaml\n- promptLines: [1, 1]\n  kind: \"no-op\"\n  message: \"already satisfied\"\n```";

    /// A derivation model answering each of the three system prompts.
    fn completer(ml: &'static str) -> impl Fn(&str, &str) -> Result<String, String> {
        move |system: &str, _user: &str| {
            if system.starts_with(IR_DERIVATION_SYSTEM) {
                Ok(IR_YAML.to_string())
            } else if system.starts_with(ATTRIBUTION_SYSTEM) {
                Ok(ATTRIBUTION_YAML.to_string())
            } else {
                Ok(ml.to_string())
            }
        }
    }

    /// A coding agent that writes the given target-relative files on each run.
    fn agent_writing(
        files: Vec<(&'static str, String)>,
    ) -> impl Fn(&str, &Path, &[String]) -> Result<String, String> {
        move |_task: &str, cwd: &Path, _tools: &[String]| {
            for (rel, content) in &files {
                write_writable(&cwd.join(rel), content);
            }
            Ok("done".to_string())
        }
    }

    /// The standard single-module project: one prompt, nothing generated yet.
    fn project(tag: &str, body: &str) -> TmpRoot {
        let tmp = TmpRoot::new(tag);
        tmp.write(PROMPT, &prompt_text(body));
        tmp
    }

    /// Run the generator, collecting every emitted line.
    fn run_gen(
        root: &Path,
        force: bool,
        full: bool,
        scope: Option<&str>,
        run_agent: RunAgent,
        complete: &dyn Fn(&str, &str) -> Result<String, String>,
        run_tests: &dyn Fn(&str, &[String], &Path) -> RunOutput,
    ) -> (Result<i32, String>, Vec<String>) {
        let lines = RefCell::new(Vec::new());
        let result = gen(
            root,
            "rust",
            force,
            full,
            scope,
            Seams {
                run_agent,
                complete,
                now: &now,
                run_tests,
            },
            &mut |line| lines.borrow_mut().push(line.to_string()),
        );
        (result, lines.into_inner())
    }

    /// The happy-path generation of the standard project.
    fn generate_once(tmp: &TmpRoot) -> Vec<String> {
        let agent = agent_writing(vec![
            ("m/src/lib.rs", CODE.to_string()),
            ("m/Cargo.toml", MANIFEST.to_string()),
        ]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );
        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        lines
    }

    #[test]
    fn frontmatter_messages_are_the_pinned_contract() {
        assert_eq!(
            frontmatter_message(&FrontmatterError::MissingFrontmatter),
            MISSING_FRONTMATTER
        );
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
    }

    #[test]
    fn path_dependency_names_reads_the_runtime_dependency_table() {
        let manifest = concat!(
            "[package]\nname = \"m\"\nfoo = { path = \"../foo\" }\n\n",
            "[dependencies]\n# comment\nzed = { path = \"../zed\" }\n",
            "serde = \"1\"\nalpha = { path = \"../alpha\" }\n\n",
            "[dev-dependencies]\nbar = { path = \"../bar\" }\n"
        );
        assert_eq!(
            path_dependency_names(manifest),
            vec!["alpha".to_string(), "zed".to_string()]
        );
    }

    #[test]
    fn path_dependency_names_is_empty_without_a_dependencies_section() {
        assert!(path_dependency_names("[package]\nname = \"m\"\n").is_empty());
    }

    #[test]
    fn deps_gate_accepts_declared_and_rejects_undeclared() {
        let tmp = TmpRoot::new("gate");
        tmp.write(
            "Cargo.toml",
            "[dependencies]\nhash = { path = \"../hash\" }\n",
        );
        let manifest = tmp.path.join("Cargo.toml");

        let declared = DepsGate {
            declared: BTreeSet::from(["hash".to_string()]),
            manifest: manifest.clone(),
            module: "m".to_string(),
            target: "rust".to_string(),
        };
        assert_eq!(deps_gate_error(&declared), None);

        let undeclared = DepsGate {
            declared: BTreeSet::new(),
            manifest,
            module: "m".to_string(),
            target: "rust".to_string(),
        };
        assert_eq!(
            deps_gate_error(&undeclared),
            Some("gen failed for module 'm' (rust): the generated Cargo.toml declares a path dependency on the sibling crate 'hash', which is not declared in the prompt's `deps:` frontmatter \u{2014} declare it in `deps:` or remove the dependency.".to_string())
        );
    }

    #[test]
    fn deps_gate_exempts_a_dev_dependency_sibling() {
        let tmp = TmpRoot::new("gate-dev");
        tmp.write(
            "Cargo.toml",
            concat!(
                "[package]\nname = \"m\"\n\n",
                "[dependencies]\nserde = \"1\"\n\n",
                "[dev-dependencies]\nhash = { path = \"../hash\" }\n"
            ),
        );

        let gate = DepsGate {
            declared: BTreeSet::new(),
            manifest: tmp.path.join("Cargo.toml"),
            module: "m".to_string(),
            target: "rust".to_string(),
        };
        assert_eq!(deps_gate_error(&gate), None);
    }

    #[test]
    fn crate_assignment_merges_sibling_deps_per_member_crate() {
        let tmp = TmpRoot::new("assign");
        tmp.write(
            "a.napl",
            "---\nmodule: a\ntargets: [rust]\ncrate: shared\ndeps: [b, c]\n---\n\nA.\n",
        );
        tmp.write(
            "b.napl",
            "---\nmodule: b\ntargets: [rust]\ncrate: shared\n---\n\nB.\n",
        );
        tmp.write("c.napl", "---\nmodule: c\ntargets: [rust]\n---\n\nC.\n");
        tmp.write("d.napl", "---\nmodule: d\ntargets: [react]\n---\n\nD.\n");

        let files = find_prompt_files(&tmp.path, &[]).expect("walk");
        let assignment = crate_assignment(&files, "rust");

        assert_eq!(
            assignment.get("shared"),
            Some(&BTreeSet::from(["c".to_string()]))
        );
        assert_eq!(assignment.get("c"), Some(&BTreeSet::new()));
        assert!(!assignment.contains_key("d"));
    }

    #[test]
    fn changed_paths_reports_new_and_modified_files_sorted() {
        let before = BTreeMap::from([
            ("/b".to_string(), "1".to_string()),
            ("/c".to_string(), "1".to_string()),
        ]);
        let after = BTreeMap::from([
            ("/a".to_string(), "9".to_string()),
            ("/b".to_string(), "2".to_string()),
            ("/c".to_string(), "1".to_string()),
        ]);
        assert_eq!(
            changed_paths(&before, &after),
            vec!["/a".to_string(), "/b".to_string()]
        );
    }

    #[test]
    fn numbered_files_numbers_source_files_and_skips_the_rest() {
        let tmp = TmpRoot::new("numbered");
        tmp.write("m/src/lib.rs", "one\ntwo\n");
        tmp.write("m/Cargo.toml", "[package]\n");

        let files = vec![
            AttributedFile {
                absolute: tmp.path.join("m/src/lib.rs").to_string_lossy().into_owned(),
                target_rel: "m/src/lib.rs".to_string(),
            },
            AttributedFile {
                absolute: tmp.path.join("m/Cargo.toml").to_string_lossy().into_owned(),
                target_rel: "m/Cargo.toml".to_string(),
            },
        ];
        let (text, labels) = numbered_files(&files);

        assert_eq!(labels, vec!["m/src/lib.rs".to_string()]);
        assert_eq!(
            text,
            format!(
                "=== FILE: m/src/lib.rs ===\n{}",
                number_lines(&["one".to_string(), "two".to_string(), String::new()])
            )
        );
    }

    #[test]
    fn numbered_files_caps_the_file_count() {
        let tmp = TmpRoot::new("numbered-cap");
        let mut files = Vec::new();
        for index in 0..MAX_ATTRIBUTION_FILES + 3 {
            let rel = format!("m/src/f{index}.rs");
            tmp.write(&rel, "x\n");
            files.push(AttributedFile {
                absolute: tmp.path.join(&rel).to_string_lossy().into_owned(),
                target_rel: rel,
            });
        }
        let (_, labels) = numbered_files(&files);
        assert_eq!(labels.len(), MAX_ATTRIBUTION_FILES);
    }

    #[test]
    fn numbered_files_caps_the_line_count() {
        let tmp = TmpRoot::new("numbered-lines");
        let content: String = (0..MAX_FILE_LINES + 20)
            .map(|index| format!("line {index}\n"))
            .collect();
        tmp.write("m/src/lib.rs", &content);

        let (text, _) = numbered_files(&[AttributedFile {
            absolute: tmp.path.join("m/src/lib.rs").to_string_lossy().into_owned(),
            target_rel: "m/src/lib.rs".to_string(),
        }]);
        assert!(text.contains(&format!("line {}", MAX_FILE_LINES - 1)));
        assert!(!text.contains(&format!("line {MAX_FILE_LINES}\n")));
    }

    #[test]
    fn workspace_manifest_lists_member_dirs_plus_the_current_module() {
        let tmp = TmpRoot::new("manifest");
        tmp.write("b/Cargo.toml", "[package]\n");
        tmp.write("a/src/lib.rs", "");

        let adapter = get_adapter("rust").expect("adapter");
        refresh_workspace_manifest(&adapter, &tmp.path, Some("z")).expect("manifest");

        let expected = workspace_manifest_toml(&["b".to_string(), "z".to_string()]);
        assert_eq!(tmp.read("Cargo.toml"), expected);
    }

    #[test]
    fn workspace_manifest_is_skipped_for_non_workspace_targets() {
        let tmp = TmpRoot::new("manifest-skip");
        let adapter = get_adapter("typescript").expect("adapter");
        refresh_workspace_manifest(&adapter, &tmp.path, Some("z")).expect("manifest");
        assert!(!tmp.exists("Cargo.toml"));
    }

    #[test]
    fn declared_crate_files_list_every_grouped_module_and_dep() {
        let tmp = TmpRoot::new("crate");
        tmp.write("shared/src/b.rs", "");
        tmp.write("shared/src/lib.rs", "pub mod b;\n");

        refresh_declared_crate(
            &tmp.path,
            "shared",
            "a",
            &BTreeSet::from(["hash".to_string(), "yaml".to_string()]),
        )
        .expect("crate");

        assert_eq!(tmp.read("shared/src/lib.rs"), "pub mod a;\npub mod b;\n");
        assert_eq!(
            tmp.read("shared/Cargo.toml"),
            concat!(
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n",
                "[dependencies]\nhash = { path = \"../hash\" }\nyaml = { path = \"../yaml\" }\n"
            )
        );
    }

    #[test]
    fn declared_crate_files_end_every_refresh_locked_read_only() {
        let tmp = TmpRoot::new("crate-lock");
        tmp.write("shared/src/a.rs", "");

        refresh_declared_crate(&tmp.path, "shared", "a", &BTreeSet::new()).expect("crate");
        assert_eq!(tmp.mode("shared/src/lib.rs"), fsutil_io::READONLY_MODE);
        assert_eq!(tmp.mode("shared/Cargo.toml"), fsutil_io::READONLY_MODE);

        refresh_declared_crate(&tmp.path, "shared", "b", &BTreeSet::new()).expect("rewrite");
        assert_eq!(tmp.read("shared/src/lib.rs"), "pub mod a;\npub mod b;\n");
        assert_eq!(tmp.mode("shared/src/lib.rs"), fsutil_io::READONLY_MODE);
        assert_eq!(tmp.mode("shared/Cargo.toml"), fsutil_io::READONLY_MODE);
    }

    #[test]
    fn full_gen_writes_every_artifact_and_locks_the_files() {
        let tmp = project("full", "Return one.\n");
        let lines = generate_once(&tmp);

        assert_eq!(
            lines,
            vec![
                "gen     m (rust)".to_string(),
                "  mode: full (no prior successful gen for this target)".to_string(),
                "  attempt 1/3: running coding agent".to_string(),
                "  attempt 1/3: tests passed".to_string(),
                "  attribution attempt 1/3: 1 mapping(s) valid".to_string(),
                "  machine-layer attempt 1/2: 0 entr(ies) valid".to_string(),
                "  attributed 2 file(s) to m".to_string(),
                "  attribution: 1 mapping(s) -> .napl/attribution/m.yaml".to_string(),
                "  machine layer: 0 entr(ies) -> .napl/mapl/m.mapl".to_string(),
                "  journal: gen #1 recorded (2 file patch(es)) -> .napl/journal.jsonl".to_string(),
                "generated 1, skipped 0".to_string(),
            ]
        );

        assert_eq!(tmp.read(LIB_RS), CODE);
        assert_eq!(tmp.mode(LIB_RS), fsutil_io::READONLY_MODE);
        assert_eq!(tmp.mode(CARGO), fsutil_io::READONLY_MODE);
        assert_eq!(tmp.read(".napl/prompts-at-gen/m.md"), "Return one.\n");
        assert!(tmp.exists(".napl/ir/m.yaml"));
        assert!(tmp.exists(".napl/mapl/m.mapl"));
        assert!(tmp.read(".napl/attribution/m.yaml").contains("m/src/lib.rs"));
        assert_eq!(tmp.read(&format!("{TARGET_DIR}/AGENTS.md")), GUARD_DOC);
        assert_eq!(
            tmp.read(&format!("{TARGET_DIR}/Cargo.toml")),
            workspace_manifest_toml(&["m".to_string()])
        );

        let map = read_map(&tmp.path.join(".napl/map.json")).expect("map");
        let record = map
            .prompts
            .get("m")
            .and_then(|prompt| prompt.targets.get("rust"))
            .expect("target record");
        assert_eq!(record.files, vec![CARGO.to_string(), LIB_RS.to_string()]);
        assert!(record.prompt_hash_at_gen.is_some());

        let (journal, _) = read_journal(&tmp.path.join(".napl/journal.jsonl")).expect("journal");
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].gen, 1);
        assert_eq!(journal[0].timestamp, now());
        assert_eq!(journal[0].mode, JournalMode::Full);
        assert_eq!(journal[0].files.len(), 2);
    }

    #[test]
    fn an_unchanged_prompt_is_skipped_on_the_next_run() {
        let tmp = project("skip", "Return one.\n");
        generate_once(&tmp);
        let lines = generate_once(&tmp);

        assert_eq!(
            lines,
            vec![
                "skip    m (rust) up to date".to_string(),
                "generated 0, skipped 1".to_string(),
            ]
        );
    }

    #[test]
    fn a_module_outside_the_scope_is_neither_generated_nor_skipped() {
        let tmp = project("scope", "Return one.\n");
        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            Some("other"),
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0));
        assert_eq!(lines, vec!["generated 0, skipped 0".to_string()]);
        assert!(!tmp.exists(LIB_RS));
    }

    #[test]
    fn a_changed_prompt_regenerates_incrementally() {
        let tmp = project("incremental", "Return one.\n");
        generate_once(&tmp);
        tmp.write(PROMPT, &prompt_text("Return two.\n"));

        let agent = agent_writing(vec![("m/src/lib.rs", EDITED_CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert!(
            lines.iter().any(|line| line.starts_with("  mode: INCREMENTAL")),
            "lines: {lines:#?}"
        );
        assert!(lines.contains(
            &"  journal: gen #2 recorded (1 file patch(es)) -> .napl/journal.jsonl".to_string()
        ));
        assert_eq!(tmp.read(LIB_RS), EDITED_CODE);
        assert_eq!(tmp.mode(LIB_RS), fsutil_io::READONLY_MODE);
    }

    #[test]
    fn full_forces_a_full_regeneration_of_a_changed_prompt() {
        let tmp = project("forced-full", "Return one.\n");
        generate_once(&tmp);
        tmp.write(PROMPT, &prompt_text("Return two.\n"));

        let agent = agent_writing(vec![("m/src/lib.rs", EDITED_CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            true,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert!(lines.contains(&"  mode: full (forced --full)".to_string()));
    }

    #[test]
    fn hand_edited_generated_files_block_the_run() {
        let tmp = project("drift", "Return one.\n");
        generate_once(&tmp);
        write_writable(&tmp.path.join(LIB_RS), "pub fn f() -> u32 {\n    99\n}\n");
        tmp.write(PROMPT, &prompt_text("Return two.\n"));

        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(
            result,
            Err("gen blocked: 1 generated file(s) across 1 module(s) have drifted from their prompts for target 'rust'. Resolve the drift shown above, or pass --force to discard the edits and regenerate.".to_string())
        );
        assert!(lines
            .iter()
            .any(|line| line.starts_with("BLOCKED  drift detected")));
    }

    #[test]
    fn force_regenerates_over_drift() {
        let tmp = project("force", "Return one.\n");
        generate_once(&tmp);
        write_writable(&tmp.path.join(LIB_RS), "pub fn f() -> u32 {\n    99\n}\n");

        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            true,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert_eq!(tmp.read(LIB_RS), CODE);
    }

    #[test]
    fn failing_tests_exhaust_every_attempt() {
        let tmp = project("tests-fail", "Return one.\n");
        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &failing_tests,
        );

        assert_eq!(
            result,
            Err("code generation failed for module 'm' (rust) after 3 attempts.".to_string())
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.ends_with("tests failed"))
                .count(),
            3
        );
    }

    #[test]
    fn an_agent_failure_is_returned_unchanged() {
        let tmp = project("agent-fail", "Return one.\n");
        let agent = |_: &str, _: &Path, _: &[String]| Err("agent exploded".to_string());
        let complete = completer(EMPTY_ML_YAML);
        let (result, _) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );
        assert_eq!(result, Err("agent exploded".to_string()));
    }

    #[test]
    fn an_undeclared_sibling_dependency_fails_the_gate() {
        let tmp = project("gate-e2e", "Return one.\n");
        let agent = agent_writing(vec![
            ("m/src/lib.rs", CODE.to_string()),
            (
                "m/Cargo.toml",
                format!("{MANIFEST}\n[dependencies]\nhash = {{ path = \"../hash\" }}\n"),
            ),
        ]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(
            result,
            Err("gen failed for module 'm' (rust): the generated Cargo.toml declares a path dependency on the sibling crate 'hash', which is not declared in the prompt's `deps:` frontmatter \u{2014} declare it in `deps:` or remove the dependency.".to_string())
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.ends_with("undeclared sibling dependency in Cargo.toml"))
                .count(),
            3
        );
    }

    #[test]
    fn a_declared_sibling_dependency_passes_the_gate() {
        let tmp = TmpRoot::new("gate-declared");
        tmp.write(
            PROMPT,
            "---\nmodule: m\ntargets: [rust]\ndeps: [hash]\n---\n\nReturn one.\n",
        );
        tmp.write(
            "hash.napl",
            "---\nmodule: hash\ntargets: [rust]\n---\n\nHash.\n",
        );

        let agent = agent_writing(vec![
            ("m/src/lib.rs", CODE.to_string()),
            (
                "m/Cargo.toml",
                format!("{MANIFEST}\n[dependencies]\nhash = {{ path = \"../hash\" }}\n"),
            ),
        ]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            Some("m"),
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
    }

    #[test]
    fn a_declared_crate_groups_the_module_and_notes_it() {
        let tmp = TmpRoot::new("grouped");
        tmp.write(
            PROMPT,
            "---\nmodule: m\ntargets: [rust]\ncrate: shared\ndeps: [hash]\n---\n\nReturn one.\n",
        );
        tmp.write(
            "hash.napl",
            "---\nmodule: hash\ntargets: [rust]\n---\n\nHash.\n",
        );

        let agent = agent_writing(vec![("shared/src/m.rs", CODE.to_string())]);
        let complete = |system: &str, _: &str| {
            if system.starts_with(IR_DERIVATION_SYSTEM) {
                Ok(IR_YAML.to_string())
            } else if system.starts_with(ATTRIBUTION_SYSTEM) {
                Ok("```yaml\n- promptLines: [1, 1]\n  file: \"shared/src/m.rs\"\n  lines: [1, 1]\n  note: \"n\"\n```".to_string())
            } else {
                Ok(EMPTY_ML_YAML.to_string())
            }
        };
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            Some("m"),
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert!(lines.contains(&"  crate: m grouped into member crate 'shared' as src/m.rs (Cargo.toml + lib.rs toolchain-owned)".to_string()));
        assert_eq!(tmp.read(".napl/src/rust/shared/src/lib.rs"), "pub mod m;\n");
        assert!(tmp
            .read(".napl/src/rust/shared/Cargo.toml")
            .contains("hash = { path = \"../hash\" }"));
    }

    #[test]
    fn a_failed_attribution_marks_the_target_unattributed() {
        let tmp = project("attribution-fail", "Return one.\n");
        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = |system: &str, _: &str| {
            if system.starts_with(IR_DERIVATION_SYSTEM) {
                Ok(IR_YAML.to_string())
            } else if system.starts_with(ATTRIBUTION_SYSTEM) {
                Ok("```yaml\n[]\n```".to_string())
            } else {
                Ok(EMPTY_ML_YAML.to_string())
            }
        };
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(
            result,
            Err("gen failed for module 'm' (rust): required prompt attribution could not be derived after 3 attempts. The generated files were left unlocked and the target is marked unattributed; re-run 'napl gen rust --force' after resolving the issue. attribution derivation failed for module 'm' (rust) after 3 attempts; last validation error: attribution has no entries but the module has attributed source files".to_string())
        );
        assert!(lines.contains(&"  FAILED attribution for 'm' (rust); files left unlocked, target marked unattributed".to_string()));
        assert_eq!(tmp.mode(LIB_RS), fsutil_io::WRITABLE_MODE);

        let map = read_map(&tmp.path.join(".napl/map.json")).expect("map");
        let record = map
            .prompts
            .get("m")
            .and_then(|prompt| prompt.targets.get("rust"))
            .expect("target record");
        assert_eq!(record.unattributed, Some(true));
        assert_eq!(record.prompt_hash_at_gen, None);
    }

    #[test]
    fn a_no_op_with_a_no_op_note_leaves_the_module_clean() {
        let tmp = project("no-op-ok", "Return one.\n");
        generate_once(&tmp);
        tmp.write(PROMPT, &prompt_text("Return one, clearly.\n"));

        let idle = |_: &str, _: &Path, _: &[String]| Ok("nothing to do".to_string());
        let complete = completer(NO_OP_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &idle,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert!(lines.contains(&"  prompt changed but the agent made no source edits \u{2014} retrying once with an explicit change-required instruction".to_string()));
        assert!(lines
            .iter()
            .any(|line| line.starts_with("  no-op: prompt changed but the agent produced no edits")));
        assert!(lines.contains(
            &"  journal: gen #2 recorded (0 file patch(es)) -> .napl/journal.jsonl".to_string()
        ));
    }

    #[test]
    fn a_no_op_without_a_no_op_note_leaves_the_module_stale() {
        let tmp = project("no-op-fail", "Return one.\n");
        generate_once(&tmp);
        let prior_hash = read_map(&tmp.path.join(".napl/map.json"))
            .expect("map")
            .prompts
            .get("m")
            .and_then(|prompt| prompt.targets.get("rust"))
            .and_then(|record| record.prompt_hash_at_gen.clone())
            .expect("prior hash");
        tmp.write(PROMPT, &prompt_text("Return one, clearly.\n"));

        let idle = |_: &str, _: &Path, _: &[String]| Ok("nothing to do".to_string());
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &idle,
            &complete,
            &passing_tests,
        );

        assert_eq!(
            result,
            Err("gen failed for module 'm' (rust): the prompt changed but the coding agent made no source edits, and the machine layer produced no \"no-op\" entry explaining why nothing changed. The requested change was NOT applied and the module is left stale; refine the prompt and re-run 'napl gen rust --module m --force'.".to_string())
        );
        assert!(lines.contains(&"  FAILED no-op check for 'm' (rust); module left stale, promptHashAtGen not updated".to_string()));

        let map = read_map(&tmp.path.join(".napl/map.json")).expect("map");
        let record = map
            .prompts
            .get("m")
            .and_then(|prompt| prompt.targets.get("rust"))
            .expect("target record");
        assert_eq!(record.prompt_hash_at_gen, Some(prior_hash));
    }

    #[test]
    fn a_change_required_retry_whose_tests_fail_is_rejected() {
        let tmp = project("retry-fail", "Return one.\n");
        generate_once(&tmp);
        tmp.write(PROMPT, &prompt_text("Return two.\n"));

        let calls = RefCell::new(0usize);
        let agent = |_: &str, cwd: &Path, _: &[String]| {
            let mut calls = calls.borrow_mut();
            *calls += 1;
            if *calls > 1 {
                write_writable(&cwd.join("m/src/lib.rs"), EDITED_CODE);
            }
            Ok("done".to_string())
        };
        let tests = |_: &str, _: &[String], _: &Path| RunOutput {
            code: i32::from(*calls.borrow() > 1),
            output: "boom".to_string(),
        };
        let complete = completer(EMPTY_ML_YAML);
        let (result, _) = run_gen(&tmp.path, false, false, None, &agent, &complete, &tests);

        assert_eq!(
            result,
            Err("code generation failed for module 'm' (rust): the change-required retry produced edits but its tests did not pass.".to_string())
        );
    }

    #[test]
    fn a_failed_ir_derivation_warns_and_continues() {
        let tmp = project("ir-fail", "Return one.\n");
        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = |system: &str, _: &str| {
            if system.starts_with(IR_DERIVATION_SYSTEM) {
                Err("model offline".to_string())
            } else if system.starts_with(ATTRIBUTION_SYSTEM) {
                Ok(ATTRIBUTION_YAML.to_string())
            } else {
                Ok(EMPTY_ML_YAML.to_string())
            }
        };
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert!(lines.contains(&"  warn: IR derivation for 'm' failed (best-effort, IR skipped, gen continues): model offline".to_string()));
        assert!(!tmp.exists(".napl/ir/m.yaml"));
    }

    #[test]
    fn a_failed_machine_layer_derivation_warns_and_writes_an_empty_document() {
        let tmp = project("ml-fail", "Return one.\n");
        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = |system: &str, _: &str| {
            if system.starts_with(IR_DERIVATION_SYSTEM) {
                Ok(IR_YAML.to_string())
            } else if system.starts_with(ATTRIBUTION_SYSTEM) {
                Ok(ATTRIBUTION_YAML.to_string())
            } else {
                Err("model offline".to_string())
            }
        };
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Ok(0), "lines: {lines:#?}");
        assert!(lines.contains(&"  warn: machine-layer derivation failed (non-fatal, empty .mapl written): machine-layer derivation failed for module 'm' (rust) after 2 attempts: model offline".to_string()));
        assert!(tmp.exists(".napl/mapl/m.mapl"));
    }

    #[test]
    fn a_duplicate_module_stops_the_run() {
        let tmp = project("duplicate", "Return one.\n");
        tmp.write("copy.napl", &prompt_text("Return one.\n"));

        let agent = agent_writing(vec![("m/src/lib.rs", CODE.to_string())]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, _) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert!(result.clone().is_err());
        assert!(result.unwrap_err().contains("copy.napl"));
    }

    #[test]
    fn broken_frontmatter_is_reported_with_the_pinned_message() {
        let tmp = TmpRoot::new("frontmatter");
        tmp.write(PROMPT, "no frontmatter here\n");

        let agent = agent_writing(vec![]);
        let complete = completer(EMPTY_ML_YAML);
        let (result, _) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
        );

        assert_eq!(result, Err(MISSING_FRONTMATTER.to_string()));
    }

    #[test]
    fn an_unknown_target_is_rejected() {
        let tmp = project("unknown", "Return one.\n");
        let agent = agent_writing(vec![]);
        let complete = completer(EMPTY_ML_YAML);
        let lines = RefCell::new(Vec::new());
        let result = gen(
            &tmp.path,
            "cobol",
            false,
            false,
            None,
            Seams {
                run_agent: &agent,
                complete: &complete,
                now: &now,
                run_tests: &passing_tests,
            },
            &mut |line| lines.borrow_mut().push(line.to_string()),
        );

        assert!(result.unwrap_err().starts_with("unknown target 'cobol'"));
    }

    #[test]
    fn a_prior_attribution_for_another_target_is_ignored() {
        let tmp = TmpRoot::new("prior-attribution");
        let paths = resolve_paths(&tmp.path);
        tmp.write(
            ".napl/attribution/m.yaml",
            &attribution_to_yaml(&Attribution {
                module: "m".to_string(),
                target: "react".to_string(),
                entries: vec![AttributionEntry {
                    prompt_lines: LineRange::new(1, 1),
                    file: "m/src/lib.rs".to_string(),
                    lines: LineRange::new(1, 1),
                    note: "n".to_string(),
                }],
            }),
        );

        assert!(load_prior_attribution(&paths, "m", "rust").is_none());
        assert!(load_prior_attribution(&paths, "m", "react").is_some());
    }

    #[test]
    fn the_public_entry_point_surfaces_the_agent_error() {
        let tmp = project("public", "Return one.\n");
        let result = run(
            &tmp.path,
            "rust",
            false,
            false,
            None,
            &|_, _, _| Err("no engine configured".to_string()),
            &|_, _| Ok(String::new()),
            &now,
        );
        assert_eq!(result, Err("no engine configured".to_string()));
    }
}
