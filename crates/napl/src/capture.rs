//! `napl edit` and `napl write`: the deterministic capture layer in front of the
//! same guarded door.
//!
//! The verbs carry the familiar tool signatures and add capture, never
//! exclusivity: either side is editable, a prompt or a generated file, by a
//! human or an LLM, and a hand edit through an ordinary editor stays equally
//! legal. Nothing here synthesizes or rewrites prose beyond the bytes given,
//! invokes a model, decides placement, repairs a reference, or bypasses the
//! guard. `add` and `commit` remain exactly what they are; a reference-bearing
//! call goes through them.
//!
//! Each call is validate, apply, capture, in that order. Only a call that will
//! succeed touches the working tree, so every refusal leaves every file
//! byte-identical, and a refusal payload says so.
//!
//! `napl write` takes the file's full content from stdin, which its usage line
//! says, and empty stdin refuses rather than truncating: `--empty` is the
//! spelling that authorizes writing a zero-byte file, so a forgotten pipe can
//! never silently empty a file.
//!
//! The verbs read no clock. Model identity and timestamp come from the session
//! window's log lines or read `unavailable`, so the same call over the same
//! working tree, store state, and log bytes produces byte-identical records.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::attribution::{self, Attribution, Direction, Entry, Provenance, UsageRef, UsageWindow};
use napl_store::store_hash::{object_name, ObjectKind};

use crate::canon::canonical_bytes;
use crate::cli::{flag, has_switch, positional, require_flag, resolve_workspace, CliResult};
use crate::commit::AttributionMode;
use crate::disk;
use crate::error::{error, CompilerError, OutcomeCode, Result};
use crate::paths::is_under;
use crate::source::{parse_source, SourceModule};
use crate::store_view::get_blob;
use crate::target::{builtin_target, is_owned_path, placement_root, TargetDef};
use crate::workspace::{discover_sources, write_file};

/// The usage-proxy log, workspace-relative. A recorded window names this path
/// rather than an absolute one, so a record is the same on any machine.
pub const USAGE_LOG_PATH: &str = ".napl/usage-proxy.jsonl";

/// The media type of that log, as the usage-proxy prompt names it.
pub const USAGE_LOG_MEDIA_TYPE: &str = "application/x-napl-usage-proxy-jsonl-v1";

/// The environment variable naming the session window, injected by `napl agent`
/// into every child it wraps. `--session` overrides it.
pub const SESSION_VARIABLE: &str = "NAPL_SESSION";

/// What a verb will write, once every validation has passed.
struct Application {
    /// The target's workspace-relative path.
    path: String,
    bytes: Vec<u8>,
}

pub(crate) fn run_edit(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let given = positional(args, 1)?;
    let old = require_flag(args, "--old-string")?;
    let new = require_flag(args, "--new-string")?;
    let replace_all = has_switch(args, "--replace-all");
    let path = match relative_target(&workspace, cwd, &given) {
        Ok(path) => path,
        Err(err) => return Ok(refusal(&err)),
    };
    let current = match std::fs::read(workspace.join(&path)) {
        Ok(bytes) => bytes,
        Err(e) => return Ok(refusal(&disk::io(&workspace.join(&path), &e))),
    };
    let replaced = match replace_exact(&current, old.as_bytes(), new.as_bytes(), replace_all) {
        Ok(bytes) => bytes,
        Err(err) => return Ok(refusal(&err)),
    };
    apply_and_capture(&workspace, args, Application { path, bytes: replaced })
}

