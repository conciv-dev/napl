//! The store shell: the compiler's read seam and write path, over real bytes.
//!
//! Every syscall in this file is one `napl-store` already knows how to make.
//! Publication, the HEAD compare-and-set, module-keyed locks with dead-holder
//! steal, and commit markers are the store's; this module only points them at a
//! store root and translates their failures into the compiler's outcome
//! vocabulary.
//!
//! This is also where the object backend is chosen, by observation and never by
//! configuration: a workspace whose root sits inside a git repository whose
//! `refs/heads/napl-store` exists reads and writes its objects through the git
//! provider, and every other workspace uses the tracked-file layout. Nothing
//! else moves. HEAD, staging, locks, markers, installed stamps, and attribution
//! keep the disk paths they have always had, because every one of them is
//! branch-local state one shared ref could never speak for.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::error::{error, CompilerError, OutcomeCode, Result};
use crate::store_view::ObjectSource;
use napl_store::git_store::{self, GitProvider, GitStoreError};
use napl_store::store_hash::ObjectKind;
use napl_store::store_io::{self, LockGuard, PackFinding, RepackOutcome, StoreIoError};
use napl_store::store_txn_core::CommitMarker;

/// The store directory, relative to the workspace root.
pub const STORE_DIR: &str = ".napl/store";

/// The lock guarding the pointer swap and the install.
///
/// Deliberately not `HEAD`: the store's own compare-and-set takes `HEAD` for the
/// duration of its read-compare-write, and holding it here would deadlock
/// against that.
pub const POINTER_LOCK: &str = "pointer";

/// A store rooted under one workspace.
///
/// The backend is a cache, resolved once on first object access and never part
/// of the store's identity: two stores over the same workspace are the same
/// store whether or not either has looked at the repository yet.
#[derive(Default)]
pub struct Store {
    pub workspace: PathBuf,
    pub root: PathBuf,
    backend: OnceCell<Option<GitProvider>>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("workspace", &self.workspace)
            .field("root", &self.root)
            .finish()
    }
}

impl Clone for Store {
    fn clone(&self) -> Store {
        open(&self.workspace)
    }
}

impl PartialEq for Store {
    fn eq(&self, other: &Store) -> bool {
        self.workspace == other.workspace && self.root == other.root
    }
}

impl Eq for Store {}

/// Point at a store without touching the filesystem.
pub fn open(workspace: &Path) -> Store {
    Store {
        workspace: workspace.to_path_buf(),
        root: workspace.join(STORE_DIR),
        backend: OnceCell::new(),
    }
}

/// The git provider this store reads and writes objects through, or `None` when
/// the tracked-file layout is the backend.
///
/// The question is asked of the filesystem exactly once per store and answered
/// by two observations: is the workspace root inside a git repository, and does
/// that repository carry the `napl-store` branch. No flag, key, or environment
/// variable is consulted, and a repository that has never migrated selects the
/// disk provider exactly as a gitless workspace does.
fn backend(store: &Store) -> Option<&GitProvider> {
    store
        .backend
        .get_or_init(|| {
            let repository = git_store::selected_repository(&store.workspace)?;
            GitProvider::open(&repository, &store.root).ok()
        })
        .as_ref()
}

/// Whether this store keeps its objects in git rather than in tracked files.
pub fn is_git_backed(store: &Store) -> bool {
    backend(store).is_some()
}

/// Point at a store, creating its directory skeleton.
pub fn init(workspace: &Path) -> Result<Store> {
    let store = open(workspace);
    for dir in ["objects", "locks", "markers", "attempts", "tmp", "notes"] {
        let path = store.root.join(dir);
        std::fs::create_dir_all(&path).map_err(|e| io(&path, &e))?;
    }
    Ok(store)
}

impl ObjectSource for Store {
    fn envelope(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match backend(self) {
            Some(git) => git.read_object(name).map_err(git_error),
            None => store_io::read_object(&self.root, name).map_err(store_error),
        }
    }

