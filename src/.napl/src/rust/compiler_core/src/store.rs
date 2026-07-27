//! The on-disk store under `.dc/`: objects, the HEAD pointer, and locks.
//!
//! Objects are immutable and named by their envelope hash, so writing one twice
//! is a no-op and reading one always verifies. Locks are module-keyed or
//! pointer-keyed; there is no global lock, and a lock is only ever taken around
//! a bounded critical section.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::canon::canonical_bytes;
use crate::error::{error, io_error, OutcomeCode, Result};
use crate::hash::{hash_envelope, is_object_name, parse_envelope, ObjectKind};

/// The store directory name at the workspace root.
pub const STORE_DIR: &str = ".dc";
/// The lock key guarding the HEAD pointer and the install swap.
pub const HEAD_LOCK: &str = "HEAD";

/// A handle to a store rooted at `<workspace>/.dc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    pub workspace: PathBuf,
    pub root: PathBuf,
}

/// Open a store handle without touching the filesystem.
pub fn open_store(workspace: &Path) -> Store {
    Store {
        workspace: workspace.to_path_buf(),
        root: workspace.join(STORE_DIR),
    }
}

/// Open a store, creating its directory skeleton if absent.
pub fn init_store(workspace: &Path) -> Result<Store> {
    let store = open_store(workspace);
    for dir in [
        store.root.clone(),
        store.root.join("objects"),
        store.root.join("locks"),
        store.root.join("staging"),
        store.root.join("trash"),
        store.root.join("notes"),
    ] {
        std::fs::create_dir_all(&dir).map_err(|e| io_error("create store directory", &dir, &e))?;
    }
    Ok(store)
}

fn object_path(store: &Store, hash: &str) -> PathBuf {
    store.root.join("objects").join(&hash[..2]).join(&hash[2..])
}

/// Write an object, returning its name. Writing an existing object is a no-op.
pub fn put_object(store: &Store, kind: ObjectKind, payload: &[u8]) -> Result<String> {
    let hash = hash_envelope(kind, payload);
    let path = object_path(store, &hash);
    if path.exists() {
        return Ok(hash);
    }
    let dir = path.parent().expect("object path has a parent");
    std::fs::create_dir_all(dir).map_err(|e| io_error("create object shard", dir, &e))?;
    let tmp = dir.join(format!("{}.tmp", &hash[2..]));
    let bytes = crate::hash::envelope(kind, payload);
    std::fs::write(&tmp, &bytes).map_err(|e| io_error("write object", &tmp, &e))?;
    std::fs::rename(&tmp, &path).map_err(|e| io_error("publish object", &path, &e))?;
    Ok(hash)
}

/// Canonicalize and write a JSON object.
pub fn put_json(store: &Store, kind: ObjectKind, value: &Value) -> Result<String> {
    put_object(store, kind, &canonical_bytes(value)?)
}

/// True when the object is present.
pub fn has_object(store: &Store, hash: &str) -> bool {
    is_object_name(hash) && object_path(store, hash).exists()
}

/// Read an object, verifying both the envelope frame and the name.
pub fn get_object(store: &Store, hash: &str) -> Result<(ObjectKind, Vec<u8>)> {
    if !is_object_name(hash) {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!("{hash:?} is not an object name"),
        ));
    }
    let path = object_path(store, hash);
    let bytes = std::fs::read(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            error(OutcomeCode::StoreIntegrity, format!("object {hash} is missing"))
        } else {
            io_error("read object", &path, &e)
        }
    })?;
    let (kind, payload) = parse_envelope(&bytes)?;
    if hash_envelope(kind, &payload) != hash {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!("object {hash} does not hash to its name"),
        ));
    }
    Ok((kind, payload))
}

/// Read an object and parse its payload as JSON, checking its kind.
pub fn get_json(store: &Store, hash: &str, expected: ObjectKind) -> Result<Value> {
    let (kind, payload) = get_object(store, hash)?;
    if kind != expected {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!(
                "object {hash} is a {} but a {} was expected",
                crate::hash::kind_token(kind),
                crate::hash::kind_token(expected)
            ),
        ));
    }
    serde_json::from_slice(&payload).map_err(|e| {
        error(OutcomeCode::StoreIntegrity, format!("object {hash} is not JSON: {e}"))
    })
}

/// Read the current HEAD snapshot pointer, if the store has one.
pub fn read_head(store: &Store) -> Result<Option<String>> {
    let path = store.root.join("HEAD");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else if is_object_name(trimmed) {
                Ok(Some(trimmed.to_string()))
            } else {
                Err(error(
                    OutcomeCode::StoreIntegrity,
                    format!("HEAD does not contain an object name: {trimmed:?}"),
                ))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_error("read HEAD", &path, &e)),
    }
}

/// Overwrite HEAD. Callers must hold the pointer lock.
pub fn write_head(store: &Store, snapshot: &str) -> Result<()> {
    let path = store.root.join("HEAD");
    let tmp = store.root.join("HEAD.next");
    std::fs::write(&tmp, format!("{snapshot}\n")).map_err(|e| io_error("stage HEAD", &tmp, &e))?;
    std::fs::rename(&tmp, &path).map_err(|e| io_error("swap HEAD", &path, &e))
}

/// A held lock. Dropping it releases the lock.
#[derive(Debug)]
pub struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn lock_path(store: &Store, name: &str) -> PathBuf {
    store.root.join("locks").join(format!("{name}.lock"))
}

/// Try to take a lock. Returns `None` when another holder has it.
///
/// The holder token is a content identity, never a pid or a timestamp, so a lock
/// file says which operation holds it and nothing about the machine.
pub fn acquire_lock(store: &Store, name: &str, holder: &str) -> Result<Option<LockGuard>> {
    let path = lock_path(store, name);
    let dir = path.parent().expect("lock path has a parent");
    std::fs::create_dir_all(dir).map_err(|e| io_error("create lock directory", dir, &e))?;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            file.write_all(format!("{holder}\n").as_bytes())
                .map_err(|e| io_error("write lock holder", &path, &e))?;
            Ok(Some(LockGuard { path }))
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(io_error("acquire lock", &path, &e)),
    }
}

/// Read the holder token recorded in a lock, if the lock is held.
pub fn lock_holder(store: &Store, name: &str) -> Result<Option<String>> {
    let path = lock_path(store, name);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text.trim().to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_error("read lock", &path, &e)),
    }
}

/// Steal a lock from a dead holder by renaming it aside.
///
/// The steal only succeeds when the caller names the exact holder token it
/// observed, so a live holder is never displaced by a stale observation.
pub fn steal_lock(store: &Store, name: &str, expected_holder: &str) -> Result<bool> {
    let path = lock_path(store, name);
    let Some(holder) = lock_holder(store, name)? else {
        return Ok(false);
    };
    if holder != expected_holder {
        return Ok(false);
    }
    let aside = store
        .root
        .join("locks")
        .join(format!("{name}.lock.aside-{expected_holder}"));
    std::fs::rename(&path, &aside).map_err(|e| io_error("rename lock aside", &path, &e))?;
    Ok(true)
}
