use std::path::Path;

use serde_json::{json, Value};

use crate::authoring::apply_fix;
use crate::canon::canonical_bytes;
use crate::cli::{
    flag, has_switch, ok, positional, positionals_from, repeated_flag, require_flag,
    resolve_workspace, usage, CliResult, CommandSpec,
};
use crate::commit::recover;
use crate::disk;
use crate::error::{outcome_exit_code, OutcomeCode, Result};
use crate::lint::{is_auto_fixable, lint_json};
use crate::mv::relocate_module;
use crate::porcelain::{
    add_note, blame_path, cat_file, cost, diff, fsck_store, gc, lint_workspace, log, module_plan,
    restore, show, status, surface_of,
};

/// The command table the core toolchain exposes to the derived registry.
///
/// `compile` and `draft-receipt` die as public spellings: the compile
/// derivation is internal, and `add` replaces `draft-receipt`. `commit` now
/// installs what `add` staged, over `--staged`.
pub fn commands() -> &'static [CommandSpec] {
    &[
        CommandSpec { name: "add", run: run_add },
        CommandSpec { name: "blame", run: run_blame },
        CommandSpec { name: "cat-file", run: run_cat_file },
        CommandSpec { name: "commit", run: run_commit },
        CommandSpec { name: "cost", run: run_cost },
        CommandSpec { name: "diff", run: run_diff },
        CommandSpec {
            name: "edit",
            run: crate::capture::run_edit,
        },
        CommandSpec { name: "fsck", run: run_fsck },
        CommandSpec { name: "gc", run: run_gc },
        CommandSpec { name: "lint", run: run_lint },
        CommandSpec { name: "log", run: run_log },
        CommandSpec { name: "lsp", run: run_lsp },
        CommandSpec { name: "mv", run: run_mv },
        CommandSpec { name: "notes", run: run_notes },
        CommandSpec { name: "recover", run: run_recover },
        CommandSpec { name: "restore", run: run_restore },
        CommandSpec { name: "show", run: run_show },
        CommandSpec { name: "status", run: run_status },
        CommandSpec { name: "surface", run: run_surface },
        CommandSpec {
            name: "write",
            run: crate::capture::run_write,
        },
    ]
}

fn run_add(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let candidate = positional(args, 1)?;
    let module = require_flag(args, "--module")?;
    let target = flag(args, "--target")?.unwrap_or_else(|| "rust".to_string());
    let attribution = flag(args, "--attribution")?;
    let usage = flag(args, "--usage")?;
    let no_verify = has_switch(args, "--no-verify");
    ok(&crate::staging::add(
        &workspace,
        &target,
        &module,
        Path::new(&candidate),
        attribution.as_deref().map(Path::new),
        usage.as_deref().map(Path::new),
        no_verify,
    )?)
}

fn run_commit(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let record = require_flag(args, "--staged")?;
    // The record path `add` reports is workspace-relative; an absolute path is
    // honored as given.
    let record_path = if Path::new(&record).is_absolute() {
        std::path::PathBuf::from(&record)
    } else {
        workspace.join(&record)
    };
    let report = crate::staging::commit_staged(&workspace, &record_path);
    Ok(CliResult {
        stdout: canonical_bytes(&report.payload),
        exit_code: outcome_exit_code(report.outcome),
    })
}

fn run_status(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let target = positional(args, 1).unwrap_or_else(|_| "rust".to_string());
    if let Some(module) = flag(args, "--module")? {
        return ok(&module_plan(&workspace, &target, &module)?);
    }
    ok(&status(&workspace, &target)?)
}

fn run_log(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    ok(&log(&workspace, flag(args, "--module")?.as_deref())?)
}

fn run_show(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    ok(&show(&workspace, &positional(args, 1)?)?)
}

fn run_cat_file(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    Ok(CliResult {
        stdout: cat_file(&workspace, &positional(args, 1)?)?,
        exit_code: 0,
    })
}

fn run_surface(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let target = positional(args, 1)?;
    let module = require_flag(args, "--module")?;
    ok(&surface_of(&workspace, &target, &module)?)
}

fn run_diff(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    ok(&diff(&workspace, &positional(args, 1)?)?)
}

fn run_blame(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    ok(&blame_path(&workspace, &positional(args, 1)?)?)
}

fn run_lint(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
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
            "contractVersion": crate::version::CONTRACT_VERSION,
            "report": lint_json(&report),
        })),
        exit_code,
    })
}

fn run_cost(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let names = positionals_from(args, 1);
    let files = repeated_flag(args, "--file");
    let sessions = repeated_flag(args, "--session");
    ok(&cost(&workspace, &names, &files, &sessions)?)
}

fn run_gc(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    ok(&gc(&workspace, has_switch(args, "--apply"))?)
}

fn run_fsck(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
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

fn run_restore(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let target = positional(args, 1)?;
    ok(&restore(&workspace, &target, has_switch(args, "--apply"))?)
}

fn run_recover(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let store = disk::init(&workspace)?;
    ok(&json!({
        "applied": recover(&store)?,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "outcome": "success",
    }))
}

fn run_notes(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    if positional(args, 1)? != "add" {
        return Err(usage("notes takes the subcommand `add`"));
    }
    let transition = require_flag(args, "--to")?;
    let note = require_flag(args, "--note")?;
    ok(&add_note(&workspace, &transition, &note)?)
}

fn run_mv(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let module = positional(args, 1)?;
    let dest = positional(args, 2)?;
    let target = flag(args, "--target")?.unwrap_or_else(|| "rust".to_string());
    let report = relocate_module(&workspace, &target, &module, &dest);
    Ok(CliResult {
        stdout: canonical_bytes(&report.payload),
        exit_code: outcome_exit_code(report.outcome),
    })
}

fn run_lsp(_cwd: &Path, _args: &[String]) -> Result<CliResult> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    crate::lsp::serve(&mut stdin.lock(), &mut stdout.lock());
    Ok(CliResult {
        stdout: Vec::new(),
        exit_code: 0,
    })
}