    /// napl HEAD, always the tracked file.
    ///
    /// The store branch never answers this: two code branches legitimately hold
    /// two different snapshots, and git worktrees sharing one repository share
    /// one `napl-store` ref, so the ref anchors the object universe and the
    /// tracked file says which snapshot this checkout is on.
    fn head(&self) -> Result<Option<String>> {
        store_io::read_head(&self.root).map_err(store_error)
    }

    /// Every name the store holds. Under the git backend that is every object
    /// the branch tip's tree carries plus everything published and still
    /// pending; under the tracked layout it is the loose files plus the packs.
    /// A packed object is present exactly as a loose one is, and an object held
    /// both ways is counted once.
    fn names(&self) -> Result<Vec<String>> {
        if let Some(git) = backend(self) {
            return Ok(git.object_names().map_err(git_error)?.into_iter().collect());
        }
        let mut names = store_io::loose_object_names(&self.root).map_err(store_error)?;
        names.extend(store_io::packed_object_names(&self.root).map_err(store_error)?);
        Ok(names.into_iter().collect())
    }
}

/// How many loose object files the store holds, the count the automatic repack
/// threshold is read against.
///
/// A git-backed store has none: the packfile layout is the tracked layout's own
/// mitigation, and git already packs itself.
pub fn loose_object_count(store: &Store) -> Result<usize> {
    if is_git_backed(store) {
        return Ok(0);
    }
    store_io::loose_object_count(&store.root).map_err(store_error)
}

/// Pack the reachable closure into one pack, deleting the loose files it packed
/// and every older pack once the new one is durable.
pub fn repack(store: &Store, reachable: &BTreeSet<String>, owner: &str) -> Result<RepackOutcome> {
    if is_git_backed(store) {
        return Ok(nothing_to_pack());
    }
    store_io::repack(&store.root, reachable, owner).map_err(store_error)
}

/// The pack a repack over `reachable` would write, without touching the store.
pub fn plan_repack(store: &Store, reachable: &BTreeSet<String>) -> Result<RepackOutcome> {
    if is_git_backed(store) {
        return Ok(nothing_to_pack());
    }
    store_io::plan_repack(&store.root, reachable).map_err(store_error)
}

/// The repack report of a store that has no tracked object files to pack.
fn nothing_to_pack() -> RepackOutcome {
    RepackOutcome {
        pack: None,
        objects_packed: 0,
        files_removed: 0,
    }
}

/// Every pack finding the store's packs carry.
pub fn verify_packs(store: &Store) -> Result<Vec<PackFinding>> {
    if is_git_backed(store) {
        return Ok(Vec::new());
    }
    store_io::verify_packs(&store.root).map_err(store_error)
}

/// Publish one object; publishing an existing object is an idempotent no-op and
/// a byte mismatch under an existing name is a loud store-integrity failure.
///
/// Under the git backend the object becomes a blob the instant it is published
/// and is recorded pending until the next transaction folds it into a tree, so
/// it is readable immediately, exactly as a loose file is.
pub fn publish(store: &Store, kind: ObjectKind, payload: &[u8], owner: &str) -> Result<String> {
    match backend(store) {
        Some(git) => git.publish_object(kind, payload).map_err(git_error),
        None => store_io::publish_object(&store.root, kind, payload, owner).map_err(store_error),
    }
}

/// Move HEAD forward only from the value the caller observed.
///
/// The compare-and-swap is the tracked file's, under either backend and with the
/// same decision table behind it. Once it has won, a git-backed store closes its
/// object transaction: the pending blobs fold into a fanout tree and one commit
/// whose `Napl-Snapshot` trailer records the snapshot that just landed, as
/// provenance. A ref race there is a retry the provider resolves by unioning
/// over the new tip, never a verdict about this HEAD.
pub fn compare_and_set_head(store: &Store, expected: Option<&str>, next: &str) -> Result<()> {
    store_io::compare_and_set_head(&store.root, expected, next).map_err(store_error)?;
    if let Some(git) = backend(store) {
        git.commit_transaction(next, crate::version::CONTRACT_VERSION)
            .map_err(git_error)?;
    }
    Ok(())
}

