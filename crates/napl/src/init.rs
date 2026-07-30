use std::path::Path;

use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::cli::{CliResult, CommandSpec, FlagSpec, WORKSPACE_FLAG};
use crate::disk;
use crate::error::Result;
use crate::workspace::find_workspace_root;

const WATCH_FLAGS: &[FlagSpec] = &[WORKSPACE_FLAG];

/// The command table the `commands` module contributes to the derived registry:
/// `init` and `watch`. The query surface that used to live here belongs to the
/// `query` module now.
///
/// `init` declares an empty flag table. Like `git init`, the directory it runs
/// in is the whole story: there is nothing to configure, so anything beyond the
/// shared help flag is a usage error the dispatch loop refuses before `init`
/// runs.
pub fn commands() -> &'static [CommandSpec] {
    &[
        CommandSpec {
            name: "init",
            summary: "bootstrap a workspace in this directory, creating the records skeleton",
            usage: "napl init",
            flags: &[],
            passthrough: false,
            run: run_init,
        },
        CommandSpec {
            name: "watch",
            summary: "re-derive the compile output whenever a prompt's content changes",
            usage: "napl watch [--workspace <path>]",
            flags: WATCH_FLAGS,
            passthrough: false,
            run: crate::watch::run_watch,
        },
    ]
}

/// `napl init`: bootstrap a workspace by creating the records directory with an
/// empty store skeleton, unless an ancestor workspace already exists.
///
/// Inside an existing workspace it changes nothing and reports
/// `already_initialized`; it never nests a workspace under another and never
/// touches an existing store's bytes. A fresh store has no head and no objects,
/// exactly the state a first `napl compile` expects.
///
/// Like `git init`, the directory it runs in is the whole story: the success
/// payload names that directory as the workspace root, there is nothing to
/// configure, and a prompt written beside `.napl` is already inside placement.
pub(crate) fn run_init(cwd: &Path, _args: &[String]) -> Result<CliResult> {
    let dir = cwd.to_path_buf();
    if let Some(existing) = find_workspace_root(&dir) {
        return Ok(CliResult {
            stdout: canonical_bytes(&json!({
                "changed": Vec::<String>::new(),
                "contractVersion": crate::version::CONTRACT_VERSION,
                "outcome": "already_initialized",
                "workspaceRoot": display_path(&existing),
            })),
            exit_code: 0,
        });
    }
    disk::init(&dir)?;
    Ok(CliResult {
        stdout: canonical_bytes(&json!({
            "contractVersion": crate::version::CONTRACT_VERSION,
            "created": [".napl/store"],
            "head": Value::Null,
            "outcome": "initialized",
            "workspaceRoot": display_path(&dir),
        })),
        exit_code: 0,
    })
}

/// The workspace root as the payload names it: the directory itself, with
/// separators normalized so the bytes are stable across platforms.
fn display_path(dir: &Path) -> String {
    dir.to_string_lossy().replace('\\', "/")
}
