use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use napl_core::hash::content_hash;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const PROMPT_REL: &str = "examples/greeting.napl";
const GEN_REL: &str = ".napl/src/typescript/src/greeting.ts";
const MAP_REL: &str = ".napl/map.json";
const PROMPT_RAW: &str =
    "---\nmodule: greeting\ntargets: [typescript]\n---\nGreet a user.\n\nThe greet function takes a name.\n";
const GEN_CONTENT: &str =
    "export function greet(name: string): string {\n  return `Hello, ${name}!`;\n}\n";
const ATTRIBUTION: &str = "module: greeting\ntarget: typescript\nentries:\n  - promptLines:\n      - 3\n      - 3\n    file: src/greeting.ts\n    lines:\n      - 1\n      - 1\n    note: greet function signature\n";
const MAPL: &str = "module: greeting\ntarget: typescript\nentries:\n  - promptLines:\n      - 3\n      - 3\n    kind: ambiguity\n    message: name may be empty\n    reasoning: unclear\n";

const BODY_LINE_3_DOC: u32 = 6;
const AMBIGUITY_MESSAGE: &str = "name may be empty";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const IDLE_TIMEOUT: Duration = Duration::from_millis(1500);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    kind: char,
    #[cfg(unix)]
    mode: u32,
    hash: Option<String>,
    link: Option<String>,
}

fn write_file(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn build_fixture(root: &Path) {
    write_file(root, PROMPT_REL, PROMPT_RAW);
    write_file(root, GEN_REL, GEN_CONTENT);
    write_file(root, ".napl/attribution/greeting.yaml", ATTRIBUTION);
    write_file(root, ".napl/mapl/greeting.mapl", MAPL);
    let prompt_hash = content_hash(PROMPT_RAW);
    let file_hash = content_hash(GEN_CONTENT);
    let map = format!(
        "{{\n  \"version\": 2,\n  \"prompts\": {{\n    \"{PROMPT_REL}\": {{\n      \"module\": \"greeting\",\n      \"promptHash\": \"{prompt_hash}\",\n      \"declaredTargets\": [\"typescript\"],\n      \"targets\": {{\n        \"typescript\": {{\n          \"promptHashAtGen\": \"{prompt_hash}\",\n          \"files\": [\"{GEN_REL}\"]\n        }}\n      }}\n    }}\n  }},\n  \"files\": {{\n    \"{GEN_REL}\": {{\n      \"target\": \"typescript\",\n      \"hash\": \"{file_hash}\",\n      \"prompts\": [\"{PROMPT_REL}\"]\n    }}\n  }}\n}}\n"
    );
    write_file(root, MAP_REL, &map);
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn walk(root: &Path, path: &Path, out: &mut BTreeMap<String, Entry>) {
    let meta = std::fs::symlink_metadata(path).unwrap();
    let rel = path.strip_prefix(root).unwrap().to_string_lossy().to_string();
    #[cfg(unix)]
    let mode = meta.permissions().mode();
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(path).unwrap().to_string_lossy().to_string();
        out.insert(
            rel,
            Entry {
                kind: 'l',
                #[cfg(unix)]
                mode,
                hash: None,
                link: Some(target),
            },
        );
    } else if meta.is_dir() {
        out.insert(
            rel,
            Entry {
                kind: 'd',
                #[cfg(unix)]
                mode,
                hash: None,
                link: None,
            },
        );
        let mut children: Vec<PathBuf> = std::fs::read_dir(path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        children.sort();
        for child in children {
            walk(root, &child, out);
        }
    } else {
        let bytes = std::fs::read(path).unwrap();
        out.insert(
            rel,
            Entry {
                kind: 'f',
                #[cfg(unix)]
                mode,
                hash: Some(sha256_hex(&bytes)),
                link: None,
            },
        );
    }
}

fn manifest(root: &Path) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    walk(root, &root.join(".napl"), &mut out);
    out
}

fn build_napl_binary() -> PathBuf {
    let output = Command::new(env!("CARGO"))
        .args([
            "build",
            "-p",
            "napl-cli",
            "--bin",
            "napl",
            "--message-format=json",
        ])
        .stderr(Stdio::inherit())
        .output()
        .expect("failed to spawn cargo build for napl binary");
    assert!(
        output.status.success(),
        "cargo build of the napl binary failed"
    );
    let mut found = None;
    for line in output.stdout.split(|&b| b == b'\n') {
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_slice(line) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let is_napl = value.get("reason").and_then(Value::as_str) == Some("compiler-artifact")
            && value
                .get("target")
                .and_then(|t| t.get("name"))
                .and_then(Value::as_str)
                == Some("napl");
        if is_napl {
            if let Some(exe) = value.get("executable").and_then(Value::as_str) {
                found = Some(PathBuf::from(exe));
            }
        }
    }
    found.expect("napl executable path not present in cargo build output")
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.to_str().unwrap())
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
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = rest.trim().parse().ok();
        }
    }
    let len = content_length?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn write_message(stdin: &mut ChildStdin, message: &Value) {
    let body = serde_json::to_vec(message).unwrap();
    write!(stdin, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    stdin.write_all(&body).unwrap();
    stdin.flush().unwrap();
}

fn send_request(stdin: &mut ChildStdin, id: i64, method: &str, params: Value) {
    let mut message = serde_json::Map::new();
    message.insert("jsonrpc".to_string(), json!("2.0"));
    message.insert("id".to_string(), json!(id));
    message.insert("method".to_string(), json!(method));
    message.insert("params".to_string(), params);
    write_message(stdin, &Value::Object(message));
}

fn send_notify(stdin: &mut ChildStdin, method: &str, params: Value) {
    let mut message = serde_json::Map::new();
    message.insert("jsonrpc".to_string(), json!("2.0"));
    message.insert("method".to_string(), json!(method));
    message.insert("params".to_string(), params);
    write_message(stdin, &Value::Object(message));
}

fn answer_server_request(stdin: &mut ChildStdin, message: &Value) {
    let id = message.get("id").cloned().unwrap_or(Value::Null);
    write_message(
        stdin,
        &json!({"jsonrpc": "2.0", "id": id, "result": Value::Null}),
    );
}

fn capture_publish(message: &Value, diagnostics: &mut Vec<Value>) {
    if message.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics") {
        if let Some(params) = message.get("params") {
            diagnostics.push(params.clone());
        }
    }
}

