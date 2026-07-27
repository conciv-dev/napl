//! The `napl gen <target>` command over the content-addressed store.
//!
//! The I/O skeleton of the generator: it runs the coding agent that writes
//! target code from prompts, gates each module on its test command, locks the
//! accepted files, derives the IR, the span attribution, and the machine layer,
//! and records every accepted gen as a real commit into the NAPL
//! content-addressed store. Every path reads or writes the real filesystem,
//! spawns a subprocess, drives the coding agent, or commits store objects, so
//! this module declares no given/expect corpus.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};
use std::thread::sleep;
use std::time::Duration;

use body_lines::{number_lines, prompt_body_lines};
use discovery_core::{declared_crate, find_duplicate_module, module_paths_from};
use drift::{format_gen_drift_report, DriftReason, DriftedFile, ModuleDrift};
use extensions::machine_extension_for_prompt;
use gen_attribution_check::assert_attribution_sane;
use gen_classify::{first_meaningful_line, is_source_file, split_body_lines};
use gen_mode::{can_incremental, full_mode_message, incremental_mode_message, FullModeReason};
use guard::{GUARD_DOC, GUARD_FILE_NAMES};
use hash::content_hash;
use incremental::{diff_body_lines, incremental_unlock_list, select_intersecting_entries};
use parse_output::extract_yaml;
use paths_core::{rel_to, resolve_paths, NaplPaths};
use paths_walk::find_prompt_files;
use process_run::{run_command, RunOutput, UsageRecord};
use prompts::{
    build_agent_task, build_attribution_repair, build_attribution_user, build_change_required_retry,
    build_incremental_task, build_ir_derivation_user, build_ml_derivation_user, DepSummary,
    IncrementalTaskInput, ATTRIBUTION_SYSTEM, IR_DERIVATION_SYSTEM, ML_DERIVATION_SYSTEM,
    YAML_STRICTNESS,
};
use schemas_attribution::{
    parse_attribution_entries, validate_attribution, Attribution, GeneratedBy,
};
use schemas_frontmatter::{parse_frontmatter, Frontmatter, FrontmatterError};
use schemas_ir::validate_ir;
use schemas_map::{
    record_attribution, record_unattributed, AttributionInput, FileInput, NaplMap,
    UnattributedInput,
};
use schemas_ml::{parse_ml_entries, validate_ml, Ml, MlEntry, MlKind};
use snapshot_filter::{make_filter, SnapshotFilter};
use snapshot_io::snapshot_hashes;
use state_io::{load_prompt_aliases, read_map};
use store_hash::ObjectKind;
use store_objects::{
    validate_event, validate_module_state, validate_snapshot, AttemptUsage, AuditFields,
    DerivationFields, DerivationOutcome, Event, EventPayload, GenFields, GenMode, GenOutcome,
    ModuleState, MoveFields, ReconcileFields, RootEntry, Snapshot, StateRef, TargetArtifacts,
    TokenUsage,
};
use store_reduce::{BundleMode, Classification, ObjectProvider, Observed, ReduceError};
use store_tree::{BuiltTree, EntryKind, Tree, TreeChange, TreeFile, FILE_MODE};
use store_txn_core::{plan_install_steps, CommitMarker};
use targets::{get_adapter, workspace_manifest_toml, TargetAdapter};
use yaml::{attribution_to_yaml, ir_to_yaml, ml_to_yaml};

/// The maximum number of code-generation attempts per module, and the maximum
/// number of attribution derivation attempts.
const MAX_ATTEMPTS: usize = 3;

/// The maximum number of source files fed to attribution and IR derivation.
const MAX_ATTRIBUTION_FILES: usize = 24;

/// The maximum number of lines taken from any one source file when numbering it.
const MAX_FILE_LINES: usize = 500;

/// The no-captured-bundle sentinel: a well-formed object name no consumer
/// dereferences.
const NO_BUNDLE: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The genesis event-head sentinel and the genesis snapshot parent.
const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The bounded number of compare-and-set attempts one commit rebases through.
const MAX_COMMIT_ATTEMPTS: u32 = 8;

/// The named lock held across the install of a landed commit, the same lock
/// `store_io::recover` holds while it installs.
const INSTALL_LOCK: &str = "install";

/// The bounded number of attempts the install lock is acquired through when a
/// live owner holds it.
const INSTALL_LOCK_ATTEMPTS: u32 = 50;

/// The fixed interval waited between two install-lock acquire attempts.
const INSTALL_LOCK_WAIT: Duration = Duration::from_millis(20);

/// The lock name a run that gens every module of a target contends on.
const WHOLE_TARGET_LOCK: &str = "gen";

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

fn store_message(error: store_io::StoreIoError) -> String {
    match error {
        store_io::StoreIoError::Io(context)
        | store_io::StoreIoError::Integrity(context)
        | store_io::StoreIoError::Corrupt(context) => context,
        store_io::StoreIoError::HeadConflict { expected, found } => format!(
            "head conflict: expected {expected}, found {found}",
            expected = expected.unwrap_or_default(),
            found = found.unwrap_or_default(),
        ),
    }
}

fn reduce_message(error: ReduceError) -> String {
    match error {
        ReduceError::CorruptObject(name) | ReduceError::MissingObject(name) => name,
        ReduceError::UnsupportedForLegacy => "unsupported for a legacy state".to_string(),
    }
}

/// The injected coding-agent run: the task text, the working directory the
/// agent runs in, the resolved model this attempt runs on, and the agent's
/// allowed-tools list, yielding the captured output and the engine's usage.
type RunAgent<'a> =
    &'a dyn Fn(&str, &Path, &str, &[String]) -> Result<(String, UsageRecord), String>;

/// The behaviors this command cannot reach from its own crate, plus the
/// test-command runner the CLI wires to a real subprocess.
struct Seams<'a> {
    run_agent: RunAgent<'a>,
    complete: &'a dyn Fn(&str, &str) -> Result<String, String>,
    now: &'a dyn Fn() -> String,
    run_tests: &'a dyn Fn(&str, &[String], &Path) -> RunOutput,
    is_alive: &'a dyn Fn(u64) -> bool,
    batch_id: &'a str,
    engine: &'a str,
    cli_model: Option<&'a str>,
    lock_model: &'a str,
    this_host: &'a str,
}

const SOURCE_CLI_FLAG: &str = "cli-flag";

const SOURCE_FRONTMATTER: &str = "frontmatter";

const SOURCE_LOCK: &str = "lock";

const OUTCOME_OK: &str = "ok";

const OUTCOME_DEPS_GATE: &str = "deps-gate";

const OUTCOME_TESTS_FAILED: &str = "tests-failed";

#[derive(Debug, Clone)]
struct ModelChoice {
    model: String,
    source: String,
}

fn resolve_model(
    cli_model: Option<&str>,
    frontmatter_model: Option<&str>,
    lock_model: &str,
) -> ModelChoice {
    let layered = [
        (cli_model, SOURCE_CLI_FLAG),
        (frontmatter_model, SOURCE_FRONTMATTER),
    ];
    for (candidate, source) in layered {
        if let Some(value) = candidate {
            if !value.trim().is_empty() {
                return ModelChoice {
                    model: value.to_string(),
                    source: source.to_string(),
                };
            }
        }
    }
    ModelChoice {
        model: lock_model.to_string(),
        source: SOURCE_LOCK.to_string(),
    }
}

fn attempt_usage(
    attempt: usize,
    choice: &ModelChoice,
    outcome: &str,
    capture: &UsageRecord,
) -> AttemptUsage {
    AttemptUsage {
        attempt: u32::try_from(attempt).unwrap_or(u32::MAX),
        outcome: outcome.to_string(),
        requested_model: choice.model.clone(),
        resolved_model: capture.resolved_model.clone(),
        source: choice.source.clone(),
        engine: capture.engine.clone(),
        tokens: TokenUsage {
            input: capture.input_tokens,
            output: capture.output_tokens,
            cache_read: (capture.cache_read_tokens != 0).then_some(capture.cache_read_tokens),
            cache_write: (capture.cache_write_tokens != 0).then_some(capture.cache_write_tokens),
        },
        cost_usd: capture.cost_usd.clone(),
        duration_ms: capture.duration_ms,
        num_turns: capture.num_turns,
    }
}

fn fractional_digits(cost: &str) -> usize {
    cost.split_once('.').map(|(_, tail)| tail.len()).unwrap_or(0)
}

fn scaled_cost(cost: &str, scale: usize) -> i128 {
    let (whole, fraction) = cost.split_once('.').unwrap_or((cost, ""));
    let mut digits = String::from(whole);
    digits.push_str(fraction);
    for _ in fraction.len()..scale {
        digits.push('0');
    }
    digits.parse::<i128>().unwrap_or(0)
}

fn render_scaled(total: i128, scale: usize) -> String {
    if total == 0 {
        return "0".to_string();
    }
    let digits = total.to_string();
    if scale == 0 {
        return digits;
    }
    let padded = format!("{digits:0>width$}", width = scale + 1);
    let split = padded.len() - scale;
    let mut rendered = format!("{}.{}", &padded[..split], &padded[split..]);
    while rendered.ends_with('0') {
        rendered.pop();
    }
    if rendered.ends_with('.') {
        rendered.pop();
    }
    rendered
}

fn sum_costs(usage: &[AttemptUsage]) -> String {
    let costs: Vec<&str> = usage
        .iter()
        .filter_map(|record| record.cost_usd.as_deref())
        .collect();
    let scale = costs.iter().map(|cost| fractional_digits(cost)).max();
    let Some(scale) = scale else {
        return "0".to_string();
    };
    let total: i128 = costs.iter().map(|cost| scaled_cost(cost, scale)).sum();
    render_scaled(total, scale)
}