pub(crate) fn run_write(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let given = positional(args, 1)?;
    let path = match relative_target(&workspace, cwd, &given) {
        Ok(path) => path,
        Err(err) => return Ok(refusal(&err)),
    };
    let mut bytes: Vec<u8> = Vec::new();
    if std::io::stdin().read_to_end(&mut bytes).is_err() {
        return Ok(refusal(&error(
            OutcomeCode::IoError,
            "napl write reads the file's full content from stdin, which could not be read",
        )));
    }
    // A forgotten pipe reaches here as empty stdin, and truncating the target
    // silently would make the commonest mistake the most destructive one. Writing
    // nothing is a legitimate intent, so it has a spelling: `--empty` authorizes
    // it explicitly and empty stdin alone never does. The refusal is a usage
    // error under the command line contract and applies nothing.
    if bytes.is_empty() && !has_switch(args, "--empty") {
        return Err(crate::cli::usage(
            "napl write takes the file's full content from stdin, and stdin was empty: \
             pass --empty to authorize writing a zero-byte file, or pipe the content in",
        ));
    }
    apply_and_capture(&workspace, args, Application { path, bytes })
}

/// Write a file's full content, as `napl write` does, from a caller that already
/// holds the bytes. The one seam a test or an embedding driver uses instead of
/// stdin; every rule below is the same.
pub fn write_bytes(workspace: &Path, path: &str, bytes: &[u8], reference: Option<&str>, session: Option<&str>) -> Result<CliResult> {
    let application = Application {
        path: path.to_string(),
        bytes: bytes.to_vec(),
    };
    capture(workspace, application, reference, session)
}

/// Replace an exact occurrence, as `napl edit` does, from a caller that already
/// holds the strings.
pub fn edit_bytes(
    workspace: &Path,
    path: &str,
    old: &str,
    new: &str,
    replace_all: bool,
    reference: Option<&str>,
    session: Option<&str>,
) -> Result<CliResult> {
    let current = std::fs::read(workspace.join(path))
        .map_err(|e| disk::io(&workspace.join(path), &e))?;
    let replaced = match replace_exact(&current, old.as_bytes(), new.as_bytes(), replace_all) {
        Ok(bytes) => bytes,
        Err(err) => return Ok(refusal(&err)),
    };
    capture(
        workspace,
        Application {
            path: path.to_string(),
            bytes: replaced,
        },
        reference,
        session,
    )
}

fn apply_and_capture(
    workspace: &Path,
    args: &[String],
    application: Application,
) -> Result<CliResult> {
    let reference = flag(args, "--ref")?;
    let session = flag(args, "--session")?;
    capture(
        workspace,
        application,
        reference.as_deref(),
        session.as_deref(),
    )
}

/// Validate, apply, capture.
fn capture(
    workspace: &Path,
    application: Application,
    reference: Option<&str>,
    session: Option<&str>,
) -> Result<CliResult> {
    let sources = discover_sources(workspace)?;

    // A prompt target's RESULT is validated first, by the same reader `check` and
    // `add` use. A result that fails refuses and applies nothing.
    if is_prompt(&application.path) {
        if let Err(err) = validate_prompt(&application.path, &application.bytes) {
            return Ok(refusal(&err));
        }
    }

    // The reference is validated against the bytes that will exist after the
    // edit, which is the content it is a claim about. It is validated
    // referentially only, exactly as strong as attribution validation.
    let claim = match reference {
        None => None,
        Some(text) => match parse_reference(text) {
            Ok(claim) => Some(claim),
            Err(err) => return Ok(refusal(&err)),
        },
    };
    let resolved = match &claim {
        None => None,
        Some(claim) => match resolve_reference(workspace, &sources, &application, claim) {
            Ok(resolved) => Some(resolved),
            Err(err) => return Ok(refusal(&err)),
        },
    };

    // Every validation passed, so the working tree may be touched.
    write_file(&workspace.join(&application.path), &application.bytes)?;

    let Some(resolved) = resolved else {
        // A call without a reference is a plain edit: apply, no record, no store
        // touch. Any existing reference whose endpoint this moved needs no
        // marking, because both-ends staleness is computed at read time.
        // A written or edited file is working-tree drift until it is staged and
        // committed, so the success payload spells the sequence that performs
        // the second act: `napl add` for the module, then `napl commit`.
        let sequence = add_then_commit(&sources, &application.path);
        return Ok(ok_payload(json!({
            "applied": true,
            "contractVersion": crate::version::CONTRACT_VERSION,
            "editedPathState": "working-tree drift",
            "nextSteps": sequence.steps,
            "outcome": "applied",
            "path": application.path,
            "recorded": false,
            "semanticStatePublished": false,
            "sequence": sequence.detail,
        })));
    };

    record_reference(workspace, &resolved, session)
}

