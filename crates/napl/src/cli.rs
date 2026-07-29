use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::canon::canonical_bytes;
use crate::error::{error, error_payload, outcome_exit_code, CompilerError, OutcomeCode, Result};
use crate::workspace::require_workspace_root;

#[derive(Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    pub run: fn(&Path, &[String]) -> Result<CliResult>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliResult {
    pub stdout: Vec<u8>,
    pub exit_code: i32,
}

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
    for spec in crate::registry() {
        if spec.name == command {
            return (spec.run)(cwd, args);
        }
    }
    Err(usage(&format!("unknown command {command:?}")))
}

pub(crate) fn ok(value: &Value) -> Result<CliResult> {
    Ok(CliResult {
        stdout: canonical_bytes(value),
        exit_code: 0,
    })
}

pub(crate) fn usage(detail: &str) -> CompilerError {
    let mut names: Vec<&str> = crate::registry().iter().map(|spec| spec.name).collect();
    names.sort();
    names.dedup();
    error(
        OutcomeCode::InvalidReceipt,
        format!("{detail}; usage: napl <{}> ...", names.join("|")),
    )
}

pub(crate) fn resolve_workspace(cwd: &Path, args: &[String]) -> Result<PathBuf> {
    match flag(args, "--workspace")? {
        Some(explicit) => Ok(PathBuf::from(explicit)),
        None => require_workspace_root(cwd),
    }
}

fn is_flag(arg: &str) -> bool {
    arg.starts_with("--")
}

fn is_switch(arg: &str) -> bool {
    matches!(arg, "--fix" | "--apply" | "--no-verify" | "--replace-all")
}

pub(crate) fn positional(args: &[String], index: usize) -> Result<String> {
    positionals_from(args, 0)
        .get(index)
        .cloned()
        .ok_or_else(|| usage(&format!("missing positional argument {index}")))
}

pub(crate) fn positionals_from(args: &[String], skip: usize) -> Vec<String> {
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

pub(crate) fn has_switch(args: &[String], name: &str) -> bool {
    args.iter().any(|arg| arg == name)
}

pub(crate) fn flag(args: &[String], name: &str) -> Result<Option<String>> {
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

pub(crate) fn repeated_flag(args: &[String], name: &str) -> Vec<String> {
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

pub(crate) fn require_flag(args: &[String], name: &str) -> Result<String> {
    flag(args, name)?.ok_or_else(|| usage(&format!("{name} is required")))
}