fn generated_by(
    usage: &[AttemptUsage],
    choice: &ModelChoice,
    engine: &str,
    timestamp: String,
) -> GeneratedBy {
    GeneratedBy {
        requested_model: choice.model.clone(),
        resolved_model: usage
            .iter()
            .rev()
            .find(|record| !record.resolved_model.is_empty())
            .map(|record| record.resolved_model.clone())
            .unwrap_or_default(),
        source: choice.source.clone(),
        engine: engine.to_string(),
        attempts: u32::try_from(usage.len()).unwrap_or(u32::MAX),
        input_tokens: usage.iter().map(|record| record.tokens.input).sum(),
        output_tokens: usage.iter().map(|record| record.tokens.output).sum(),
        cache_read_tokens: usage
            .iter()
            .map(|record| record.tokens.cache_read.unwrap_or(0))
            .sum(),
        cache_write_tokens: usage
            .iter()
            .map(|record| record.tokens.cache_write.unwrap_or(0))
            .sum(),
        cost_usd: sum_costs(usage),
        duration_ms: usage.iter().map(|record| record.duration_ms).sum(),
        num_turns: usage.iter().map(|record| record.num_turns).sum(),
        timestamp,
    }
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

/// Whether `path` belongs to the module's own crate directory under the target.
fn module_owned(run: &GenRun, member_dir: &str, path: &Path) -> bool {
    if !run.adapter.workspace_layout {
        return true;
    }
    let rel = posix_rel(&run.target_dir, path);
    rel == member_dir || rel.starts_with(&format!("{member_dir}/"))
}

/// Parse a YAML document into a `serde_json::Value`.
fn yaml_to_json(text: &str) -> Result<serde_json::Value, String> {
    let value: serde_yaml::Value = serde_yaml::from_str(text).map_err(|err| err.to_string())?;
    serde_json::to_value(value).map_err(|err| err.to_string())
}

/// The state artifacts an advancing gen commit publishes.
#[derive(Debug, Clone)]
pub struct GenArtifacts {
    /// The raw prompt bytes that become the module's prompt blob.
    pub prompt: Vec<u8>,
    /// The block index segmented from the prompt.
    pub block_index: store_blocks::BlockIndex,
    /// The generated tree, keyed by target-directory-relative paths.
    pub generated_tree: BuiltTree,
    /// The payload of every generated file the tree names.
    pub file_blobs: Vec<Vec<u8>>,
    /// The attribution document, absent when the target is unattributed.
    pub attribution: Option<store_diff::Attribution>,
    /// The machine-layer document's bytes.
    pub mapl: Option<Vec<u8>>,
    /// The contract-level IR document's bytes.
    pub ir: Option<Vec<u8>>,
    /// The task-bundle blob's bytes.
    pub task_bundle: Vec<u8>,
}

/// A code-generation event's commit inputs.
#[derive(Debug, Clone)]
pub struct GenCommit {
    pub module: String,
    pub target: String,
    /// The state artifacts an advancing gen publishes; absent on a
    /// non-advancing failed gen.
    pub artifacts: Option<GenArtifacts>,
    pub mode: GenMode,
    pub outcome: GenOutcome,
    pub attempts: u32,
    pub diagnostics: Vec<String>,
    pub attempt_id: String,
    /// The per-attempt coding-agent usage this gen accumulated, burned attempts
    /// included; empty when the run captured none.
    pub usage: Vec<AttemptUsage>,
}

/// An IR, machine-layer, or attribution derivation event's commit inputs.
#[derive(Debug, Clone)]
pub struct DerivationCommit {
    pub module: String,
    pub target: Option<String>,
    pub derivation: String,
    pub outcome: DerivationOutcome,
    pub attempts: u32,
    pub error: String,
    pub diagnostics: Vec<String>,
    pub attempt_id: String,
}

/// An `audit` no-op event's commit inputs.
#[derive(Debug, Clone)]
pub struct AuditCommit {
    pub module: String,
    pub target: String,
    pub noop: bool,
    pub attempt_id: String,
}

/// What one commit records.
#[derive(Debug, Clone)]
pub enum EventCommit {
    /// A code-generation event, advancing `Ok` or non-advancing `Failed`; this
    /// module never produces an `Interrupted` gen event.
    Gen(GenCommit),
    /// A derivation event.
    Derivation(DerivationCommit),
    /// An `audit` no-op event.
    Audit(AuditCommit),
    /// A relocation heal, carrying exactly the `healing_io::MoveCommit` fields.
    Move {
        module: String,
        target: String,
        healed_tree: BuiltTree,
        context: String,
    },
    /// A drift reconcile, mirroring the reconcile shell's commit fields.
    Reconcile {
        module: String,
        target: String,
        prompt_file: String,
        accepted_files: Vec<(String, String)>,
        drift_summary: String,
        amended_prompt: String,
    },
}

impl EventCommit {
    fn module(&self) -> &str {
        match self {
            EventCommit::Gen(commit) => &commit.module,
            EventCommit::Derivation(commit) => &commit.module,
            EventCommit::Audit(commit) => &commit.module,
            EventCommit::Move { module, .. } | EventCommit::Reconcile { module, .. } => module,
        }
    }

    fn target(&self) -> Option<&str> {
        match self {
            EventCommit::Gen(commit) => Some(&commit.target),
            EventCommit::Derivation(commit) => commit.target.as_deref(),
            EventCommit::Audit(commit) => Some(&commit.target),
            EventCommit::Move { target, .. } | EventCommit::Reconcile { target, .. } => Some(target),
        }
    }

    fn attempt_id(&self) -> Option<&str> {
        match self {
            EventCommit::Gen(commit) => Some(&commit.attempt_id),
            EventCommit::Derivation(commit) => Some(&commit.attempt_id),
            EventCommit::Audit(commit) => Some(&commit.attempt_id),
            EventCommit::Move { .. } | EventCommit::Reconcile { .. } => None,
        }
    }

    fn publishes_state(&self) -> bool {
        match self {
            EventCommit::Gen(commit) => commit.artifacts.is_some(),
            EventCommit::Derivation(_) | EventCommit::Audit(_) => false,
            EventCommit::Move { .. } | EventCommit::Reconcile { .. } => true,
        }
    }
}

/// The module's committed state at HEAD, read straight from the HEAD snapshot.
struct HeadState {
    head: Option<String>,
    seq: u64,
    root: BTreeMap<String, RootEntry>,
    entry: Option<RootEntry>,
}

fn read_head_state<P: ObjectProvider>(provider: &P, module: &str) -> Result<HeadState, String> {
    let Some(head) = provider.head_snapshot_hash() else {
        return Ok(HeadState {
            head: None,
            seq: 0,
            root: BTreeMap::new(),
            entry: None,
        });
    };
    let bytes = provider
        .object_bytes(&head)
        .ok_or_else(|| format!("missing head snapshot {head}"))?;
    let verified = store_hash::verify_object(&head, &bytes)
        .map_err(|_| format!("corrupt head snapshot {head}"))?;
    let value: serde_json::Value = serde_json::from_slice(&verified.payload)
        .map_err(|_| format!("corrupt head snapshot {head}"))?;
    let snapshot =
        validate_snapshot(value).map_err(|_| format!("invalid head snapshot {head}"))?;
    let entry = snapshot.root.get(module).cloned();
    Ok(HeadState {
        head: Some(head),
        seq: snapshot.seq,
        root: snapshot.root,
        entry,
    })
}

fn head_module_state<P: ObjectProvider>(
    provider: &P,
    head: &HeadState,
) -> Result<Option<ModuleState>, String> {
    let Some(entry) = &head.entry else {
        return Ok(None);
    };
    let name = &entry.module_state;
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| format!("missing module state {name}"))?;
    let verified =
        store_hash::verify_object(name, &bytes).map_err(|_| format!("corrupt module state {name}"))?;
    let value: serde_json::Value = serde_json::from_slice(&verified.payload)
        .map_err(|_| format!("corrupt module state {name}"))?;
    validate_module_state(value)
        .map(Some)
        .map_err(|_| format!("invalid module state {name}"))
}

fn publish(
    store_root: &Path,
    kind: ObjectKind,
    payload: &[u8],
    owner: &str,
) -> Result<String, String> {
    store_io::publish_object(store_root, kind, payload, owner).map_err(store_message)
}

fn publish_json(
    store_root: &Path,
    kind: ObjectKind,
    value: &serde_json::Value,
    owner: &str,
) -> Result<String, String> {
    publish(store_root, kind, &store_hash::canonical_json(value), owner)
}

fn publish_tree(store_root: &Path, tree: &BuiltTree, owner: &str) -> Result<(), String> {
    for object in tree.objects.values() {
        let value = serde_json::to_value(object).map_err(|err| err.to_string())?;
        store_tree::validate_tree(value.clone()).map_err(|err| format!("{err:?}"))?;
        publish_json(store_root, ObjectKind::Tree, &value, owner)?;
    }
    Ok(())
}

fn load_blob_text<P: ObjectProvider>(provider: &P, name: &str) -> Result<Option<String>, String> {
    let Some(bytes) = provider.object_bytes(name) else {
        return Ok(None);
    };
    let verified =
        store_hash::verify_object(name, &bytes).map_err(|_| format!("corrupt blob {name}"))?;
    if verified.kind != ObjectKind::Blob {
        return Err(format!("corrupt blob {name}"));
    }
    Ok(String::from_utf8(verified.payload).ok())
}

/// One directory level of a stored tree, resolved through the provider.
fn load_tree<P: ObjectProvider>(provider: &P, name: &str) -> Result<Tree, String> {
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| format!("missing tree {name}"))?;
    let verified =
        store_hash::verify_object(name, &bytes).map_err(|_| format!("corrupt tree {name}"))?;
    let value: serde_json::Value =
        serde_json::from_slice(&verified.payload).map_err(|_| format!("corrupt tree {name}"))?;
    store_tree::validate_tree(value).map_err(|_| format!("invalid tree {name}"))
}

fn collect_tree_objects<P: ObjectProvider>(
    provider: &P,
    name: &str,
    objects: &mut BTreeMap<String, Tree>,
) -> Result<(), String> {
    if objects.contains_key(name) {
        return Ok(());
    }
    let tree = load_tree(provider, name)?;
    objects.insert(name.to_string(), tree.clone());
    for entry in &tree.entries {
        if entry.kind == EntryKind::Dir {
            collect_tree_objects(provider, &entry.hash, objects)?;
        }
    }
    Ok(())
}

/// Every leaf of a stored tree, as its slash-joined path paired with its blob
/// name, in ascending path order.
fn tree_leaves<P: ObjectProvider>(
    provider: &P,
    name: &str,
    prefix: &str,
    leaves: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let tree = load_tree(provider, name)?;
    for entry in &tree.entries {
        let path = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{prefix}/{name}", name = entry.name)
        };
        match entry.kind {
            EntryKind::File => leaves.push((path, entry.hash.clone())),
            EntryKind::Dir => tree_leaves(provider, &entry.hash, &path, leaves)?,
        }
    }
    Ok(())
}

fn head_leaves<P: ObjectProvider>(
    provider: &P,
    head: &HeadState,
    target: &str,
) -> Result<Vec<(String, String)>, String> {
    let Some(state) = head_module_state(provider, head)? else {
        return Ok(Vec::new());
    };
    let Some(artifacts) = state.targets.get(target) else {
        return Ok(Vec::new());
    };
    let mut leaves = Vec::new();
    tree_leaves(provider, &artifacts.generated_tree, "", &mut leaves)?;
    Ok(leaves)
}

/// The blob object name of a generated file's current bytes on disk.
fn observed_blob(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| store_hash::object_name(ObjectKind::Blob, &bytes))
}

/// The module's working generated tree root over the paths HEAD names, or
/// `None` when HEAD names no tree or a named file is gone.
fn observed_tree<P: ObjectProvider>(
    provider: &P,
    head: &HeadState,
    target_dir: &Path,
    target: &str,
) -> Result<Option<String>, String> {
    let leaves = head_leaves(provider, head, target)?;
    if leaves.is_empty() {
        return Ok(None);
    }
    let mut files = Vec::with_capacity(leaves.len());
    for (path, _) in &leaves {
        let Some(hash) = observed_blob(&target_dir.join(path)) else {
            return Ok(None);
        };
        files.push(TreeFile {
            path: path.clone(),
            hash,
            mode: FILE_MODE,
        });
    }
    let built = store_tree::build_tree(&files).map_err(|err| format!("{err:?}"))?;
    Ok(Some(built.root))
}

/// The published state a commit's content objects add up to.
struct PublishedState {
    state_name: String,
    tree_diff: Vec<TreeChange>,
    task_bundle: Option<String>,
}

fn merged_state(
    prior: Option<&ModuleState>,
    prompt_blob: String,
    block_index: String,
    mapl: Option<String>,
    ir: Option<String>,
    target: &str,
    artifacts: TargetArtifacts,
) -> ModuleState {
    let mut targets = prior.map(|state| state.targets.clone()).unwrap_or_default();
    targets.insert(target.to_string(), artifacts);
    ModuleState {
        prompt_blob,
        block_index,
        mapl,
        ir,
        targets,
    }
}

fn publish_state(
    store_root: &Path,
    state: &ModuleState,
    owner: &str,
) -> Result<String, String> {
    let value = serde_json::to_value(state).map_err(|err| err.to_string())?;
    validate_module_state(value.clone()).map_err(|err| format!("{err:?}"))?;
    publish_json(store_root, ObjectKind::ModuleState, &value, owner)
}

fn tree_diff_of<P: ObjectProvider>(
    provider: &P,
    prior_root: Option<&str>,
    built: &BuiltTree,
) -> Result<Vec<TreeChange>, String> {
    let mut objects = built.objects.clone();
    if let Some(prior) = prior_root {
        collect_tree_objects(provider, prior, &mut objects)?;
    }
    store_tree::diff_trees(prior_root, Some(&built.root), &objects)
        .map_err(|err| format!("{err:?}"))
}

/// The store's ownership document for a derived attribution.
fn ownership_document(attribution: &Attribution) -> store_diff::Attribution {
    store_diff::Attribution {
        module: attribution.module.clone(),
        target: attribution.target.clone(),
        entries: attribution
            .entries
            .iter()
            .map(|entry| store_diff::OwnershipEntry {
                prompt_lines: [entry.prompt_lines.start, entry.prompt_lines.end],
                file: entry.file.clone(),
                lines: [entry.lines.start, entry.lines.end],
                note: entry.note.clone(),
            })
            .collect(),
    }
}

fn block_index_of(prompt: &[u8]) -> store_blocks::BlockIndex {
    let text = String::from_utf8_lossy(prompt);
    store_blocks::segment(&text, store_blocks::SEG_VERSION)
}