// --------------------------------------------------------------- the edit rule

/// Replace an exact occurrence, or refuse.
///
/// An `--old-string` that matches nowhere, matches more than once without
/// `--replace-all`, or equals `--new-string` is `edit-mismatch`, so a no-op edit
/// can never mint a record.
fn replace_exact(
    current: &[u8],
    old: &[u8],
    new: &[u8],
    replace_all: bool,
) -> Result<Vec<u8>> {
    if old == new {
        return Err(error(
            OutcomeCode::EditMismatch,
            "--old-string equals --new-string, so the edit is a no-op",
        ));
    }
    let hits = occurrences(current, old);
    if hits.is_empty() {
        return Err(error(
            OutcomeCode::EditMismatch,
            "--old-string matches nowhere in the file",
        ));
    }
    if hits.len() > 1 && !replace_all {
        return Err(error(
            OutcomeCode::EditMismatch,
            format!(
                "--old-string matches {} times; pass --replace-all to replace every occurrence",
                hits.len()
            ),
        ));
    }
    let chosen = if replace_all { &hits[..] } else { &hits[..1] };
    let mut out: Vec<u8> = Vec::with_capacity(current.len());
    let mut cursor = 0usize;
    for start in chosen {
        out.extend_from_slice(&current[cursor..*start]);
        out.extend_from_slice(new);
        cursor = start + old.len();
    }
    out.extend_from_slice(&current[cursor..]);
    Ok(out)
}

/// The start offsets of every non-overlapping occurrence, left to right. An
/// empty needle occurs nowhere: it would otherwise "match" at every boundary and
/// make the count meaningless.
fn occurrences(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    if needle.is_empty() || needle.len() > haystack.len() {
        return out;
    }
    let mut index = 0usize;
    while index + needle.len() <= haystack.len() {
        if &haystack[index..index + needle.len()] == needle {
            out.push(index);
            index += needle.len();
        } else {
            index += 1;
        }
    }
    out
}

// ------------------------------------------------------------- prompt validity

fn is_prompt(path: &str) -> bool {
    path.ends_with(&format!(".{}", crate::source::SOURCE_EXTENSION))
}

/// Validate a prompt target's result with the same reader `check` and `add` use.
fn validate_prompt(path: &str, bytes: &[u8]) -> Result<()> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        error(
            OutcomeCode::PromptInvalid,
            format!("the result for {path:?} is not valid UTF-8"),
        )
    })?;
    parse_source(path, text).map(|_| ()).map_err(|err| {
        error(
            OutcomeCode::PromptInvalid,
            format!("the result for {path:?} does not parse: {}", err.detail),
        )
    })
}

// ------------------------------------------------------------- the reference

/// A reference exactly as a caller spells it: a direction and both endpoints.
struct ReferenceClaim {
    direction: Direction,
    module: String,
    file: String,
    line_start: u32,
    line_end: u32,
    prompt_start: u32,
    prompt_end: u32,
    note: String,
}

/// A reference proven against the post-edit bytes, with the module it belongs to.
struct ResolvedReference {
    module: String,
    target: TargetDef,
    entry: Entry,
}