fn handle_side_message(stdin: &mut ChildStdin, message: &Value, diagnostics: &mut Vec<Value>) {
    if message.get("id").is_some() && message.get("method").is_some() {
        answer_server_request(stdin, message);
    } else if message.get("method").is_some() {
        capture_publish(message, diagnostics);
    }
}

fn await_response(
    stdin: &mut ChildStdin,
    rx: &Receiver<Value>,
    id: i64,
    diagnostics: &mut Vec<Value>,
) -> Value {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining) {
            Ok(message) => {
                if message.get("id") == Some(&json!(id)) && message.get("method").is_none() {
                    return message;
                }
                handle_side_message(stdin, &message, diagnostics);
            }
            Err(RecvTimeoutError::Timeout) => {
                panic!("no response to request id {id} within timeout; server is not answering")
            }
            Err(RecvTimeoutError::Disconnected) => {
                panic!("server stdout closed before responding to request id {id}")
            }
        }
    }
}

fn request(
    stdin: &mut ChildStdin,
    rx: &Receiver<Value>,
    id: i64,
    method: &str,
    params: Value,
    diagnostics: &mut Vec<Value>,
) -> Value {
    send_request(stdin, id, method, params);
    let response = await_response(stdin, rx, id, diagnostics);
    assert_eq!(
        response.get("jsonrpc").and_then(Value::as_str),
        Some("2.0"),
        "request {method} (id {id}) response is not a JSON-RPC 2.0 message: {response}"
    );
    assert!(
        response.get("error").is_none(),
        "request {method} (id {id}) returned an error: {response}"
    );
    assert!(
        response.get("result").is_some(),
        "request {method} (id {id}) returned no result: {response}"
    );
    response
}