fn publish_block_index(
    store_root: &Path,
    index: &store_blocks::BlockIndex,
    owner: &str,
) -> Result<String, String> {
    let value = serde_json::to_value(index).map_err(|err| err.to_string())?;
    store_blocks::validate_block_index(value.clone()).map_err(|err| format!("{err:?}"))?;
    publish_json(store_root, ObjectKind::BlockIndex, &value, owner)
}

fn publish_commit_state<P: ObjectProvider>(
    store_root: &Path,
    provider: &P,
    owner: &str,
    head: &HeadState,
    commit: &EventCommit,
) -> Result<Option<PublishedState>, String> {
    if !commit.publishes_state() {
        return Ok(None);
    }
    let prior = head_module_state(provider, head)?;
    let prior_tree = |target: &str| -> Option<String> {
        prior
            .as_ref()
            .and_then(|state| state.targets.get(target))
            .map(|artifacts| artifacts.generated_tree.clone())
    };

    match commit {
        EventCommit::Gen(gen) => {
            let Some(artifacts) = &gen.artifacts else {
                return Ok(None);
            };
            for blob in &artifacts.file_blobs {
                publish(store_root, ObjectKind::Blob, blob, owner)?;
            }
            let prompt_blob = publish(store_root, ObjectKind::Blob, &artifacts.prompt, owner)?;
            let block_index = publish_block_index(store_root, &artifacts.block_index, owner)?;
            publish_tree(store_root, &artifacts.generated_tree, owner)?;
            let attribution = match &artifacts.attribution {
                Some(document) => {
                    let value = serde_json::to_value(document).map_err(|err| err.to_string())?;
                    store_diff::validate_attribution(value.clone())
                        .map_err(|err| format!("{err:?}"))?;
                    Some(publish_json(store_root, ObjectKind::Blob, &value, owner)?)
                }
                None => None,
            };
            let mapl = match &artifacts.mapl {
                Some(bytes) => Some(publish(store_root, ObjectKind::Blob, bytes, owner)?),
                None => None,
            };
            let ir = match &artifacts.ir {
                Some(bytes) => Some(publish(store_root, ObjectKind::Blob, bytes, owner)?),
                None => None,
            };
            let task_bundle =
                publish(store_root, ObjectKind::Blob, &artifacts.task_bundle, owner)?;
            let state = merged_state(
                prior.as_ref(),
                prompt_blob,
                block_index,
                mapl,
                ir,
                &gen.target,
                TargetArtifacts {
                    generated_tree: artifacts.generated_tree.root.clone(),
                    attribution,
                },
            );
            let tree_diff = tree_diff_of(
                provider,
                prior_tree(&gen.target).as_deref(),
                &artifacts.generated_tree,
            )?;
            Ok(Some(PublishedState {
                state_name: publish_state(store_root, &state, owner)?,
                tree_diff,
                task_bundle: Some(task_bundle),
            }))
        }
        EventCommit::Derivation(_) | EventCommit::Audit(_) => Ok(None),
        EventCommit::Move {
            target,
            healed_tree,
            ..
        } => {
            let Some(prior_state) = prior.as_ref() else {
                return Ok(None);
            };
            publish_tree(store_root, healed_tree, owner)?;
            let attribution = prior_state
                .targets
                .get(target)
                .and_then(|artifacts| artifacts.attribution.clone());
            let state = merged_state(
                prior.as_ref(),
                prior_state.prompt_blob.clone(),
                prior_state.block_index.clone(),
                prior_state.mapl.clone(),
                prior_state.ir.clone(),
                target,
                TargetArtifacts {
                    generated_tree: healed_tree.root.clone(),
                    attribution,
                },
            );
            let tree_diff = tree_diff_of(provider, prior_tree(target).as_deref(), healed_tree)?;
            Ok(Some(PublishedState {
                state_name: publish_state(store_root, &state, owner)?,
                tree_diff,
                task_bundle: None,
            }))
        }
        EventCommit::Reconcile {
            target,
            accepted_files,
            amended_prompt,
            ..
        } => {
            let prefix = format!(".napl/src/{target}/");
            let mut files = Vec::with_capacity(accepted_files.len());
            for (path, content) in accepted_files {
                let bytes = content.as_bytes().to_vec();
                let hash = publish(store_root, ObjectKind::Blob, &bytes, owner)?;
                let tree_path = path.strip_prefix(&prefix).unwrap_or(path).to_string();
                files.push(TreeFile {
                    path: tree_path,
                    hash,
                    mode: FILE_MODE,
                });
            }
            let built = store_tree::build_tree(&files).map_err(|err| format!("{err:?}"))?;
            publish_tree(store_root, &built, owner)?;
            let prompt_bytes = amended_prompt.as_bytes().to_vec();
            let prompt_blob = publish(store_root, ObjectKind::Blob, &prompt_bytes, owner)?;
            let index = block_index_of(&prompt_bytes);
            let block_index = publish_block_index(store_root, &index, owner)?;
            let state = merged_state(
                prior.as_ref(),
                prompt_blob,
                block_index,
                prior.as_ref().and_then(|state| state.mapl.clone()),
                prior.as_ref().and_then(|state| state.ir.clone()),
                target,
                TargetArtifacts {
                    generated_tree: built.root.clone(),
                    attribution: None,
                },
            );
            let tree_diff = tree_diff_of(provider, prior_tree(target).as_deref(), &built)?;
            Ok(Some(PublishedState {
                state_name: publish_state(store_root, &state, owner)?,
                tree_diff,
                task_bundle: None,
            }))
        }
    }
}

