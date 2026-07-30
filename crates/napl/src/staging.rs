//! `napl add`: stage a module state; `napl commit --staged`: install what add staged.
//!
//! Git parity is the mental model: add stages, commit installs. The staged
//! record is the internal receipt between them, never a user-facing noun. It is
//! transient coordination state, disposable litter by the git-state law: never
//! promoted to history, safely deletable, and re-creatable by re-running add.
//! Add ingests the staged bytes into an immutable copy and every later step
//! reads that copy, so tampering with the source files after add cannot change
//! what commit installs. That holds for all three sources equally, because all
//! three become a list of scanned entries before ingestion sees them.
//!
//! The working tree is the default source, exactly as in git. `napl add <path>`
//! names files and stages the owning module's committed output with those files
//! overlaid; `napl add --module <name>` stages the module's whole owned tree as
//! it sits on disk; `napl add <candidate-dir> --module <name>` stages explicit
//! bytes, for the rare case where what must be staged is not the working tree.
//!
//! Attribution transports rather than being demanded. Add diffs the committed
//! output against the staged bytes and the committed prompt body against the
//! pending one, and carries every recorded claim through those diffs. A claim the
//! diff proves survives; a claim it does not prove is asked for, never invented.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::attribution::{self, Attribution};
use crate::authoring::draft_receipt_for;
use crate::candidate::{default_limits, ingest, Candidate, EntryKind, ScannedEntry};
use crate::commit::{commit_with_mode, AttributionMode, CommitReport};
use crate::disk::{self, Store};
use crate::error::{error, error_payload, OutcomeCode, Result};
use crate::objects::{read_module_state, snapshot_states};
use crate::source::SourceModule;
use crate::store_view::{flatten_tree, get_blob, ObjectSource};
use crate::target::{builtin_target, is_owned_path, owned_globs, placement_root, TargetDef};
use crate::transaction::check_candidate_shape;
use crate::transport::{
    refusal_detail, refusal_payload, transport_attribution, TransportInputs, TransportOutcome,
};
use crate::workspace::{discover_sources, scan_candidate, write_file};

/// The disposable staging area for `add`, workspace-relative.
pub const STAGING_DIR: &str = ".napl/staging";

/// Where the bytes `add` stages come from.
///
/// Three sources, one pipeline: each resolves to a list of scanned entries, and
/// from ingestion onward nothing downstream can tell them apart.
#[derive(Debug, Clone)]
pub enum AddSource {
    /// Explicit candidate bytes in a directory: the exception, not the routine.
    CandidateDir(PathBuf),
    /// The module's whole owned tree, as it sits in the working tree.
    WorkingTree,
    /// The module's committed output with exactly these workspace-relative paths
    /// overlaid from the working tree.
    Overlay(Vec<String>),
}

/// Stage one module state from any of the three sources.
///
/// Ingest the staged bytes into immutable blobs, validate against the slice,
/// resolve attribution by transport or affirmation, attach usage evidence, then
/// write the staged record. Validation failures surface here with the same
/// outcome classes commit uses.
#[allow(clippy::too_many_arguments)]
pub fn add(
    workspace: &Path,
    target_name: &str,
    module: &str,
    source: &AddSource,
    attribution_path: Option<&Path>,
    usage_path: Option<&Path>,
    no_verify: bool,
    check: bool,
) -> Result<Value> {
    let target = builtin_target(target_name)?;
    let sources = discover_sources(workspace)?;
    let prompt = sources.iter().find(|s| s.module == module).ok_or_else(|| {
        error(
            OutcomeCode::MappingIntegrity,
            format!("module {module:?} has no prompt file in the workspace"),
        )
    })?;
    let root = placement_root(prompt);
    let store = disk::open(workspace);

    // Resolve the source to entries, then ingest once into immutable bytes;
    // every later step reads these, never the files they came from.
    let entries = scan_source(workspace, &store, &target, module, &sources, source)?;
    let candidate = ingest(&entries, default_limits())?;
    check_candidate_shape(&target, &root, &candidate)?;
    // The parse gate, before anything reads the bytes as a surface: every staged
    // file the target claims as source has to parse under the target's pinned
    // grammar, or the record refuses naming the file, the first error's line, and
    // the malformed region. Syntax only; everything past it is the battery's job.
    //
    // The refusal enumerates the same validations a passing `--check` verdict
    // enumerates, so the reader learns which gate stopped them in the same
    // vocabulary that would have told them everything passed.
    if let Err(err) = crate::surface::parse_gate(&target, &root, &candidate.files) {
        let mut data = match err.data {
            Some(Value::Object(map)) => map,
            _ => serde_json::Map::new(),
        };
        data.insert("module".into(), json!(module));
        data.insert("notJudged".into(), not_judged());
        data.insert(
            "validations".into(),
            validations_run(attribution_path.is_some()),
        );
        return Err(crate::error::error_with(
            err.code,
            err.detail,
            Value::Object(data),
        ));
    }

    // The receipt is drafted against the ingested copy, not against files on
    // disk, so the whole verdict is computable before anything is written. That
    // is what makes `--check` a real dry run rather than a staged record deleted
    // afterwards.
    let receipt = draft_receipt_for(workspace, target_name, module, &candidate, usage_path)?;

    // Resolve the attribution update: transported where the diffs prove it,
    // affirmed where they do not, refused when neither.
    let attribution_bytes = resolve_attribution(
        workspace,
        &store,
        &target,
        &root,
        module,
        prompt,
        &candidate,
        attribution_path,
        no_verify,
    )?;

    if check {
        // The dry run has now run the entire pipeline, transport verdict and
        // refusal listing included, and it writes nothing: no staged record, no
        // entry in the staging directory, no store byte touched.
        //
        // And it says exactly what it judged. `would-stage` is a verdict about a
        // record, not about code: the staged bytes could be a file that does not
        // parse in the target language and this command would still, correctly,
        // answer would-stage. Enumerating the validations that ran beside the one
        // that deliberately did not is what keeps the two from being confused.
        return Ok(json!({
            "checked": true,
            "contractVersion": crate::version::CONTRACT_VERSION,
            "module": module,
            "notJudged": not_judged(),
            "outcome": "would-stage",
            "staged": false,
            "target": target_name,
            "validations": validations_run(attribution_path.is_some()),
        }));
    }

    let record_dir = record_dir(workspace, module, &candidate.tree_hash);
    if record_dir.exists() {
        std::fs::remove_dir_all(&record_dir).map_err(|e| disk::io(&record_dir, &e))?;
    }
    let staged_dir = record_dir.join("candidate");
    for (path, bytes) in &candidate.files {
        write_file(&staged_dir.join(path), bytes)?;
    }

    write_file(
        &record_dir.join("receipt.json"),
        &crate::canon::canonical_bytes(&receipt),
    )?;
    let attribution_present = match &attribution_bytes {
        Some(bytes) => {
            write_file(&record_dir.join("attribution.yaml"), bytes)?;
            true
        }
        None => false,
    };
    write_record(
        &record_dir,
        module,
        target_name,
        &candidate.tree_hash,
        attribution_present,
        if no_verify {
            AttributionMode::Escape
        } else {
            AttributionMode::Prove
        },
    )?;

    Ok(json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "module": module,
        "outcome": "staged",
        "record": display_path(workspace, &record_dir),
        "target": target_name,
    }))
}

