//! Subprocess orchestration and the gen lock.
//!
//! This module is the CLI's subprocess seam: it spawns the coding agent and the
//! LLM client, runs the target's test command, probes that a program exists on
//! `PATH`, and holds the single-writer gen lock file. Every function shells out
//! to a real binary or touches the real filesystem, so it is an I/O shell, not a
//! pure module. Beyond the Rust standard library it depends only on `serde` and
//! `serde_json`, used to derive the usage-capture record and to parse the coding
//! agent's JSON result envelope.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// The uniform result of running the coding agent or a command.
pub struct RunOutput {
    /// The captured process text.
    pub output: String,
    /// The process exit code.
    pub code: i32,
}

/// What one model invocation reported about its own token usage, cost, and
/// timing. It is the raw per-invocation capture only: the attempt index and the
/// eventual gate outcome are stamped on by the caller that drives the attempt
/// loop, never here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRecord {
    /// The coarse engine identifier that produced this record.
    pub engine: String,
    /// The model string this invocation was asked to run.
    pub requested_model: String,
    /// The exact model id the engine reported actually running.
    pub resolved_model: String,
    /// The input tokens the engine reported.
    pub input_tokens: u64,
    /// The output tokens the engine reported.
    pub output_tokens: u64,
    /// The cache-write tokens the engine reported.
    pub cache_write_tokens: u64,
    /// The cache-read tokens the engine reported.
    pub cache_read_tokens: u64,
    /// The cost the engine reported, as a decimal string in US dollars.
    pub cost_usd: Option<String>,
    /// The wall-clock milliseconds the engine reported.
    pub duration_ms: u64,
    /// The number of model turns the engine reported.
    pub num_turns: u32,
}

/// The honest "ran but reported nothing" record for an engine and a requested
/// model: empty resolved model, zero counts, no cost, zero timing.
fn reported_nothing(engine: &str, requested_model: &str) -> UsageRecord {
    UsageRecord {
        engine: engine.to_string(),
        requested_model: requested_model.to_string(),
        resolved_model: String::new(),
        input_tokens: 0,
        output_tokens: 0,
        cache_write_tokens: 0,
        cache_read_tokens: 0,
        cost_usd: None,
        duration_ms: 0,
        num_turns: 0,
    }
}

/// The model id `modelUsage` reports: an entry's `canonicalModel` string when it
/// carries one, otherwise the entry's key, and the empty string when the object
/// is absent or empty.
fn resolved_model_of(envelope: &serde_json::Value) -> String {
    let Some(usage) = envelope.get("modelUsage").and_then(|v| v.as_object()) else {
        return String::new();
    };
    let Some((key, entry)) = usage.iter().next() else {
        return String::new();
    };
    entry
        .get("canonicalModel")
        .and_then(|v| v.as_str())
        .unwrap_or(key)
        .to_string()
}

fn number_at(value: &serde_json::Value, path: &[&str]) -> u64 {
    let mut cursor = value;
    for key in path {
        match cursor.get(key) {
            Some(next) => cursor = next,
            None => return 0,
        }
    }
    cursor.as_u64().unwrap_or(0)
}

/// Read the coding agent's JSON result envelope from captured stdout: `Some` of
/// the `result` text and the fully populated record when the stdout parses as a
/// JSON object, `None` for any non-JSON output.
fn parse_envelope(
    stdout: &str,
    engine: &str,
    requested_model: &str,
) -> Option<(String, UsageRecord)> {
    let envelope: serde_json::Value = serde_json::from_str(stdout).ok()?;
    if !envelope.is_object() {
        return None;
    }
    let text = envelope
        .get("result")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let record = UsageRecord {
        engine: engine.to_string(),
        requested_model: requested_model.to_string(),
        resolved_model: resolved_model_of(&envelope),
        input_tokens: number_at(&envelope, &["usage", "input_tokens"]),
        output_tokens: number_at(&envelope, &["usage", "output_tokens"]),
        cache_write_tokens: number_at(&envelope, &["usage", "cache_creation_input_tokens"]),
        cache_read_tokens: number_at(&envelope, &["usage", "cache_read_input_tokens"]),
        cost_usd: envelope
            .get("total_cost_usd")
            .filter(|v| v.is_number())
            .map(|v| v.to_string()),
        duration_ms: number_at(&envelope, &["duration_ms"]),
        num_turns: u32::try_from(number_at(&envelope, &["num_turns"])).unwrap_or(0),
    };
    Some((text, record))
}