fn commit_payload(
    store_root: &Path,
    owner: &str,
    commit: &EventCommit,
    published: Option<&PublishedState>,
) -> Result<EventPayload, String> {
    match commit {
        EventCommit::Gen(gen) => Ok(EventPayload::Gen(GenFields {
            mode: gen.mode,
            outcome: gen.outcome,
            attempts: gen.attempts,
            task_bundle: published
                .and_then(|state| state.task_bundle.clone())
                .unwrap_or_else(|| NO_BUNDLE.to_string()),
            diagnostics: gen.diagnostics.clone(),
            provenance: None,
            usage: gen.usage.clone(),
        })),
        EventCommit::Derivation(derivation) => Ok(EventPayload::Derivation(DerivationFields {
            derivation: derivation.derivation.clone(),
            outcome: derivation.outcome,
            attempts: derivation.attempts,
            error: derivation.error.clone(),
            diagnostic: None,
            diagnostics: derivation.diagnostics.clone(),
            provenance: None,
        })),
        EventCommit::Audit(audit) => Ok(EventPayload::Audit(AuditFields { noop: audit.noop })),
        EventCommit::Move { context, .. } => Ok(EventPayload::Move(MoveFields {
            context: context.clone(),
        })),
        EventCommit::Reconcile {
            drift_summary,
            amended_prompt,
            ..
        } => {
            let amendment_bundle = publish(
                store_root,
                ObjectKind::Blob,
                amended_prompt.as_bytes(),
                owner,
            )?;
            Ok(EventPayload::Reconcile(ReconcileFields {
                drift_summary: drift_summary.clone(),
                amendment_bundle,
            }))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn commit_event_core<P: ObjectProvider>(
    store_root: &Path,
    live_tree: &Path,
    provider: &P,
    batch_id: &str,
    engine: &str,
    now: &dyn Fn() -> String,
    this_host: &str,
    is_alive: &dyn Fn(u64) -> bool,
    commit: &EventCommit,
    on_before_attempt: &mut dyn FnMut(&Path, u32),
) -> Result<(u64, usize), String> {
    let module = commit.module().to_string();
    let base = read_head_state(provider, &module)?;
    let published = publish_commit_state(store_root, provider, batch_id, &base, commit)?;
    let advances = published.is_some();
    let tree_diff = published
        .as_ref()
        .map(|state| state.tree_diff.clone())
        .unwrap_or_default();
    let base_entry = base.entry.clone();

    let mut current = base;
    let mut attempt = 0u32;
    loop {
        on_before_attempt(store_root, attempt);
        let (ordinal, snapshot_name) = build_rebased_commit(
            store_root,
            batch_id,
            engine,
            now,
            commit,
            &module,
            &current,
            published.as_ref(),
            &tree_diff,
        )?;
        match store_io::compare_and_set_head(store_root, current.head.as_deref(), &snapshot_name) {
            Ok(()) => {
                land_commit(
                    store_root,
                    live_tree,
                    &snapshot_name,
                    advances,
                    this_host,
                    is_alive,
                )?;
                return Ok((ordinal, tree_diff.len()));
            }
            Err(store_io::StoreIoError::HeadConflict { expected, found }) => {
                let conflict = store_message(store_io::StoreIoError::HeadConflict {
                    expected,
                    found,
                });
                attempt += 1;
                if attempt >= MAX_COMMIT_ATTEMPTS {
                    return Err(conflict);
                }
                let next = read_head_state(provider, &module)?;
                if next.entry != base_entry {
                    return Err(conflict);
                }
                store_io::delete_commit_marker(store_root, &snapshot_name).map_err(store_message)?;
                current = next;
            }
            Err(other) => return Err(store_message(other)),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_rebased_commit(
    store_root: &Path,
    batch_id: &str,
    engine: &str,
    now: &dyn Fn() -> String,
    commit: &EventCommit,
    module: &str,
    head: &HeadState,
    published: Option<&PublishedState>,
    tree_diff: &[TreeChange],
) -> Result<(u64, String), String> {
    let state_before = head
        .entry
        .as_ref()
        .map(|entry| StateRef::State(entry.module_state.clone()));
    let state_after = match published {
        Some(state) => Some(StateRef::State(state.state_name.clone())),
        None => state_before.clone(),
    };
    let ordinal = head.seq + 1;
    let parents = match &head.entry {
        Some(entry) if entry.event_head != GENESIS => vec![entry.event_head.clone()],
        _ => Vec::new(),
    };

    let event = Event {
        parents,
        module: module.to_string(),
        target: commit.target().map(str::to_string),
        ordinal,
        timestamp: now(),
        engine: engine.to_string(),
        state_before,
        state_after,
        payload: commit_payload(store_root, batch_id, commit, published)?,
        attempt_id: commit.attempt_id().map(str::to_string),
    };
    let event_value = serde_json::to_value(&event).map_err(|err| err.to_string())?;
    validate_event(event_value.clone()).map_err(|err| format!("{err:?}"))?;
    let event_name = publish_json(store_root, ObjectKind::Event, &event_value, batch_id)?;

    let mut root = head.root.clone();
    let state_name = published
        .map(|state| state.state_name.clone())
        .or_else(|| head.entry.as_ref().map(|entry| entry.module_state.clone()));
    if let Some(module_state) = state_name {
        root.insert(
            module.to_string(),
            RootEntry {
                module_state,
                event_head: event_name,
            },
        );
    }
    let snapshot = Snapshot {
        parents: vec![head
            .head
            .clone()
            .unwrap_or_else(|| GENESIS.to_string())],
        seq: ordinal,
        root,
    };
    let snapshot_value = serde_json::to_value(&snapshot).map_err(|err| err.to_string())?;
    validate_snapshot(snapshot_value.clone()).map_err(|err| format!("{err:?}"))?;
    let snapshot_name =
        publish_json(store_root, ObjectKind::Snapshot, &snapshot_value, batch_id)?;

    store_io::write_commit_marker(
        store_root,
        &CommitMarker {
            domain: module.to_string(),
            owner: batch_id.to_string(),
            snapshot: snapshot_name.clone(),
            steps: plan_install_steps(tree_diff),
        },
    )
    .map_err(store_message)?;

    Ok((ordinal, snapshot_name))
}

fn land_commit(
    store_root: &Path,
    live_tree: &Path,
    snapshot_name: &str,
    advances: bool,
    this_host: &str,
    is_alive: &dyn Fn(u64) -> bool,
) -> Result<(), String> {
    let guard = acquire_install_lock(store_root, this_host, is_alive)?;
    let installed = install_landed(store_root, live_tree, snapshot_name, advances);
    let released = store_io::release_lock(guard).map_err(store_message);
    installed?;
    released
}

fn acquire_install_lock(
    store_root: &Path,
    this_host: &str,
    is_alive: &dyn Fn(u64) -> bool,
) -> Result<store_io::LockGuard, String> {
    let mut attempt = 0u32;
    loop {
        match store_io::acquire_lock(store_root, INSTALL_LOCK, this_host, is_alive) {
            Ok(guard) => return Ok(guard),
            Err(store_io::StoreIoError::Io(context)) => {
                attempt += 1;
                if attempt >= INSTALL_LOCK_ATTEMPTS {
                    return Err(store_message(store_io::StoreIoError::Io(context)));
                }
                sleep(INSTALL_LOCK_WAIT);
            }
            Err(other) => return Err(store_message(other)),
        }
    }
}

fn install_landed(
    store_root: &Path,
    live_tree: &Path,
    snapshot_name: &str,
    advances: bool,
) -> Result<(), String> {
    if advances {
        store_io::install_to_head(store_root, live_tree).map_err(store_message)?;
    }
    store_io::delete_commit_marker(store_root, snapshot_name).map_err(store_message)
}

fn noop_attempt(_: &Path, _: u32) {}

/// Commit one event into the store and return the ordinal it allocated.
///
/// Publishes the content objects the new state names, records the event,
/// advances a snapshot, moves HEAD behind a commit marker, rebasing onto a
/// racing writer's disjoint-module HEAD when the compare-and-set conflicts, and
/// installs the result behind the store's durable stamp under the `install`
/// lock, taken with a bounded wait under `this_host` and `is_alive`. The owner
/// token throughout is `batch_id`.
#[allow(clippy::too_many_arguments)]
pub fn commit_event<P: ObjectProvider>(
    store_root: &Path,
    live_tree: &Path,
    provider: &P,
    batch_id: &str,
    engine: &str,
    now: &dyn Fn() -> String,
    this_host: &str,
    is_alive: &dyn Fn(u64) -> bool,
    commit: &EventCommit,
) -> Result<u64, String> {
    commit_event_observed(
        store_root,
        live_tree,
        provider,
        batch_id,
        engine,
        now,
        this_host,
        is_alive,
        commit,
        &mut noop_attempt,
    )
}

/// `commit_event` with one added seam: `on_before_attempt` is called exactly
/// once per compare-and-set attempt, with the store root and the zero-based
/// attempt index, after the base HEAD for that attempt is read and before the
/// commit is rebuilt on it.
#[allow(clippy::too_many_arguments)]
pub fn commit_event_observed<P: ObjectProvider>(
    store_root: &Path,
    live_tree: &Path,
    provider: &P,
    batch_id: &str,
    engine: &str,
    now: &dyn Fn() -> String,
    this_host: &str,
    is_alive: &dyn Fn(u64) -> bool,
    commit: &EventCommit,
    on_before_attempt: &mut dyn FnMut(&Path, u32),
) -> Result<u64, String> {
    commit_event_core(
        store_root,
        live_tree,
        provider,
        batch_id,
        engine,
        now,
        this_host,
        is_alive,
        commit,
        on_before_attempt,
    )
    .map(|(ordinal, _)| ordinal)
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

/// The decisions mode selection yields: the gen mode, the task plan, and the
/// files to unlock before the agent runs.
struct ModeChoice {
    mode: GenMode,
    plan: TaskPlan,
    unlock: Vec<String>,
}

/// The module's prompt bytes at HEAD, as text.
fn prior_prompt_at_head<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Option<String>, String> {
    store_reduce::prompt_bytes_at_head(provider, module)
        .map_err(reduce_message)
        .map(|bytes| bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}

/// The prompt body of the module's committed prompt: the body the next gen
/// diffs against.
fn prior_body_at_head<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Option<String>, String> {
    let Some(prompt) = prior_prompt_at_head(provider, module)? else {
        return Ok(None);
    };
    Ok(Some(match parse_frontmatter(&prompt) {
        Ok(parsed) => parsed.body,
        Err(_) => prompt,
    }))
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
fn select_mode<P: ObjectProvider>(
    run: &GenRun,
    provider: &P,
    head: &HeadState,
    module: &str,
    member_dir: &str,
    body: &str,
    deps: Vec<DepSummary>,
    out: &mut dyn FnMut(&str),
) -> Result<ModeChoice, String> {
    let state = head_module_state(provider, head)?;
    let artifacts = state
        .as_ref()
        .and_then(|state| state.targets.get(run.target));
    let owned_files: Vec<String> = head_leaves(provider, head, run.target)?
        .into_iter()
        .map(|(path, _)| run.target_dir.join(path))
        .filter(|absolute| module_owned(run, member_dir, absolute))
        .map(|absolute| posix_rel(run.root, &absolute))
        .collect();

    let prior_prompt = prior_prompt_at_head(provider, module)?;
    let incremental_possible = can_incremental(
        run.full,
        artifacts.is_some(),
        artifacts.map(|it| it.attribution.is_none()) == Some(true),
        prior_prompt.is_some(),
    );

    if incremental_possible {
        let baseline = head
            .entry
            .as_ref()
            .map(|entry| StateRef::State(entry.module_state.clone()));
        let diffable = match store_reduce::bundle_since(
            provider,
            module,
            run.target,
            baseline.as_ref(),
        ) {
            Ok(query) => query.mode == BundleMode::Diff,
            Err(ReduceError::UnsupportedForLegacy) => false,
            Err(error) => return Err(reduce_message(error)),
        };
        let prior_body = prior_body_at_head(provider, module)?;
        let prior_attribution = load_prior_attribution(&run.paths, module, run.target);
        if let (true, Some(prior_body), Some(prior_attribution)) =
            (diffable, prior_body, prior_attribution)
        {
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

            return Ok(ModeChoice {
                mode: GenMode::Incremental,
                plan: TaskPlan::Incremental(IncrementalTaskInput {
                    module: module.to_string(),
                    diff: diff.unified,
                    intersecting_entries: intersecting,
                    owned_files: owned_relative,
                }),
                unlock,
            });
        }
        out(&full_mode_message(FullModeReason::NoPriorOnDisk));
    } else if run.full {
        out(&full_mode_message(FullModeReason::ForcedFull));
    } else {
        out(&full_mode_message(FullModeReason::NoPriorGen));
    }

    Ok(ModeChoice {
        mode: GenMode::Full,
        plan: TaskPlan::Full(deps),
        unlock: owned_files,
    })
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

/// The path-dependency crate names declared in a Cargo manifest's
/// `[dependencies]` or `[dev-dependencies]` table, sorted and deduped.
fn path_dependency_names(manifest: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut in_dependencies = false;

    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_dependencies = trimmed == "[dependencies]" || trimmed == "[dev-dependencies]";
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
/// agent output, the last dependency-gate failure, and the diagnostics it
/// accumulated.
struct AttemptOutcomeRecord {
    succeeded: bool,
    output: String,
    gate_error: Option<String>,
    attempts: u32,
    diagnostics: Vec<String>,
    usage: Vec<AttemptUsage>,
}

/// Run the coding agent up to `MAX_ATTEMPTS` times, gating each run on the
/// target's test command and on the dependency gate.
#[allow(clippy::too_many_arguments)]
fn run_attempts(
    run: &GenRun,
    frontmatter: &Frontmatter,
    body: &str,
    plan: &TaskPlan,
    crate_note: &str,
    gate: Option<&DepsGate>,
    choice: &ModelChoice,
    out: &mut dyn FnMut(&str),
) -> Result<AttemptOutcomeRecord, String> {
    let mut failure: Option<String> = None;
    let mut last_output = String::new();
    let mut gate_error: Option<String> = None;
    let mut diagnostics: Vec<String> = Vec::new();
    let mut usage: Vec<AttemptUsage> = Vec::new();
    let mut used = 0u32;

    for attempt in 1..=MAX_ATTEMPTS {
        used = u32::try_from(attempt).unwrap_or(u32::MAX);
        out(&format!(
            "  attempt {attempt}/{MAX_ATTEMPTS}: running coding agent"
        ));

        let mut task = build_task(&run.adapter, frontmatter, body, plan, failure.as_deref());
        task.push_str(crate_note);
        let captured =
            (run.seams.run_agent)(&task, &run.target_dir, &choice.model, &run.adapter.agent_tools)?;
        last_output = captured.0;
        let capture = captured.1;

        let command = run.adapter.test_command(&run.target_dir.to_string_lossy());
        let result = (run.seams.run_tests)(&command.command, &command.args, &run.target_dir);

        if result.code == 0 {
            match gate.and_then(deps_gate_error) {
                Some(error) => {
                    usage.push(attempt_usage(attempt, choice, OUTCOME_DEPS_GATE, &capture));
                    out(&format!(
                        "  attempt {attempt}/{MAX_ATTEMPTS}: undeclared sibling dependency in Cargo.toml"
                    ));
                    failure = Some(error.clone());
                    gate_error = Some(error);
                }
                None => {
                    usage.push(attempt_usage(attempt, choice, OUTCOME_OK, &capture));
                    out(&format!("  attempt {attempt}/{MAX_ATTEMPTS}: tests passed"));
                    return Ok(AttemptOutcomeRecord {
                        succeeded: true,
                        output: last_output,
                        gate_error: None,
                        attempts: used,
                        diagnostics,
                        usage,
                    });
                }
            }
        } else {
            usage.push(attempt_usage(attempt, choice, OUTCOME_TESTS_FAILED, &capture));
            gate_error = None;
            failure = Some(result.output.clone());
            diagnostics.push(content_hash(&result.output));
            out(&format!("  attempt {attempt}/{MAX_ATTEMPTS}: tests failed"));
        }
    }

    Ok(AttemptOutcomeRecord {
        succeeded: false,
        output: last_output,
        gate_error,
        attempts: used,
        diagnostics,
        usage,
    })
}

/// Re-run the agent once with an explicit change-required instruction, and
/// report its output and whether its tests passed.
fn change_required_retry(
    run: &GenRun,
    base_task: &str,
    choice: &ModelChoice,
    usage: &mut Vec<AttemptUsage>,
) -> Result<(String, bool), String> {
    let task = build_change_required_retry(base_task);
    let (output, capture) = (run.seams.run_agent)(
        &task,
        &run.target_dir,
        &choice.model,
        &run.adapter.agent_tools,
    )?;
    let command = run.adapter.test_command(&run.target_dir.to_string_lossy());
    let result = (run.seams.run_tests)(&command.command, &command.args, &run.target_dir);
    let passed = result.code == 0;
    let outcome = if passed { OUTCOME_OK } else { OUTCOME_TESTS_FAILED };
    usage.push(attempt_usage(usage.len() + 1, choice, outcome, &capture));
    Ok((output, passed))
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
                            generated_by: None,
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
fn enforce_no_op(
    run: &GenRun,
    module: &str,
    machine_ext: &str,
    entries: &[MlEntry],
    ml_error: Option<&str>,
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

/// The changed set restricted to the module's own crate directory.
fn owned_changed_paths(
    run: &GenRun,
    member_dir: &str,
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Vec<String> {
    changed_paths(before, after)
        .into_iter()
        .filter(|path| module_owned(run, member_dir, Path::new(path)))
        .collect()
}

/// Detect drift against the committed store, module by module.
fn detect_store_drift<P: ObjectProvider>(
    provider: &P,
    root: &Path,
    target_dir: &Path,
    target: &str,
    scope: Option<&str>,
    prompt_paths: &BTreeMap<String, String>,
) -> Result<Vec<ModuleDrift>, String> {
    let mut drifts = Vec::new();

    for (module, prompt_file) in prompt_paths {
        if let Some(scope) = scope {
            if module != scope {
                continue;
            }
        }
        let baseline = match store_reduce::drift_baseline(provider, module, target) {
            Ok(baseline) => baseline,
            Err(ReduceError::MissingObject(_)) => continue,
            Err(error) => return Err(reduce_message(error)),
        };

        let mut leaves = Vec::new();
        for entry in &baseline.tree.entries {
            match entry.kind {
                EntryKind::File => leaves.push((entry.name.clone(), entry.hash.clone())),
                EntryKind::Dir => tree_leaves(provider, &entry.hash, &entry.name, &mut leaves)?,
            }
        }

        let mut files = Vec::new();
        for (tree_path, recorded) in &leaves {
            let absolute = target_dir.join(tree_path);
            let file = posix_rel(root, &absolute);
            let baseline_content = load_blob_text(provider, recorded)?;
            if !absolute.exists() {
                files.push(DriftedFile {
                    file,
                    reason: DriftReason::Missing,
                    expected_hash: Some(recorded.clone()),
                    actual_hash: None,
                    baseline: baseline_content,
                    current: None,
                    diff: None,
                });
                continue;
            }
            let current = fs::read_to_string(&absolute).map_err(|err| err.to_string())?;
            let actual = store_hash::object_name(ObjectKind::Blob, current.as_bytes());
            if &actual == recorded {
                continue;
            }
            let diff = baseline_content
                .as_ref()
                .map(|base| diff_body_lines(base, &current).unified);
            files.push(DriftedFile {
                file,
                reason: DriftReason::Edited,
                expected_hash: Some(recorded.clone()),
                actual_hash: Some(actual),
                baseline: baseline_content,
                current: Some(current),
                diff,
            });
        }

        if files.is_empty() {
            continue;
        }
        drifts.push(ModuleDrift {
            module: module.clone(),
            prompt_file: prompt_file.clone(),
            target: target.to_string(),
            files,
        });
    }

    Ok(drifts)
}

/// What one prompt file contributed to the run's two lists.
enum PromptOutcome {
    Ignored,
    Skipped(String),
    Generated(String),
}

/// The per-module inputs the commit needs from the working tree.
struct GenState {
    attributed: Vec<AttributedFile>,
    file_inputs: Vec<FileInput>,
    tree_files: Vec<TreeFile>,
    file_blobs: Vec<Vec<u8>>,
}

fn collect_gen_state(
    run: &GenRun,
    rels: &[String],
    after: &BTreeMap<String, String>,
) -> GenState {
    let mut attributed: Vec<AttributedFile> = Vec::new();
    let mut file_inputs: Vec<FileInput> = Vec::new();
    let mut tree_files: Vec<TreeFile> = Vec::new();
    let mut file_blobs: Vec<Vec<u8>> = Vec::new();

    for rel in rels {
        let absolute = run.root.join(rel);
        if !absolute.exists() {
            continue;
        }
        let absolute_string = absolute.to_string_lossy().into_owned();
        let content = fs::read_to_string(&absolute).unwrap_or_default();
        let hash = match after.get(&absolute_string) {
            Some(hash) => hash.clone(),
            None => content_hash(&content),
        };
        let target_rel = posix_rel(&run.target_dir, &absolute);
        tree_files.push(TreeFile {
            path: target_rel.clone(),
            hash: store_hash::object_name(ObjectKind::Blob, content.as_bytes()),
            mode: FILE_MODE,
        });
        file_blobs.push(content.into_bytes());
        attributed.push(AttributedFile {
            target_rel,
            absolute: absolute_string,
        });
        file_inputs.push(FileInput {
            file_path: rel.clone(),
            hash,
        });
    }

    GenState {
        attributed,
        file_inputs,
        tree_files,
        file_blobs,
    }
}

/// Generate one prompt's module for the run's target.
#[allow(clippy::too_many_arguments)]
fn generate_prompt<P: ObjectProvider>(
    run: &GenRun,
    provider: &P,
    prompt_path: &Path,
    summaries: &BTreeMap<String, DepSummary>,
    crate_deps: &BTreeMap<String, BTreeSet<String>>,
    map: &mut NaplMap,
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
    let head = read_head_state(provider, &module)?;

    let observed = Observed {
        prompt_blob: Some(store_hash::object_name(ObjectKind::Blob, raw.as_bytes())),
        generated_tree: observed_tree(provider, &head, &run.target_dir, run.target)?,
    };
    let classification = store_reduce::classify(provider, &module, run.target, &observed)
        .map_err(reduce_message)?;
    if !run.force && classification == Classification::Clean {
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

    let choice = select_mode(run, provider, &head, &module, &member_dir, &body, deps, out)?;
    for file in &choice.unlock {
        let absolute = run.root.join(file);
        if absolute.exists() {
            let _ = fsutil_io::set_mode(&absolute, fsutil_io::WRITABLE_MODE);
        }
    }

    let committed_prompt_hash =
        head_module_state(provider, &head)?.map(|state| state.prompt_blob);
    let prompt_changed = committed_prompt_hash
        .map(|prior| prior != store_hash::object_name(ObjectKind::Blob, raw.as_bytes()))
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

    let attempt_id = format!(
        "{batch}-{module}-{target}",
        batch = run.seams.batch_id,
        target = run.target
    );
    let model = resolve_model(
        run.seams.cli_model,
        frontmatter.model.as_deref(),
        run.seams.lock_model,
    );
    let attempt = run_attempts(
        run,
        &frontmatter,
        &body,
        &choice.plan,
        &crate_note,
        gate.as_ref(),
        &model,
        out,
    )?;
    let mut usage = attempt.usage.clone();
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
    let mut changed = owned_changed_paths(run, &member_dir, &before, &after);

    if prompt_changed && changed.is_empty() {
        let mut base_task = build_task(&run.adapter, &frontmatter, &body, &choice.plan, None);
        base_task.push_str(&crate_note);
        out("  prompt changed but the agent made no source edits \u{2014} retrying once with an explicit change-required instruction");

        let (output, tests_passed) =
            change_required_retry(run, &base_task, &model, &mut usage)?;
        after = snapshot_hashes(&run.target_dir, &run.filter)?;
        changed = owned_changed_paths(run, &member_dir, &before, &after);

        if !changed.is_empty() && !tests_passed {
            return Err(format!(
                "code generation failed for module '{module}' ({target}): the change-required retry produced edits but its tests did not pass.",
                target = run.target,
            ));
        }
        agent_output = output;
    }

    let is_no_op = prompt_changed && changed.is_empty();

    let mut rels: Vec<String> = changed
        .iter()
        .map(|absolute| rel_to(run.root, Path::new(absolute)))
        .collect();
    for (tree_path, _) in head_leaves(provider, &head, run.target)? {
        let absolute = run.target_dir.join(tree_path);
        if !module_owned(run, &member_dir, &absolute) {
            continue;
        }
        let rel = posix_rel(run.root, &absolute);
        if run.root.join(&rel).exists() && !rels.contains(&rel) {
            rels.push(rel);
        }
    }
    if let Some(record) = map
        .prompts
        .get(&module)
        .and_then(|prompt| prompt.targets.get(run.target))
    {
        for file in &record.files {
            let absolute = run.root.join(file);
            if module_owned(run, &member_dir, &absolute)
                && absolute.exists()
                && !rels.contains(file)
            {
                rels.push(file.clone());
            }
        }
    }
    rels.sort();
    rels.dedup();

    let state = collect_gen_state(run, &rels, &after);

    let (files_text, labels) = numbered_files(&state.attributed);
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
        files: state.file_inputs.clone(),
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
                out,
            )?;
        }

        for file in &state.attributed {
            fsutil_io::set_mode(Path::new(&file.absolute), fsutil_io::READONLY_MODE)
                .map_err(|err| err.to_string())?;
        }

        record_attribution(map, &attribution_input);
        write_ml(run, &module, machine_ext, &entries)?;
        let audit = EventCommit::Audit(AuditCommit {
            module: module.clone(),
            target: run.target.to_string(),
            noop: true,
            attempt_id: attempt_id.clone(),
        });
        let (ordinal, patches) = commit_gen(run, provider, &audit)?;

        out(&format!(
            "  attributed {count} file(s) to {module}",
            count = state.file_inputs.len()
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
        report_commit(run, ordinal, patches, out);
        return Ok(PromptOutcome::Generated(module));
    }

    let mut attribution = match derive_attribution(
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
                    files: state
                        .file_inputs
                        .iter()
                        .map(|it| it.file_path.clone())
                        .collect(),
                },
            );
            let failed = EventCommit::Gen(GenCommit {
                module: module.clone(),
                target: run.target.to_string(),
                artifacts: None,
                mode: choice.mode,
                outcome: GenOutcome::Failed,
                attempts: attempt.attempts,
                diagnostics: attempt.diagnostics.clone(),
                attempt_id: attempt_id.clone(),
                usage: usage.clone(),
            });
            commit_gen(run, provider, &failed)?;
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
            out,
        )?;
    }

    for file in &state.attributed {
        fsutil_io::set_mode(Path::new(&file.absolute), fsutil_io::READONLY_MODE)
            .map_err(|err| err.to_string())?;
    }

    record_attribution(map, &attribution_input);

    attribution.generated_by = Some(generated_by(
        &usage,
        &model,
        run.seams.engine,
        (run.seams.now)(),
    ));

    fs::create_dir_all(&run.paths.attribution_dir).map_err(|err| err.to_string())?;
    let attribution_path = run.paths.attribution_dir.join(format!("{module}.yaml"));
    fsutil_io::write(&attribution_path, &attribution_to_yaml(&attribution))
        .map_err(|err| err.to_string())?;
    write_ml(run, &module, machine_ext, &entries)?;

    let ml_path = run.paths.ml_dir.join(format!("{module}{machine_ext}"));
    let built = store_tree::build_tree(&state.tree_files).map_err(|err| format!("{err:?}"))?;
    let task_bundle = build_task(&run.adapter, &frontmatter, &body, &choice.plan, None);
    let accepted = EventCommit::Gen(GenCommit {
        module: module.clone(),
        target: run.target.to_string(),
        artifacts: Some(GenArtifacts {
            prompt: raw.as_bytes().to_vec(),
            block_index: block_index_of(raw.as_bytes()),
            generated_tree: built,
            file_blobs: state.file_blobs.clone(),
            attribution: Some(ownership_document(&attribution)),
            mapl: fs::read(&ml_path).ok(),
            ir: fs::read(run.paths.ir_dir.join(format!("{module}.yaml"))).ok(),
            task_bundle: task_bundle.into_bytes(),
        }),
        mode: choice.mode,
        outcome: GenOutcome::Ok,
        attempts: attempt.attempts,
        diagnostics: attempt.diagnostics.clone(),
        attempt_id: attempt_id.clone(),
        usage: usage.clone(),
    });
    let (ordinal, patches) = commit_gen(run, provider, &accepted)?;

    out(&format!(
        "  attributed {count} file(s) to {module}",
        count = state.file_inputs.len()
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
            path = rel_to(run.root, &ml_path),
        )),
    }
    report_commit(run, ordinal, patches, out);

    Ok(PromptOutcome::Generated(module))
}

fn commit_gen<P: ObjectProvider>(
    run: &GenRun,
    provider: &P,
    event: &EventCommit,
) -> Result<(u64, usize), String> {
    commit_event_core(
        &run.paths.store_root,
        run.root,
        provider,
        run.seams.batch_id,
        run.seams.engine,
        run.seams.now,
        run.seams.this_host,
        run.seams.is_alive,
        event,
        &mut noop_attempt,
    )
}

fn report_commit(run: &GenRun, ordinal: u64, count: usize, out: &mut dyn FnMut(&str)) {
    out(&format!(
        "  journal: gen #{ordinal} recorded ({count} file patch(es)) -> {path}",
        path = rel_to(run.root, &run.paths.store_root),
    ));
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

    let provider = store_io::DiskProvider::open(&paths.store_root);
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
    let prompt_paths = module_paths_from(&pairs);

    let planned =
        healing_io::detect_moved_files(&provider, root, &paths, target, &prompt_paths)?;
    for plan in &planned {
        commit_event(
            &paths.store_root,
            root,
            &provider,
            seams.batch_id,
            seams.engine,
            seams.now,
            seams.this_host,
            seams.is_alive,
            &EventCommit::Move {
                module: plan.commit.module.clone(),
                target: plan.commit.target.clone(),
                healed_tree: plan.commit.healed_tree.clone(),
                context: plan.commit.context.clone(),
            },
        )?;
    }

    if !force {
        let drifts = detect_store_drift(
            &provider,
            root,
            &target_dir,
            target,
            scope,
            &prompt_paths,
        )?;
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
            &provider,
            prompt_path,
            &summaries,
            &crate_deps,
            &mut map,
            out,
        )?;
        match outcome {
            PromptOutcome::Ignored => {}
            PromptOutcome::Skipped(module) => skipped.push(module),
            PromptOutcome::Generated(module) => generated.push(module),
        }
    }

    Ok((generated, skipped))
}

/// Repair a prior crash before this gen by rolling a landed commit forward or
/// collecting a dead writer's litter; no attempt marker is surfaced or judged.
fn startup_recovery(paths: &NaplPaths, root: &Path, seams: &Seams) -> Result<(), String> {
    store_io::recover(&paths.store_root, root, seams.this_host, seams.is_alive)
        .map_err(store_message)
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
    let lock = store_io::acquire_lock(
        &paths.store_root,
        module.unwrap_or(WHOLE_TARGET_LOCK),
        seams.this_host,
        seams.is_alive,
    )
    .map_err(store_message)?;
    let result = match startup_recovery(&paths, root, &seams) {
        Err(error) => Err(error),
        Ok(()) => locked_body(root, target, force, full, module, paths, seams, out),
    };
    store_io::release_lock(lock).map_err(store_message)?;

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
/// incremental mode; `module` narrows the run to one module. `batch_id` is the
/// transaction owner identity of every commit this run makes, minted by the
/// caller and never here. `engine` stamps each event, `this_host` and
/// `is_alive` judge a lock owner's liveness, `run_agent` drives the configured
/// coding agent, `complete` drives the derivation model, and `now` is the
/// timestamp source: this module resolves neither the engine, the model, the
/// wall clock, nor process liveness itself. `cli_model` is the `--model`
/// override when the invocation carried one and `lock_model` is the lock
/// document's coding-agent model; each module's effective model is resolved
/// from them and its own frontmatter tier.
#[allow(clippy::too_many_arguments)]
pub fn run(
    root: &Path,
    target: &str,
    force: bool,
    full: bool,
    module: Option<&str>,
    batch_id: &str,
    engine: &str,
    cli_model: Option<&str>,
    lock_model: &str,
    this_host: &str,
    run_agent: RunAgent,
    complete: &dyn Fn(&str, &str) -> Result<String, String>,
    now: &dyn Fn() -> String,
    is_alive: &dyn Fn(u64) -> bool,
) -> Result<i32, String> {
    let seams = Seams {
        run_agent,
        complete,
        now,
        run_tests: &run_command,
        is_alive,
        batch_id,
        engine,
        cli_model,
        lock_model,
        this_host,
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

    const MS_SEED: &str = "e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272";
    const EV_HEAD: &str = "dc807c63cc0b542fde0132415814a66183931ce2b7334662dc8fb3810948ae9f";
    const BATCH: &str = "batch-0001";
    const ENGINE: &str = "opus";
    const HOST: &str = "fixture-host";
    const LOCK_MODEL: &str = "lock-model";
    const DEAD_PID: u64 = 424242;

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
        "2026-07-25T00:00:00Z".to_string()
    }

    fn never_alive(_: u64) -> bool {
        false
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
    ) -> impl Fn(&str, &Path, &str, &[String]) -> Result<(String, UsageRecord), String> {
        move |_task: &str, cwd: &Path, model: &str, _tools: &[String]| {
            for (rel, content) in &files {
                write_writable(&cwd.join(rel), content);
            }
            Ok(("done".to_string(), capture(model)))
        }
    }

    fn capture(model: &str) -> UsageRecord {
        UsageRecord {
            engine: ENGINE.to_string(),
            requested_model: model.to_string(),
            resolved_model: format!("{model}-resolved"),
            input_tokens: 11,
            output_tokens: 7,
            cache_write_tokens: 3,
            cache_read_tokens: 5,
            cost_usd: Some("0.125".to_string()),
            duration_ms: 40,
            num_turns: 2,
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
        run_target(root, "rust", force, full, scope, run_agent, complete, run_tests)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_target(
        root: &Path,
        target: &str,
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
            target,
            force,
            full,
            scope,
            Seams {
                run_agent,
                complete,
                now: &now,
                run_tests,
                is_alive: &never_alive,
                batch_id: BATCH,
                engine: ENGINE,
                cli_model: None,
                lock_model: LOCK_MODEL,
                this_host: HOST,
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

    fn head_prompt(tmp: &TmpRoot, module: &str) -> Option<String> {
        let paths = resolve_paths(&tmp.path);
        let provider = store_io::DiskProvider::open(&paths.store_root);
        prior_prompt_at_head(&provider, module).expect("head prompt")
    }

    fn head_snapshot_name(store: &Path) -> Option<String> {
        store_io::read_head(store).expect("head")
    }

    fn object_bytes_at(store: &Path, name: &str) -> Vec<u8> {
        fs::read(store.join("objects").join(&name[..2]).join(&name[2..])).expect("object")
    }

    fn interrupted_events(store: &Path) -> usize {
        let mut count = 0;
        let objects = store.join("objects");
        let Ok(prefixes) = fs::read_dir(&objects) else {
            return 0;
        };
        for prefix in prefixes.flatten() {
            let Ok(entries) = fs::read_dir(prefix.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                let bytes = fs::read(entry.path()).expect("object bytes");
                if !bytes.starts_with(b"napl-store event v1 ") {
                    continue;
                }
                let Some(split) = bytes.iter().position(|byte| *byte == b'\n') else {
                    continue;
                };
                let value: serde_json::Value =
                    serde_json::from_slice(&bytes[split + 1..]).expect("event json");
                let event = validate_event(value).expect("valid event");
                let interrupted = match &event.payload {
                    EventPayload::Gen(fields) => {
                        matches!(fields.outcome, GenOutcome::Interrupted)
                    }
                    EventPayload::Derivation(fields) => {
                        matches!(fields.outcome, DerivationOutcome::Interrupted)
                    }
                    _ => false,
                };
                if interrupted {
                    count += 1;
                }
            }
        }
        count
    }

    /// Republish the committed gen event `EV_HEAD` names.
    fn corpus_head_event(store: &Path) -> String {
        let event = Event {
            parents: vec!["1".repeat(64)],
            module: "greeting".to_string(),
            target: Some("rust".to_string()),
            ordinal: 5,
            timestamp: "2026-07-25T00:00:00Z".to_string(),
            engine: "opus".to_string(),
            state_before: Some(StateRef::State("2".repeat(64))),
            state_after: Some(StateRef::State("3".repeat(64))),
            payload: EventPayload::Gen(GenFields {
                mode: GenMode::Full,
                outcome: GenOutcome::Ok,
                attempts: 1,
                task_bundle: "4".repeat(64),
                diagnostics: Vec::new(),
                provenance: None,
                usage: Vec::new(),
            }),
            attempt_id: None,
        };
        let value = serde_json::to_value(&event).expect("event serializes");
        publish_json(store, ObjectKind::Event, &value, BATCH).expect("corpus event")
    }

    fn publish_snapshot(
        store: &Path,
        parents: Vec<String>,
        seq: u64,
        root: BTreeMap<String, RootEntry>,
    ) -> String {
        let snapshot = Snapshot {
            parents,
            seq,
            root,
        };
        let value = serde_json::to_value(&snapshot).expect("snapshot serializes");
        publish_json(store, ObjectKind::Snapshot, &value, BATCH).expect("snapshot")
    }

    fn set_installed(store: &Path, snapshot: &str) {
        fs::write(store.join("INSTALLED"), format!("{snapshot}\n")).expect("installed stamp");
    }

    fn write_owner_lock(store: &Path, token: &str) {
        let record = store_txn_core::LockFile {
            host: HOST.to_string(),
            pid: DEAD_PID,
            purpose: token.to_string(),
            start_time: 0,
            token: token.to_string(),
        };
        let dir = store.join("locks");
        fs::create_dir_all(&dir).expect("locks dir");
        fs::write(
            dir.join(format!("{token}.lock")),
            store_txn_core::canonical_lock(&record),
        )
        .expect("owner lock");
    }

    /// A store whose HEAD is the `seq` 5 snapshot naming `greeting` at
    /// `MS_SEED` and `EV_HEAD`, installed.
    struct Committed {
        tmp: TmpRoot,
        store: PathBuf,
        base: String,
    }

    fn committed_store(tag: &str) -> Committed {
        let tmp = TmpRoot::new(tag);
        let store = resolve_paths(&tmp.path).store_root;
        fs::create_dir_all(&store).expect("store root");

        let event = corpus_head_event(&store);
        assert_eq!(event, EV_HEAD, "the corpus event name is pinned");

        let mut root = BTreeMap::new();
        root.insert(
            "greeting".to_string(),
            RootEntry {
                module_state: MS_SEED.to_string(),
                event_head: event,
            },
        );
        let base = publish_snapshot(&store, vec![GENESIS.to_string()], 5, root);
        store_io::write_head(&store, &base).expect("head");
        set_installed(&store, &base);
        Committed { tmp, store, base }
    }

    fn place_dead_marker(store: &Path, attempt: &str, module: &str, target: &str) {
        let marker = store_txn_core::AttemptMarker {
            attempt_id: attempt.to_string(),
            diagnostics: Vec::new(),
            module: module.to_string(),
            operation: "agent-run".to_string(),
            state: store_txn_core::AttemptState::InFlight,
            target: Some(target.to_string()),
        };
        store_io::write_attempt_marker(store, attempt, &marker).expect("marker");
        write_owner_lock(store, attempt);
    }

    fn recover_startup(committed: &Committed) -> Result<(), String> {
        let agent =
            |_: &str, _: &Path, model: &str, _: &[String]| Ok((String::new(), capture(model)));
        let complete = |_: &str, _: &str| Ok(String::new());
        let probe = |_: u64| false;
        let seams = Seams {
            run_agent: &agent,
            complete: &complete,
            now: &now,
            run_tests: &passing_tests,
            is_alive: &probe,
            batch_id: BATCH,
            engine: ENGINE,
            cli_model: None,
            lock_model: LOCK_MODEL,
            this_host: HOST,
        };
        startup_recovery(
            &resolve_paths(&committed.tmp.path),
            &committed.tmp.path,
            &seams,
        )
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
    fn path_dependency_names_reads_both_policed_dependency_tables() {
        let manifest = concat!(
            "[package]\nname = \"m\"\nfoo = { path = \"../foo\" }\n\n",
            "[dependencies]\n# comment\nzed = { path = \"../zed\" }\n",
            "serde = \"1\"\nalpha = { path = \"../alpha\" }\n\n",
            "[dev-dependencies]\nbar = { path = \"../bar\" }\n"
        );
        assert_eq!(
            path_dependency_names(manifest),
            vec!["alpha".to_string(), "bar".to_string(), "zed".to_string()]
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
    fn deps_gate_polices_a_dev_dependency_sibling() {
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
        assert_eq!(
            deps_gate_error(&gate),
            Some("gen failed for module 'm' (rust): the generated Cargo.toml declares a path dependency on the sibling crate 'hash', which is not declared in the prompt's `deps:` frontmatter \u{2014} declare it in `deps:` or remove the dependency.".to_string())
        );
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
    fn full_gen_writes_every_artifact_and_commits_it_to_the_store() {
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
                "  journal: gen #1 recorded (2 file patch(es)) -> .napl/store".to_string(),
                "generated 1, skipped 0".to_string(),
            ]
        );

        assert_eq!(tmp.read(LIB_RS), CODE);
        assert_eq!(tmp.mode(LIB_RS), fsutil_io::READONLY_MODE);
        assert_eq!(tmp.mode(CARGO), fsutil_io::READONLY_MODE);
        assert!(tmp.exists(".napl/ir/m.yaml"));
        assert!(tmp.exists(".napl/mapl/m.mapl"));
        assert!(tmp.read(".napl/attribution/m.yaml").contains("m/src/lib.rs"));
        assert_eq!(tmp.read(&format!("{TARGET_DIR}/AGENTS.md")), GUARD_DOC);
        assert_eq!(
            tmp.read(&format!("{TARGET_DIR}/Cargo.toml")),
            workspace_manifest_toml(&["m".to_string()])
        );

        assert_eq!(head_prompt(&tmp, "m").as_deref(), Some(prompt_text("Return one.\n").as_str()));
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
        assert!(
            lines.contains(
                &"  journal: gen #2 recorded (1 file patch(es)) -> .napl/store".to_string()
            ),
            "lines: {lines:#?}"
        );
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
        let agent = |_: &str, _: &Path, _: &str, _: &[String]| Err("agent exploded".to_string());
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
    fn a_failed_attribution_leaves_the_files_unlocked_and_authority_unmoved() {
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
        assert_eq!(head_prompt(&tmp, "m"), None);
    }

    #[test]
    fn a_no_op_with_a_no_op_note_leaves_the_module_clean() {
        let tmp = project("no-op-ok", "Return one.\n");
        generate_once(&tmp);
        tmp.write(PROMPT, &prompt_text("Return one, clearly.\n"));

        let idle = |_: &str, _: &Path, model: &str, _: &[String]| {
            Ok(("nothing to do".to_string(), capture(model)))
        };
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
        assert!(
            lines.contains(
                &"  journal: gen #2 recorded (0 file patch(es)) -> .napl/store".to_string()
            ),
            "lines: {lines:#?}"
        );
    }

    #[test]
    fn a_no_op_without_a_no_op_note_leaves_the_module_stale() {
        let tmp = project("no-op-fail", "Return one.\n");
        generate_once(&tmp);
        let prior = head_prompt(&tmp, "m").expect("prior prompt");
        tmp.write(PROMPT, &prompt_text("Return one, clearly.\n"));

        let idle = |_: &str, _: &Path, model: &str, _: &[String]| {
            Ok(("nothing to do".to_string(), capture(model)))
        };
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
        assert_eq!(head_prompt(&tmp, "m"), Some(prior));
    }

    #[test]
    fn a_change_required_retry_whose_tests_fail_is_rejected() {
        let tmp = project("retry-fail", "Return one.\n");
        generate_once(&tmp);
        tmp.write(PROMPT, &prompt_text("Return two.\n"));

        let calls = RefCell::new(0usize);
        let agent = |_: &str, cwd: &Path, model: &str, _: &[String]| {
            let mut calls = calls.borrow_mut();
            *calls += 1;
            if *calls > 1 {
                write_writable(&cwd.join("m/src/lib.rs"), EDITED_CODE);
            }
            Ok(("done".to_string(), capture(model)))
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
        let (result, _) = run_target(
            &tmp.path,
            "cobol",
            false,
            false,
            None,
            &agent,
            &complete,
            &passing_tests,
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
                generated_by: None,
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
            BATCH,
            ENGINE,
            None,
            LOCK_MODEL,
            HOST,
            &|_, _, _, _| Err("no engine configured".to_string()),
            &|_, _| Ok(String::new()),
            &now,
            &never_alive,
        );
        assert_eq!(result, Err("no engine configured".to_string()));
    }

    fn prompt_text_with_model(body: &str, model: &str) -> String {
        format!("---\nmodule: m\ntargets: [rust]\nmodel: {model}\n---\n\n{body}")
    }

    fn generate_with_models(tmp: &TmpRoot, cli_model: Option<&str>) -> String {
        let seen = RefCell::new(String::new());
        let agent = |_: &str, cwd: &Path, model: &str, _: &[String]| {
            *seen.borrow_mut() = model.to_string();
            write_writable(&cwd.join("m/src/lib.rs"), CODE);
            write_writable(&cwd.join("m/Cargo.toml"), MANIFEST);
            Ok(("done".to_string(), capture(model)))
        };
        let complete = completer(EMPTY_ML_YAML);
        let lines = RefCell::new(Vec::new());
        let result = gen(
            &tmp.path,
            "rust",
            false,
            false,
            None,
            Seams {
                run_agent: &agent,
                complete: &complete,
                now: &now,
                run_tests: &passing_tests,
                is_alive: &never_alive,
                batch_id: BATCH,
                engine: ENGINE,
                cli_model,
                lock_model: LOCK_MODEL,
                this_host: HOST,
            },
            &mut |line| lines.borrow_mut().push(line.to_string()),
        );
        assert_eq!(result, Ok(0), "lines: {:#?}", lines.into_inner());
        seen.into_inner()
    }

    fn head_gen_usage(tmp: &TmpRoot) -> Vec<AttemptUsage> {
        let store = resolve_paths(&tmp.path).store_root;
        let head = head_snapshot_name(&store).expect("head");
        let snapshot: Snapshot =
            serde_json::from_slice(&payload_of(&store, &head)).expect("snapshot");
        let entry = snapshot.root.get("m").expect("root entry");
        let event: Event =
            serde_json::from_slice(&payload_of(&store, &entry.event_head)).expect("event");
        match event.payload {
            EventPayload::Gen(fields) => fields.usage,
            other => panic!("expected a gen payload, found {other:?}"),
        }
    }

    fn payload_of(store: &Path, name: &str) -> Vec<u8> {
        let bytes = object_bytes_at(store, name);
        store_hash::verify_object(name, &bytes)
            .expect("verified object")
            .payload
    }

    #[test]
    fn the_cli_override_wins_the_model_precedence() {
        assert_eq!(
            resolve_model(Some("cli"), Some("front"), "lock").model,
            "cli".to_string()
        );
        assert_eq!(
            resolve_model(Some("cli"), Some("front"), "lock").source,
            SOURCE_CLI_FLAG.to_string()
        );
    }

    #[test]
    fn the_frontmatter_tier_wins_without_a_cli_override() {
        assert_eq!(
            resolve_model(None, Some("front"), "lock").model,
            "front".to_string()
        );
        assert_eq!(
            resolve_model(None, Some("front"), "lock").source,
            SOURCE_FRONTMATTER.to_string()
        );
    }

    #[test]
    fn the_lock_model_is_the_last_resort() {
        assert_eq!(resolve_model(None, None, "lock").model, "lock".to_string());
        assert_eq!(
            resolve_model(None, None, "lock").source,
            SOURCE_LOCK.to_string()
        );
    }

    #[test]
    fn a_blank_higher_layer_falls_through_to_the_next() {
        assert_eq!(
            resolve_model(Some("  "), Some("front"), "lock").model,
            "front".to_string()
        );
        assert_eq!(
            resolve_model(Some("  "), Some(" \t"), "lock").model,
            "lock".to_string()
        );
    }

    #[test]
    fn the_resolved_model_reaches_the_agent_from_the_frontmatter() {
        let tmp = TmpRoot::new("model-frontmatter");
        tmp.write(PROMPT, &prompt_text_with_model("Return one.\n", "tier-model"));
        assert_eq!(generate_with_models(&tmp, None), "tier-model".to_string());
    }

    #[test]
    fn the_resolved_model_reaches_the_agent_from_the_cli_override() {
        let tmp = TmpRoot::new("model-cli");
        tmp.write(PROMPT, &prompt_text_with_model("Return one.\n", "tier-model"));
        assert_eq!(
            generate_with_models(&tmp, Some("flag-model")),
            "flag-model".to_string()
        );
    }

    #[test]
    fn summed_costs_render_as_an_exact_trimmed_decimal() {
        let costs = ["0.10", "0.025", "1"];
        let usage: Vec<AttemptUsage> = costs
            .iter()
            .enumerate()
            .map(|(index, cost)| {
                attempt_usage(
                    index + 1,
                    &resolve_model(None, None, "lock"),
                    OUTCOME_OK,
                    &UsageRecord {
                        cost_usd: Some((*cost).to_string()),
                        ..capture("lock")
                    },
                )
            })
            .collect();
        assert_eq!(sum_costs(&usage), "1.125".to_string());
    }

    #[test]
    fn a_cost_less_usage_list_sums_to_zero() {
        assert_eq!(sum_costs(&[]), "0".to_string());
    }

    #[test]
    fn a_successful_gen_writes_the_generated_by_block() {
        let tmp = project("generated-by", "Return one.\n");
        generate_once(&tmp);
        let yaml = tmp.read(".napl/attribution/m.yaml");
        let attribution: Attribution =
            serde_yaml::from_str(&yaml).expect("attribution parses");
        let generated_by = attribution.generated_by.expect("generatedBy block");

        assert_eq!(generated_by.requested_model, LOCK_MODEL.to_string());
        assert_eq!(generated_by.resolved_model, "lock-model-resolved".to_string());
        assert_eq!(generated_by.source, SOURCE_LOCK.to_string());
        assert_eq!(generated_by.engine, ENGINE.to_string());
        assert_eq!(generated_by.attempts, 1);
        assert_eq!(generated_by.input_tokens, 11);
        assert_eq!(generated_by.output_tokens, 7);
        assert_eq!(generated_by.cache_read_tokens, 5);
        assert_eq!(generated_by.cache_write_tokens, 3);
        assert_eq!(generated_by.cost_usd, "0.125".to_string());
        assert_eq!(generated_by.duration_ms, 40);
        assert_eq!(generated_by.num_turns, 2);
        assert_eq!(generated_by.timestamp, now());
    }

    #[test]
    fn an_accepted_gen_event_records_the_per_attempt_usage() {
        let tmp = project("gen-usage", "Return one.\n");
        generate_once(&tmp);

        assert_eq!(
            head_gen_usage(&tmp),
            vec![attempt_usage(
                1,
                &resolve_model(None, None, LOCK_MODEL),
                OUTCOME_OK,
                &capture(LOCK_MODEL),
            )]
        );
    }

    #[test]
    fn a_burned_attempt_is_recorded_beside_the_winning_one() {
        let tmp = project("burned-usage", "Return one.\n");
        let calls = RefCell::new(0usize);
        let agent = |_: &str, cwd: &Path, model: &str, _: &[String]| {
            *calls.borrow_mut() += 1;
            write_writable(&cwd.join("m/src/lib.rs"), CODE);
            write_writable(&cwd.join("m/Cargo.toml"), MANIFEST);
            Ok(("done".to_string(), capture(model)))
        };
        let tests = |_: &str, _: &[String], _: &Path| RunOutput {
            code: i32::from(*calls.borrow() < 2),
            output: "boom".to_string(),
        };
        let complete = completer(EMPTY_ML_YAML);
        let (result, lines) = run_gen(&tmp.path, false, false, None, &agent, &complete, &tests);
        assert_eq!(result, Ok(0), "lines: {lines:#?}");

        let usage = head_gen_usage(&tmp);
        assert_eq!(usage.len(), 2);
        assert_eq!(usage[0].attempt, 1);
        assert_eq!(usage[0].outcome, OUTCOME_TESTS_FAILED.to_string());
        assert_eq!(usage[1].attempt, 2);
        assert_eq!(usage[1].outcome, OUTCOME_OK.to_string());
    }

    #[test]
    fn fx_no_conversion_leaves_head_unchanged_and_produces_no_interrupted_event() {
        let committed = committed_store("fx-no-conversion");
        place_dead_marker(&committed.store, "att-0001", "greeting", "rust");

        recover_startup(&committed).expect("startup recovery");

        assert_eq!(
            head_snapshot_name(&committed.store).as_deref(),
            Some(committed.base.as_str())
        );
        assert_eq!(interrupted_events(&committed.store), 0);
    }

    const GEN_MODULE: &str = "greeting";
    const RACER_MODULE: &str = "farewell";
    const BASE_BODY: &str = "base";

    fn rebase_prompt(module: &str, body: &str) -> Vec<u8> {
        format!("---\nmodule: {module}\ntargets: [rust]\n---\n\n{body}\n").into_bytes()
    }

    fn rebase_code(module: &str, body: &str) -> String {
        format!("pub fn {module}() -> &'static str {{\n    \"{body}\"\n}}\n")
    }

    fn rebase_artifacts(module: &str, body: &str) -> GenArtifacts {
        let prompt = rebase_prompt(module, body);
        let content = rebase_code(module, body);
        let files = vec![TreeFile {
            path: "src/lib.rs".to_string(),
            hash: store_hash::object_name(ObjectKind::Blob, content.as_bytes()),
            mode: FILE_MODE,
        }];
        GenArtifacts {
            block_index: block_index_of(&prompt),
            prompt,
            generated_tree: store_tree::build_tree(&files).expect("tree"),
            file_blobs: vec![content.into_bytes()],
            attribution: None,
            mapl: None,
            ir: None,
            task_bundle: b"task".to_vec(),
        }
    }

    fn rebase_gen(module: &str, body: &str) -> EventCommit {
        EventCommit::Gen(GenCommit {
            module: module.to_string(),
            target: "rust".to_string(),
            artifacts: Some(rebase_artifacts(module, body)),
            mode: GenMode::Full,
            outcome: GenOutcome::Ok,
            attempts: 1,
            diagnostics: Vec::new(),
            attempt_id: format!("{BATCH}-{module}-rust-{body}"),
            usage: Vec::new(),
        })
    }

    fn seed_module_state(store: &Path, module: &str) -> String {
        let artifacts = rebase_artifacts(module, BASE_BODY);
        for blob in &artifacts.file_blobs {
            publish(store, ObjectKind::Blob, blob, BATCH).expect("file blob");
        }
        let prompt_blob = publish(store, ObjectKind::Blob, &artifacts.prompt, BATCH).expect("prompt");
        let block_index =
            publish_block_index(store, &artifacts.block_index, BATCH).expect("block index");
        publish_tree(store, &artifacts.generated_tree, BATCH).expect("tree");
        let state = merged_state(
            None,
            prompt_blob,
            block_index,
            None,
            None,
            "rust",
            TargetArtifacts {
                generated_tree: artifacts.generated_tree.root.clone(),
                attribution: None,
            },
        );
        publish_state(store, &state, BATCH).expect("module state")
    }

    /// A store whose HEAD is the `seq` 6 base snapshot `B0` naming `greeting`
    /// and `farewell`, each at its own committed module state, installed.
    struct RebaseStore {
        tmp: TmpRoot,
        store: PathBuf,
        base: String,
    }

    fn rebase_store(tag: &str) -> RebaseStore {
        let tmp = TmpRoot::new(tag);
        let store = tmp.path.join("store");
        fs::create_dir_all(&store).expect("store root");
        let mut root = BTreeMap::new();
        for module in [GEN_MODULE, RACER_MODULE] {
            root.insert(
                module.to_string(),
                RootEntry {
                    module_state: seed_module_state(&store, module),
                    event_head: GENESIS.to_string(),
                },
            );
        }
        let base = publish_snapshot(&store, vec![GENESIS.to_string()], 6, root);
        store_io::write_head(&store, &base).expect("head");
        set_installed(&store, &base);
        RebaseStore { tmp, store, base }
    }

    fn read_snapshot(store: &Path, name: &str) -> Snapshot {
        let bytes = object_bytes_at(store, name);
        let verified = store_hash::verify_object(name, &bytes).expect("verified snapshot");
        validate_snapshot(serde_json::from_slice(&verified.payload).expect("snapshot json"))
            .expect("snapshot")
    }

    fn load_module_state(store: &Path, name: &str) -> ModuleState {
        let bytes = object_bytes_at(store, name);
        let verified = store_hash::verify_object(name, &bytes).expect("verified state");
        validate_module_state(serde_json::from_slice(&verified.payload).expect("state json"))
            .expect("module state")
    }

    /// The module-state name an advancing `body` gen of `module` builds over the
    /// committed state `prior`.
    fn built_state_name(store: &Path, module: &str, body: &str, prior: &str) -> String {
        let artifacts = rebase_artifacts(module, body);
        let index_value = serde_json::to_value(&artifacts.block_index).expect("index json");
        let state = merged_state(
            Some(&load_module_state(store, prior)),
            store_hash::object_name(ObjectKind::Blob, &artifacts.prompt),
            store_hash::object_name(
                ObjectKind::BlockIndex,
                &store_hash::canonical_json(&index_value),
            ),
            None,
            None,
            "rust",
            TargetArtifacts {
                generated_tree: artifacts.generated_tree.root.clone(),
                attribution: None,
            },
        );
        let value = serde_json::to_value(&state).expect("state json");
        store_hash::object_name(ObjectKind::ModuleState, &store_hash::canonical_json(&value))
    }

    fn race(store: &Path, live_tree: &Path, module: &str, body: &str) {
        let provider = store_io::DiskProvider::open(store);
        commit_event(
            store,
            live_tree,
            &provider,
            BATCH,
            ENGINE,
            &now,
            HOST,
            &never_alive,
            &rebase_gen(module, body),
        )
        .expect("racing commit");
    }

    #[test]
    fn fx_rebase_disjoint_rebases_onto_the_disjoint_racers_head() {
        let fixture = rebase_store("fx-rebase-disjoint");
        let provider = store_io::DiskProvider::open(&fixture.store);
        let base = read_snapshot(&fixture.store, &fixture.base);
        let expected_state = built_state_name(
            &fixture.store,
            GEN_MODULE,
            "advanced",
            &base.root[GEN_MODULE].module_state,
        );
        let attempts = RefCell::new(Vec::new());
        let racer = RefCell::new(String::new());

        let mut seam = |store: &Path, index: u32| {
            attempts.borrow_mut().push(index);
            if index == 0 {
                race(store, &fixture.tmp.path, RACER_MODULE, "raced");
                *racer.borrow_mut() = store_io::read_head(store)
                    .expect("racer head")
                    .expect("racer head present");
            }
        };
        let ordinal = commit_event_observed(
            &fixture.store,
            &fixture.tmp.path,
            &provider,
            BATCH,
            ENGINE,
            &now,
            HOST,
            &never_alive,
            &rebase_gen(GEN_MODULE, "advanced"),
            &mut seam,
        )
        .expect("rebased commit");

        assert_eq!(attempts.into_inner(), vec![0, 1]);
        let racer_name = racer.into_inner();
        let b1 = read_snapshot(&fixture.store, &racer_name);
        assert_eq!(b1.seq, base.seq + 1);
        assert_eq!(ordinal, b1.seq + 1);

        let landed_name = store_io::read_head(&fixture.store)
            .expect("head")
            .expect("head present");
        let landed = read_snapshot(&fixture.store, &landed_name);
        assert_eq!(landed.seq, ordinal);
        assert_eq!(landed.parents, vec![racer_name]);
        assert_eq!(landed.root[RACER_MODULE], b1.root[RACER_MODULE]);
        assert_eq!(landed.root[GEN_MODULE].module_state, expected_state);
    }

    #[test]
    fn fx_rebase_same_module_refuses_to_clobber_the_racer() {
        let fixture = rebase_store("fx-rebase-same-module");
        let provider = store_io::DiskProvider::open(&fixture.store);
        let attempts = RefCell::new(Vec::new());
        let racer = RefCell::new(String::new());

        let mut seam = |store: &Path, index: u32| {
            attempts.borrow_mut().push(index);
            if index == 0 {
                race(store, &fixture.tmp.path, GEN_MODULE, "raced");
                *racer.borrow_mut() = store_io::read_head(store)
                    .expect("racer head")
                    .expect("racer head present");
            }
        };
        let outcome = commit_event_observed(
            &fixture.store,
            &fixture.tmp.path,
            &provider,
            BATCH,
            ENGINE,
            &now,
            HOST,
            &never_alive,
            &rebase_gen(GEN_MODULE, "advanced"),
            &mut seam,
        );

        let conflict = outcome.expect_err("same-module conflict");
        assert!(
            conflict.starts_with("head conflict: expected "),
            "conflict: {conflict}"
        );
        let racer_name = racer.into_inner();
        assert_eq!(head_snapshot_name(&fixture.store), Some(racer_name));
        assert_eq!(
            fs::read_to_string(fixture.tmp.path.join(GEN_MODULE).join("src/lib.rs"))
                .expect("installed live file"),
            rebase_code(GEN_MODULE, "raced")
        );
    }

    #[test]
    fn fx_rebase_bounded_gives_up_after_eight_attempts() {
        let fixture = rebase_store("fx-rebase-bounded");
        let provider = store_io::DiskProvider::open(&fixture.store);
        let attempts = RefCell::new(Vec::new());

        let mut seam = |store: &Path, index: u32| {
            attempts.borrow_mut().push(index);
            race(
                store,
                &fixture.tmp.path,
                RACER_MODULE,
                &format!("raced-{index}"),
            );
        };
        let outcome = commit_event_observed(
            &fixture.store,
            &fixture.tmp.path,
            &provider,
            BATCH,
            ENGINE,
            &now,
            HOST,
            &never_alive,
            &rebase_gen(GEN_MODULE, "advanced"),
            &mut seam,
        );

        let conflict = outcome.expect_err("bounded conflict");
        assert!(
            conflict.starts_with("head conflict: expected "),
            "conflict: {conflict}"
        );
        assert_eq!(attempts.into_inner(), vec![0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn fx_install_stale_steal_takes_the_install_lock_under_the_real_identity() {
        let fixture = rebase_store("fx-install-stale-steal");
        let provider = store_io::DiskProvider::open(&fixture.store);
        write_owner_lock(&fixture.store, INSTALL_LOCK);
        let install_lock = fixture.store.join("locks").join("install.lock");
        assert!(install_lock.exists(), "the stale install lock is placed");

        let ordinal = commit_event_observed(
            &fixture.store,
            &fixture.tmp.path,
            &provider,
            BATCH,
            ENGINE,
            &now,
            HOST,
            &never_alive,
            &rebase_gen(GEN_MODULE, "advanced"),
            &mut noop_attempt,
        )
        .expect("commit over the stale install lock");

        assert_eq!(ordinal, 7);
        let landed_name = store_io::read_head(&fixture.store)
            .expect("head")
            .expect("head present");
        assert_eq!(read_snapshot(&fixture.store, &landed_name).seq, 7);
        assert_eq!(
            fs::read_to_string(fixture.store.join("INSTALLED"))
                .expect("installed stamp")
                .trim(),
            landed_name
        );
        assert!(!install_lock.exists(), "the install lock is released");
    }

    const GREETING_PROMPT: &str = "greeting.napl";
    const GREETING_CODE: &str = "pub fn hello() -> u32 {\n    1\n}\n";
    const SIBLING_JUNK: &str = "pub fn junk() -> u32 {\n    0\n}\n";
    const GREETING_ATTRIBUTION_YAML: &str = "```yaml\n- promptLines: [1, 1]\n  file: \"greeting/src/lib.rs\"\n  lines: [1, 1]\n  note: \"the greeting\"\n```";

    fn greeting_completer(system: &str, _user: &str) -> Result<String, String> {
        if system.starts_with(IR_DERIVATION_SYSTEM) {
            Ok(IR_YAML.to_string())
        } else if system.starts_with(ATTRIBUTION_SYSTEM) {
            Ok(GREETING_ATTRIBUTION_YAML.to_string())
        } else {
            Ok(EMPTY_ML_YAML.to_string())
        }
    }

    fn tests_pass_while_siblings_churn(_: &str, _: &[String], cwd: &Path) -> RunOutput {
        write_writable(&cwd.join("farewell/src/lib.rs"), SIBLING_JUNK);
        write_writable(&cwd.join("salutation/src/lib.rs"), SIBLING_JUNK);
        RunOutput {
            code: 0,
            output: String::new(),
        }
    }

    #[test]
    fn fx_own_crate_only_commits_a_tree_of_the_modules_own_crate_directory() {
        let tmp = TmpRoot::new("fx-own-crate-only");
        tmp.write(
            GREETING_PROMPT,
            "---\nmodule: greeting\ntargets: [rust]\n---\n\nSay hello.\n",
        );
        tmp.write(
            &format!("{TARGET_DIR}/farewell/src/lib.rs"),
            "pub fn stale() -> u32 {\n    9\n}\n",
        );
        tmp.write(
            &format!("{TARGET_DIR}/salutation/src/lib.rs"),
            "pub fn stale() -> u32 {\n    8\n}\n",
        );

        let agent = agent_writing(vec![("greeting/src/lib.rs", GREETING_CODE.to_string())]);
        let (result, lines) = run_gen(
            &tmp.path,
            false,
            false,
            None,
            &agent,
            &greeting_completer,
            &tests_pass_while_siblings_churn,
        );
        assert_eq!(result, Ok(0), "lines: {lines:#?}");

        let paths = resolve_paths(&tmp.path);
        let provider = store_io::DiskProvider::open(&paths.store_root);
        let head = read_head_state(&provider, "greeting").expect("head state");
        let leaves = head_leaves(&provider, &head, "rust").expect("generated tree");

        assert!(!leaves.is_empty(), "the committed tree names files");
        for (path, _) in &leaves {
            assert!(
                path.starts_with("greeting/"),
                "tree path is module-owned: {path}"
            );
            assert!(
                !path.starts_with("farewell/") && !path.starts_with("salutation/"),
                "no sibling crate path is committed: {path}"
            );
        }
    }
}