/// The validations `--check` actually ran, in the order the pipeline runs them.
///
/// Every one of these is a fact about the record: where the bytes may live, what
/// shape the ingest accepts, whether the recorded claims still point at
/// something, and whether the supplied evidence validates. None of them is a
/// fact about whether the code works.
fn validations_run(attribution_supplied: bool) -> Value {
    json!([
        {
            "detail": "every staged path lies inside the module's placement root and its owned globs, no path is a user-owned manifest, and no path is a derived entry-file projection",
            "judged": true,
            "name": "placement",
        },
        {
            "detail": "the staged bytes ingest into content-addressed blobs: no links or devices, no duplicate normalized paths, no absolute or parent-escaping path, nothing over the compiled-in size bounds",
            "judged": true,
            "name": "ingest",
        },
        {
            "detail": "every staged file the target claims as source parsed under the target's pinned tree-sitter grammar; a parse tree carrying an error node refuses as invalid-candidate naming the file, the first error's line, and the malformed region",
            "judged": true,
            "name": "parse gate",
            "scope": crate::surface::SOURCE_SYNTAX_SCOPE,
        },
        {
            "detail": if attribution_supplied {
                "every recorded claim was carried through the committed-to-staged and committed-to-pending diffs, and the supplied --attribution map was layered over the transported remainder and revalidated"
            } else {
                "every recorded claim was carried through the committed-to-staged and committed-to-pending diffs, and any claim the diffs do not prove is listed with both endpoints' verdicts"
            },
            "judged": true,
            "name": "attribution transport",
        },
        {
            "detail": "any supplied usage envelope was validated by its media type's registered validator and checked against the compiled-in evidence bounds",
            "judged": true,
            "name": "evidence",
        },
    ])
}

/// What `--check` deliberately did not judge.
///
/// The dry run answers a question about staging and about syntax. Whether the
/// code type checks, borrow checks, or passes its tests is the acceptance
/// battery's question, and this command never ran it, so `would-stage` means the
/// record is sound and the syntax parses, never that the code is correct.
fn not_judged() -> Value {
    json!([
        {
            "detail": "whether the staged bytes compile, type check, borrow check, or pass their tests is the acceptance battery's job and nothing here ran it; the parse gate judged syntax and only syntax, so would-stage means the record is sound and the syntax parses, never that the code is correct",
            "judged": false,
            "name": "everything past syntax",
        },
    ])
}

/// `napl add <path> [<path>...]`: stage one record per owning module.
///
/// Each path resolves to its owning module through the committed output manifest,
/// which is unique by the commit invariant that two modules never claim one path,
/// so no `--module` is needed. A path no module owns is a usage error that names
/// the owned globs which do exist, because the useful answer to "this is not
/// owned" is "here is what is".
///
/// `napl add <path> --module <name>` is the same form with the resolution
/// declared instead of derived: a file that is new in a crate several modules
/// share matches every one of their identical globs and is committed by none of
/// them, so neither the manifest nor the globs can name an owner. The author
/// names it, and the form exists precisely so that answer is sayable.
#[allow(clippy::too_many_arguments)]
pub fn add_working_tree_paths(
    workspace: &Path,
    cwd: &Path,
    target_name: &str,
    given: &[String],
    explicit_module: Option<&str>,
    attribution_path: Option<&Path>,
    usage_path: Option<&Path>,
    no_verify: bool,
    check: bool,
) -> Result<Value> {
    let target = builtin_target(target_name)?;
    let sources = discover_sources(workspace)?;
    let store = disk::open(workspace);
    let ownership = committed_ownership(&store, target_name)?;

    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for raw in given {
        let path = workspace_relative(workspace, cwd, raw);
        let owner = match explicit_module {
            Some(named) => Some(named.to_string()),
            None => ownership
                .get(&path)
                .cloned()
                .or_else(|| sole_glob_owner(&target, &sources, &path, &ownership)),
        };
        let Some(owner) = owner else {
            return Err(unowned_path(&target, &sources, &path));
        };
        grouped.entry(owner).or_default().push(path);
    }

    let mut records: Vec<Value> = Vec::new();
    for (module, paths) in grouped {
        records.push(add(
            workspace,
            target_name,
            &module,
            &AddSource::Overlay(paths),
            attribution_path,
            usage_path,
            no_verify,
            check,
        )?);
    }
    Ok(staged_payload(target_name, records))
}

