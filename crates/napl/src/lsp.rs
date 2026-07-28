use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub prompt_start: u32,
    pub prompt_end: u32,
    pub file: String,
    pub line_start: u32,
    pub line_end: u32,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribution {
    pub module: String,
    pub target: String,
    pub entries: Vec<Entry>,
}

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

pub fn parse_attribution(text: &str) -> Option<Attribution> {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut module: Option<String> = None;
    let mut target: Option<String> = None;
    let mut entries: Vec<Entry> = Vec::new();
    let mut in_entries = false;
    let mut entry_indent: Option<usize> = None;
    let mut current: Vec<(String, Vec<String>)> = Vec::new();
    let mut pending_key: Option<String> = None;

    let flush = |current: &mut Vec<(String, Vec<String>)>, entries: &mut Vec<Entry>| {
        if let Some(entry) = build_entry(current) {
            entries.push(entry);
        }
        current.clear();
    };

    for raw in unified.split('\n') {
        if raw.trim().is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent == 0 {
            if in_entries {
                flush(&mut current, &mut entries);
                in_entries = false;
            }
            let (key, value) = raw.split_once(':')?;
            match key.trim() {
                "module" => module = Some(unquote(value.trim())),
                "target" => target = Some(unquote(value.trim())),
                "entries" => {
                    in_entries = true;
                    entry_indent = None;
                }
                _ => {}
            }
            pending_key = None;
            continue;
        }
        if !in_entries {
            continue;
        }
        let trimmed = raw.trim_start();
        let is_item = trimmed == "-" || trimmed.starts_with("- ");
        let starts_entry = is_item && entry_indent.map(|width| indent <= width).unwrap_or(true);
        if starts_entry {
            flush(&mut current, &mut entries);
            entry_indent = Some(indent);
            pending_key = None;
            let rest = trimmed.strip_prefix("- ").unwrap_or("").trim();
            if !rest.is_empty() {
                append_field(&mut current, &mut pending_key, rest);
            }
            continue;
        }
        if is_item {
            let value = trimmed.strip_prefix("- ").unwrap_or("").trim();
            if let Some(key) = &pending_key {
                if let Some(slot) = current.iter_mut().find(|(field, _)| field == key) {
                    slot.1.push(unquote(value));
                }
            }
            continue;
        }
        append_field(&mut current, &mut pending_key, trimmed);
    }
    if in_entries {
        flush(&mut current, &mut entries);
    }

    Some(Attribution {
        module: module?,
        target: target.unwrap_or_default(),
        entries,
    })
}

fn append_field(
    current: &mut Vec<(String, Vec<String>)>,
    pending_key: &mut Option<String>,
    text: &str,
) {
    let Some((key, value)) = text.split_once(':') else {
        return;
    };
    let key = key.trim().to_string();
    let value = value.trim();
    if value.is_empty() {
        current.push((key.clone(), Vec::new()));
        *pending_key = Some(key);
    } else {
        current.push((key, vec![unquote(value)]));
        *pending_key = None;
    }
}

fn build_entry(fields: &[(String, Vec<String>)]) -> Option<Entry> {
    let mut prompt: Option<(u32, u32)> = None;
    let mut lines: Option<(u32, u32)> = None;
    let mut file: Option<String> = None;
    let mut note = String::new();
    for (key, values) in fields {
        match key.as_str() {
            "promptLines" => prompt = pair(values),
            "lines" => lines = pair(values),
            "file" => file = values.first().cloned(),
            "note" => note = values.first().cloned().unwrap_or_default(),
            _ => {}
        }
    }
    let (prompt_start, prompt_end) = prompt?;
    let (line_start, line_end) = lines?;
    Some(Entry {
        prompt_start,
        prompt_end,
        file: file?,
        line_start,
        line_end,
        note,
    })
}

fn pair(values: &[String]) -> Option<(u32, u32)> {
    let first = values.first()?.parse::<u32>().ok()?;
    let second = values.get(1)?.parse::<u32>().ok()?;
    Some((first.min(second), first.max(second)))
}

fn unquote(text: &str) -> String {
    let quoted = text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"'))
            || (text.starts_with('\'') && text.ends_with('\'')));
    if quoted {
        text[1..text.len() - 1].to_string()
    } else {
        text.to_string()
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
            if generated_match(file, &entry.file)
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
            let mut lines: Vec<String> = Vec::new();
            for entry in matched {
                lines.push(format!(
                    "{}:{}-{} - {}",
                    entry.file, entry.line_start, entry.line_end, entry.note
                ));
            }
            markdown(lines)
        }
        Located::Generated { file, line } => {
            let matched = generated_entries(&records, &file, line);
            if matched.is_empty() {
                return Value::Null;
            }
            let mut lines: Vec<String> = Vec::new();
            for (record, entry) in matched {
                lines.push(format!(
                    "{}.napl:{}-{} - {}",
                    record.module, entry.prompt_start, entry.prompt_end, entry.note
                ));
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

fn prompt_offset(workspace: &Path, docs: &BTreeMap<String, String>, module: &str) -> u32 {
    let rel = format!("{module}.napl");
    let uri = format!("file://{}", workspace.join(&rel).to_string_lossy());
    document_text(workspace, docs, &uri, &rel)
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
                out.push(location(workspace, &entry.file, entry.line_start, entry.line_end));
            }
        }
        Located::Generated { file, line } => {
            for (record, entry) in generated_entries(&records, &file, line) {
                let offset = prompt_offset(workspace, docs, &record.module);
                out.push(location(
                    workspace,
                    &format!("{}.napl", record.module),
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
        let offset = prompt_offset(workspace, docs, &record.module);
        out.push(location(
            workspace,
            &format!("{}.napl", record.module),
            entry.prompt_start + offset,
            entry.prompt_end + offset,
        ));
        out.push(location(workspace, &entry.file, entry.line_start, entry.line_end));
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
                files.insert(entry.file.as_str());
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
