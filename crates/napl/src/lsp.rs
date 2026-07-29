use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::attribution::{
    code_drifted, parse as parse_attribution, reference_status, Attribution, Entry,
};

/// The banner a hover carries when the record it resolved is marked stale, so a
/// reader is told the mapping was never proven rather than being shown nothing.
const STALE_MARKER: &str = "stale attribution: regenerate with a fresh commit";

pub fn serve<R: BufRead, W: Write>(reader: &mut R, writer: &mut W) {
    let mut docs: BTreeMap<String, String> = BTreeMap::new();
    while let Some(message) = read_message(reader) {
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let id = message.get("id").cloned();
        match method.as_str() {
            "initialize" => respond(writer, id, initialize_result()),
            "initialized" => {}
            "shutdown" => respond(writer, id, Value::Null),
            "exit" => break,
            "textDocument/didOpen" => track_open(&mut docs, &message),
            "textDocument/didChange" => track_change(&mut docs, &message),
            "textDocument/didClose" => track_close(&mut docs, &message),
            "textDocument/hover" => respond(writer, id, hover(&docs, &message)),
            "textDocument/definition" => respond(writer, id, definition(&docs, &message)),
            "textDocument/references" => respond(writer, id, references(&docs, &message)),
            "textDocument/codeLens" => respond(writer, id, code_lens(&docs, &message)),
            _ => {
                if id.is_some() {
                    respond(writer, id, Value::Null);
                }
            }
        }
    }
}

fn initialize_result() -> Value {
    json!({
        "capabilities": {
            "codeLensProvider": { "resolveProvider": false },
            "definitionProvider": true,
            "hoverProvider": true,
            "referencesProvider": true,
            "textDocumentSync": 1
        },
        "serverInfo": { "name": "napl-lsp" }
    })
}

fn respond<W: Write>(writer: &mut W, id: Option<Value>, result: Value) {
    let Some(id) = id else {
        return;
    };
    write_message(
        writer,
        &json!({ "id": id, "jsonrpc": "2.0", "result": result }),
    );
}

fn read_message<R: BufRead>(reader: &mut R) -> Option<Value> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).ok()?;
        if read == 0 {
            return None;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some(value) = trimmed.strip_prefix("Content-Length:") {
            content_length = value.trim().parse::<usize>().ok();
        }
    }
    let length = content_length?;
    let mut buffer = vec![0u8; length];
    reader.read_exact(&mut buffer).ok()?;
    serde_json::from_slice(&buffer).ok()
}

fn write_message<W: Write>(writer: &mut W, value: &Value) {
    let body = serde_json::to_vec(value).unwrap_or_default();
    let _ = write!(writer, "Content-Length: {}\r\n\r\n", body.len());
    let _ = writer.write_all(&body);
    let _ = writer.flush();
}

fn track_open(docs: &mut BTreeMap<String, String>, message: &Value) {
    let item = &message["params"]["textDocument"];
    if let (Some(uri), Some(text)) = (item["uri"].as_str(), item["text"].as_str()) {
        docs.insert(uri.to_string(), text.to_string());
    }
}

fn track_change(docs: &mut BTreeMap<String, String>, message: &Value) {
    let params = &message["params"];
    let Some(uri) = params["textDocument"]["uri"].as_str() else {
        return;
    };
    let changes = params["contentChanges"].as_array();
    if let Some(text) = changes
        .and_then(|list| list.last())
        .and_then(|change| change["text"].as_str())
    {
        docs.insert(uri.to_string(), text.to_string());
    }
}

fn track_close(docs: &mut BTreeMap<String, String>, message: &Value) {
    if let Some(uri) = message["params"]["textDocument"]["uri"].as_str() {
        docs.remove(uri);
    }
}

fn load_records(workspace: &Path) -> Vec<Attribution> {
    let dir = workspace.join(".napl").join("attribution");
    let mut names: Vec<String> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(".yaml"))
            .collect(),
        Err(_) => return Vec::new(),
    };
    names.sort();
    let mut records: Vec<Attribution> = Vec::new();
    for name in names {
        if let Ok(text) = std::fs::read_to_string(dir.join(&name)) {
            if let Some(record) = parse_attribution(&text) {
                records.push(record);
            }
        }
    }
    records
}