/// The payload every `add` form reports.
///
/// `records` is the whole truth, one entry per staged module. A single-record
/// invocation also states its module and record at the top level, because that is
/// what a caller pipes straight into `commit --staged`.
pub fn staged_payload(target_name: &str, records: Vec<Value>) -> Value {
    let mut payload = serde_json::Map::new();
    payload.insert(
        "contractVersion".into(),
        json!(crate::version::CONTRACT_VERSION),
    );
    // A dry run reports the verdict it would have staged under, never `staged`,
    // because nothing was.
    let checked = records
        .iter()
        .all(|record| record["checked"].as_bool().unwrap_or(false));
    payload.insert(
        "outcome".into(),
        json!(if checked && !records.is_empty() {
            "would-stage"
        } else {
            "staged"
        }),
    );
    payload.insert("staged".into(), json!(!checked || records.is_empty()));
    payload.insert("target".into(), json!(target_name));
    if records.len() == 1 {
        payload.insert("module".into(), records[0]["module"].clone());
        if let Some(record) = records[0].get("record") {
            payload.insert("record".into(), record.clone());
        }
        // A dry run's verdict is the whole point of the invocation, so it is
        // read at the top level and never dug out of the array.
        for key in ["validations", "notJudged"] {
            if let Some(value) = records[0].get(key) {
                payload.insert(key.into(), value.clone());
            }
        }
    }
    payload.insert("records".into(), Value::Array(records));
    Value::Object(payload)
}

/// Resolve a path as the caller spelled it to a workspace-relative path.
///
/// A path already spelled relative to the workspace wins, so the spelling every
/// napl payload uses round-trips. Otherwise it is resolved against the working
/// directory, which is what a shell completion produces.
fn workspace_relative(workspace: &Path, cwd: &Path, given: &str) -> String {
    let normalized = given.replace('\\', "/");
    let direct = normalized.trim_start_matches("./").to_string();
    if workspace.join(&direct).exists() {
        return direct;
    }
    let absolute = if Path::new(given).is_absolute() {
        PathBuf::from(given)
    } else {
        cwd.join(given)
    };
    match absolute.strip_prefix(workspace) {
        Ok(rest) => rest.to_string_lossy().replace('\\', "/"),
        Err(_) => direct,
    }
}

/// The committed `path -> module` ownership map for one target.
fn committed_ownership(store: &Store, target_name: &str) -> Result<BTreeMap<String, String>> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let Some(head) = store.head()? else {
        return Ok(out);
    };
    for ((state_target, module), hash) in snapshot_states(store, &head)? {
        if state_target != target_name {
            continue;
        }
        let state = read_module_state(store, &hash)?;
        if !crate::store_view::has_object(store, &state.output_tree) {
            continue;
        }
        for path in flatten_tree(store, &state.output_tree)?.into_keys() {
            out.insert(path, module.clone());
        }
    }
    Ok(out)
}

/// The module a not-yet-committed path belongs to, when exactly one module's
/// owned globs match it and no module has committed it.
///
/// Where several prompts share one crate their owned globs are identical, so this
/// answers `None` rather than picking one: a new file in a shared crate is a
/// declaration the author has to make, through `--module` or an explicit
/// candidate directory.
fn sole_glob_owner(
    target: &TargetDef,
    sources: &[SourceModule],
    path: &str,
    ownership: &BTreeMap<String, String>,
) -> Option<String> {
    if ownership.contains_key(path) {
        return None;
    }
    let mut matched: Vec<&SourceModule> = sources
        .iter()
        .filter(|source| source.targets.iter().any(|t| t == &target.name))
        .filter(|source| is_owned_path(target, &placement_root(source), path))
        .collect();
    matched.dedup_by(|a, b| a.module == b.module);
    match matched.as_slice() {
        [only] => Some(only.module.clone()),
        _ => None,
    }
}

/// The refusal a path no module owns earns: a usage error that lists the owned
/// globs which do exist, so the reader learns the shape of what is ownable
/// instead of only that this was not.
fn unowned_path(
    target: &TargetDef,
    sources: &[SourceModule],
    path: &str,
) -> crate::error::CompilerError {
    let mut globs: BTreeSet<String> = BTreeSet::new();
    for source in sources {
        if !source.targets.iter().any(|t| t == &target.name) {
            continue;
        }
        for glob in owned_globs(target, &placement_root(source)) {
            globs.insert(glob);
        }
    }
    let listed: Vec<String> = globs.into_iter().collect();
    crate::cli::usage(&format!(
        "no module owns {path:?}, so there is nothing to stage it as. The owned globs that exist are: {}",
        listed.join(", ")
    ))
}

/// Turn one add source into the entry list ingestion judges.
fn scan_source(
    workspace: &Path,
    store: &Store,
    target: &TargetDef,
    module: &str,
    sources: &[SourceModule],
    source: &AddSource,
) -> Result<Vec<ScannedEntry>> {
    match source {
        AddSource::CandidateDir(dir) => scan_candidate(dir),
        AddSource::Overlay(paths) => {
            let mut staged = committed_output(store, &target.name, module)?;
            if staged.is_empty() {
                return Err(error(
                    OutcomeCode::InvalidCandidate,
                    format!(
                        "module {module:?} has no committed output to overlay onto; stage the whole tree with --module {module} or an explicit candidate directory"
                    ),
                ));
            }
            for path in paths {
                match std::fs::read(workspace.join(path)) {
                    Ok(bytes) => {
                        staged.insert(path.clone(), bytes);
                    }
                    // A named path that is gone is a deletion, which is a real
                    // staged state and not an error.
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        staged.remove(path);
                    }
                    Err(e) => return Err(disk::io(&workspace.join(path), &e)),
                }
            }
            Ok(entries_from(&staged))
        }
        AddSource::WorkingTree => {
            let committed = committed_output(store, &target.name, module)?;
            let mut staged: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            for path in committed.keys() {
                match std::fs::read(workspace.join(path)) {
                    Ok(bytes) => {
                        staged.insert(path.clone(), bytes);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(disk::io(&workspace.join(path), &e)),
                }
            }
            for path in unclaimed_working_paths(workspace, store, target, module, sources)? {
                let bytes = std::fs::read(workspace.join(&path))
                    .map_err(|e| disk::io(&workspace.join(&path), &e))?;
                staged.insert(path, bytes);
            }
            if staged.is_empty() {
                return Err(nothing_stageable(workspace, target, module, sources));
            }
            Ok(entries_from(&staged))
        }
    }
}