/// The whole `--ref` contract, carried by every refusal a ref payload earns.
///
/// A contract discovered one missing field per attempt is a contract reverse
/// engineered, so the FIRST validation failure answers with all of it: every
/// field with its meaning, the closed list of direction values, and one complete
/// valid example. There is no second, more informative refusal to work towards.
pub fn ref_contract() -> Value {
    json!({
        "directions": [
            Direction::CodeToPrompt.as_str(),
            Direction::PromptToCode.as_str(),
        ],
        "example": {
            "direction": "code_to_prompt",
            "file": "crates/example/src/greet.rs",
            "lines": [12, 18],
            "module": "example",
            "note": "the greeting the prompt's second paragraph asks for",
            "promptLines": [4, 9],
        },
        "fields": [
            {
                "meaning": "which way the reference was recorded, one of the direction values listed here",
                "name": "direction",
                "required": true,
            },
            {
                "meaning": "the workspace-relative generated file the code endpoint names, inside the module's placement",
                "name": "file",
                "required": true,
            },
            {
                "meaning": "the code endpoint as a pair of 1-based inclusive line numbers in that file",
                "name": "lines",
                "required": true,
            },
            {
                "meaning": "the module the reference belongs to, by its name in the prompt frontmatter",
                "name": "module",
                "required": true,
            },
            {
                "meaning": "free text recorded with the reference; absent reads as the empty note",
                "name": "note",
                "required": false,
            },
            {
                "meaning": "the prompt endpoint as a pair of 1-based inclusive line numbers in the normalized body",
                "name": "promptLines",
                "required": true,
            },
        ],
        "flag": "--ref",
        "shape": "a single JSON object",
    })
}

/// A ref refusal: the reason, and the whole contract beside it.
fn ref_refusal(why: String) -> crate::error::CompilerError {
    crate::error::error_with(
        OutcomeCode::ReferenceUnresolvable,
        why,
        json!({ "refContract": ref_contract() }),
    )
}

fn parse_reference(text: &str) -> Result<ReferenceClaim> {
    let bad = ref_refusal;
    let value: Value = serde_json::from_str(text)
        .map_err(|e| bad(format!("--ref is not JSON: {e}")))?;
    if !value.is_object() {
        return Err(bad("--ref must be a single JSON object".to_string()));
    }
    let text_field = |name: &str| -> Result<String> {
        value[name]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| bad(format!("--ref has no {name} string")))
    };
    let pair = |name: &str| -> Result<(u32, u32)> {
        let entries = value[name]
            .as_array()
            .ok_or_else(|| bad(format!("--ref has no {name} pair")))?;
        if entries.len() != 2 {
            return Err(bad(format!("--ref {name} is not a pair of line numbers")));
        }
        let numbers: Vec<u32> = entries
            .iter()
            .filter_map(|entry| entry.as_u64())
            .filter_map(|entry| u32::try_from(entry).ok())
            .collect();
        if numbers.len() != 2 {
            return Err(bad(format!("--ref {name} is not a pair of line numbers")));
        }
        Ok((numbers[0].min(numbers[1]), numbers[0].max(numbers[1])))
    };
    let direction = match value["direction"].as_str() {
        Some("code_to_prompt") => Direction::CodeToPrompt,
        Some("prompt_to_code") => Direction::PromptToCode,
        Some(other) => {
            return Err(bad(format!(
                "--ref names direction {other:?}, which the reference contract does not have"
            )))
        }
        None => return Err(bad("--ref has no direction".to_string())),
    };
    let (line_start, line_end) = pair("lines")?;
    let (prompt_start, prompt_end) = pair("promptLines")?;
    Ok(ReferenceClaim {
        direction,
        module: text_field("module")?,
        file: text_field("file")?,
        line_start,
        line_end,
        prompt_start,
        prompt_end,
        note: value["note"].as_str().unwrap_or_default().to_string(),
    })
}

