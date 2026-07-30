use std::env;
use std::fs;
use std::os::unix::process::CommandExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::args::{command_after_separator, flag_value, has_switch};
use crate::proxy::SESSION_HEADER;
use crate::session::new_session_id;
use crate::state::{
    claim_state, clear_state, live_state, log_path, napl_dir, process_alive, read_state, terminate,
    workspace_root, Claim, SidecarState,
};
use crate::upstream::DEFAULT_UPSTREAM;

const BASE_URL_VARIABLE: &str = "ANTHROPIC_BASE_URL";
const CUSTOM_HEADERS_VARIABLE: &str = "ANTHROPIC_CUSTOM_HEADERS";
const SESSION_VARIABLE: &str = "NAPL_SESSION";
const START_TIMEOUT: Duration = Duration::from_secs(20);

pub fn run(cwd: &Path, args: &[String]) -> i32 {
    let Some(root) = workspace_root(cwd) else {
        eprintln!("napl agent: no workspace here; run inside a directory holding .napl");
        return 2;
    };
    if has_switch(args, "--stop") {
        return stop(&root);
    }
    let Some(command) = command_after_separator(args) else {
        eprintln!("napl agent: usage: napl agent [--upstream <url>] -- <command> [args]");
        return 2;
    };
    let upstream = flag_value(args, "--upstream").unwrap_or_else(|| DEFAULT_UPSTREAM.to_string());
    let state = match ensure_sidecar(&root, &upstream) {
        Ok(state) => state,
        Err(reason) => {
            eprintln!("napl agent: {reason}");
            return 1;
        }
    };
    execute(&command, state.port)
}

fn stop(root: &Path) -> i32 {
    if let Some(state) = read_state(root) {
        terminate(state.pid);
        let deadline = Instant::now() + Duration::from_secs(5);
        while process_alive(state.pid) && Instant::now() < deadline {
            sleep(Duration::from_millis(10));
        }
    }
    clear_state(root);
    0
}

fn execute(command: &[String], port: u16) -> i32 {
    let session = new_session_id();
    let mut child = Command::new(&command[0]);
    child.args(&command[1..]);
    child.env(SESSION_VARIABLE, &session);
    match env::var_os(BASE_URL_VARIABLE) {
        Some(value) if !value.is_empty() => eprintln!(
            "napl agent: {BASE_URL_VARIABLE} is already set, leaving it alone and routing nothing through the usage proxy"
        ),
        _ => {
            child.env(BASE_URL_VARIABLE, format!("http://127.0.0.1:{port}"));
        }
    }
    match env::var_os(CUSTOM_HEADERS_VARIABLE) {
        Some(value) if !value.is_empty() => eprintln!(
            "napl agent: {CUSTOM_HEADERS_VARIABLE} is already set, leaving it alone; calls from this run log their session as unavailable"
        ),
        _ => {
            child.env(
                CUSTOM_HEADERS_VARIABLE,
                format!("{SESSION_HEADER}: {session}"),
            );
        }
    }
    child.stdin(Stdio::inherit());
    child.stdout(Stdio::inherit());
    child.stderr(Stdio::inherit());
    let mut running = match child.spawn() {
        Ok(running) => running,
        Err(err) => {
            eprintln!("napl agent: cannot run {}: {err}", command[0]);
            return 127;
        }
    };
    match running.wait() {
        Ok(status) => match status.code() {
            Some(code) => code,
            None => status.signal().map(|signal| 128 + signal).unwrap_or(1),
        },
        Err(err) => {
            eprintln!("napl agent: lost the command: {err}");
            1
        }
    }
}

fn ensure_sidecar(root: &Path, upstream: &str) -> Result<SidecarState, String> {
    if let Some(state) = live_state(root) {
        return Ok(state);
    }
    let log = log_path(root);
    let exe = env::current_exe().map_err(|err| format!("cannot find the sidecar binary: {err}"))?;
    let announce = announce_path(root);
    let mut spawned = spawn_sidecar(&exe, &log, upstream, &announce)?;
    let port = match await_announcement(&announce, &mut spawned) {
        Ok(port) => port,
        Err(reason) => {
            let _ = spawned.kill();
            let _ = spawned.wait();
            let _ = fs::remove_file(&announce);
            return Err(reason);
        }
    };
    let _ = fs::remove_file(&announce);
    let claimed = SidecarState {
        log: log.display().to_string(),
        pid: spawned.id() as i32,
        port,
        upstream: upstream.to_string(),
    };
    match claim_state(root, &claimed) {
        Claim::Won => Ok(claimed),
        Claim::Lost(winner) => {
            terminate(claimed.pid);
            let _ = spawned.wait();
            Ok(winner)
        }
        Claim::Failed(reason) => {
            terminate(claimed.pid);
            let _ = spawned.wait();
            Err(reason)
        }
    }
}

fn announce_path(root: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    napl_dir(root).join(format!(
        "usage-proxy.announce.{}.{nanos}",
        std::process::id()
    ))
}

fn spawn_sidecar(
    exe: &Path,
    log: &Path,
    upstream: &str,
    announce: &Path,
) -> Result<std::process::Child, String> {
    let mut sidecar = Command::new(exe);
    sidecar
        .arg("serve")
        .arg("--port")
        .arg("0")
        .arg("--log")
        .arg(log)
        .arg("--upstream")
        .arg(upstream)
        .arg("--announce")
        .arg(announce)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    unsafe {
        sidecar.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    sidecar
        .spawn()
        .map_err(|err| format!("cannot start the usage sidecar: {err}"))
}

fn await_announcement(announce: &Path, spawned: &mut std::process::Child) -> Result<u16, String> {
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(port) = read_announcement(announce) {
            return Ok(port);
        }
        if let Ok(Some(status)) = spawned.try_wait() {
            return Err(format!(
                "the usage sidecar exited before it was ready: {status}"
            ));
        }
        sleep(Duration::from_millis(10));
    }
    Err("the usage sidecar did not report a port".to_string())
}

fn read_announcement(announce: &Path) -> Option<u16> {
    let text = fs::read_to_string(announce).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    u16::try_from(value.get("port")?.as_u64()?).ok()
}
