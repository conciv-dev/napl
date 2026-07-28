//! `napl prompt` (alias `napl p`): the prompt builder.
//!
//! It reads typed refs from stdin — the objects a `napl q` stage selected — and
//! emits markdown built from committed state at the refs' snapshot, never the
//! working tree and never the current head. A prompt ref yields specification
//! prose; a file ref yields code: one resolver, both directions. Law sections of
//! every module a ref touches are appended by default; refs into a stale module
//! refuse unless `--allow-stale` is set.

use std::io::{Read as _, Write as _};
use std::path::Path;

use serde_json::{json, Value};

use crate::attribution::{self, Attribution};
use crate::canon::canonical_bytes;
use crate::cli::{has_switch, resolve_workspace, CliResult};
use crate::disk::{self, Store};
use crate::error::Result;
use crate::objects::{read_module_state, snapshot_states};
use crate::store_view::{flatten_tree, get_blob, has_object};
use crate::workspace::discover_sources;

/// One typed ref from stdin.
struct Ref {
    head: String,
    is_prompt: bool,
    path: String,
    start: u32,
    end: u32,
    module: Option<String>,
    note: Option<String>,
    cases: Vec<Value>,
    input_line: usize,
}

pub(crate) fn run_prompt(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let no_laws = has_switch(args, "--no-laws");
    let allow_stale = has_switch(args, "--allow-stale");
    let workspace = resolve_workspace(cwd, args)?;
    let store = disk::open(&workspace);

    let mut stdin = String::new();
    if std::io::stdin().read_to_string(&mut stdin).is_err() {
        return Ok(fail(2, "could not read stdin"));
    }
    let refs = match parse_refs(&stdin) {
        Ok(refs) => refs,
        Err(msg) => return Ok(fail(2, &msg)),
    };
    if refs.is_empty() {
        return Ok(fail(2, "nothing selected"));
    }
    let heads: std::collections::BTreeSet<&str> = refs.iter().map(|r| r.head.as_str()).collect();
    if heads.len() > 1 {
        return Ok(fail(2, "refs name more than one head"));
    }
    let head = refs[0].head.clone();

    // Staleness is judged against the current prompt bodies, and a stale module
    // refuses by default with its fix directive.
    let sources = discover_sources(&workspace).unwrap_or_default();
    let mut touched: Vec<String> = Vec::new();
    for r in &refs {
        if let Some(module) = ref_module(&store, &head, r)? {
            if !touched.contains(&module) {
                touched.push(module);
            }
        }
    }
    if !allow_stale {
        for module in &touched {
            if module_stale(&store, &head, module, &sources)? {
                return Ok(fail_stale(module));
            }
        }
    }

    let mut out = String::new();
    let mut seen: std::collections::BTreeSet<(String, bool, String, u32, u32)> =
        std::collections::BTreeSet::new();
    for r in &refs {
        let key = (r.head.clone(), r.is_prompt, r.path.clone(), r.start, r.end);
        if !seen.insert(key) {
            continue;
        }
        let module = ref_module(&store, &head, r)?;
        let stale_stamp = allow_stale
            && module
                .as_ref()
                .map(|m| module_stale(&store, &head, m, &sources).unwrap_or(false))
                .unwrap_or(false);
        match materialize(&store, &head, r, module.as_deref()) {
            Ok(body) => {
                out.push_str(&header(r, module.as_deref(), stale_stamp));
                out.push_str(&body);
                out.push('\n');
                for case in &r.cases {
                    out.push_str(&fenced_json(case));
                    out.push('\n');
                }
            }
            Err(msg) => return Ok(fail(2, &msg)),
        }
    }

    if !no_laws {
        let laws = law_closure(&store, &head, &touched)?;
        if !laws.is_empty() {
            out.push_str("## Laws\n\n");
            out.push_str(&laws);
        }
    }

    Ok(CliResult {
        stdout: out.into_bytes(),
        exit_code: 0,
    })
}

/// The module a ref resolves to at the snapshot: a prompt ref carries it (or is
/// matched by prompt path); a file ref is resolved through the output manifests.
fn ref_module(store: &Store, head: &str, r: &Ref) -> Result<Option<String>> {
    if let Some(module) = &r.module {
        return Ok(Some(module.clone()));
    }
    if r.is_prompt {
        // Fall back to matching the prompt path against a discovered source.
        let sources = discover_sources(&store.workspace).unwrap_or_default();
        return Ok(sources
            .into_iter()
            .find(|s| s.path == r.path)
            .map(|s| s.module));
    }
    // A file ref: find the committed module whose output owns the path.
    for ((_, module), state_hash) in snapshot_states(store, head)? {
        let state = read_module_state(store, &state_hash)?;
        if !has_object(store, &state.output_tree) {
            continue;
        }
        if flatten_tree(store, &state.output_tree)?.contains_key(&r.path) {
            return Ok(Some(module));
        }
    }
    Ok(None)
}

