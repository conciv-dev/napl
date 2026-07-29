mod common;

use std::thread;

use common::{
    http_post, json_response, new_workspace, parse_line, read_lines, sse_response, start_sidecar,
    status_response, stub_upstream, wait_for_lines,
};

const USAGE_BODY: &str = "{\"id\":\"msg_1\",\"model\":\"claude-opus-4-6\",\"type\":\"message\",\"usage\":{\"input_tokens\":41,\"output_tokens\":9,\"cache_read_input_tokens\":7}}";

#[test]
fn passthrough_returns_upstream_body_and_status_byte_for_byte() {
    let workspace = new_workspace("passthrough");
    let body = "{\"content\":[{\"text\":\"hello\",\"type\":\"text\"}],\"id\":\"msg_pass\"}";
    let stub = stub_upstream(json_response(body));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    let response = http_post(
        sidecar.port,
        "/v1/messages",
        &[("content-type", "application/json")],
        b"{\"model\":\"claude-opus-4-6\"}",
    );

    assert_eq!(response.status, 200);
    assert_eq!(response.body, body.as_bytes());
}

#[test]
fn a_non_streaming_response_appends_one_usage_line_with_session_and_tokens() {
    let workspace = new_workspace("nonstreaming");
    let stub = stub_upstream(json_response(USAGE_BODY));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    let response = http_post(
        sidecar.port,
        "/v1/messages?beta=true",
        &[
            ("content-type", "application/json"),
            ("x-napl-session", "session-abc"),
        ],
        b"{\"model\":\"claude-opus-4-6\"}",
    );
    assert_eq!(response.status, 200);

    let lines = wait_for_lines(&sidecar.log, 1);
    assert_eq!(lines.len(), 1);
    let line = parse_line(&lines[0]);
    assert_eq!(line["session"], "session-abc");
    assert_eq!(line["model"], "claude-opus-4-6");
    assert_eq!(line["endpoint"], "/v1/messages");
    assert_eq!(line["status"], 200);
    assert_eq!(line["requestId"], "req_stub_1");
    assert_eq!(line["usage"]["input_tokens"], 41);
    assert_eq!(line["usage"]["output_tokens"], 9);

    let seen = stub.requests.lock().expect("stub requests");
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].head.to_ascii_lowercase().contains("x-napl-session"));
}

#[test]
fn an_sse_response_yields_usage_from_message_start_and_message_delta() {
    let workspace = new_workspace("sse");
    let events = [
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_sse\",\"model\":\"claude-sonnet-4-6\",\"usage\":{\"input_tokens\":83,\"output_tokens\":1}}}",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"text\":\"hi\"}}",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":57}}",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}",
    ];
    let (raw, payload) = sse_response(&events);
    let stub = stub_upstream(raw);
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    let response = http_post(
        sidecar.port,
        "/v1/messages",
        &[
            ("content-type", "application/json"),
            ("x-napl-session", "session-sse"),
        ],
        b"{\"stream\":true}",
    );

    assert_eq!(response.status, 200);
    assert_eq!(response.body, payload);

    let lines = wait_for_lines(&sidecar.log, 1);
    assert_eq!(lines.len(), 1);
    let line = parse_line(&lines[0]);
    assert_eq!(line["model"], "claude-sonnet-4-6");
    assert_eq!(line["session"], "session-sse");
    assert_eq!(line["usage"]["input_tokens"], 83);
    assert_eq!(line["usage"]["output_tokens"], 57);
}

#[test]
fn an_unparseable_response_still_passes_through_and_logs_usage_unavailable() {
    let workspace = new_workspace("malformed");
    let body = "{\"model\":\"claude-opus-4-6\",\"usage\":";
    let stub = stub_upstream(json_response(body));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    let response = http_post(
        sidecar.port,
        "/v1/messages",
        &[("content-type", "application/json")],
        b"{}",
    );

    assert_eq!(response.status, 200);
    assert_eq!(response.body, body.as_bytes());

    let lines = wait_for_lines(&sidecar.log, 1);
    assert_eq!(lines.len(), 1);
    let line = parse_line(&lines[0]);
    assert_eq!(line["usage"], "unavailable");
    assert_eq!(line["model"], "unavailable");
    assert_eq!(line["session"], "unavailable");
}