/// Merge the two captured streams the way the agent runners do: stdout alone
/// when the trimmed stderr is empty, otherwise stdout, a newline, then stderr.
fn merge_streams(stdout: &str, stderr: &str) -> String {
    if stderr.trim().is_empty() {
        stdout.to_string()
    } else {
        format!("{stdout}\n{stderr}")
    }
}

/// Run `command` with `args` in directory `cwd`, with stdin connected to null
/// and stdout+stderr captured. The output is stdout immediately followed by
/// stderr, with no separator between them.
pub fn run_command(command: &str, args: &[String], cwd: &Path) -> RunOutput {
    let spawned = Command::new(command)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    match spawned {
        Ok(out) => RunOutput {
            output: format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            code: out.status.code().unwrap_or(1),
        },
        Err(error) => RunOutput {
            output: format!("\n{error}"),
            code: 1,
        },
    }
}

/// Run `program --version` with its output discarded and report whether it
/// launched and exited successfully.
pub fn program_available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Spawn `command` with the three streams piped, write `task` to its stdin, wait
/// for it to finish, and capture stdout, stderr and the exit code.
fn run_piped(mut command: Command, task: &str) -> std::io::Result<(String, String, i32)> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(task.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    Ok((
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.code().unwrap_or(1),
    ))
}

/// Run the `claude` CLI as a coding agent in `cwd`, feeding `task` on stdin, and
/// return both its result and the usage it reported.
pub fn run_agent(
    task: &str,
    cwd: &Path,
    model: &str,
    allowed_tools: &[String],
) -> Result<(RunOutput, UsageRecord), String> {
    let mut command = Command::new("claude");
    command
        .args([
            "-p",
            "--output-format",
            "json",
            "--model",
            model,
            "--no-session-persistence",
            "--permission-mode",
            "acceptEdits",
            "--allowedTools",
        ])
        .args(allowed_tools)
        .current_dir(cwd);
    let (stdout, stderr, code) = run_piped(command, task)
        .map_err(|e| format!("failed to spawn the \"claude\" agent: {e}"))?;
    let (output, usage) = match parse_envelope(&stdout, "claude", model) {
        Some(parsed) => parsed,
        None => (
            merge_streams(&stdout, &stderr),
            reported_nothing("claude", model),
        ),
    };
    Ok((RunOutput { output, code }, usage))
}

/// Run the `codex` CLI in headless mode in `cwd`, feeding `task` on stdin. The
/// codex engine surfaces no usage envelope this module reads.
pub fn run_codex(task: &str, cwd: &Path, model: &str) -> Result<(RunOutput, UsageRecord), String> {
    let mut command = Command::new("codex");
    command
        .args(["exec", "--full-auto", "--model", model])
        .current_dir(cwd);
    let (stdout, stderr, code) = run_piped(command, task)
        .map_err(|e| format!("failed to spawn the \"codex\" agent: {e}"))?;
    Ok((
        RunOutput {
            output: merge_streams(&stdout, &stderr),
            code,
        },
        reported_nothing("codex", model),
    ))
}