/// Prove a reference referentially, and no more: the file path inside the owning
/// module's placement, both line ranges present in the post-edit bytes of their
/// files. Nothing semantic is examined, so the record never implies the sentence
/// describes the code.
fn resolve_reference(
    workspace: &Path,
    sources: &[SourceModule],
    application: &Application,
    claim: &ReferenceClaim,
) -> Result<ResolvedReference> {
    let bad = ref_refusal;
    let source = sources
        .iter()
        .find(|source| source.module == claim.module)
        .ok_or_else(|| {
            bad(format!(
                "--ref names module {:?}, which has no prompt file in the workspace",
                claim.module
            ))
        })?;
    let target = builtin_target("rust")?;
    let root = placement_root(source);
    if !is_under(&claim.file, &root) || !is_owned_path(&target, &root, &claim.file) {
        return Err(bad(format!(
            "--ref names {:?}, which is outside the placement of module {:?}",
            claim.file, claim.module
        )));
    }

    // The prompt endpoint is judged against the prompt as it will be, which is
    // the edited bytes when the edit is the prompt's own.
    let body = if application.path == source.path {
        let text = std::str::from_utf8(&application.bytes).map_err(|_| {
            bad(format!("the result for {:?} is not valid UTF-8", source.path))
        })?;
        parse_source(&source.path, text)?.normalized_body
    } else {
        source.normalized_body.clone()
    };
    let body_lines = body.lines().count() as u32;
    check_range(
        claim.prompt_start,
        claim.prompt_end,
        body_lines,
        &format!("the normalized body of {:?}", source.path),
    )?;

    // The code endpoint is judged the same way, against post-edit bytes.
    let code_bytes = if application.path == claim.file {
        application.bytes.clone()
    } else {
        std::fs::read(workspace.join(&claim.file)).map_err(|_| {
            bad(format!(
                "--ref names {:?}, which the working tree does not contain",
                claim.file
            ))
        })?
    };
    let code_lines = String::from_utf8_lossy(&code_bytes).lines().count() as u32;
    check_range(
        claim.line_start,
        claim.line_end,
        code_lines,
        &format!("the post-edit bytes of {:?}", claim.file),
    )?;

    // A reference the verb records is evidence, and evidence serves itself: the
    // record names the content hash of each endpoint's post-edit bytes, the file
    // as this verb wrote it and the normalized body it validated against. Every
    // later reader judges freshness from these first, and the next add affirms
    // this region from them instead of demanding a hand-authored map.
    let code_hash = object_name(ObjectKind::Blob, &code_bytes);
    let prompt_hash = object_name(ObjectKind::Blob, body.as_bytes());

    Ok(ResolvedReference {
        module: claim.module.clone(),
        target,
        entry: Entry {
            prompt_start: claim.prompt_start,
            prompt_end: claim.prompt_end,
            file: Some(claim.file.clone()),
            line_start: claim.line_start,
            line_end: claim.line_end,
            note: claim.note.clone(),
            direction: claim.direction,
            provenance: Provenance::default(),
            // A captured reference names both endpoints explicitly: the verbs
            // record the bytes the caller pointed at, never a whole file.
            whole_prompt: false,
            whole_file: false,
            code_hash: Some(code_hash),
            prompt_hash: Some(prompt_hash),
        },
    })
}

fn check_range(start: u32, end: u32, available: u32, what: &str) -> Result<()> {
    let bad = ref_refusal;
    if start == 0 || start > end {
        return Err(bad(format!("--ref names the empty range {start}-{end}")));
    }
    if end > available {
        return Err(bad(format!(
            "--ref names lines {start}-{end} but {what} has {available} lines"
        )));
    }
    Ok(())
}

// ------------------------------------------------------------ the capture step