/// The refusal for a module whose owned tree holds nothing stageable.
///
/// The usual cause is that the only file under the crate's source directory is
/// the entry file, which is a derived projection this module may not own. A
/// refusal that says "owns nothing" while a file plainly sits there reads as a
/// bug, so it names which present paths are projections and what the first legal
/// file would be. The obvious wrong next move, hand-writing the entry file, is
/// warned against here rather than one rejection later.
fn nothing_stageable(
    workspace: &Path,
    target: &TargetDef,
    module: &str,
    sources: &[SourceModule],
) -> crate::error::CompilerError {
    let root = sources
        .iter()
        .find(|s| s.module == module)
        .map(placement_root)
        .unwrap_or_default();
    let present: Vec<Value> = crate::porcelain::projection_labels(target, &root)
        .into_iter()
        .filter(|label| {
            label["path"]
                .as_str()
                .is_some_and(|path| workspace.join(path).is_file())
        })
        .collect();
    let first = crate::porcelain::first_output(target, &root, module);
    let hint = match first["path"].as_str() {
        Some(path) => format!(
            "; the first legal file would be {path:?}, and the crate's entry file is not one of this module's to write"
        ),
        None => String::new(),
    };
    crate::error::error_with(
        OutcomeCode::InvalidCandidate,
        format!(
            "module {module:?} owns nothing stageable in the working tree yet{hint}. Write an owned file, or stage an explicit candidate directory"
        ),
        json!({
            "firstOutput": first,
            "ownedGlobs": owned_globs(target, &root),
            "placementRoot": root,
            "projectionsPresent": present,
        }),
    )
}

/// Working-tree files under a module's owned globs that no module has committed
/// and no other module's globs also match: files this module owns by elimination.
pub fn unclaimed_working_paths(
    workspace: &Path,
    store: &Store,
    target: &TargetDef,
    module: &str,
    sources: &[SourceModule],
) -> Result<Vec<String>> {
    let ownership = committed_ownership(store, &target.name)?;
    let Some(source) = sources.iter().find(|s| s.module == module) else {
        return Ok(Vec::new());
    };
    let root = placement_root(source);
    let src_dir = crate::paths::join_root(&root, &target.source_dir);
    let dir = workspace.join(&src_dir);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out: Vec<String> = Vec::new();
    for entry in scan_candidate(&dir)? {
        if entry.kind != EntryKind::File {
            continue;
        }
        let path = crate::paths::join_root(&src_dir, &entry.path);
        if !is_owned_path(target, &root, &path) {
            continue;
        }
        if sole_glob_owner(target, sources, &path, &ownership).as_deref() == Some(module) {
            out.push(path);
        }
    }
    Ok(out)
}

fn entries_from(files: &BTreeMap<String, Vec<u8>>) -> Vec<ScannedEntry> {
    files
        .iter()
        .map(|(path, bytes)| ScannedEntry {
            path: path.clone(),
            kind: EntryKind::File,
            bytes: bytes.clone(),
        })
        .collect()
}

/// A module's committed output as `path -> bytes`.
fn committed_output(
    store: &Store,
    target_name: &str,
    module: &str,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let Some(state) = crate::porcelain::committed_state(store, target_name, module)? else {
        return Ok(out);
    };
    if !crate::store_view::has_object(store, &state.output_tree) {
        return Ok(out);
    }
    for (path, (blob, _mode)) in flatten_tree(store, &state.output_tree)? {
        out.insert(path, get_blob(store, &blob)?);
    }
    Ok(out)
}

/// The wire spelling of an attribution mode on a staged record.
pub fn mode_slug(mode: AttributionMode) -> &'static str {
    match mode {
        AttributionMode::Prove => "prove",
        AttributionMode::PreProven => "pre-proven",
        AttributionMode::Escape => "escape",
    }
}

/// Write the staged record's metadata: what commit needs to find the pieces and
/// to know how the attribution update was meant to be judged.
///
/// The mode rides the record rather than the command line so that a staged
/// record commits the same way whoever picks it up. A record written before
/// modes existed carries only `noVerify` and reads as `escape` or `prove`.
pub fn write_record(
    record_dir: &Path,
    module: &str,
    target_name: &str,
    tree_hash: &str,
    attribution_present: bool,
    mode: AttributionMode,
) -> Result<()> {
    let record = json!({
        "attribution": attribution_present,
        "candidateTreeHash": tree_hash,
        "mode": mode_slug(mode),
        "module": module,
        "noVerify": mode == AttributionMode::Escape,
        "receiptVersion": crate::receipt::RECEIPT_VERSION,
        "target": target_name,
    });
    write_file(
        &record_dir.join("record.json"),
        &crate::canon::canonical_bytes(&record),
    )
}

/// The workspace-relative directory a staged record for one candidate lives in.
pub fn record_dir(workspace: &Path, module: &str, tree_hash: &str) -> PathBuf {
    workspace.join(STAGING_DIR).join(format!(
        "{}-{}",
        crate::paths::encode_name(module),
        &tree_hash[..16]
    ))
}