/// Materialize a ref's bytes from the snapshot's content-addressed blobs.
fn materialize(store: &Store, head: &str, r: &Ref, module: Option<&str>) -> std::result::Result<String, String> {
    let bytes = if r.is_prompt {
        prompt_bytes(store, head, module).ok_or_else(|| {
            format!("cannot resolve prompt ref {:?} at its snapshot", r.path)
        })?
    } else {
        file_bytes(store, head, &r.path)
            .ok_or_else(|| format!("cannot resolve file ref {:?} at its snapshot", r.path))?
    };
    let text = String::from_utf8_lossy(&bytes);
    slice_lines(&text, r.start, r.end).ok_or_else(|| {
        format!(
            "stdin line {} names lines {}-{} out of range for {:?}",
            r.input_line, r.start, r.end, r.path
        )
    })
}

/// The committed prompt bytes of a module at a snapshot, from the blob the
/// attribution's prompt hash names.
fn prompt_bytes(store: &Store, head: &str, module: Option<&str>) -> Option<Vec<u8>> {
    let module = module?;
    let states = snapshot_states(store, head).ok()?;
    let state_hash = states.get(&("rust".to_string(), module.to_string()))?;
    let state = read_module_state(store, state_hash).ok()?;
    let attribution = state.attribution.as_ref()?;
    if !has_object(store, &attribution.prompt_hash) {
        return None;
    }
    get_blob(store, &attribution.prompt_hash).ok()
}

/// The committed bytes of a generated file at a snapshot.
fn file_bytes(store: &Store, head: &str, path: &str) -> Option<Vec<u8>> {
    let states = snapshot_states(store, head).ok()?;
    for state_hash in states.values() {
        let state = read_module_state(store, state_hash).ok()?;
        if !has_object(store, &state.output_tree) {
            continue;
        }
        if let Some((blob, _)) = flatten_tree(store, &state.output_tree).ok()?.get(path) {
            return get_blob(store, blob).ok();
        }
    }
    None
}

/// Slice a 1-based inclusive line range out of body text.
fn slice_lines(text: &str, start: u32, end: u32) -> Option<String> {
    if start == 0 || start > end {
        return None;
    }
    let lines: Vec<&str> = text.lines().collect();
    if (end as usize) > lines.len() {
        return None;
    }
    Some(lines[(start as usize - 1)..(end as usize)].join("\n"))
}

/// The provenance header for a chunk: `path:start-end` plus module and note.
fn header(r: &Ref, module: Option<&str>, stale: bool) -> String {
    let mut head = format!("### {}:{}-{}", r.path, r.start, r.end);
    if let Some(module) = module {
        head.push_str(&format!(" (module {module})"));
    }
    if stale {
        head.push_str(" (stale)");
    }
    head.push('\n');
    if let Some(note) = &r.note {
        if !note.is_empty() {
            head.push_str(note);
            head.push('\n');
        }
    }
    head.push('\n');
    head
}

/// Render a value as a canonical JSON code block inside a fence sized one longer
/// than the longest backtick run in the content, immune to backticks in values.
fn fenced_json(value: &Value) -> String {
    let body = String::from_utf8_lossy(&canonical_bytes(value)).trim_end().to_string();
    let mut longest = 0usize;
    let mut run = 0usize;
    for ch in body.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}json\n{body}\n{fence}\n")
}