/// Stage a reference-only record and commit it through the guarded transaction,
/// in the same invocation.
///
/// The candidate is the module's own committed output, byte for byte, so the
/// transition carries the reference entry and its provenance with no output-tree
/// change and no surface change. Every rule of the decision table, journaled
/// atomicity, and recovery applies to it unchanged.
fn record_reference(
    workspace: &Path,
    resolved: &ResolvedReference,
    session: Option<&str>,
) -> Result<CliResult> {
    let store = disk::init(workspace)?;
    let target = resolved.target.name.clone();
    let state = crate::porcelain::committed_state(&store, &target, &resolved.module)?
        .ok_or_else(|| {
            error(
                OutcomeCode::ReferenceUnresolvable,
                format!(
                    "module {:?} has no committed output for a reference to attach to",
                    resolved.module
                ),
            )
        })?;

    // Materialize the committed output as the candidate. The reference-only
    // transition changes the attribution record and nothing else.
    let scratch = store
        .root
        .join("tmp")
        .join(format!("capture-{}", crate::paths::encode_name(&resolved.module)));
    if scratch.exists() {
        std::fs::remove_dir_all(&scratch).map_err(|e| disk::io(&scratch, &e))?;
    }
    let owned = crate::store_view::flatten_tree(&store, &state.output_tree)?;
    if owned.is_empty() {
        return Ok(refusal(&error(
            OutcomeCode::ReferenceUnresolvable,
            format!(
                "module {:?} has no committed files for a reference to attach to",
                resolved.module
            ),
        )));
    }
    for (path, (blob, _mode)) in &owned {
        write_file(&scratch.join(path), &get_blob(&store, blob)?)?;
    }

    // Carry the module's recorded references forward and add this one, with the
    // provenance the session window supplies.
    let mut entry = resolved.entry.clone();
    let provenance = window_provenance(workspace, session);
    entry.provenance = provenance.clone();
    let mut record = match crate::porcelain::committed_attribution_yaml(&store, &target, &resolved.module)? {
        Some(bytes) => attribution::parse(&String::from_utf8_lossy(&bytes)).ok_or_else(|| {
            error(
                OutcomeCode::StoreIntegrity,
                format!(
                    "the committed attribution of module {:?} is not a parseable record",
                    resolved.module
                ),
            )
        })?,
        None => Attribution {
            module: resolved.module.clone(),
            target: target.clone(),
            stale: false,
            entries: Vec::new(),
        },
    };
    record.stale = false;
    if !record.entries.contains(&entry) {
        record.entries.push(entry);
    }
    let yaml = attribution::to_yaml(&record);

    // Stage exactly as `add` stages, then commit exactly as `commit --staged`
    // commits. The staged record carries the mode, so the reference the verb
    // already proved is installed fresh rather than judged a second time against
    // bytes it never claimed anything about.
    let candidate = crate::candidate::ingest(
        &crate::workspace::scan_candidate(&scratch)?,
        crate::candidate::default_limits(),
    )?;
    let record_dir = crate::staging::record_dir(workspace, &resolved.module, &candidate.tree_hash);
    if record_dir.exists() {
        std::fs::remove_dir_all(&record_dir).map_err(|e| disk::io(&record_dir, &e))?;
    }
    for (path, bytes) in &candidate.files {
        write_file(&record_dir.join("candidate").join(path), bytes)?;
    }
    // The staged record reports its session window, never a total: the window is
    // the reference, and `napl cost` sums the log's lines at read time. Reported
    // telemetry never enters a receipt's semantic identity, so this changes what
    // the record says it cost and nothing about what it installs.
    let mut receipt = crate::authoring::draft_receipt(
        workspace,
        &target,
        &resolved.module,
        &scratch,
        None,
    )?;
    if let Some(window @ UsageRef::Window(_)) = &provenance.usage {
        receipt["reported"] = json!({ "usage": { "window": window.as_json() } });
    }
    write_file(
        &record_dir.join("receipt.json"),
        &canonical_bytes(&receipt),
    )?;
    write_file(&record_dir.join("attribution.yaml"), &yaml)?;
    crate::staging::write_record(
        &record_dir,
        &resolved.module,
        &target,
        &candidate.tree_hash,
        true,
        AttributionMode::PreProven,
    )?;

    let report = crate::staging::commit_staged(workspace, &record_dir);
    let recorded_entry = record
        .entries
        .last()
        .cloned()
        .unwrap_or_default();
    let mut payload = report.payload;
    if let Some(object) = payload.as_object_mut() {
        object.insert("applied".to_string(), Value::Bool(true));
        object.insert("recorded".to_string(), Value::Bool(true));
        // Recording a reference and advancing the committed baseline are
        // different acts. The transition installed here carries the reference and
        // no output-tree change at all, so the file the caller just edited is
        // still working-tree drift. Saying it in the payload is what stops
        // `recorded: true` from being read as "committed".
        object.insert(
            "editedPathState".to_string(),
            Value::String("working-tree drift".to_string()),
        );
        object.insert(
            "driftUntil".to_string(),
            Value::String(format!(
                "the edited file remains working-tree drift until module {:?} is committed; this transition recorded a reference and changed no output tree",
                resolved.module
            )),
        );
        object.insert("outputTreeChanged".to_string(), Value::Bool(false));
        // The payload spells the act that advances the baseline, so nobody reads
        // `recorded: true` as committed and nobody feeds a bare commit nothing.
        let sequence = sequence_for_module(&resolved.module);
        object.insert("nextSteps".to_string(), Value::Array(sequence.steps));
        object.insert("sequence".to_string(), Value::String(sequence.detail));
        object.insert("reference".to_string(), recorded_entry.as_json());
        object.insert(
            "staged".to_string(),
            Value::String(crate::staging::relative_record(workspace, &record_dir)),
        );
    }
    Ok(CliResult {
        stdout: canonical_bytes(&payload),
        exit_code: crate::error::outcome_exit_code(report.outcome),
    })
}