fn drain_idle(stdin: &mut ChildStdin, rx: &Receiver<Value>, diagnostics: &mut Vec<Value>) {
    loop {
        match rx.recv_timeout(IDLE_TIMEOUT) {
            Ok(message) => handle_side_message(stdin, &message, diagnostics),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn await_publish_for(
    stdin: &mut ChildStdin,
    rx: &Receiver<Value>,
    uri: &str,
    diagnostics: &mut Vec<Value>,
) {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining) {
            Ok(message) => {
                let is_publish = message.get("method").and_then(Value::as_str)
                    == Some("textDocument/publishDiagnostics")
                    && message
                        .get("params")
                        .and_then(|p| p.get("uri"))
                        .and_then(Value::as_str)
                        == Some(uri);
                handle_side_message(stdin, &message, diagnostics);
                if is_publish {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                panic!("watcher did not trigger a diagnostics refresh within timeout")
            }
            Err(RecvTimeoutError::Disconnected) => {
                panic!("server stdout closed while awaiting the watcher refresh")
            }
        }
    }
}

fn await_empty_publish_for(
    stdin: &mut ChildStdin,
    rx: &Receiver<Value>,
    uri: &str,
    diagnostics: &mut Vec<Value>,
) {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining) {
            Ok(message) => {
                let is_empty_publish = message.get("method").and_then(Value::as_str)
                    == Some("textDocument/publishDiagnostics")
                    && message
                        .get("params")
                        .and_then(|p| p.get("uri"))
                        .and_then(Value::as_str)
                        == Some(uri)
                    && message
                        .get("params")
                        .and_then(|p| p.get("diagnostics"))
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty);
                handle_side_message(stdin, &message, diagnostics);
                if is_empty_publish {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                panic!("did_close never published empty diagnostics for the closed document")
            }
            Err(RecvTimeoutError::Disconnected) => {
                panic!("server stdout closed while awaiting the didClose empty publish")
            }
        }
    }
}

fn published_ambiguity(diagnostics: &[Value], uri: &str) -> bool {
    diagnostics.iter().any(|params| {
        params.get("uri").and_then(Value::as_str) == Some(uri)
            && params
                .get("diagnostics")
                .and_then(Value::as_array)
                .is_some_and(|list| {
                    list.iter().any(|d| {
                        d.get("message").and_then(Value::as_str) == Some(AMBIGUITY_MESSAGE)
                    })
                })
    })
}