/// Working-tree drift per committed output path. A workspace with no store, no
/// head, or an unreadable object yields an empty map: the server then claims no
/// drift rather than guessing at one.
fn load_drift(workspace: &Path) -> BTreeMap<String, bool> {
    let mut out: BTreeMap<String, bool> = BTreeMap::new();
    use crate::store_view::ObjectSource;
    let store = crate::disk::open(workspace);
    let Ok(Some(head)) = store.head() else {
        return out;
    };
    let Ok(states) = crate::objects::snapshot_states(&store, &head) else {
        return out;
    };
    for hash in states.values() {
        let Ok(state) = crate::objects::read_module_state(&store, hash) else {
            continue;
        };
        let Ok(files) = crate::store_view::flatten_tree(&store, &state.output_tree) else {
            continue;
        };
        for (path, (blob, _mode)) in files {
            let bytes = std::fs::read(workspace.join(&path)).ok();
            out.insert(path, code_drifted(Some(blob.as_str()), bytes.as_deref()));
        }
    }
    out
}

/// The one line a hover adds beside a resolved span: the direction it was
/// recorded in, the provenance recorded with it, that it is referentially valid,
/// and whether it reads fresh or stale at both endpoints. Nothing here claims the
/// sentence describes the code.
fn reference_detail(entry: &Entry, record_stale: bool, drift: &BTreeMap<String, bool>) -> String {
    let code_drift = entry
        .file
        .as_ref()
        .and_then(|file| drift.get(file).copied())
        .unwrap_or(false);
    let status = reference_status(record_stale, false, code_drift);
    let provenance = entry
        .provenance
        .served()
        .iter()
        .map(|(key, value)| format!("{key} {value}"))
        .collect::<Vec<String>>()
        .join(", ");
    let ends = if status.stale {
        format!(" at {}", status.endpoints.join(" and "))
    } else {
        String::new()
    };
    format!(
        "{}, recorded with {provenance}, referentially valid, {}{ends}",
        entry.direction.as_str(),
        status.as_str()
    )
}

enum Located {
    Prompt { module: String, line: u32 },
    Generated { file: String, line: u32 },
    None,
}

fn uri_to_path(uri: &str) -> String {
    let stripped = uri.strip_prefix("file://").unwrap_or(uri);
    percent_decode(stripped)
}

fn resolve_workspace(uri: &str) -> Option<PathBuf> {
    let path = uri_to_path(uri);
    crate::workspace::find_workspace_root(Path::new(&path))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn relativize(workspace: &Path, path: &str) -> String {
    match Path::new(path).strip_prefix(workspace) {
        Ok(rest) => rest.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string(),
    }
}

fn stem(rel: &str) -> Option<String> {
    let name = rel.rsplit('/').next()?;
    name.strip_suffix(".napl").map(str::to_string)
}

fn generated_match(rel: &str, file: &str) -> bool {
    rel == file || rel.ends_with(&format!("/{file}"))
}

fn document_text(
    workspace: &Path,
    docs: &BTreeMap<String, String>,
    uri: &str,
    rel: &str,
) -> Option<String> {
    if let Some(text) = docs.get(uri) {
        return Some(text.clone());
    }
    std::fs::read_to_string(workspace.join(rel)).ok()
}

fn frontmatter_lines(text: &str) -> u32 {
    let mut fences = 0;
    let mut count = 0u32;
    for line in text.split('\n') {
        count += 1;
        if line.trim_end_matches('\r') == "---" {
            fences += 1;
            if fences == 2 {
                return count;
            }
        }
    }
    0
}

fn locate(
    workspace: &Path,
    docs: &BTreeMap<String, String>,
    records: &[Attribution],
    uri: &str,
    line0: u32,
) -> Located {
    let path = uri_to_path(uri);
    let rel = relativize(workspace, &path);
    let raw_line = line0 + 1;
    if let Some(module) = stem(&rel) {
        if records.iter().any(|record| record.module == module) {
            let offset = document_text(workspace, docs, uri, &rel)
                .map(|text| frontmatter_lines(&text))
                .unwrap_or(0);
            if raw_line > offset {
                return Located::Prompt {
                    module,
                    line: raw_line - offset,
                };
            }
            return Located::None;
        }
    }
    Located::Generated {
        file: rel,
        line: raw_line,
    }
}

fn prompt_entries<'a>(records: &'a [Attribution], module: &str, line: u32) -> Vec<&'a Entry> {
    records
        .iter()
        .filter(|record| record.module == module)
        .flat_map(|record| record.entries.iter())
        .filter(|entry| entry.prompt_start <= line && line <= entry.prompt_end)
        .collect()
}