/// The workspace-relative spelling of a path, the form `add` reports and
/// `commit --staged` accepts.
pub fn relative_record(workspace: &Path, path: &Path) -> String {
    display_path(workspace, path)
}

/// Resolve the attribution update that rides this stage.
///
/// The order is transport first, affirmation second, refusal last. When the
/// diffs carry every recorded claim, nothing is asked for: the paperwork updates
/// itself as a consequence of the diff already being content-addressed on both
/// sides. When they do not, the listed claims are what `--attribution` affirms,
/// and an explicit map that covers the whole record still wins whole, because an
/// author reshaping a mapping is allowed to say so outright.
#[allow(clippy::too_many_arguments)]
fn resolve_attribution(
    workspace: &Path,
    store: &Store,
    target: &TargetDef,
    root: &str,
    module: &str,
    prompt: &SourceModule,
    candidate: &Candidate,
    attribution_path: Option<&Path>,
    no_verify: bool,
) -> Result<Option<Vec<u8>>> {
    let body_lines = prompt.normalized_body.lines().count() as u32;
    let supplied = match attribution_path {
        Some(path) => Some(std::fs::read(path).map_err(|e| disk::io(path, &e))?),
        None => None,
    };
    if no_verify {
        // The escape hatch proves nothing and says so: the record installs
        // marked stale, and an absent map stays absent.
        return Ok(supplied);
    }

    let transported = transport_for(workspace, store, target, module, prompt, candidate)?;

    match (transported, supplied) {
        // Nothing recorded to carry: the map is the author's to supply, exactly
        // as it was before transport existed.
        (None, Some(bytes)) => {
            let map = parse_map(&bytes)?;
            attribution::validate(target, root, module, &candidate.files, body_lines, &map)?;
            Ok(Some(bytes))
        }
        // A module's first add has no committed map to transport, and it demands
        // no hand-authored one either: the trivial whole map claims every staged
        // file in full by the whole prompt body. It is honestly coarse, it is
        // present and fresh rather than absent, and it is why the cold path to a
        // verified first commit never needs `--no-verify`.
        (None, None) => {
            let whole = attribution::whole_map(module, &target.name, &candidate.files);
            attribution::validate(target, root, module, &candidate.files, body_lines, &whole)?;
            Ok(Some(attribution::to_yaml(&whole)))
        }
        (Some(outcome), Some(bytes)) => {
            let map = parse_map(&bytes)?;
            let layered = layer_affirmations(module, &outcome, &map)?;
            attribution::validate(target, root, module, &candidate.files, body_lines, &layered)?;
            Ok(Some(attribution::to_yaml(&layered)))
        }
        (Some(outcome), None) => {
            // Transport seeds from the evidence a capture verb already recorded:
            // a claim refusing in a rewritten region is affirmed automatically
            // when a reference covering that region carries endpoint hashes that
            // still match the staged bytes, because the tool that applied the
            // edit owns its diff. A recorded reference whose hashes no longer
            // match affirms nothing and stays listed.
            let (outcome, affirmed) =
                self_affirm(outcome, &candidate.files, &prompt.normalized_body);
            if !outcome.complete() {
                let mut payload = refusal_payload(module, &outcome.refusals);
                if let Some(object) = payload.as_object_mut() {
                    object.insert("affirmedFromReferenceRecord".into(), json!(affirmed));
                }
                return Err(crate::error::error_with(
                    OutcomeCode::InvalidCandidate,
                    refusal_detail(module, &outcome.refusals),
                    payload,
                ));
            }
            let carried = outcome.record;
            attribution::validate(target, root, module, &candidate.files, body_lines, &carried)?;
            Ok(Some(attribution::to_yaml(&carried)))
        }
    }
}

/// Transport the module's recorded attribution onto the staged bytes and the
/// pending prompt body, or `None` when nothing is recorded yet.
fn transport_for(
    workspace: &Path,
    store: &Store,
    target: &TargetDef,
    module: &str,
    prompt: &SourceModule,
    candidate: &Candidate,
) -> Result<Option<TransportOutcome>> {
    let Some(state) = crate::porcelain::committed_state(store, &target.name, module)? else {
        return Ok(None);
    };
    let Some(recorded) = state.attribution.as_ref() else {
        return Ok(None);
    };
    if !crate::store_view::has_object(store, &recorded.record)
        || !crate::store_view::has_object(store, &recorded.prompt_hash)
    {
        return Ok(None);
    }
    let record_bytes = get_blob(store, &recorded.record)?;
    let Some(record) = attribution::parse(&String::from_utf8_lossy(&record_bytes)) else {
        return Ok(None);
    };
    let committed_body = String::from_utf8_lossy(&get_blob(store, &recorded.prompt_hash)?)
        .into_owned();
    let committed_files: BTreeMap<String, String> =
        committed_output(store, &target.name, module)?
            .into_iter()
            .map(|(path, bytes)| (path, String::from_utf8_lossy(&bytes).into_owned()))
            .collect();
    let staged_files: BTreeMap<String, String> = candidate
        .files
        .iter()
        .map(|(path, bytes)| (path.clone(), String::from_utf8_lossy(bytes).into_owned()))
        .collect();
    let _ = workspace;
    Ok(Some(transport_attribution(
        &record,
        &TransportInputs {
            committed_body: &committed_body,
            pending_body: &prompt.normalized_body,
            committed_files: &committed_files,
            staged_files: &staged_files,
        },
    )))
}

