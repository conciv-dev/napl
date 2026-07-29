mod common;

use std::process::Child;

use common::{
    alive, http_post, json_response, kill_hard, log_path, new_workspace, parse_line, process_count,
    read_state, run_agent, spawn_agent, state_pid, state_port, stub_upstream, wait_for_lines,
};

const IDLE_UPSTREAM: &str = "http://127.0.0.1:1";
const USAGE_BODY: &str = "{\"id\":\"msg_smoke\",\"model\":\"claude-opus-4-6\",\"type\":\"message\",\"usage\":{\"input_tokens\":128,\"output_tokens\":64}}";

#[test]
fn agent_runs_a_child_with_the_terminal_inherited_and_returns_its_exit_code() {
    let workspace = new_workspace("inherit");
    let run = run_agent(
        &workspace.root,
        &[
            "--upstream",
            IDLE_UPSTREAM,
            "--",
            "sh",
            "-c",
            "read line; printf 'got:%s' \"$line\"; exit 7",
        ],
        &[],
        Some("typed-on-stdin\n"),
    );

    assert_eq!(run.code, 7);
    assert_eq!(run.stdout, "got:typed-on-stdin");
}

#[test]
fn agent_injects_the_base_url_and_session_and_leaves_the_rest_of_the_environment_alone() {
    let workspace = new_workspace("inject");
    let run = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "env"],
        &[("NAPL_PROBE_MARKER", "kept-verbatim")],
        None,
    );

    assert_eq!(run.code, 0);
    let port = state_port(&workspace.root).expect("state port");
    assert!(run
        .stdout
        .contains(&format!("ANTHROPIC_BASE_URL=http://127.0.0.1:{port}")));
    assert!(run.stdout.contains("NAPL_PROBE_MARKER=kept-verbatim"));
    assert!(run
        .stdout
        .contains("ANTHROPIC_CUSTOM_HEADERS=x-napl-session: "));

    let session = environment_value(&run.stdout, "NAPL_SESSION").expect("session id");
    assert_eq!(session.len(), 32);
    assert!(run.stdout.contains(&format!(
        "ANTHROPIC_CUSTOM_HEADERS=x-napl-session: {session}"
    )));
}

#[test]
fn a_pre_existing_base_url_in_the_parent_environment_wins_with_a_warning() {
    let workspace = new_workspace("preset");
    let run = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "env"],
        &[("ANTHROPIC_BASE_URL", "http://preset.example:9999")],
        None,
    );

    assert_eq!(run.code, 0);
    assert!(run
        .stdout
        .contains("ANTHROPIC_BASE_URL=http://preset.example:9999"));
    assert!(run.stderr.contains("ANTHROPIC_BASE_URL"));
    assert!(run.stderr.contains("already set"));
}

#[test]
fn a_pre_existing_custom_headers_value_is_left_alone_with_a_warning() {
    let workspace = new_workspace("headers");
    let run = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "env"],
        &[("ANTHROPIC_CUSTOM_HEADERS", "x-team: platform")],
        None,
    );

    assert_eq!(run.code, 0);
    assert!(run
        .stdout
        .contains("ANTHROPIC_CUSTOM_HEADERS=x-team: platform"));
    assert!(run.stderr.contains("ANTHROPIC_CUSTOM_HEADERS"));
    assert!(run.stderr.contains("already set"));
}

#[test]
fn an_empty_command_is_a_usage_error() {
    let workspace = new_workspace("usage");
    let missing = run_agent(&workspace.root, &["--upstream", IDLE_UPSTREAM], &[], None);
    assert_eq!(missing.code, 2);
    assert!(missing.stderr.contains("usage: napl agent"));

    let empty = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--"],
        &[],
        None,
    );
    assert_eq!(empty.code, 2);
}

#[test]
fn two_runs_reuse_one_sidecar_and_a_stale_state_file_is_replaced() {
    let workspace = new_workspace("reuse");
    let first = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "exit 0"],
        &[],
        None,
    );
    assert_eq!(first.code, 0);
    let started = state_pid(&workspace.root).expect("first pid");

    let second = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "exit 0"],
        &[],
        None,
    );
    assert_eq!(second.code, 0);
    assert_eq!(state_pid(&workspace.root), Some(started));

    kill_hard(started);
    assert!(!alive(started));

    let third = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "exit 0"],
        &[],
        None,
    );
    assert_eq!(third.code, 0);
    let replaced = state_pid(&workspace.root).expect("replacement pid");
    assert_ne!(replaced, started);
    assert!(alive(replaced));
}