fn wait_or_kill(child: &mut Child) {
    let deadline = Instant::now() + EXIT_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

#[test]
fn shipping_lsp_never_writes_napl_state() {
    let binary = build_napl_binary();

    let dir = TempDir::new().unwrap();
    let root = dir.path().to_path_buf();
    build_fixture(&root);

    let before = manifest(&root);

    let prompt_uri = file_uri(&root.join(PROMPT_REL));
    let gen_uri = file_uri(&root.join(GEN_REL));
    let map_uri = file_uri(&root.join(MAP_REL));

    let mut child = Command::new(&binary)
        .arg("lsp")
        .current_dir(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn napl lsp");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Value>();
    let reader = std::thread::spawn(move || {
        let mut buffered = BufReader::new(stdout);
        while let Some(message) = read_message(&mut buffered) {
            if tx.send(message).is_err() {
                break;
            }
        }
    });

    let mut diagnostics: Vec<Value> = Vec::new();

    let init = request(
        &mut stdin,
        &rx,
        1,
        "initialize",
        json!({
            "processId": null,
            "rootUri": file_uri(&root),
            "capabilities": {},
            "workspaceFolders": [{"uri": file_uri(&root), "name": "fixture"}]
        }),
        &mut diagnostics,
    );
    assert_eq!(
        init.pointer("/result/serverInfo/name").and_then(Value::as_str),
        Some("napl")
    );
    assert!(
        init.pointer("/result/capabilities/hoverProvider").is_some(),
        "initialize did not advertise a hover provider: {init}"
    );

    send_notify(&mut stdin, "initialized", json!({}));

    send_notify(
        &mut stdin,
        "textDocument/didOpen",
        json!({"textDocument": {"uri": prompt_uri, "languageId": "napl", "version": 1, "text": PROMPT_RAW}}),
    );
    send_notify(
        &mut stdin,
        "textDocument/didChange",
        json!({"textDocument": {"uri": prompt_uri, "version": 2}, "contentChanges": [{"text": PROMPT_RAW}]}),
    );
    send_notify(
        &mut stdin,
        "textDocument/didSave",
        json!({"textDocument": {"uri": prompt_uri}, "text": PROMPT_RAW}),
    );

    let hover = request(
        &mut stdin,
        &rx,
        2,
        "textDocument/hover",
        json!({"textDocument": {"uri": prompt_uri}, "position": {"line": BODY_LINE_3_DOC, "character": 4}}),
        &mut diagnostics,
    );
    let hover_text = hover
        .pointer("/result/contents/value")
        .and_then(Value::as_str)
        .unwrap_or("");
    assert!(
        hover_text.contains("machine says") && hover_text.contains(AMBIGUITY_MESSAGE),
        "hover result missing attribution or machine layer: {hover}"
    );

    let definition = request(
        &mut stdin,
        &rx,
        3,
        "textDocument/definition",
        json!({"textDocument": {"uri": prompt_uri}, "position": {"line": BODY_LINE_3_DOC, "character": 4}}),
        &mut diagnostics,
    );
    let definition_uri = definition
        .pointer("/result/0/uri")
        .or_else(|| definition.pointer("/result/uri"))
        .and_then(Value::as_str)
        .unwrap_or("");
    assert!(
        definition_uri.ends_with("greeting.ts"),
        "definition did not resolve to the generated source: {definition}"
    );

    let references = request(
        &mut stdin,
        &rx,
        4,
        "textDocument/references",
        json!({
            "textDocument": {"uri": gen_uri},
            "position": {"line": 0, "character": 0},
            "context": {"includeDeclaration": true}
        }),
        &mut diagnostics,
    );
    assert!(
        references
            .pointer("/result/0/uri")
            .and_then(Value::as_str)
            .is_some_and(|u| u.ends_with("greeting.napl")),
        "references did not list the prompt location: {references}"
    );

    let lenses = request(
        &mut stdin,
        &rx,
        5,
        "textDocument/codeLens",
        json!({"textDocument": {"uri": gen_uri}}),
        &mut diagnostics,
    );
    assert!(
        lenses
            .pointer("/result/0/command/command")
            .and_then(Value::as_str)
            == Some("napl.revealLocation"),
        "code lens did not carry the reveal command: {lenses}"
    );

    drain_idle(&mut stdin, &rx, &mut diagnostics);
    assert!(
        published_ambiguity(&diagnostics, &prompt_uri),
        "server never published the machine-layer ambiguity diagnostic"
    );

    send_request(
        &mut stdin,
        6,
        "textDocument/diagnostic",
        json!({"textDocument": {"uri": prompt_uri}}),
    );
    let pull = await_response(&mut stdin, &rx, 6, &mut diagnostics);
    assert_eq!(
        pull.get("jsonrpc").and_then(Value::as_str),
        Some("2.0"),
        "pull diagnostics response is not a JSON-RPC 2.0 message: {pull}"
    );
    assert!(
        pull.get("result").is_none(),
        "server advertises no pull-diagnostics provider yet returned a result: {pull}"
    );
    assert_eq!(
        pull.pointer("/error/code").and_then(Value::as_i64),
        Some(-32601),
        "expected MethodNotFound for the unsupported pull-diagnostics request: {pull}"
    );

    std::fs::write(root.join(MAP_REL), std::fs::read(root.join(MAP_REL)).unwrap()).unwrap();
    send_notify(
        &mut stdin,
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": map_uri, "type": 2}]}),
    );
    await_publish_for(&mut stdin, &rx, &prompt_uri, &mut diagnostics);
    drain_idle(&mut stdin, &rx, &mut diagnostics);

    send_notify(
        &mut stdin,
        "textDocument/didClose",
        json!({"textDocument": {"uri": prompt_uri}}),
    );
    await_empty_publish_for(&mut stdin, &rx, &prompt_uri, &mut diagnostics);
    let post_close = request(
        &mut stdin,
        &rx,
        7,
        "textDocument/codeLens",
        json!({"textDocument": {"uri": gen_uri}}),
        &mut diagnostics,
    );
    assert!(
        post_close
            .pointer("/result/0/command/command")
            .and_then(Value::as_str)
            == Some("napl.revealLocation"),
        "post-didClose code lens did not resolve: {post_close}"
    );
    drain_idle(&mut stdin, &rx, &mut diagnostics);

    assert!(
        matches!(child.try_wait(), Ok(None)),
        "server process exited during the session"
    );

    let after = manifest(&root);
    assert_eq!(
        before, after,
        "the .napl tree changed across the session; the server wrote state"
    );

    let shutdown = request(&mut stdin, &rx, 8, "shutdown", Value::Null, &mut diagnostics);
    assert!(shutdown.get("result").is_some());
    send_notify(&mut stdin, "exit", Value::Null);
    drop(stdin);

    wait_or_kill(&mut child);
    let _ = reader.join();
}