/// Run a user-supplied agent command template. `{task}` is replaced with the
/// path of a temporary file holding `task`, and `{dir}` with `cwd`.
pub fn run_custom(
    task: &str,
    cwd: &Path,
    command: &[String],
) -> Result<(RunOutput, UsageRecord), String> {
    let Some((program_template, arg_templates)) = command.split_first() else {
        return Err("the custom agent command is empty".to_string());
    };

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let task_file = std::env::temp_dir().join(format!(
        "napl-agent-task-{}-{}.txt",
        std::process::id(),
        nanos
    ));
    fs::write(&task_file, task)
        .map_err(|e| format!("could not write the custom agent task file: {e}"))?;

    let task_path = task_file.to_string_lossy().to_string();
    let dir_path = cwd.to_string_lossy().to_string();
    let substitute = |arg: &String| {
        arg.replace("{task}", &task_path)
            .replace("{dir}", &dir_path)
    };
    let program = substitute(program_template);
    let args: Vec<String> = arg_templates.iter().map(substitute).collect();

    let spawned = Command::new(&program)
        .args(&args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    let _ = fs::remove_file(&task_file);

    match spawned {
        Ok(out) => Ok((
            RunOutput {
                output: merge_streams(
                    &String::from_utf8_lossy(&out.stdout),
                    &String::from_utf8_lossy(&out.stderr),
                ),
                code: out.status.code().unwrap_or(1),
            },
            reported_nothing("custom", ""),
        )),
        Err(error) => Err(format!(
            "failed to spawn the custom agent \"{program}\": {error}"
        )),
    }
}

/// Run the `claude` CLI as a one-shot completion and return both the completion
/// text and the usage it reported.
pub fn llm_complete(
    model: &str,
    system: &str,
    user: &str,
) -> Result<(String, UsageRecord), String> {
    let mut command = Command::new("claude");
    command.args([
        "-p",
        "--output-format",
        "json",
        "--model",
        model,
        "--no-session-persistence",
    ]);
    if !system.trim().is_empty() {
        command.args(["--system-prompt", system]);
    }
    complete_with(command, user, model)
}

/// Spawn an already-built `claude` completion command with the three streams
/// piped, feed `user` to its stdin, and apply the completion result rules.
fn complete_with(
    mut command: Command,
    user: &str,
    model: &str,
) -> Result<(String, UsageRecord), String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn the \"claude\" CLI: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(user.as_bytes())
            .map_err(|e| format!("failed to spawn the \"claude\" CLI: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("failed to spawn the \"claude\" CLI: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let code = out.status.code().unwrap_or(1);
    if code != 0 {
        let detail = stderr.trim();
        let detail = if detail.is_empty() {
            "the claude CLI produced no stderr output"
        } else {
            detail
        };
        return Err(format!(
            "the \"claude\" CLI exited with code {code}: {detail}"
        ));
    }
    let (text, usage) = match parse_envelope(&stdout, "claude", model) {
        Some(parsed) => parsed,
        None => (stdout, reported_nothing("claude", model)),
    };
    if text.trim().is_empty() {
        return Err("the \"claude\" CLI returned an empty response".to_string());
    }
    Ok((text, usage))
}

/// A held gen lock: the CLI's single-writer guard.
pub struct GenLock {
    path: PathBuf,
}

impl GenLock {
    /// Remove the lock file if it still exists, ignoring any error.
    pub fn release(&self) {
        if self.path.exists() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Report whether a process with the given id is alive, via `kill -0 {pid}`.
pub fn is_alive(pid: i32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Read the currently held pid: the file's trimmed contents parsed as an `i32`,
/// or `None` when the file is unreadable or unparseable. An existing but empty
/// file means a competing acquirer created it and has not written its pid yet, so
/// give that write a bounded chance to land before calling the lock unheld.
fn read_holder(lock_path: &Path) -> Option<i32> {
    for _ in 0..100 {
        let text = fs::read_to_string(lock_path).ok()?;
        if !text.trim().is_empty() {
            return text.trim().parse::<i32>().ok();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    None
}

/// Acquire the gen lock atomically, with the process id and the liveness check
/// injected so tests are deterministic.
pub fn acquire_gen_lock_with(
    lock_path: &Path,
    pid: i32,
    is_alive: &dyn Fn(i32) -> bool,
) -> Result<GenLock, String> {
    if let Some(parent) = lock_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }

    let steal = |lock: GenLock| -> Result<GenLock, String> {
        fs::write(&lock.path, format!("{pid}\n")).map_err(|e| e.to_string())?;
        Ok(lock)
    };

    let lock = GenLock {
        path: lock_path.to_path_buf(),
    };
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(lock_path)
    {
        Ok(mut file) => {
            file.write_all(format!("{pid}\n").as_bytes())
                .map_err(|e| e.to_string())?;
            Ok(lock)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let holder = read_holder(lock_path);
            match holder {
                Some(other) if other != pid && is_alive(other) => Err(format!(
                    "another napl gen is already running (pid {other}); the lock {} is held. Wait for it to finish or remove the lock if the process is gone.",
                    lock_path.to_string_lossy()
                )),
                _ => steal(lock),
            }
        }
        Err(error) => Err(format!(
            "could not acquire gen lock at {}: {error}",
            lock_path.to_string_lossy()
        )),
    }
}

/// Acquire the gen lock with the real process id and the real liveness probe.
pub fn acquire_gen_lock(lock_path: &Path) -> Result<GenLock, String> {
    let pid = i32::try_from(std::process::id()).unwrap_or(0);
    acquire_gen_lock_with(lock_path, pid, &is_alive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "process-run-test-{label}-{}-{nanos}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn run_command_concatenates_stdout_then_stderr() {
        let dir = temp_dir("run-command");
        let run = run_command(
            "sh",
            &argv(&["-c", "printf OUT; printf ERR >&2; exit 3"]),
            &dir,
        );

        assert_eq!(run.output, "OUTERR");
        assert_eq!(run.code, 3);
    }

    #[test]
    fn run_command_reports_a_spawn_failure_as_a_leading_newline() {
        let dir = temp_dir("run-command-missing");
        let run = run_command("napl-no-such-program", &[], &dir);

        assert!(run.output.starts_with('\n'), "unexpected: {:?}", run.output);
        assert_eq!(run.code, 1);
    }

    #[test]
    fn program_available_reflects_whether_the_program_launches() {
        assert!(program_available("cargo"));
        assert!(!program_available("napl-no-such-program"));
    }

    #[test]
    fn run_custom_rejects_an_empty_command() {
        let dir = temp_dir("custom-empty");

        match run_custom("task", &dir, &[]) {
            Ok(_) => panic!("an empty command must be refused"),
            Err(error) => assert_eq!(error, "the custom agent command is empty"),
        }
    }

    #[test]
    fn run_custom_substitutes_the_task_file_and_the_directory() {
        let dir = temp_dir("custom-subst");

        let (run, usage) =
            run_custom("the task body", &dir, &argv(&["cat", "{task}"])).expect("ran");
        assert_eq!(run.output, "the task body");
        assert_eq!(run.code, 0);
        assert_eq!(usage, reported_nothing("custom", ""));

        let (run, _) = run_custom("ignored", &dir, &argv(&["printf", "%s", "{dir}"])).expect("ran");
        assert_eq!(run.output, dir.to_string_lossy());
    }

    #[test]
    fn run_custom_reports_a_spawn_failure_with_the_program_name() {
        let dir = temp_dir("custom-missing");

        let error = match run_custom("task", &dir, &argv(&["napl-no-such-program"])) {
            Ok(_) => panic!("a missing program must fail to spawn"),
            Err(error) => error,
        };
        assert!(
            error.starts_with("failed to spawn the custom agent \"napl-no-such-program\": "),
            "unexpected message: {error}"
        );
    }

    #[test]
    fn parses_the_coding_agent_result_envelope() {
        let stdout = r#"{
            "result": "the answer",
            "total_cost_usd": 0.0123,
            "duration_ms": 4200,
            "num_turns": 3,
            "unknown_key": {"ignored": true},
            "usage": {
                "input_tokens": 11,
                "output_tokens": 22,
                "cache_creation_input_tokens": 33,
                "cache_read_input_tokens": 44
            },
            "modelUsage": {"claude-opus-5": {"canonicalModel": "claude-opus-5-20260101"}}
        }"#;

        let (text, usage) = parse_envelope(stdout, "claude", "opus").expect("an envelope");
        assert_eq!(text, "the answer");
        assert_eq!(
            usage,
            UsageRecord {
                engine: "claude".to_string(),
                requested_model: "opus".to_string(),
                resolved_model: "claude-opus-5-20260101".to_string(),
                input_tokens: 11,
                output_tokens: 22,
                cache_write_tokens: 33,
                cache_read_tokens: 44,
                cost_usd: Some("0.0123".to_string()),
                duration_ms: 4200,
                num_turns: 3,
            }
        );
    }

    #[test]
    fn a_plain_text_stub_carries_no_envelope() {
        assert!(parse_envelope("just text\n", "claude", "opus").is_none());

        let (text, usage) =
            parse_envelope("{\"modelUsage\": {}}", "claude", "opus").expect("an envelope");
        assert_eq!(text, "");
        assert_eq!(usage, reported_nothing("claude", "opus"));
    }

    #[test]
    fn acquires_a_fresh_lock_and_releases_it() {
        let dir = temp_dir("fresh");
        let path = dir.join("nested").join("gen.lock");

        let lock = acquire_gen_lock_with(&path, 4242, &|_| false).expect("acquired");
        assert_eq!(fs::read_to_string(&path).unwrap(), "4242\n");

        lock.release();
        assert!(!path.exists());
    }

    #[test]
    fn refuses_a_lock_held_by_a_live_other_process() {
        let dir = temp_dir("live");
        let path = dir.join("gen.lock");
        fs::write(&path, "9999\n").unwrap();

        let error = match acquire_gen_lock_with(&path, 4242, &|_| true) {
            Ok(_) => panic!("expected the contended lock to be refused"),
            Err(error) => error,
        };
        assert!(
            error.contains("another napl gen is already running (pid 9999)"),
            "unexpected message: {error}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "9999\n");
    }

    #[test]
    fn steals_a_lock_whose_holder_is_dead() {
        let dir = temp_dir("stale");
        let path = dir.join("gen.lock");
        fs::write(&path, "9999\n").unwrap();

        acquire_gen_lock_with(&path, 4242, &|_| false).expect("stolen");
        assert_eq!(fs::read_to_string(&path).unwrap(), "4242\n");
    }

    #[test]
    fn reacquires_a_lock_held_by_this_same_pid() {
        let dir = temp_dir("same-pid");
        let path = dir.join("gen.lock");
        fs::write(&path, "4242\n").unwrap();

        acquire_gen_lock_with(&path, 4242, &|_| true).expect("reacquired");
        assert_eq!(fs::read_to_string(&path).unwrap(), "4242\n");
    }

    #[test]
    fn only_one_racing_thread_acquires_a_fresh_lock() {
        let dir = temp_dir("race");
        let path = dir.join("gen.lock");

        let outcomes: Vec<Result<GenLock, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|index| {
                    let path = path.clone();
                    scope.spawn(move || acquire_gen_lock_with(&path, 5000 + index, &|_| true))
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("thread"))
                .collect()
        });

        let acquired = outcomes.iter().filter(|outcome| outcome.is_ok()).count();
        assert_eq!(acquired, 1, "exactly one thread must hold the lock");
        for outcome in &outcomes {
            if let Err(error) = outcome {
                assert!(
                    error.contains("another napl gen is already running (pid 5"),
                    "unexpected message: {error}"
                );
            }
        }
        let contents = fs::read_to_string(&path).unwrap();
        assert!(
            contents.trim().parse::<i32>().is_ok(),
            "lock file never holds a partial pid: {contents:?}"
        );
    }

    #[test]
    fn a_broken_child_stdin_pipe_is_an_error() {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 0"]);
        let task = "x".repeat(4 * 1024 * 1024);

        assert!(
            run_piped(command, &task).is_err(),
            "a broken stdin pipe must surface as an error"
        );
    }

    #[test]
    fn a_broken_completion_stdin_pipe_is_an_error() {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 0"]);
        let user = "x".repeat(4 * 1024 * 1024);

        assert!(
            complete_with(command, &user, "a-model").is_err(),
            "a broken stdin pipe on the completion path must surface as an error"
        );
    }
}