/// Affirm refused claims from the evidence a capture verb recorded.
///
/// A reference the verbs record carries the content hash of each endpoint's
/// post-edit bytes. When those hashes still match the staged bytes and the
/// pending body, the reference proves the current content is exactly what its
/// recorder wrote, so a claim landing in that region needs no hand-authored
/// affirmation: the record IS the affirmation. The claim keeps its recorded
/// coordinates, which the hashes prove are coordinates in these bytes.
///
/// Nothing here guesses. A reference whose hashes no longer match proves
/// nothing, affirms nothing, and its claim stays in the refusal list beside
/// every other.
fn self_affirm(
    outcome: TransportOutcome,
    staged_files: &BTreeMap<String, Vec<u8>>,
    pending_body: &str,
) -> (TransportOutcome, usize) {
    let body_lines = pending_body.lines().count() as u32;
    // The references whose evidence still holds, by the file they name.
    let mut evidence: BTreeMap<String, Vec<(u32, u32)>> = BTreeMap::new();
    for entry in &outcome.record.entries {
        let Some(file) = &entry.file else { continue };
        if !entry.self_affirming() {
            continue;
        }
        if !entry.hashes_match(staged_files.get(file).map(Vec::as_slice), pending_body) {
            continue;
        }
        evidence
            .entry(file.clone())
            .or_default()
            .push((entry.line_start, entry.line_end));
    }
    if evidence.is_empty() {
        return (outcome, 0);
    }

    let TransportOutcome { record, refusals } = outcome;
    let mut kept: Vec<crate::transport::ClaimRefusal> = Vec::new();
    let mut affirmed = 0usize;
    for refusal in refusals {
        let entry = &record.entries[refusal.index];
        let covered = entry
            .file
            .as_ref()
            .and_then(|file| evidence.get(file).map(|spans| (file.clone(), spans)))
            .map(|(file, spans)| {
                let lines = staged_files
                    .get(&file)
                    .map(|bytes| String::from_utf8_lossy(bytes).lines().count() as u32)
                    .unwrap_or(0);
                let in_bounds = entry.whole_file
                    || (entry.line_start >= 1 && entry.line_end <= lines);
                let prompt_in_bounds =
                    entry.whole_prompt || (entry.prompt_start >= 1 && entry.prompt_end <= body_lines);
                let overlaps = entry.whole_file
                    || spans.iter().any(|(start, end)| {
                        entry.line_start <= *end && *start <= entry.line_end
                    });
                in_bounds && prompt_in_bounds && overlaps
            })
            .unwrap_or(false);
        if covered {
            affirmed += 1;
            continue;
        }
        kept.push(refusal);
    }
    (
        TransportOutcome {
            record,
            refusals: kept,
        },
        affirmed,
    )
}

/// Layer affirmations over the transported remainder.
///
/// A map with one entry per listed claim affirms exactly those, in the order the
/// refusal listed them, and every carried claim is kept. A map covering the whole
/// record replaces it outright. Anything between is refused rather than guessed
/// at, because a partial map whose entries cannot be matched to claims is not an
/// affirmation of anything in particular.
fn layer_affirmations(
    module: &str,
    outcome: &TransportOutcome,
    supplied: &Attribution,
) -> Result<Attribution> {
    if outcome.complete() || supplied.entries.len() == outcome.record.entries.len() {
        return Ok(supplied.clone());
    }
    if supplied.entries.len() != outcome.refusals.len() {
        return Err(error(
            OutcomeCode::InvalidCandidate,
            format!(
                "the attribution update for module {module:?} carries {} entries, but the transport listed {} claims needing affirmation and the record holds {} in all; supply one entry per listed claim, in the order they were listed, or a complete map",
                supplied.entries.len(),
                outcome.refusals.len(),
                outcome.record.entries.len()
            ),
        ));
    }
    let mut layered = outcome.record.clone();
    for (affirmation, refusal) in supplied.entries.iter().zip(outcome.refusals.iter()) {
        layered.entries[refusal.index] = affirmation.clone();
    }
    Ok(layered)
}

/// Read a supplied `--attribution` map, answering a bad one with the whole
/// contract rather than a bare "not parseable".
///
/// The first refusal is the only one the author gets before they go rewrite the
/// file, so it carries every field, the closed vocabularies, and one complete
/// valid example. This is the same law the `--ref` payload already follows.
/// A map that fails mid-parse, or parses into no entries at all, is refused
/// naming the exact line and the construct that stopped the reader, beside the
/// full contract. A bare count of zero would describe the reader's outcome
/// rather than the author's document.
fn parse_map(bytes: &[u8]) -> Result<Attribution> {
    let bad = |why: String, located: Option<&attribution::MapParseError>| {
        crate::error::error_with(
            OutcomeCode::InvalidCandidate,
            why,
            json!({
                "mapContract": attribution::map_contract(),
                "stoppedAt": match located {
                    Some(err) => json!({
                        "construct": err.construct,
                        "detail": err.detail,
                        "line": err.line,
                    }),
                    None => Value::Null,
                },
            }),
        )
    };
    let text = std::str::from_utf8(bytes)
        .map_err(|_| bad("the --attribution file is not valid UTF-8".to_string(), None))?;
    let parsed = attribution::parse_detailed(text).map_err(|err| {
        bad(
            format!(
                "the --attribution file stopped being readable at line {}, reading a {}: {}",
                err.line, err.construct, err.detail
            ),
            Some(&err),
        )
    })?;
    if parsed.module.is_empty() || parsed.target.is_empty() {
        return Err(bad(
            "the --attribution file names no module or no target".to_string(),
            None,
        ));
    }
    Ok(parsed)
}

