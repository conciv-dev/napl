use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use serde_json::Value;

use crate::canonical::quote_string;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidecarState {
    pub log: String,
    pub pid: i32,
    pub port: u16,
    pub upstream: String,
}

#[derive(Debug)]
pub enum Claim {
    Won,
    Lost(SidecarState),
    Failed(String),
}

pub fn napl_dir(root: &Path) -> PathBuf {
    root.join(".napl")
}

pub fn state_path(root: &Path) -> PathBuf {
    napl_dir(root).join("usage-proxy.state")
}

pub fn log_path(root: &Path) -> PathBuf {
    napl_dir(root).join("usage-proxy.jsonl")
}

pub fn encode_state(state: &SidecarState) -> String {
    format!(
        "{{\"log\":{},\"pid\":{},\"port\":{},\"upstream\":{}}}\n",
        quote_string(&state.log),
        state.pid,
        state.port,
        quote_string(&state.upstream)
    )
}

pub fn decode_state(text: &str) -> Option<SidecarState> {
    let value: Value = serde_json::from_str(text).ok()?;
    Some(SidecarState {
        log: value.get("log")?.as_str()?.to_string(),
        pid: i32::try_from(value.get("pid")?.as_i64()?).ok()?,
        port: u16::try_from(value.get("port")?.as_u64()?).ok()?,
        upstream: value.get("upstream")?.as_str()?.to_string(),
    })
}

pub fn read_state(root: &Path) -> Option<SidecarState> {
    let text = fs::read_to_string(state_path(root)).ok()?;
    decode_state(&text)
}

pub fn live_state(root: &Path) -> Option<SidecarState> {
    let state = read_state(root)?;
    if process_alive(state.pid) {
        Some(state)
    } else {
        None
    }
}

pub fn process_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    let outcome = unsafe { libc::kill(pid, 0) };
    if outcome == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

pub fn terminate(pid: i32) {
    if pid > 0 {
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
    }
}

pub fn clear_state(root: &Path) {
    let _ = fs::remove_file(state_path(root));
}

pub fn claim_state(root: &Path, state: &SidecarState) -> Claim {
    let path = state_path(root);
    let staged = napl_dir(root).join(format!(
        "usage-proxy.state.{}.{}.claim",
        std::process::id(),
        state.port
    ));
    if let Err(err) = write_whole(&staged, encode_state(state).as_bytes()) {
        return Claim::Failed(format!("could not write the sidecar state file: {err}"));
    }
    for _ in 0..128 {
        match fs::hard_link(&staged, &path) {
            Ok(()) => {
                let _ = fs::remove_file(&staged);
                return Claim::Won;
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => match read_state(root) {
                Some(existing) if process_alive(existing.pid) => {
                    let _ = fs::remove_file(&staged);
                    return Claim::Lost(existing);
                }
                _ => {
                    let _ = fs::remove_file(&path);
                    sleep(Duration::from_millis(5));
                }
            },
            Err(err) => {
                let _ = fs::remove_file(&staged);
                return Claim::Failed(format!("could not claim the sidecar state file: {err}"));
            }
        }
    }
    let _ = fs::remove_file(&staged);
    Claim::Failed("could not claim the sidecar state file".to_string())
}

pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

pub fn place_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let staged = match path.file_name().and_then(|name| name.to_str()) {
        Some(name) => path.with_file_name(format!("{name}.{}.tmp", std::process::id())),
        None => return Err(std::io::Error::new(ErrorKind::InvalidInput, "unnamed path")),
    };
    write_whole(&staged, bytes)?;
    fs::rename(&staged, path)
}

pub fn workspace_root(start: &Path) -> Option<PathBuf> {
    let mut current = Some(start);
    while let Some(dir) = current {
        if dir.join(".napl").is_dir() {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}