#[test]
fn wrappers_racing_from_cold_converge_on_one_surviving_sidecar() {
    let workspace = new_workspace("race");
    let marker = workspace.root.display().to_string();
    let mut racers: Vec<Child> = Vec::new();
    for _ in 0..4 {
        racers.push(spawn_agent(
            &workspace.root,
            &[
                "--upstream",
                IDLE_UPSTREAM,
                "--",
                "sh",
                "-c",
                "printf '%s' \"$ANTHROPIC_BASE_URL\"",
            ],
            &[],
        ));
    }

    let mut seen: Vec<String> = Vec::new();
    for racer in racers {
        let output = racer.wait_with_output().expect("racer output");
        assert_eq!(output.status.code(), Some(0));
        seen.push(String::from_utf8_lossy(&output.stdout).to_string());
    }

    let port = state_port(&workspace.root).expect("state port");
    let expected = format!("http://127.0.0.1:{port}");
    for reported in &seen {
        assert_eq!(reported, &expected);
    }
    assert_eq!(process_count(&marker), 1);
    let pid = state_pid(&workspace.root).expect("surviving pid");
    assert!(alive(pid));
    assert!(log_path(&workspace.root).is_file());
    assert_eq!(log_file_count(&workspace.root), 1);
}

#[test]
fn agent_stop_shuts_the_sidecar_down_and_clears_the_state_file() {
    let workspace = new_workspace("stop");
    let run = run_agent(
        &workspace.root,
        &["--upstream", IDLE_UPSTREAM, "--", "sh", "-c", "exit 0"],
        &[],
        None,
    );
    assert_eq!(run.code, 0);
    let pid = state_pid(&workspace.root).expect("pid");

    let stopped = run_agent(&workspace.root, &["--stop"], &[], None);
    assert_eq!(stopped.code, 0);
    assert!(!alive(pid));
    assert!(read_state(&workspace.root).is_none());
}

#[test]
fn a_wrapped_child_call_is_captured_end_to_end() {
    let workspace = new_workspace("smoke");
    let stub = stub_upstream(json_response(USAGE_BODY));
    let upstream = format!("http://127.0.0.1:{}", stub.port);
    let helper = std::env::current_exe()
        .expect("test binary")
        .display()
        .to_string();

    let run = run_agent(
        &workspace.root,
        &[
            "--upstream",
            &upstream,
            "--",
            &helper,
            "helper_calls_through_the_injected_base_url",
            "--exact",
            "--ignored",
            "--nocapture",
        ],
        &[],
        None,
    );

    assert_eq!(run.code, 7);
    let session = marked_value(&run.stdout, "helper-session=").expect("session from the child");

    let lines = wait_for_lines(&log_path(&workspace.root), 1);
    assert_eq!(lines.len(), 1);
    let line = parse_line(&lines[0]);
    assert_eq!(line["session"], session);
    assert_eq!(line["model"], "claude-opus-4-6");
    assert_eq!(line["endpoint"], "/v1/messages");
    assert_eq!(line["usage"]["input_tokens"], 128);
    assert_eq!(line["usage"]["output_tokens"], 64);
    assert!(!lines[0].contains("sk-ant-smoke-secret"));
    assert!(!lines[0].to_ascii_lowercase().contains("x-api-key"));

    let seen = stub.requests.lock().expect("stub requests");
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].head.to_ascii_lowercase().contains("x-napl-session"));
}

#[test]
#[ignore]
fn helper_calls_through_the_injected_base_url() {
    let base = std::env::var("ANTHROPIC_BASE_URL").expect("injected base url");
    let session = std::env::var("NAPL_SESSION").expect("injected session");
    let headers = std::env::var("ANTHROPIC_CUSTOM_HEADERS").expect("injected headers");
    let (name, value) = headers.split_once(':').expect("header pair");
    let port: u16 = base
        .trim_end_matches('/')
        .rsplit(':')
        .next()
        .expect("port")
        .parse()
        .expect("port number");
    println!("helper-session={session}");
    let response = http_post(
        port,
        "/v1/messages",
        &[
            ("content-type", "application/json"),
            ("x-api-key", "sk-ant-smoke-secret"),
            (name.trim(), value.trim()),
        ],
        b"{\"model\":\"claude-opus-4-6\"}",
    );
    assert_eq!(response.status, 200);
    std::process::exit(7);
}

fn environment_value(text: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix).map(|value| value.to_string()))
}

fn marked_value(text: &str, marker: &str) -> Option<String> {
    text.lines().find_map(|line| {
        line.strip_prefix(marker)
            .map(|value| value.trim().to_string())
    })
}

fn log_file_count(root: &std::path::Path) -> usize {
    std::fs::read_dir(root.join(".napl"))
        .expect("napl dir")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".jsonl"))
        .count()
}