/// Every staged record currently sitting in the staging directory, workspace
/// relative, with the module and target each one names.
///
/// This is a plain directory read: staged records are disposable litter by the
/// git-state law, so what is there is the whole truth and nothing indexes them.
pub fn staged_records(workspace: &Path) -> Result<Vec<StagedRecord>> {
    let dir = workspace.join(STAGING_DIR);
    let mut out: Vec<StagedRecord> = Vec::new();
    let listing = match std::fs::read_dir(&dir) {
        Ok(listing) => listing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(disk::io(&dir, &e)),
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in listing {
        let entry = entry.map_err(|e| disk::io(&dir, &e))?;
        if entry.path().join("record.json").is_file() {
            paths.push(entry.path());
        }
    }
    // The directory hands entries back in whatever order the filesystem holds
    // them, which is exactly the ambient enumeration order the determinism
    // contract excludes: sort before anything reads them.
    paths.sort();
    for path in paths {
        let bytes = std::fs::read(path.join("record.json"))
            .map_err(|e| disk::io(&path.join("record.json"), &e))?;
        let meta: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        out.push(StagedRecord {
            module: meta["module"].as_str().unwrap_or_default().to_string(),
            target: meta["target"].as_str().unwrap_or("rust").to_string(),
            relative: display_path(workspace, &path),
            path,
        });
    }
    Ok(out)
}

/// One staged record as the staging directory holds it.
#[derive(Debug, Clone)]
pub struct StagedRecord {
    pub module: String,
    pub target: String,
    /// The workspace-relative spelling, which is what `--staged` accepts.
    pub relative: String,
    pub path: PathBuf,
}

/// `napl commit` with no arguments: install every staged record in dependency
/// wave order, one outcome reported per record.
///
/// A multi-module add followed by a bare commit is one command each. The
/// sequencing and the retry the decision table already defines belong to the
/// tool, so nobody hand-loops over records in wave order and gets it subtly
/// wrong. Each record still goes through exactly the same guarded transaction
/// `--staged` runs, and each reports its own outcome whatever the others did.
pub fn commit_all(workspace: &Path) -> Result<(Value, i32)> {
    let records = staged_records(workspace)?;
    let ordered = in_wave_order(workspace, records)?;
    let mut outcomes: Vec<Value> = Vec::new();
    let mut exit_code = 0;
    // Set once an earlier record in this invocation has moved the head. Only
    // then is a later record's write-conflict or stale-input this invocation's
    // own doing, and only then is re-deriving it the tool's job rather than a
    // report the caller has to act on.
    let mut head_moved = false;
    for record in &ordered {
        let mut report = commit_staged(workspace, &record.path);
        let mut retried = false;
        if head_moved && retryable_against_a_moved_head(report.outcome) {
            // Re-derive exactly what re-running `add` would produce now: the
            // record's own ingested bytes, re-drafted against the head this
            // invocation just advanced, with its resolved attribution carried
            // back in as affirmations. Modules sharing one crate overlap on the
            // crate's ownership write key, so the second one always arrives
            // against a head the first one moved; the retry is what makes that
            // pair one invocation instead of a hand-ordered sequence.
            if rederive_against_head(workspace, record).is_ok() {
                retried = true;
                report = commit_staged(workspace, &record.path);
            }
        }
        if report.outcome != OutcomeCode::Success && exit_code == 0 {
            exit_code = crate::error::outcome_exit_code(report.outcome);
        }
        if report.outcome == OutcomeCode::Success {
            head_moved = true;
        }
        outcomes.push(json!({
            "module": record.module,
            "outcome": report.payload["outcome"].clone(),
            "record": record.relative,
            "report": report.payload,
            "retried": retried,
            "target": record.target,
        }));
    }
    let mut payload = json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "installed": outcomes.len() as u64,
        "order": ordered
            .iter()
            .map(|record| json!(record.module))
            .collect::<Vec<Value>>(),
        "outcomes": outcomes,
    });
    // A bare commit that found nothing staged says so instead of dressing
    // emptiness as success, and it names the work that is actually waiting: every
    // module carrying working-tree drift, beside the exact `napl add` invocation
    // that would stage it. The empty commit is the teacher, never the trap.
    if ordered.is_empty() {
        let drifted = drifted_modules(workspace)?;
        if let Some(object) = payload.as_object_mut() {
            object.insert("stagedRecords".to_string(), json!(0));
            object.insert(
                "detail".to_string(),
                json!(if drifted.is_empty() {
                    "zero records were staged and no module carries working-tree drift, so there was nothing to install".to_string()
                } else {
                    format!(
                        "zero records were staged; {} module(s) carry working-tree drift and are listed with the exact `napl add` invocation that would stage each",
                        drifted.len()
                    )
                }),
            );
            object.insert(
                "driftedModules".to_string(),
                Value::Array(drifted),
            );
        }
    }
    Ok((payload, exit_code))
}

/// Every module whose committed output the working tree has moved away from,
/// beside the exact `napl add` invocation that stages it.
///
/// This is the same drift `status` and `diff` report, read straight off the
/// committed output trees, so the empty bare commit can never disagree with the
/// query surface about what is waiting.
fn drifted_modules(workspace: &Path) -> Result<Vec<Value>> {
    let store = disk::open(workspace);
    let Some(head) = store.head()? else {
        return Ok(Vec::new());
    };
    let mut listed: Vec<Value> = Vec::new();
    for ((target, module), state_hash) in snapshot_states(&store, &head)? {
        let state = read_module_state(&store, &state_hash)?;
        if !crate::store_view::has_object(&store, &state.output_tree) {
            continue;
        }
        let mut paths: Vec<String> = Vec::new();
        for (path, (blob, _mode)) in flatten_tree(&store, &state.output_tree)? {
            let bytes = std::fs::read(workspace.join(&path)).ok();
            // An unreadable working file is not drift: the reader knows nothing
            // about it, so it claims nothing, exactly as status does.
            if attribution::code_drifted(Some(blob.as_str()), bytes.as_deref()) {
                paths.push(path);
            }
        }
        if paths.is_empty() {
            continue;
        }
        listed.push(json!({
            "addCommand": format!("napl add --module {module}"),
            "driftedPaths": paths,
            "module": module,
            "target": target,
        }));
    }
    Ok(listed)
}

