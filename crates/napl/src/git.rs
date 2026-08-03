//! What the toolchain observes about the git repository a workspace sits in.
//!
//! Two questions only, and both are answered by reading files: is this workspace
//! inside a git repository, and does that repository still carry the legacy
//! `refs/heads/napl-store`. No git library is linked and no git process is run,
//! because the store is ordinary tracked files now and nothing here needs to
//! understand a pack, an index, or a revision.

use std::path::{Path, PathBuf};

use crate::error::{error, CompilerError, OutcomeCode, Result};

/// The ref a workspace migrated to the side-ref layout left behind.
pub const LEGACY_STORE_REF: &str = "refs/heads/napl-store";

/// The nearest ancestor of `start`, itself included, that carries a `.git`
/// entry: a directory in an ordinary checkout, a file in a linked worktree.
pub fn enclosing_repository(start: &Path) -> Option<PathBuf> {
    let mut here = Some(start);
    while let Some(directory) = here {
        if directory.join(".git").exists() {
            return Some(directory.to_path_buf());
        }
        here = directory.parent();
    }
    None
}

/// The directory a repository keeps its refs in, following the two indirections
/// git writes as plain text.
///
/// A linked worktree's `.git` is a file holding `gitdir: <path>`, and that
/// directory holds a `commondir` file naming the repository every worktree
/// shares. Refs live in the common directory, so a worktree and its parent
/// checkout answer the legacy question identically, which is the only reason
/// this walks the indirections at all.
pub fn common_git_dir(start: &Path) -> Option<PathBuf> {
    let repository = enclosing_repository(start)?;
    let entry = repository.join(".git");
    let git_dir = if entry.is_dir() {
        entry
    } else {
        let text = std::fs::read_to_string(&entry).ok()?;
        let target = text.strip_prefix("gitdir:")?.trim();
        resolve(&repository, Path::new(target))
    };
    match std::fs::read_to_string(git_dir.join("commondir")) {
        Ok(text) => Some(resolve(&git_dir, Path::new(text.trim()))),
        Err(_) => Some(git_dir),
    }
}

/// A path git wrote, made absolute against the directory it was written in.
fn resolve(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// Whether the repository enclosing this workspace still carries the legacy
/// store ref, loose or packed.
///
/// Both spellings are read as text: `refs/heads/napl-store` as a file under the
/// common directory, and a `packed-refs` line whose ref name is exactly that.
/// A workspace outside a git repository has no legacy ref to carry.
pub fn has_legacy_store_ref(workspace: &Path) -> bool {
    let Some(common) = common_git_dir(workspace) else {
        return false;
    };
    if common.join(LEGACY_STORE_REF).exists() {
        return true;
    }
    let Ok(packed) = std::fs::read_to_string(common.join("packed-refs")) else {
        return false;
    };
    packed
        .lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with('^'))
        .filter_map(|line| line.split_once(' '))
        .any(|(_, name)| name.trim() == LEGACY_STORE_REF)
}

/// Refuse a workspace whose repository still carries the legacy store ref, and
/// hand back the road out of it.
///
/// The refusal writes nothing. The recipe is three ordinary git steps the reader
/// performs themselves, because materializing a tree, committing it, and
/// deleting a ref are the user's operations on the user's repository and never
/// the toolchain's.
pub fn guard_legacy_store_ref(workspace: &Path) -> Result<()> {
    if !has_legacy_store_ref(workspace) {
        return Ok(());
    }
    Err(legacy_store_ref_refusal())
}

/// The refusal a legacy clone gets, naming every step of the road back.
pub fn legacy_store_ref_refusal() -> CompilerError {
    error(
        OutcomeCode::MappingIntegrity,
        format!(
            "this repository still carries {LEGACY_STORE_REF}, the retired side-ref store, and the store's one home is now the working tree: {}",
            LEGACY_STORE_REF_RECIPE
        ),
    )
}

/// The road back from the side-ref layout, in the order the reader runs it.
pub const LEGACY_STORE_REF_RECIPE: &str = "check out the store branch's tree into .napl/store/objects/, commit it on the code branch, and delete the ref locally and on every remote";

/// The exact commands the recipe names, for a payload that wants to print them.
pub const LEGACY_STORE_REF_COMMANDS: &[&str] = &[
    "git archive refs/heads/napl-store | tar -x -C .napl/store/objects",
    "git add .napl/store/objects && git commit -m 'the store comes home'",
    "git branch -D napl-store && git push origin --delete napl-store",
];
