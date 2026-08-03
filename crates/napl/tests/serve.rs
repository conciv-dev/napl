//! `napl serve`: the ten vectors the serve prompt pins for the local server,
//! its three routes, its stream, and its generated description.

mod common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use common::{commit_with_attribution, display, scratch, write, Scratch};
use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_napl");

const SNAPSHOT: &str = "tests/snapshots/serve-openapi.json";

const BASE_PROMPT: &str = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n:::docs\n### The base module\n\nOne greeting, exposed once.\n:::\n# base\n\nExpose a greeting.\n\n::: test\nname: base greets\ngiven: { workspace: fixture_two_modules }\nexpect: { greeting: true }\n:::\n";

const LEAF_PROMPT: &str = "---\nmodule: leaf\ndeps: []\ntargets: [rust]\n---\n:::docs\n### The leaf module\n\nIt shouts what base greets with.\n:::\n# leaf\n\nShout the greeting.\n";

const BASE_API: &str = "pub fn greet() -> &'static str {\n    \"hello\"\n}\n";
const LEAF_API: &str = "pub fn shout() {}\n";

const BASE_MAP: &str = "module: base\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 4\n    file: crates/base/src/api.rs\n    lines:\n      - 1\n      - 2\n    note: the greeting\n";

const LEAF_MAP: &str = "module: leaf\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: crates/leaf/src/api.rs\n    lines:\n      - 1\n      - 1\n    note: the shout\n";

const THIRD_PROMPT: &str = "---\nmodule: third\ndeps: []\ntargets: [rust]\n---\n:::docs\n### The third module\n\nIt arrives while the stream is open.\n:::\n# third\n\nCount to one.\n";

const THIRD_API: &str = "pub fn one() -> u8 {\n    1\n}\n";

const THIRD_MAP: &str = "module: third\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: crates/third/src/api.rs\n    lines:\n      - 1\n      - 3\n    note: the count\n";

fn candidate(scratch: &Scratch, label: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = scratch.root.join(format!("candidate-{label}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, contents) in files {
        write(&dir.join(path), contents);
    }
    dir
}

fn install(scratch: &Scratch, ws: &Path, module: &str, files: &[(&str, &str)], map: &str) {
    let dir = candidate(scratch, module, files);
    let done = commit_with_attribution(scratch, ws, module, module, &dir, map);
    assert_eq!(done.exit_code, 0, "{}", String::from_utf8_lossy(&done.stdout));
}

/// Two committed modules, the fixture every serve vector reads.
fn fixture_two_modules(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).unwrap();
    write(&ws.join("crates/base/base.napl"), BASE_PROMPT);
    write(&ws.join("crates/leaf/leaf.napl"), LEAF_PROMPT);
    install(
        &scratch,
        &ws,
        "base",
        &[("crates/base/src/api.rs", BASE_API)],
        BASE_MAP,
    );
    install(
        &scratch,
        &ws,
        "leaf",
        &[("crates/leaf/src/api.rs", LEAF_API)],
        LEAF_MAP,
    );
    (scratch, ws)
}

/// A running server, stopped and reaped when the test drops it.
struct Server {
    child: Child,
    stdout: BufReader<std::process::ChildStdout>,
    port: u16,
    workspace: String,
}

impl Server {
    fn url(&self, route: &str) -> String {
        format!("http://{}:{}{route}", Ipv4Addr::LOCALHOST, self.port)
    }

    /// Stop the server the way a parent process does, and answer with its exit
    /// code and whatever it wrote to stdout after its announcement.
    fn stop(mut self) -> (i32, String) {
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(self.child.id().to_string())
            .status();
        let code = self
            .child
            .wait()
            .expect("the server is waitable")
            .code()
            .unwrap_or(-1);
        let mut rest = String::new();
        let _ = self.stdout.read_to_string(&mut rest);
        (code, rest)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(self.child.id().to_string())
            .status();
        let _ = self.child.wait();
    }
}

/// Start a server over a workspace and read its announcement line.
fn start(ws: &Path, port: &str) -> (Server, Value) {
    let mut child = Command::new(BIN)
        .arg("serve")
        .arg("--port")
        .arg(port)
        .arg("--workspace")
        .arg(display(ws))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the napl binary spawns");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
    let mut line = String::new();
    stdout
        .read_line(&mut line)
        .expect("the server announces itself");
    let announcement: Value = serde_json::from_str(&line).expect("the announcement is JSON");
    let server = Server {
        child,
        stdout,
        port: announcement["port"].as_u64().expect("a port") as u16,
        workspace: announcement["workspace"]
            .as_str()
            .expect("a workspace")
            .to_string(),
    };
    (server, announcement)
}

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("a client")
}

/// One request, answered with its status and its exact body bytes.
fn request(server: &Server, route: &str) -> (u16, Vec<u8>) {
    let response = client()
        .get(server.url(route))
        .send()
        .expect("the server answers");
    let status = response.status().as_u16();
    let body = response.bytes().expect("a body").to_vec();
    (status, body)
}