/// The two outcomes an earlier record in the same invocation can cause: the
/// head moved under this record, and moving it is what this invocation did.
///
/// `base-output-changed` is deliberately not here. It says the module's *own*
/// committed output moved, which no other module's commit can do, so it is a
/// genuine report to the caller rather than self-inflicted sequencing.
fn retryable_against_a_moved_head(outcome: OutcomeCode) -> bool {
    matches!(outcome, OutcomeCode::WriteConflict | OutcomeCode::StaleInput)
}

/// Re-derive a staged record against the current head, in place.
///
/// The record's ingested candidate bytes are the immutable truth of what was
/// staged, whichever of the three sources produced them, so re-running the add
/// pipeline over them is exactly re-running add: the receipt is re-drafted
/// against the head that just moved, the attribution transport is recomputed,
/// and the resolved map already in the record rides back in as affirmations.
/// The record directory is keyed by the candidate tree hash, which the bytes did
/// not change, so the record rewrites itself at the same path.
fn rederive_against_head(workspace: &Path, record: &StagedRecord) -> Result<()> {
    let (_, candidate_dir, attribution_path, mode) = resolve(&record.path)?;
    add(
        workspace,
        &record.target,
        &record.module,
        &AddSource::CandidateDir(candidate_dir),
        attribution_path.as_deref(),
        None,
        mode == AttributionMode::Escape,
        false,
    )?;
    Ok(())
}

/// Remove one staged record directory.
fn sweep_record(workspace: &Path, record: &Path) -> Result<()> {
    let dir = if record.join("record.json").is_file() {
        record.to_path_buf()
    } else if record.file_name().and_then(|n| n.to_str()) == Some("record.json") {
        match record.parent() {
            Some(parent) => parent.to_path_buf(),
            None => return Ok(()),
        }
    } else {
        return Ok(());
    };
    if !dir.starts_with(workspace.join(STAGING_DIR)) {
        return Ok(());
    }
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(disk::io(&dir, &e)),
    }
}

/// Sort staged records into dependency wave order, the order commit installs in.
///
/// A module the graph does not place sorts after every placed one rather than
/// blocking the whole batch: its own commit will say what is wrong with it, and
/// refusing to sequence is not the same as refusing to install.
fn in_wave_order(workspace: &Path, records: Vec<StagedRecord>) -> Result<Vec<StagedRecord>> {
    let sources = discover_sources(workspace)?;
    let mut keyed: Vec<(usize, String, StagedRecord)> = Vec::new();
    for record in records {
        let wave = crate::compile::graph_for(&sources, &record.target)
            .ok()
            .and_then(|graph| crate::graph::topological_levels(&graph).ok())
            .and_then(|levels| levels.get(&record.module).copied())
            .unwrap_or(usize::MAX);
        keyed.push((wave, record.relative.clone(), record));
    }
    keyed.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    Ok(keyed.into_iter().map(|(_, _, record)| record).collect())
}

/// Install what add staged: read the staged record and run the one guarded
/// commit over the immutable staged copy.
///
/// A record that installs is swept. It has become history, and leaving it in the
/// staging directory would make the next bare commit re-attempt an installed
/// transition against a head that has already moved past it. Nobody should ever
/// hand-edit `.napl` to be rid of one, and nobody should have to.
pub fn commit_staged(workspace: &Path, record: &Path) -> CommitReport {
    let report = match resolve(record) {
        Ok((receipt_path, candidate_dir, attribution_path, mode)) => commit_with_mode(
            workspace,
            &receipt_path,
            &candidate_dir,
            attribution_path.as_deref(),
            mode,
        ),
        Err(err) => CommitReport {
            outcome: err.code,
            payload: error_payload(&err, false, false),
        },
    };
    if report.outcome == OutcomeCode::Success {
        if let Err(err) = sweep_record(workspace, record) {
            return CommitReport {
                outcome: err.code,
                payload: error_payload(&err, true, true),
            };
        }
    }
    report
}

fn resolve(record: &Path) -> Result<(PathBuf, PathBuf, Option<PathBuf>, AttributionMode)> {
    let record_dir = if record.join("record.json").is_file() {
        record.to_path_buf()
    } else if record.file_name().and_then(|n| n.to_str()) == Some("record.json") {
        record
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        return Err(error(
            OutcomeCode::InvalidReceipt,
            format!("no staged record at {}", record.display()),
        ));
    };
    let bytes = std::fs::read(record_dir.join("record.json"))
        .map_err(|e| disk::io(&record_dir.join("record.json"), &e))?;
    let meta: Value = serde_json::from_slice(&bytes).map_err(|e| {
        error(
            OutcomeCode::InvalidReceipt,
            format!("staged record is not JSON: {e}"),
        )
    })?;
    let no_verify = meta["noVerify"].as_bool().unwrap_or(false);
    let mode = match meta["mode"].as_str() {
        Some("pre-proven") => AttributionMode::PreProven,
        Some("escape") => AttributionMode::Escape,
        Some("prove") => AttributionMode::Prove,
        // A record written before modes existed says only whether it escaped.
        _ if no_verify => AttributionMode::Escape,
        _ => AttributionMode::Prove,
    };
    let attribution_path = if meta["attribution"].as_bool().unwrap_or(false) {
        Some(record_dir.join("attribution.yaml"))
    } else {
        None
    };
    Ok((
        record_dir.join("receipt.json"),
        record_dir.join("candidate"),
        attribution_path,
        mode,
    ))
}

fn display_path(workspace: &Path, path: &Path) -> String {
    path.strip_prefix(workspace)
        .map(|rest| rest.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}
