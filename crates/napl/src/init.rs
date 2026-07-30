use std::path::Path;

use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::cli::{CliResult, CommandSpec, FlagSpec, WORKSPACE_FLAG};
use crate::disk;
use crate::error::Result;
use crate::source::{MINIMAL_PROMPT, SOURCE_EXTENSION};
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
            example: "napl init",
            summary: "bootstrap a workspace in this directory, creating the records skeleton",
            usage: "napl init",
            flags: &[],
            passthrough: false,
            run: run_init,
        },
        CommandSpec {
            name: "watch",
            example: "napl watch",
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
/// configure, and a prompt written beside `.napl` is already inside placement. The
/// payload also teaches the first mile through its `nextSteps` field, so the
/// grammar arrives with the workspace instead of being discovered one validation
/// error at a time.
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
            "nextSteps": next_steps(),
            "outcome": "initialized",
            "workspaceRoot": display_path(&dir),
        })),
        exit_code: 0,
    })
}

/// The first mile, carried in the success payload so a cold user never reverse
/// engineers the grammar one validation error at a time.
///
/// Three facts, and nothing a reader has to infer: a complete minimal prompt,
/// which is the reader's own [`MINIMAL_PROMPT`] and therefore passes `napl check`
/// by construction rather than by resemblance; how discovery finds a prompt,
/// which is the `.napl` extension and not a registry or a configuration file; and
/// the exact commands from writing that prompt through `add` and `commit`.
///
/// The sequence ends with one forward pointer rather than a command: reachability
/// analysis needs a `roots` declaration before it can judge anything, and naming
/// that here makes lint's later refusal a reminder instead of a first encounter.
fn next_steps() -> Value {
    json!({
        "discovery": format!(
            "discovery walks the workspace for files whose extension is {:?}, so a prompt is found by its name and nothing registers it",
            SOURCE_EXTENSION
        ),
        "minimalPrompt": MINIMAL_PROMPT,
        "promptExtension": format!(".{SOURCE_EXTENSION}"),
        "sequence": [
            {
                "command": "napl write example.napl < the-prompt-above",
                "step": "write the prompt beside .napl, named with the .napl extension",
            },
            {
                "command": "napl check example.napl",
                "step": "confirm the prompt parses under the same reader add uses",
            },
            {
                "command": "napl status --module example",
                "step": "read the module's plan: owned globs, placement root, receipt requirements",
            },
            {
                "command": "napl add --module example",
                "step": "stage the generated code as the module's output; a first add needs no attribution map",
            },
            {
                "command": "napl commit",
                "step": "install what add staged, through the one guarded transaction",
            },
            {
                "command": "napl lint rust",
                "forward": true,
                "step": "later: lint needs a `roots` declaration in a prompt's frontmatter before it can judge reachability, and refuses without one",
            },
        ],
    })
}

/// The workspace root as the payload names it: the directory itself, with
/// separators normalized so the bytes are stable across platforms.
fn display_path(dir: &Path) -> String {
    dir.to_string_lossy().replace('\\', "/")
}