// -------------------------------------------------------------- the window

/// The session window a call records, read from the log the usage proxy appends
/// to.
///
/// The recorded usage reference is the window itself, never a total: media type,
/// workspace-relative log path, session id, and the line span observed here.
/// Model identity and timestamp come from the window's log lines; a call with no
/// window records neither, and every absent field reads `unavailable`.
fn window_provenance(workspace: &Path, session: Option<&str>) -> Provenance {
    let Some(session) = session_id(session) else {
        return Provenance::default();
    };
    let Ok(text) = std::fs::read_to_string(workspace.join(USAGE_LOG_PATH)) else {
        return Provenance::default();
    };
    let mut span: Option<(u32, u32)> = None;
    let mut model: Option<String> = None;
    let mut timestamp: Option<String> = None;
    for (index, line) in text.lines().enumerate() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["session"].as_str() != Some(session.as_str()) {
            continue;
        }
        let number = (index + 1) as u32;
        span = Some(match span {
            None => (number, number),
            Some((start, _)) => (start, number),
        });
        // The window's own lines name the model and the moment; the later line
        // wins, so the record names the call this edit most closely followed.
        if let Some(named) = reported(&value["model"]) {
            model = Some(named);
        }
        if let Some(named) = reported(&value["timestamp"]) {
            timestamp = Some(named);
        }
    }
    let Some((line_start, line_end)) = span else {
        return Provenance::default();
    };
    Provenance {
        model,
        timestamp,
        tool_version: None,
        usage: Some(UsageRef::Window(UsageWindow {
            media_type: USAGE_LOG_MEDIA_TYPE.to_string(),
            log_path: USAGE_LOG_PATH.to_string(),
            session,
            line_start,
            line_end,
        })),
    }
}