/// The law sections of every touched module, deduplicated, ordered by module
/// then prompt range, materialized as prose.
fn law_closure(store: &Store, head: &str, touched: &[String]) -> Result<String> {
    let mut modules: Vec<String> = touched.to_vec();
    modules.sort();
    modules.dedup();
    let mut out = String::new();
    for module in modules {
        let Some(record) = committed_attribution(store, head, &module)? else {
            continue;
        };
        let mut laws: Vec<&attribution::Entry> =
            record.entries.iter().filter(|e| e.is_law()).collect();
        laws.sort_by_key(|e| (e.prompt_start, e.prompt_end));
        if laws.is_empty() {
            continue;
        }
        let Some(bytes) = prompt_bytes(store, head, Some(&module)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        for law in laws {
            out.push_str(&format!("### law {module}:{}-{}\n", law.prompt_start, law.prompt_end));
            if !law.note.is_empty() {
                out.push_str(&law.note);
                out.push('\n');
            }
            if let Some(prose) = slice_lines(&text, law.prompt_start, law.prompt_end) {
                out.push('\n');
                out.push_str(&prose);
                out.push('\n');
            }
            out.push('\n');
        }
    }
    Ok(out)
}

fn committed_attribution(store: &Store, head: &str, module: &str) -> Result<Option<Attribution>> {
    let states = snapshot_states(store, head)?;
    let Some(state_hash) = states.get(&("rust".to_string(), module.to_string())) else {
        return Ok(None);
    };
    let state = read_module_state(store, state_hash)?;
    let Some(attribution) = state.attribution.as_ref() else {
        return Ok(None);
    };
    if !has_object(store, &attribution.record) {
        return Ok(None);
    }
    let bytes = get_blob(store, &attribution.record)?;
    Ok(attribution::parse(&String::from_utf8_lossy(&bytes)))
}

/// True when a module's committed attribution no longer matches the current
/// prompt body.
fn module_stale(
    store: &Store,
    head: &str,
    module: &str,
    sources: &[crate::source::SourceModule],
) -> Result<bool> {
    let states = snapshot_states(store, head)?;
    let Some(state_hash) = states.get(&("rust".to_string(), module.to_string())) else {
        return Ok(false);
    };
    let state = read_module_state(store, state_hash)?;
    let Some(attribution) = state.attribution.as_ref() else {
        return Ok(true);
    };
    if attribution.stale {
        return Ok(true);
    }
    let current = sources
        .iter()
        .find(|s| s.module == module)
        .map(|s| s.normalized_source_hash.as_str());
    Ok(current != Some(attribution.prompt_hash.as_str()))
}

fn parse_refs(stdin: &str) -> std::result::Result<Vec<Ref>, String> {
    let mut refs: Vec<Ref> = Vec::new();
    for (index, line) in stdin.lines().enumerate() {
        let number = index + 1;
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|_| format!("stdin line {number} is not JSON"))?;
        let object = value
            .as_object()
            .ok_or_else(|| format!("stdin line {number} is not an object"))?;
        let head = object
            .get("head")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("stdin line {number} has no head"))?
            .to_string();
        let prompt_path = object.get("promptPath").and_then(Value::as_str);
        let file_path = object.get("path").and_then(Value::as_str);
        let (is_prompt, path) = match (prompt_path, file_path) {
            (Some(p), None) => (true, p.to_string()),
            (None, Some(p)) => (false, p.to_string()),
            _ => {
                return Err(format!(
                    "stdin line {number} must carry exactly one of promptPath or path"
                ))
            }
        };
        let (start, end) = parse_lines(object.get("lines"), number)?;
        let module = object.get("module").and_then(Value::as_str).map(str::to_string);
        let note = object.get("note").and_then(Value::as_str).map(str::to_string);
        let cases = object
            .get("cases")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        refs.push(Ref {
            head,
            is_prompt,
            path,
            start,
            end,
            module,
            note,
            cases,
            input_line: number,
        });
    }
    Ok(refs)
}

fn parse_lines(lines: Option<&Value>, number: usize) -> std::result::Result<(u32, u32), String> {
    let array = lines
        .and_then(Value::as_array)
        .ok_or_else(|| format!("stdin line {number} has no lines range"))?;
    if array.len() != 2 {
        return Err(format!("stdin line {number} lines range is not a pair"));
    }
    let start = array[0]
        .as_u64()
        .ok_or_else(|| format!("stdin line {number} lines start is not an integer"))?;
    let end = array[1]
        .as_u64()
        .ok_or_else(|| format!("stdin line {number} lines end is not an integer"))?;
    if start == 0 || start > end {
        return Err(format!("stdin line {number} lines range is zero or reversed"));
    }
    let start = u32::try_from(start)
        .map_err(|_| format!("stdin line {number} lines start is out of range"))?;
    let end = u32::try_from(end)
        .map_err(|_| format!("stdin line {number} lines end is out of range"))?;
    Ok((start, end))
}

fn fail(code: i32, detail: &str) -> CliResult {
    let payload = json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "detail": detail,
        "outcome": "prompt-error",
    });
    emit_stderr(&canonical_bytes(&payload));
    CliResult {
        stdout: Vec::new(),
        exit_code: code,
    }
}

fn fail_stale(module: &str) -> CliResult {
    let payload = json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "detail": format!("module {module:?} attribution is stale; pass --allow-stale to proceed"),
        "fix": {
            "command": "commit",
            "directive": format!(
                "commit module {module:?} for target \"rust\" with a fresh attribution update"
            ),
            "module": module,
            "target": "rust",
        },
        "outcome": "prompt-stale",
    });
    emit_stderr(&canonical_bytes(&payload));
    CliResult {
        stdout: Vec::new(),
        exit_code: 20,
    }
}

fn emit_stderr(bytes: &[u8]) {
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = lock.write_all(bytes);
    let _ = lock.flush();
}