/// One CLI invocation of the same binary, answered with its exact stdout bytes.
fn cli(ws: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new(BIN)
        .arg("--workspace")
        .arg(display(ws))
        .args(args)
        .output()
        .expect("the napl binary runs");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// The command line words one written invocation carries, split the way a shell
/// splits them, with the single-quoted expression left whole.
fn words(invocation: &str) -> Vec<&str> {
    invocation.split(' ').collect()
}

/// Open the event stream and hand every event it carries to the test thread, so
/// the test can make the change that produces one while the stream is open.
fn stream_events(server: &Server) -> mpsc::Receiver<Value> {
    let url = server.url("/events");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let response = match client().get(url).send() {
            Ok(response) => response,
            Err(_) => return,
        };
        let mut reader = BufReader::new(response);
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            if let Some(payload) = line.strip_prefix("data: ") {
                if let Ok(event) = serde_json::from_str::<Value>(payload.trim_end()) {
                    if sender.send(event).is_err() {
                        return;
                    }
                }
            }
            line.clear();
        }
    });
    std::thread::sleep(Duration::from_millis(500));
    receiver
}

/// The first event of a kind, or a failure naming what arrived instead.
fn await_event(events: &mpsc::Receiver<Value>, kind: &str) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let mut seen: Vec<Value> = Vec::new();
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_secs(1)) {
            Ok(event) => {
                if event["kind"] == json!(kind) {
                    return event;
                }
                seen.push(event);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    panic!("no {kind} event arrived; saw {seen:?}");
}

/// Every file under a directory with the digest of its bytes.
fn tree_digests(root: &Path) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    collect(root, root, &mut out);
    out
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let key = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        out.insert(key, format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&bytes)));
    }
}

fn snapshot_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT)
}

#[test]
fn serve_announces_its_port_and_workspace_as_one_canonical_json_line() {
    let (_scratch, ws) = fixture_two_modules("serve-announce");
    let (server, announcement) = start(&ws, "0");
    assert_eq!(
        announcement.as_object().map(|fields| fields
            .keys()
            .cloned()
            .collect::<Vec<String>>()),
        Some(vec!["port".to_string(), "workspace".to_string()]),
        "the announcement carries the port and the workspace and nothing else"
    );
    assert!(server.port > 0, "the operating system assigned a port");
    assert!(
        Path::new(&server.workspace).is_absolute(),
        "the announced workspace is absolute: {}",
        server.workspace
    );
    let (code, rest) = server.stop();
    assert_eq!(code, 0, "a signalled server exits cleanly");
    assert_eq!(rest, "", "the announcement is the only line on stdout");
}

#[test]
fn the_q_route_serves_the_same_bytes_as_the_cli_for_the_same_expression_and_flags() {
    let (_scratch, ws) = fixture_two_modules("serve-q-parity");
    let (server, _) = start(&ws, "0");

    for (route, invocation) in [
        ("/q?expr=.", "q ."),
        ("/q?expr=.pending", "q .pending"),
        ("/q?expr=.&output=markdown", "q . --output=markdown"),
        ("/q?expr=.modules[0].name&raw=true", "q .modules[0].name -r"),
        ("/q?expr=.&workingTree=true", "q . --working-tree"),
    ] {
        let (status, body) = request(&server, route);
        assert_eq!(status, 200, "{route} answers");
        assert_eq!(
            String::from_utf8_lossy(&body),
            String::from_utf8_lossy(&cli(&ws, &words(invocation))),
            "GET {route} is napl {invocation}"
        );
    }
}

#[test]
fn a_bare_q_route_is_a_400_teaching_the_explicit_dot() {
    let (_scratch, ws) = fixture_two_modules("serve-q-bare");
    let (server, _) = start(&ws, "0");

    let (status, body) = request(&server, "/q");
    assert_eq!(status, 400);
    let refusal: Value = serde_json::from_slice(&body).expect("a canonical refusal");
    let detail = refusal["detail"].as_str().unwrap_or_default();
    assert!(
        detail.contains("napl q '.'"),
        "the refusal teaches the explicit dot: {detail}"
    );
    assert!(
        refusal.get("modules").is_none() && refusal.get("docVersion").is_none(),
        "a bare request dumps no document: {refusal}"
    );
}

#[test]
fn the_q_route_refuses_impure_builtins_and_narrow_selection_narrows() {
    let (_scratch, ws) = fixture_two_modules("serve-q-narrow");
    let (server, _) = start(&ws, "0");

    let (status, body) = request(&server, "/q?expr=now");
    assert_eq!(status, 400, "an impure builtin is refused at the same gate");
    let refusal: Value = serde_json::from_slice(&body).expect("a canonical refusal");
    assert!(
        refusal["detail"].as_str().unwrap_or_default().contains("now"),
        "the refusal names the builtin: {refusal}"
    );

    let (status, body) = request(&server, "/q?expr=.modules[0]&output=markdown");
    assert_eq!(status, 200);
    let envelope: Value = serde_json::from_slice(&body).expect("an envelope");
    let modules = envelope["modules"].as_array().expect("modules");
    assert_eq!(modules.len(), 1, "the expression selected one module");
    assert_eq!(modules[0]["name"], json!("base"));
}

