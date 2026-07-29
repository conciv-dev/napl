#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

pub const BIN: &str = env!("CARGO_BIN_EXE_napl-usage-proxy");

static UNIQUE: AtomicU32 = AtomicU32::new(0);

pub struct Workspace {
    pub root: PathBuf,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        stop_sidecar(&self.root);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn new_workspace(label: &str) -> Workspace {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let unique = UNIQUE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "napl-usage-proxy-{label}-{}-{nanos}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join(".napl")).expect("workspace");
    Workspace { root }
}

pub fn log_path(root: &Path) -> PathBuf {
    root.join(".napl").join("usage-proxy.jsonl")
}

pub fn state_path(root: &Path) -> PathBuf {
    root.join(".napl").join("usage-proxy.state")
}

pub fn read_state(root: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(state_path(root)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn state_pid(root: &Path) -> Option<i64> {
    read_state(root)?.get("pid")?.as_i64()
}

pub fn state_port(root: &Path) -> Option<u64> {
    read_state(root)?.get("port")?.as_u64()
}

pub fn stop_sidecar(root: &Path) {
    let _ = Command::new(BIN)
        .arg("agent")
        .arg("--stop")
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub struct AgentRun {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn run_agent(
    root: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
    stdin_text: Option<&str>,
) -> AgentRun {
    let mut child = agent_command(root, args, envs)
        .stdin(if stdin_text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn napl agent");
    if let Some(text) = stdin_text {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(text.as_bytes()).expect("write stdin");
    }
    let output = child.wait_with_output().expect("agent output");
    AgentRun {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

pub fn spawn_agent(root: &Path, args: &[&str], envs: &[(&str, &str)]) -> Child {
    agent_command(root, args, envs)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn napl agent")
}

fn agent_command(root: &Path, args: &[&str], envs: &[(&str, &str)]) -> Command {
    let mut command = Command::new(BIN);
    command.arg("agent");
    command.args(args);
    command.current_dir(root);
    command.env_remove("ANTHROPIC_BASE_URL");
    command.env_remove("ANTHROPIC_CUSTOM_HEADERS");
    command.env_remove("NAPL_SESSION");
    for (name, value) in envs {
        command.env(name, value);
    }
    command
}

pub struct Sidecar {
    pub port: u16,
    pub child: Child,
    pub log: PathBuf,
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn start_sidecar(root: &Path, upstream: &str) -> Sidecar {
    let log = log_path(root);
    let announce = root.join(".napl").join("announce");
    let mut child = Command::new(BIN)
        .arg("serve")
        .arg("--port")
        .arg("0")
        .arg("--log")
        .arg(&log)
        .arg("--upstream")
        .arg(upstream)
        .arg("--announce")
        .arg(&announce)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn sidecar");
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if let Ok(text) = std::fs::read_to_string(&announce) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                if let Some(port) = value.get("port").and_then(Value::as_u64) {
                    return Sidecar {
                        port: port as u16,
                        child,
                        log,
                    };
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("sidecar never announced a port");
}

#[derive(Clone, Debug)]
pub struct RecordedRequest {
    pub head: String,
    pub body: Vec<u8>,
}

pub struct Stub {
    pub port: u16,
    pub requests: Arc<Mutex<Vec<RecordedRequest>>>,
}

pub fn stub_upstream(response: Vec<u8>) -> Stub {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    let requests: Arc<Mutex<Vec<RecordedRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                break;
            };
            let seen = Arc::clone(&seen);
            let reply = response.clone();
            thread::spawn(move || serve_stub_connection(stream, reply, seen));
        }
    });
    Stub { port, requests }
}

fn serve_stub_connection(
    mut stream: TcpStream,
    response: Vec<u8>,
    seen: Arc<Mutex<Vec<RecordedRequest>>>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream.try_clone().expect("clone stub stream"));
    loop {
        let mut head = String::new();
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {}
                Err(_) => return,
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
            head.push_str(&line);
        }
        if head.is_empty() {
            return;
        }
        let length = content_length(&head).unwrap_or(0);
        let mut body = vec![0u8; length];
        if length > 0 && reader.read_exact(&mut body).is_err() {
            return;
        }
        seen.lock()
            .expect("stub lock")
            .push(RecordedRequest { head, body });
        if stream.write_all(&response).is_err() {
            return;
        }
        let _ = stream.flush();
    }
}

fn content_length(head: &str) -> Option<usize> {
    for line in head.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("content-length:") {
            return value.trim().parse().ok();
        }
    }
    None
}

#[derive(Debug)]
pub struct RawResponse {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

pub fn http_post(port: u16, path: &str, headers: &[(&str, &str)], body: &[u8]) -> RawResponse {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect(address).expect("connect proxy");
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .expect("read timeout");
    let mut request = format!("POST {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("content-length: {}\r\n", body.len()));
    request.push_str("connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).expect("write request");
    stream.write_all(body).expect("write body");
    stream.flush().expect("flush request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read response");
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> RawResponse {
    let split = find_marker(raw, b"\r\n\r\n").expect("response head");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let rest = &raw[split + 4..];
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let chunked = head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let body = if chunked {
        decode_chunked(rest)
    } else {
        rest.to_vec()
    };
    RawResponse { status, head, body }
}

fn find_marker(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn decode_chunked(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = raw;
    loop {
        let Some(end) = find_marker(rest, b"\r\n") else {
            return out;
        };
        let header = String::from_utf8_lossy(&rest[..end]).to_string();
        let size_text = header.split(';').next().unwrap_or("").trim().to_string();
        let Ok(size) = usize::from_str_radix(&size_text, 16) else {
            return out;
        };
        rest = &rest[end + 2..];
        if size == 0 {
            return out;
        }
        if rest.len() < size {
            out.extend_from_slice(rest);
            return out;
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size..];
        if rest.len() >= 2 {
            rest = &rest[2..];
        }
    }
}

pub fn wait_for_lines(log: &Path, count: usize) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut lines: Vec<String> = Vec::new();
    while Instant::now() < deadline {
        lines = read_lines(log);
        if lines.len() >= count {
            return lines;
        }
        thread::sleep(Duration::from_millis(20));
    }
    lines
}

pub fn read_lines(log: &Path) -> Vec<String> {
    match std::fs::read_to_string(log) {
        Ok(text) => text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.to_string())
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub fn process_count(marker: &str) -> usize {
    let output = Command::new("ps")
        .arg("-A")
        .arg("-o")
        .arg("pid=,command=")
        .output()
        .expect("ps");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(marker) && line.contains("serve"))
        .count()
}

pub fn kill_hard(pid: i64) {
    let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && alive(pid) {
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn alive(pid: i64) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

pub fn json_response(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nrequest-id: req_stub_1\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

pub fn status_response(status: u16, reason: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

pub fn sse_response(events: &[&str]) -> (Vec<u8>, Vec<u8>) {
    let mut payload = String::new();
    for event in events {
        payload.push_str(event);
        payload.push_str("\n\n");
    }
    let mut raw = Vec::new();
    raw.extend_from_slice(
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n",
    );
    for event in events {
        let chunk = format!("{event}\n\n");
        raw.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        raw.extend_from_slice(chunk.as_bytes());
        raw.extend_from_slice(b"\r\n");
    }
    raw.extend_from_slice(b"0\r\n\r\n");
    (raw, payload.into_bytes())
}

pub fn parse_line(line: &str) -> Value {
    serde_json::from_str(line).expect("log line parses")
}