fn generated_entries<'a>(
    records: &'a [Attribution],
    file: &str,
    line: u32,
) -> Vec<(&'a Attribution, &'a Entry)> {
    let mut out: Vec<(&Attribution, &Entry)> = Vec::new();
    for record in records {
        for entry in &record.entries {
            // A law entry owns no file, so it never resolves from a generated line.
            let Some(entry_file) = &entry.file else {
                continue;
            };
            if generated_match(file, entry_file)
                && entry.line_start <= line
                && line <= entry.line_end
            {
                out.push((record, entry));
            }
        }
    }
    out
}

fn markdown(lines: Vec<String>) -> Value {
    json!({ "contents": { "kind": "markdown", "value": lines.join("\n") } })
}

fn hover(docs: &BTreeMap<String, String>, message: &Value) -> Value {
    let params = &message["params"];
    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
    let line0 = params["position"]["line"].as_u64().unwrap_or(0) as u32;
    let Some(workspace) = resolve_workspace(uri) else {
        return Value::Null;
    };
    let workspace = workspace.as_path();
    let records = load_records(workspace);
    match locate(workspace, docs, &records, uri, line0) {
        Located::Prompt { module, line } => {
            let matched = prompt_entries(&records, &module, line);
            if matched.is_empty() {
                return Value::Null;
            }
            let stale = records
                .iter()
                .any(|record| record.module == module && record.stale);
            let mut lines: Vec<String> = Vec::new();
            if stale {
                lines.push(STALE_MARKER.to_string());
            }
            let drift = load_drift(workspace);
            for entry in matched {
                match &entry.file {
                    Some(file) => lines.push(format!(
                        "{}:{}-{} - {}",
                        file, entry.line_start, entry.line_end, entry.note
                    )),
                    None => lines.push(format!("law - {}", entry.note)),
                }
                lines.push(reference_detail(entry, stale, &drift));
            }
            markdown(lines)
        }
        Located::Generated { file, line } => {
            let matched = generated_entries(&records, &file, line);
            if matched.is_empty() {
                return Value::Null;
            }
            let stale = matched.iter().any(|(record, _)| record.stale);
            let mut lines: Vec<String> = Vec::new();
            if stale {
                lines.push(STALE_MARKER.to_string());
            }
            let drift = load_drift(workspace);
            for (record, entry) in matched {
                let rel = discovered_prompt(workspace, &record.module)
                    .unwrap_or_else(|| format!("{}.napl", record.module));
                lines.push(format!(
                    "{}:{}-{} - {}",
                    rel, entry.prompt_start, entry.prompt_end, entry.note
                ));
                lines.push(reference_detail(entry, record.stale, &drift));
            }
            markdown(lines)
        }
        Located::None => Value::Null,
    }
}

fn location(workspace: &Path, file: &str, start: u32, end: u32) -> Value {
    let uri = format!("file://{}", workspace.join(file).to_string_lossy());
    let start_line = start.saturating_sub(1);
    let end_line = end.saturating_sub(1);
    json!({
        "range": {
            "end": { "character": 0, "line": end_line },
            "start": { "character": 0, "line": start_line }
        },
        "uri": uri
    })
}

fn discovered_prompt(workspace: &Path, module: &str) -> Option<String> {
    crate::workspace::discover_sources(workspace)
        .ok()?
        .into_iter()
        .find(|source| source.module == module)
        .map(|source| source.path)
}

fn prompt_offset(workspace: &Path, docs: &BTreeMap<String, String>, rel: &str) -> u32 {
    let uri = format!("file://{}", workspace.join(rel).to_string_lossy());
    document_text(workspace, docs, &uri, rel)
        .map(|text| frontmatter_lines(&text))
        .unwrap_or(0)
}