#[test]
fn a_store_commit_emits_a_store_event_on_the_stream() {
    let (scratch, ws) = fixture_two_modules("serve-store-event");
    let (server, _) = start(&ws, "0");
    let events = stream_events(&server);

    write(&ws.join("crates/third/third.napl"), THIRD_PROMPT);
    install(
        &scratch,
        &ws,
        "third",
        &[("crates/third/src/api.rs", THIRD_API)],
        THIRD_MAP,
    );

    let event = await_event(&events, "store");
    let head = event["head"].as_str().expect("the event carries the head");
    assert_eq!(head.len(), 64, "the head is an object name: {head}");
    assert_eq!(head, common::head(&ws).expect("a committed head"));
}

#[test]
fn a_prompt_file_edit_emits_a_prompt_event_with_the_workspace_relative_path() {
    let (_scratch, ws) = fixture_two_modules("serve-prompt-event");
    let (server, _) = start(&ws, "0");
    let events = stream_events(&server);

    write(
        &ws.join("crates/base/base.napl"),
        &format!("{BASE_PROMPT}\nThe greeting is never empty.\n"),
    );

    let event = await_event(&events, "prompt");
    assert_eq!(
        event["promptPath"],
        json!("crates/base/base.napl"),
        "the path is workspace relative"
    );
}

#[test]
fn the_server_binds_localhost_only_and_refuses_a_taken_port_canonically() {
    let (_scratch, ws) = fixture_two_modules("serve-bound");
    assert_eq!(
        napl::serve::BIND_ADDRESS,
        Ipv4Addr::LOCALHOST,
        "the only address the server binds"
    );
    let (server, _) = start(&ws, "0");
    let (status, _) = request(&server, "/q?expr=.");
    assert_eq!(status, 200, "the loopback interface answers");

    let second = Command::new(BIN)
        .arg("serve")
        .arg("--port")
        .arg(server.port.to_string())
        .arg("--workspace")
        .arg(display(&ws))
        .output()
        .expect("the second server runs to completion");
    assert_eq!(second.status.code(), Some(2), "the usage exit code");
    assert!(second.stdout.is_empty(), "a refusal writes no stdout");
    let refusal: Value =
        serde_json::from_slice(&second.stderr).expect("the refusal is canonical JSON");
    assert_eq!(refusal["outcome"], json!("usage"));
    assert!(refusal["detail"]
        .as_str()
        .unwrap_or_default()
        .contains(&server.port.to_string()));
}

#[test]
fn the_openapi_document_is_byte_stable_and_pinned_as_a_golden() {
    let (_scratch, ws) = fixture_two_modules("serve-openapi");

    let (first, _) = start(&ws, "0");
    let (status, one) = request(&first, "/openapi.json");
    assert_eq!(status, 200);
    drop(first);

    let (second, _) = start(&ws, "0");
    let (_, two) = request(&second, "/openapi.json");
    assert_eq!(one, two, "two runs of one binary describe themselves alike");

    let pinned = std::fs::read(snapshot_path()).expect("the pinned description is checked in");
    assert_eq!(
        String::from_utf8_lossy(&one),
        String::from_utf8_lossy(&pinned),
        "the served description drifted from {SNAPSHOT}: sanction the change by updating the snapshot"
    );

    let document: Value = serde_json::from_slice(&one).expect("the description is JSON");
    for route in napl::serve::ROUTES {
        assert!(
            document["paths"][route].is_object(),
            "the description names {route}"
        );
    }
    assert!(
        document["info"]["version"].is_string(),
        "the description carries the toolchain version"
    );
}

#[test]
fn no_route_writes_to_the_store_or_the_working_tree() {
    let (_scratch, ws) = fixture_two_modules("serve-reader");
    let (server, _) = start(&ws, "0");
    let before = tree_digests(&ws);

    for route in ["/q?expr=.", "/q?expr=.&output=markdown", "/openapi.json"] {
        let (status, _) = request(&server, route);
        assert_eq!(status, 200, "{route} answers");
    }
    let events = stream_events(&server);
    drop(events);
    std::thread::sleep(Duration::from_millis(500));

    assert_eq!(before, tree_digests(&ws), "the server wrote nothing");
}

#[test]
fn an_unknown_route_is_a_canonical_json_404() {
    let (_scratch, ws) = fixture_two_modules("serve-unknown");
    let (server, _) = start(&ws, "0");
    let (status, body) = request(&server, "/nope");
    assert_eq!(status, 404);
    let refusal: Value = serde_json::from_slice(&body).expect("the body is canonical JSON");
    assert_eq!(refusal["outcome"], json!("usage"));
    assert_eq!(refusal["unknown"], json!("/nope"), "the error names the path");
}