/// The session this call belongs to: the flag, or the environment variable the
/// wrapper injects, or none at all.
fn session_id(session: Option<&str>) -> Option<String> {
    if let Some(explicit) = session {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
        return None;
    }
    // The one environment read in the toolchain, and the contract names it: a
    // call made under `napl agent` carries its window with no extra argument.
    let inherited = std::env::var(SESSION_VARIABLE).ok()?;
    let trimmed = inherited.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// A log field that actually names something. The proxy writes `unavailable`
/// where it read nothing, and that is not a value to carry forward.
fn reported(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    if text.is_empty() || text == attribution::UNAVAILABLE {
        None
    } else {
        Some(text.to_string())
    }
}

// ---------------------------------------------------------------- plumbing

/// The workspace-relative path a verb targets, refused when it escapes the
/// workspace.
///
/// An absolute path is honored as given. A relative one is resolved against the
/// working directory first, which is what a caller standing inside the workspace
/// means, and against the workspace root otherwise, which is how every record in
/// the store already spells a path.
fn relative_target(workspace: &Path, cwd: &Path, given: &str) -> Result<String> {
    let raw = PathBuf::from(given);
    let absolute = if raw.is_absolute() {
        raw
    } else {
        let from_cwd = cwd.join(&raw);
        if from_cwd.starts_with(workspace) {
            from_cwd
        } else {
            workspace.join(&raw)
        }
    };
    let relative = absolute.strip_prefix(workspace).map_err(|_| {
        error(
            OutcomeCode::IoError,
            format!("{given}: the path is outside the workspace"),
        )
    })?;
    let mut parts: Vec<String> = Vec::new();
    for component in relative.components() {
        match component {
            std::path::Component::Normal(os) => {
                parts.push(os.to_string_lossy().into_owned())
            }
            std::path::Component::CurDir => {}
            _ => {
                return Err(error(
                    OutcomeCode::IoError,
                    format!("{given}: the path is not canonical"),
                ))
            }
        }
    }
    Ok(parts.join("/"))
}

/// The sequence that advances the committed baseline past bytes a capture verb
/// just wrote: `napl add` for the module, then `napl commit`.
///
/// Applying a file and committing it are different acts. Spelling the second one
/// in every success payload is what stops `applied: true` from being read as
/// committed and what stops anyone from feeding a bare commit nothing.
struct AddThenCommit {
    steps: Vec<Value>,
    detail: String,
}

fn add_then_commit(sources: &[SourceModule], path: &str) -> AddThenCommit {
    match owning_module(sources, path) {
        Some(module) => sequence_from(format!("napl add --module {module}")),
        // A path no single module owns is still stageable by name, and the path
        // form resolves the owner the same way add does, so that is the honest
        // spelling here rather than a guessed module.
        None => sequence_from(format!("napl add {path}")),
    }
}

fn sequence_for_module(module: &str) -> AddThenCommit {
    sequence_from(format!("napl add --module {module}"))
}

fn sequence_from(add: String) -> AddThenCommit {
    let detail = format!(
        "the file this verb wrote is working-tree drift until it is staged and committed; run `{add}` then `napl commit`"
    );
    AddThenCommit {
        steps: vec![Value::String(add), Value::String("napl commit".to_string())],
        detail,
    }
}

/// The single module that owns a working-tree path, when exactly one does.
///
/// A prompt is owned by the module it declares. A code path is owned by the
/// module whose placement and owned globs cover it, and a path several modules
/// sharing one crate all match is owned by none of them here, because naming one
/// would be a guess.
fn owning_module(sources: &[SourceModule], path: &str) -> Option<String> {
    if let Some(source) = sources.iter().find(|source| source.path == path) {
        return Some(source.module.clone());
    }
    let target = builtin_target("rust").ok()?;
    let mut owners = sources.iter().filter(|source| {
        let root = placement_root(source);
        is_under(path, &root) && is_owned_path(&target, &root, path)
    });
    let first = owners.next()?;
    match owners.next() {
        Some(_) => None,
        None => Some(first.module.clone()),
    }
}

fn ok_payload(value: Value) -> CliResult {
    CliResult {
        stdout: canonical_bytes(&value),
        exit_code: 0,
    }
}

/// A refusal: the canonical payload naming what failed and that nothing was
/// applied or published, plus the outcome's pinned exit code.
fn refusal(err: &CompilerError) -> CliResult {
    let mut payload = crate::error::error_payload(err, false, false);
    if let Some(object) = payload.as_object_mut() {
        object.insert("applied".to_string(), Value::Bool(false));
        object.insert("recorded".to_string(), Value::Bool(false));
    }
    CliResult {
        stdout: canonical_bytes(&payload),
        exit_code: crate::error::outcome_exit_code(err.code),
    }
}