fn definition(docs: &BTreeMap<String, String>, message: &Value) -> Value {
    let params = &message["params"];
    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
    let line0 = params["position"]["line"].as_u64().unwrap_or(0) as u32;
    let Some(workspace) = resolve_workspace(uri) else {
        return Value::Array(Vec::new());
    };
    let workspace = workspace.as_path();
    let records = load_records(workspace);
    let mut out: Vec<Value> = Vec::new();
    match locate(workspace, docs, &records, uri, line0) {
        Located::Prompt { module, line } => {
            for entry in prompt_entries(&records, &module, line) {
                if let Some(file) = &entry.file {
                    out.push(location(workspace, file, entry.line_start, entry.line_end));
                }
            }
        }
        Located::Generated { file, line } => {
            for (record, entry) in generated_entries(&records, &file, line) {
                let Some(rel) = discovered_prompt(workspace, &record.module) else {
                    continue;
                };
                let offset = prompt_offset(workspace, docs, &rel);
                out.push(location(
                    workspace,
                    &rel,
                    entry.prompt_start + offset,
                    entry.prompt_end + offset,
                ));
            }
        }
        Located::None => {}
    }
    Value::Array(out)
}

fn references(docs: &BTreeMap<String, String>, message: &Value) -> Value {
    let params = &message["params"];
    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
    let line0 = params["position"]["line"].as_u64().unwrap_or(0) as u32;
    let Some(workspace) = resolve_workspace(uri) else {
        return Value::Array(Vec::new());
    };
    let workspace = workspace.as_path();
    let records = load_records(workspace);
    let matched: Vec<(&Attribution, &Entry)> =
        match locate(workspace, docs, &records, uri, line0) {
            Located::Prompt { module, line } => prompt_entries(&records, &module, line)
                .into_iter()
                .filter_map(|entry| {
                    records
                        .iter()
                        .find(|record| record.module == module)
                        .map(|record| (record, entry))
                })
                .collect(),
            Located::Generated { file, line } => generated_entries(&records, &file, line),
            Located::None => Vec::new(),
        };
    let mut out: Vec<Value> = Vec::new();
    for (record, entry) in matched {
        if let Some(rel) = discovered_prompt(workspace, &record.module) {
            let offset = prompt_offset(workspace, docs, &rel);
            out.push(location(
                workspace,
                &rel,
                entry.prompt_start + offset,
                entry.prompt_end + offset,
            ));
        }
        if let Some(file) = &entry.file {
            out.push(location(workspace, file, entry.line_start, entry.line_end));
        }
    }
    Value::Array(out)
}

fn code_lens(docs: &BTreeMap<String, String>, message: &Value) -> Value {
    let uri = message["params"]["textDocument"]["uri"].as_str().unwrap_or("");
    let Some(workspace) = resolve_workspace(uri) else {
        return Value::Array(Vec::new());
    };
    let workspace = workspace.as_path();
    let records = load_records(workspace);
    let path = uri_to_path(uri);
    let rel = relativize(workspace, &path);
    let Some(module) = stem(&rel) else {
        return Value::Array(Vec::new());
    };
    let Some(record) = records.iter().find(|record| record.module == module) else {
        return Value::Array(Vec::new());
    };
    let Some(text) = document_text(workspace, docs, uri, &rel) else {
        return Value::Array(Vec::new());
    };
    let offset = frontmatter_lines(&text);
    let mut headings: Vec<u32> = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let raw_line = index as u32 + 1;
        if raw_line <= offset {
            continue;
        }
        if line.trim_start().starts_with('#') {
            headings.push(raw_line - offset);
        }
    }
    let mut lenses: Vec<Value> = Vec::new();
    for (position, &body_line) in headings.iter().enumerate() {
        let next = headings.get(position + 1).copied().unwrap_or(u32::MAX);
        let mut files: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for entry in &record.entries {
            if entry.prompt_start >= body_line && entry.prompt_start < next {
                if let Some(file) = &entry.file {
                    files.insert(file.as_str());
                }
            }
        }
        let raw_line = body_line + offset;
        lenses.push(json!({
            "command": {
                "command": "",
                "title": format!("{} attributed files", files.len())
            },
            "range": {
                "end": { "character": 0, "line": raw_line - 1 },
                "start": { "character": 0, "line": raw_line - 1 }
            }
        }));
    }
    Value::Array(lenses)
}
