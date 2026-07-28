//! The `napl` command line: argument parsing and canonical output.
//!
//! Every command writes canonical JSON to stdout and maps its outcome to the
//! contract's exit codes: 0 for success, 10 through 13 for the four returned
//! concurrency outcomes in decision-table order, and 20 through 26 for the seven
//! terminal ones. There is no logic here beyond parsing and formatting.

use std::path::{Path, PathBuf};

use crate::canon::canonical_bytes;
use crate::compile::compile;
use crate::error::{
    error, error_payload, outcome_exit_code, CompilerError, OutcomeCode, Result,
};
use crate::lint::{is_auto_fixable, lint_json};
use serde_json::{json, Value};

use crate::authoring::{apply_fix, draft_receipt};
use crate::commit::{commit, recover};
use crate::disk;
use crate::porcelain::{
    add_note, blame_path, cat_file, cost, diff, fsck_store, gc, lint_workspace, log, restore, show,
    status, surface_of,
};
use crate::workspace::{discover_sources, require_workspace_root};

/// What a command produced: bytes for stdout and the exit code to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliResult {
    pub stdout: Vec<u8>,
    pub exit_code: i32,
}

/// The commands this build accepts, for the usage line.
pub const COMMANDS: &str = "compile|commit|draft-receipt|status|log|show|cat-file|surface|diff|\
blame|lint|cost|gc|fsck|restore|recover|notes|mv|lsp";

/// Run the CLI over an argument list that excludes the program name.
pub fn run_cli(cwd: &Path, args: &[String]) -> CliResult {
    match dispatch(cwd, args) {
        Ok(result) => result,
        Err(err) => CliResult {
            stdout: canonical_bytes(&error_payload(&err, false, false)),
            exit_code: outcome_exit_code(err.code),
        },
    }
}

fn dispatch(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let command = positional(args, 0).map_err(|_| usage("no command given"))?;

    if command == "lsp" {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        crate::lsp::serve(&mut stdin.lock(), &mut stdout.lock());
        return Ok(CliResult {
            stdout: Vec::new(),
            exit_code: 0,
        });
    }

    let workspace = match flag(args, "--workspace")? {
        Some(explicit) => PathBuf::from(explicit),
        None => require_workspace_root(cwd)?,
    };

    match command.as_str() {
        "compile" => {
            let target = positional(args, 1)?;
            let module = flag(args, "--module")?;
            let store = disk::open(&workspace);
            let sources = discover_sources(&workspace)?;
            ok(&compile(&store, &sources, &target, module.as_deref())?.value)
        }
        "commit" => {
            let receipt = require_flag(args, "--receipt")?;
            let candidate = require_flag(args, "--candidate")?;
            let report = commit(&workspace, Path::new(&receipt), Path::new(&candidate));
            Ok(CliResult {
                stdout: canonical_bytes(&report.payload),
                exit_code: outcome_exit_code(report.outcome),
            })
        }
        "draft-receipt" => {
            let target = require_flag(args, "--target")?;
            let module = require_flag(args, "--module")?;
            let candidate = require_flag(args, "--candidate")?;
            ok(&draft_receipt(&workspace, &target, &module, Path::new(&candidate))?)
        }
        "status" => ok(&status(&workspace, &positional(args, 1)?)?),
        "log" => ok(&log(&workspace, flag(args, "--module")?.as_deref())?),
        "show" => ok(&show(&workspace, &positional(args, 1)?)?),
        "cat-file" => Ok(CliResult {
            stdout: cat_file(&workspace, &positional(args, 1)?)?,
            exit_code: 0,
        }),
        "surface" => {
            let target = positional(args, 1)?;
            let module = require_flag(args, "--module")?;
            ok(&surface_of(&workspace, &target, &module)?)
        }
        "diff" => ok(&diff(&workspace, &positional(args, 1)?)?),
        "blame" => ok(&blame_path(&workspace, &positional(args, 1)?)?),
        "lint" => {
            let target = positional(args, 1)?;
            let (_, report, value) = lint_workspace(&workspace, &target)?;
            if !has_switch(args, "--fix") {
                return ok(&value);
            }
            let mut applied: Vec<Value> = Vec::new();
            let mut exit_code = 0;
            for finding in report.findings.iter().filter(|f| is_auto_fixable(f)) {
                let outcome = apply_fix(&workspace, &target, finding)?;
                if outcome.outcome != OutcomeCode::Success {
                    exit_code = outcome_exit_code(outcome.outcome);
                }
                applied.push(outcome.payload);
            }
            Ok(CliResult {
                stdout: canonical_bytes(&json!({
                    "applied": applied,
                    "contractVersion": crate::CONTRACT_VERSION,
                    "report": lint_json(&report),
                })),
                exit_code,
            })
        }
        "cost" => {
            let names = positionals_from(args, 1);
            let files = repeated_flag(args, "--file");
            ok(&cost(&workspace, &names, &files)?)
        }
        "gc" => ok(&gc(&workspace, has_switch(args, "--apply"))?),
        "fsck" => {
            let (healthy, value) = fsck_store(&workspace)?;
            Ok(CliResult {
                stdout: canonical_bytes(&value),
                exit_code: if healthy {
                    0
                } else {
                    outcome_exit_code(OutcomeCode::StoreIntegrity)
                },
            })
        }
        "restore" => {
            let target = positional(args, 1)?;
            ok(&restore(&workspace, &target, has_switch(args, "--apply"))?)
        }
        "recover" => {
            let store = disk::init(&workspace)?;
            ok(&json!({
                "applied": recover(&store)?,
                "contractVersion": crate::CONTRACT_VERSION,
                "outcome": "success",
            }))
        }
        "notes" => {
            if positional(args, 1)? != "add" {
                return Err(usage("notes takes the subcommand `add`"));
            }
            let transition = require_flag(args, "--to")?;
            let note = require_flag(args, "--note")?;
            ok(&add_note(&workspace, &transition, &note)?)
        }
        "mv" => {
            let module = positional(args, 1)?;
            let dest = positional(args, 2)?;
            let target = flag(args, "--target")?.unwrap_or_else(|| "rust".to_string());
            let report = crate::mv::relocate_module(&workspace, &target, &module, &dest);
            Ok(CliResult {
                stdout: canonical_bytes(&report.payload),
                exit_code: outcome_exit_code(report.outcome),
            })
        }
        other => Err(usage(&format!("unknown command {other:?}"))),
    }
}

