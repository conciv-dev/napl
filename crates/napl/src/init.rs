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
    // The records skeleton is what init created; the scaffold is reported under
    // its own key because those files are the user's, not records, and the
    // pinned contract for `created` names the store alone.
    let scaffold = scaffold_agent_glue(&dir)?;
    let mut payload = json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "created": [".napl/store"],
        "head": Value::Null,
        "nextSteps": next_steps(),
        "outcome": "initialized",
        "scaffold": scaffold,
        "workspaceRoot": display_path(&dir),
    });
    // Outside a git repository the store branch does not exist as a concept, so
    // none of this appears: not in the payload, not on disk.
    if let Some(travel) = scaffold_store_travel(&dir)? {
        payload["storeBranch"] = travel;
    }
    Ok(CliResult {
        stdout: canonical_bytes(&payload),
        exit_code: 0,
    })
}

/// The store's travel glue, scaffolded under the same never-clobber law the
/// agent glue obeys.
///
/// A pre-push hook is written only when no pre-push hook exists; an existing one
/// is left exactly as it is and the payload prints the one line its owner may
/// add by hand. The hook pushes `napl-store` before the user's own push
/// proceeds, and the ordering carries the safety: code can never land without
/// its records, while a store push landing without its code is harmless surplus
/// nothing references yet.
///
/// The payload also teaches the two protection rules the branch needs on the
/// remote, no delete and no force push, because rewriting that branch is the
/// only measured way to lose store objects.
fn scaffold_store_travel(dir: &Path) -> Result<Option<Value>> {
    let Some(hooks) = napl_store::git_store::hooks_directory(dir) else {
        return Ok(None);
    };
    let hook = hooks.join(PRE_PUSH_HOOK);
    let exists = hook.exists();
    if !exists {
        std::fs::create_dir_all(&hooks).map_err(|e| disk::io(&hooks, &e))?;
        std::fs::write(&hook, PRE_PUSH_HOOK_BODY).map_err(|e| disk::io(&hook, &e))?;
        make_executable(&hook)?;
    }
    Ok(Some(json!({
        "branch": napl_store::git_store::STORE_BRANCH,
        "hook": {
            "detail": if exists {
                "left exactly as it was; add the line below to it by hand so the store travels with your pushes"
            } else {
                "written because it was absent; it is yours from now on and no later command rewrites it"
            },
            "hookLine": PRE_PUSH_HOOK_LINE,
            "path": format!(".git/hooks/{PRE_PUSH_HOOK}"),
            "userOwned": true,
            "written": !exists,
        },
        "protection": {
            "detail": "rewriting the store branch is the only measured way to lose store objects, so the remote must refuse both",
            "rules": ["no delete", "no force push"],
        },
        "push": "git push --atomic origin <branch> napl-store is the belt for CI, when you want both in one operation",
    })))
}

/// Give the written hook the executable bit git requires of it.
#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let permissions = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(path, permissions).map_err(|e| disk::io(path, &e))
}

/// On a platform without a unix permission bit there is nothing to set: git
/// decides executability from the filesystem, not from a mode this would write.
#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// The hook file's name, and the one line a user with their own pre-push hook
/// adds to it by hand.
const PRE_PUSH_HOOK: &str = "pre-push";
const PRE_PUSH_HOOK_LINE: &str =
    "[ -n \"$NAPL_STORE_PUSHING\" ] || NAPL_STORE_PUSHING=1 git push \"$1\" refs/heads/napl-store || exit 1";

