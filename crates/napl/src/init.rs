use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::cli::{flag, CliResult, CommandSpec};
use crate::disk;
use crate::error::Result;
use crate::workspace::find_workspace_root;

/// The command table the `commands` module contributes to the derived registry:
/// `init` and `watch`. The query surface that used to live here belongs to the
/// `query` module now.
pub fn commands() -> &'static [CommandSpec] {
    &[
        CommandSpec {
            name: "init",
            run: run_init,
        },
        CommandSpec {
            name: "watch",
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
pub(crate) fn run_init(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let dir = match flag(args, "--workspace")? {
        Some(explicit) => PathBuf::from(explicit),
        None => cwd.to_path_buf(),
    };
    if find_workspace_root(&dir).is_some() {
        return Ok(CliResult {
            stdout: canonical_bytes(&json!({
                "changed": Vec::<String>::new(),
                "contractVersion": crate::version::CONTRACT_VERSION,
                "outcome": "already_initialized",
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
        })),
        exit_code: 0,
    })
}