/// Take a lock, mapping a live holder to `lock-contended`.
///
/// The liveness probe always answers "alive" and the host is the empty string:
/// neither a pid table nor a hostname may decide a semantic outcome, so a held
/// lock is simply contended and the caller retries.
pub fn take_lock(store: &Store, name: &str) -> Result<LockGuard> {
    store_io::acquire_lock(&store.root, name, "", &|_| true).map_err(|e| match &e {
        StoreIoError::Io(detail) if detail.starts_with("lock held:") => error(
            OutcomeCode::LockContended,
            format!("lock {name:?} is held by another operation"),
        ),
        _ => store_error(e),
    })
}

/// Release a held lock.
pub fn release_lock(guard: LockGuard) -> Result<()> {
    store_io::release_lock(guard).map_err(store_error)
}

/// Write the commit marker that makes the pointer swap recoverable.
pub fn write_marker(store: &Store, marker: &CommitMarker) -> Result<()> {
    store_io::write_commit_marker(&store.root, marker).map_err(store_error)
}

/// Read a commit marker back.
pub fn read_marker(store: &Store, snapshot: &str) -> Result<Option<CommitMarker>> {
    store_io::read_commit_marker(&store.root, snapshot).map_err(store_error)
}

/// Drop a commit marker whose work is durably applied.
pub fn delete_marker(store: &Store, snapshot: &str) -> Result<()> {
    store_io::delete_commit_marker(&store.root, snapshot).map_err(store_error)
}

/// Every commit marker the store holds, in ascending snapshot order.
pub fn marker_snapshots(store: &Store) -> Result<Vec<String>> {
    let dir = store.root.join("markers");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(&dir, &e)),
    };
    let mut out: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io(&dir, &e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".json") {
            out.push(stem.to_string());
        }
    }
    out.sort();
    Ok(out)
}

/// Delete one object, used only by a sweep that already proved it unreachable.
///
/// A git-backed store deletes nothing: every historical tree stays reachable
/// from the commit chain, so the store is append-only by construction and a
/// sweep has nothing to do but report.
pub fn remove_object(store: &Store, name: &str) -> Result<()> {
    if is_git_backed(store) {
        return Ok(());
    }
    let path = object_path(&store.root, name);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(&path, &e)),
    }
}

fn object_path(root: &Path, name: &str) -> PathBuf {
    if name.len() < 3 {
        return root.join("objects").join(name);
    }
    root.join("objects").join(&name[..2]).join(&name[2..])
}

/// Wrap a filesystem failure as an `io-error` outcome, naming the path.
pub fn io(path: &Path, err: &std::io::Error) -> CompilerError {
    error(
        OutcomeCode::IoError,
        format!("{}: {err}", path.display()),
    )
}

/// Wrap a git-provider failure in the same outcome vocabulary the tracked-file
/// store's failures already speak, so the backend never shows through.
pub(crate) fn git_error(err: GitStoreError) -> CompilerError {
    match err {
        GitStoreError::Io(detail) => error(OutcomeCode::IoError, detail),
        GitStoreError::Integrity(name) => error(
            OutcomeCode::StoreIntegrity,
            format!("object {name} failed its integrity check"),
        ),
        GitStoreError::RefContention { attempts } => error(
            OutcomeCode::LockContended,
            format!("the store branch kept moving under {attempts} retries"),
        ),
        GitStoreError::Git(detail) => error(OutcomeCode::IoError, detail),
    }
}

fn store_error(err: StoreIoError) -> CompilerError {
    match err {
        StoreIoError::Io(detail) => error(OutcomeCode::IoError, detail),
        StoreIoError::Integrity(name) => error(
            OutcomeCode::StoreIntegrity,
            format!("object {name} failed its integrity check"),
        ),
        StoreIoError::HeadConflict { expected, found } => error(
            OutcomeCode::LockContended,
            format!(
                "head moved under the pointer lock: expected {}, found {}",
                expected.as_deref().unwrap_or("none"),
                found.as_deref().unwrap_or("none")
            ),
        ),
        StoreIoError::Corrupt(key) => error(
            OutcomeCode::StoreIntegrity,
            format!("corrupt store marker {key}"),
        ),
    }
}