fn ok(value: &Value) -> Result<CliResult> {
    Ok(CliResult {
        stdout: canonical_bytes(value),
        exit_code: 0,
    })
}

fn usage(detail: &str) -> CompilerError {
    error(
        OutcomeCode::InvalidReceipt,
        format!("{detail}; usage: napl <{COMMANDS}> ..."),
    )
}

fn is_flag(arg: &str) -> bool {
    arg.starts_with("--")
}

fn is_switch(arg: &str) -> bool {
    matches!(arg, "--fix" | "--apply")
}

fn positional(args: &[String], index: usize) -> Result<String> {
    positionals_from(args, 0)
        .get(index)
        .cloned()
        .ok_or_else(|| usage(&format!("missing positional argument {index}")))
}

fn positionals_from(args: &[String], skip: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if is_flag(arg) {
            if !is_switch(arg) && !arg.contains('=') {
                iter.next();
            }
            continue;
        }
        out.push(arg.clone());
    }
    out.into_iter().skip(skip).collect()
}

fn has_switch(args: &[String], name: &str) -> bool {
    args.iter().any(|arg| arg == name)
}

fn flag(args: &[String], name: &str) -> Result<Option<String>> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == name {
            return iter
                .next()
                .cloned()
                .map(Some)
                .ok_or_else(|| usage(&format!("{name} needs a value")));
        }
        if let Some(value) = arg.strip_prefix(&format!("{name}=")) {
            return Ok(Some(value.to_string()));
        }
    }
    Ok(None)
}

fn repeated_flag(args: &[String], name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == name {
            if let Some(value) = iter.next() {
                out.push(value.clone());
            }
        } else if let Some(value) = arg.strip_prefix(&format!("{name}=")) {
            out.push(value.to_string());
        }
    }
    out
}

fn require_flag(args: &[String], name: &str) -> Result<String> {
    flag(args, name)?.ok_or_else(|| usage(&format!("{name} is required")))
}