#[test]
fn authorization_material_never_appears_in_the_log() {
    let workspace = new_workspace("secrets");
    let stub = stub_upstream(json_response(USAGE_BODY));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    let response = http_post(
        sidecar.port,
        "/v1/messages",
        &[
            ("content-type", "application/json"),
            ("x-api-key", "sk-ant-secret-value"),
            ("authorization", "Bearer secret-bearer-value"),
            ("cookie", "session=secret-cookie-value"),
            ("x-napl-session", "session-secret"),
        ],
        b"{\"prompt\":\"secret-body-value\"}",
    );
    assert_eq!(response.status, 200);

    let lines = wait_for_lines(&sidecar.log, 1);
    assert_eq!(lines.len(), 1);
    let text = lines.join("\n");
    assert!(!text.contains("sk-ant-secret-value"));
    assert!(!text.contains("secret-bearer-value"));
    assert!(!text.contains("secret-cookie-value"));
    assert!(!text.contains("secret-body-value"));
    assert!(!text.to_ascii_lowercase().contains("authorization"));
    assert!(!text.to_ascii_lowercase().contains("x-api-key"));

    let seen = stub.requests.lock().expect("stub requests");
    assert!(seen[0].head.to_ascii_lowercase().contains("x-api-key"));
}

#[test]
fn concurrent_calls_append_whole_lines_that_never_interleave() {
    let workspace = new_workspace("concurrent");
    let stub = stub_upstream(json_response(USAGE_BODY));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));
    let port = sidecar.port;

    let mut callers = Vec::new();
    for index in 0..8 {
        callers.push(thread::spawn(move || {
            let session = format!("session-{index}");
            let response = http_post(
                port,
                "/v1/messages",
                &[
                    ("content-type", "application/json"),
                    ("x-napl-session", &session),
                ],
                b"{\"model\":\"claude-opus-4-6\"}",
            );
            assert_eq!(response.status, 200);
        }));
    }
    for caller in callers {
        caller.join().expect("caller");
    }

    let lines = wait_for_lines(&sidecar.log, 8);
    assert_eq!(lines.len(), 8);
    let mut sessions: Vec<String> = Vec::new();
    for line in &lines {
        let parsed = parse_line(line);
        assert_eq!(parsed["usage"]["input_tokens"], 41);
        sessions.push(parsed["session"].as_str().expect("session").to_string());
    }
    sessions.sort();
    sessions.dedup();
    assert_eq!(sessions.len(), 8);
}

#[test]
fn an_upstream_error_status_passes_through_and_logs_usage_unavailable() {
    let workspace = new_workspace("overloaded");
    let body = "{\"error\":{\"type\":\"overloaded_error\"},\"type\":\"error\"}";
    let stub = stub_upstream(status_response(529, "Overloaded", body));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    let response = http_post(
        sidecar.port,
        "/v1/messages",
        &[("content-type", "application/json")],
        b"{}",
    );

    assert_eq!(response.status, 529);
    assert_eq!(response.body, body.as_bytes());

    let lines = wait_for_lines(&sidecar.log, 1);
    assert_eq!(lines.len(), 1);
    let line = parse_line(&lines[0]);
    assert_eq!(line["status"], 529);
    assert_eq!(line["usage"], "unavailable");
}

#[test]
fn the_log_is_append_only_canonical_json_with_sorted_keys() {
    let workspace = new_workspace("canonical");
    let stub = stub_upstream(json_response(USAGE_BODY));
    let sidecar = start_sidecar(&workspace.root, &format!("http://127.0.0.1:{}", stub.port));

    for _ in 0..2 {
        let response = http_post(
            sidecar.port,
            "/v1/messages",
            &[("content-type", "application/json")],
            b"{}",
        );
        assert_eq!(response.status, 200);
    }

    let lines = wait_for_lines(&sidecar.log, 2);
    assert_eq!(lines.len(), 2);
    assert_eq!(read_lines(&sidecar.log).len(), 2);
    for line in &lines {
        let keys: Vec<&str> = ordered_keys(line);
        assert_eq!(
            keys,
            vec![
                "endpoint",
                "model",
                "requestId",
                "session",
                "status",
                "timestamp",
                "usage",
            ]
        );
    }
}

fn ordered_keys(line: &str) -> Vec<&str> {
    let mut keys = Vec::new();
    let bytes = line.as_bytes();
    let mut depth = 0;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            b'"' if depth == 1 => {
                let start = index + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'"' {
                    end += 1;
                }
                if bytes.get(end + 1) == Some(&b':') {
                    keys.push(&line[start..end]);
                }
                index = end;
            }
            _ => {}
        }
        index += 1;
    }
    keys
}