/// The hook init writes when the repository has none.
///
/// It pushes the store branch first and refuses the user's push when that fails,
/// so code can never land without its records. It exits quietly when the branch
/// does not exist yet, and the guard variable keeps its own push from
/// re-entering it.
const PRE_PUSH_HOOK_BODY: &str = "\
#!/bin/sh
if [ -n \"$NAPL_STORE_PUSHING\" ]; then
    exit 0
fi
if git show-ref --quiet --verify refs/heads/napl-store; then
    NAPL_STORE_PUSHING=1 git push \"$1\" refs/heads/napl-store || exit 1
fi
exit 0
";

/// The agent-teaching glue, written wrangler-style: only what is absent, never
/// over an existing file.
///
/// Whichever harness opens the repository finds its own native entry file
/// already pointing at the one doctrine, so nothing sniffs an environment and
/// nothing detects a harness: every entry file is written, each tiny and inert,
/// and the result is the same bytes on every machine. A file that already exists
/// is left exactly as it is and the payload prints the one reference line its
/// owner may add by hand, because the alternative — merging into a file the user
/// owns — is a rewrite nobody asked for.
///
/// Everything written here is user-owned from the moment it exists: ordinary
/// files, never records, never rewritten by any later command.
fn scaffold_agent_glue(dir: &Path) -> Result<Vec<Value>> {
    let mut out: Vec<Value> = Vec::new();
    for (path, content, reference) in [
        (AGENT_DOCTRINE_PATH, AGENT_DOCTRINE, AGENT_DOCTRINE_PATH),
        (CLAUDE_ENTRY_PATH, CLAUDE_ENTRY, CLAUDE_ENTRY_REFERENCE),
        (AGENTS_ENTRY_PATH, AGENTS_ENTRY, AGENTS_ENTRY_REFERENCE),
    ] {
        let target = dir.join(path);
        let exists = target.exists();
        if !exists {
            std::fs::write(&target, content).map_err(|e| disk::io(&target, &e))?;
        }
        out.push(json!({
            "detail": if exists {
                "left exactly as it was; add the reference line by hand if you want it"
            } else {
                "written because it was absent; it is yours from now on and no later command rewrites it"
            },
            "path": path,
            "referenceLine": reference,
            "userOwned": true,
            "written": !exists,
        }));
    }
    Ok(out)
}

/// The one doctrine file, and the two entry files that point at it.
const AGENT_DOCTRINE_PATH: &str = "napl-agents.md";
const CLAUDE_ENTRY_PATH: &str = "CLAUDE.md";
const AGENTS_ENTRY_PATH: &str = "AGENTS.md";

/// The line a user adds by hand when their entry file already exists.
const CLAUDE_ENTRY_REFERENCE: &str = "@napl-agents.md";
const AGENTS_ENTRY_REFERENCE: &str = "Read napl-agents.md before working in this repository.";

const CLAUDE_ENTRY: &str = "@napl-agents.md\n";

const AGENTS_ENTRY: &str =
    "Read napl-agents.md before working in this repository.\n";

/// The working doctrine for an LLM session in a napl workspace.
///
/// Compiled in as a constant, so the bytes are the same on every machine and
/// nothing about the environment can change them.
const AGENT_DOCTRINE: &str = "\
# Working in this napl workspace

This repository keeps its specifications in `.napl` prompt files and its records
in `.napl/`. The napl toolchain is the only writer of `.napl/`. Everything below
is how a session works here.

## Edit with your native tools

Open files and edit them the way you normally would. A hand edit to a generated
file is legal. So is a hand edit to a prompt. Nothing polices either one.

## Drift is legal, and the diagnostics mark it

When a generated file no longer matches what was committed, that is drift. Drift
is a state, not a failure: `napl status` reports it per module, `napl diff`
renders it as a patch, and the language server publishes a warning on each end of
every stale reference. Nothing repairs a reference automatically and nothing
blocks you for having one.

## The loop

    napl status                 what needs doing, per module
    napl status --module <m>    that module's plan: owned globs, placement root,
                                projections, receipt requirements, wave position
    napl add --module <m>       stage the module's owned tree from the working tree
    napl add <path> [<path>...] stage named working-tree files under their owners
    napl add --check ...        run the whole pipeline and write nothing
    napl commit                 install every staged record, in wave order

`add` stages and `commit` installs, exactly as in git. Attribution transports
itself across a diff; you supply a map only for the claims the diff cannot prove,
and a claim may be spelled `whole` so no line count is ever transcribed by hand.

## The query surface

    napl q '<jq expression>'    the whole canonical document as JSON
    napl q '.' --working-tree   the same, with prompt facts read from disk
    napl q '<selection>' | napl prompt
                                materialize the specification prose for a selection
    napl check <prompt>         validate a prompt before anything stages

Ask the toolchain rather than reading records by hand. `napl q` is jq, and any
command's JSON pipes back into it: `napl status | napl q '.pending' -`.

## The capture verbs are deliberate acts

`napl edit` and `napl write` apply a change and, when given `--ref`, record a
reference through the same guarded door `commit` uses. They never invoke a model,
never decide placement, and never repair anything. Use them when you mean to
record a reference; use your ordinary editor otherwise.

## What is not yours

`.napl/` is the toolchain's. Every `Cargo.toml` and package manifest is the
user's, edited by hand, never owned by a module. A crate's shared entry file is a
derived projection owned by no module: the tool computes it, and a candidate that
carries it is rejected.
";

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
