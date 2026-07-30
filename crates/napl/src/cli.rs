//! The command line contract: declared grammars, help, and strict parsing.
//!
//! Every command the registry serves declares its full grammar in its
//! [`CommandSpec`]: name, a one-line summary, the exact usage line, and the
//! closed table of flags it accepts, each with arity and meaning. The dispatch
//! loop owns two behaviors ahead of every command, so no command can get them
//! wrong: help is answered before the command runs and is a pure read, and any
//! flag the command's table does not name is a usage error before the command
//! executes. Exit 2 is the pinned usage-error code for the whole binary.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::error::{error, error_payload, outcome_exit_code, CompilerError, OutcomeCode, Result};
use crate::workspace::require_workspace_root;

/// How many arguments a flag consumes beyond its own token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagArity {
    /// A bare switch: present or absent, never followed by a value.
    Switch,
    /// A flag that takes exactly one value, as `--name value` or `--name=value`.
    Value,
}

/// One entry in a command's closed flag table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlagSpec {
    pub name: &'static str,
    pub arity: FlagArity,
    pub meaning: &'static str,
}

/// A switch flag: present or absent.
pub const fn switch(name: &'static str, meaning: &'static str) -> FlagSpec {
    FlagSpec {
        name,
        arity: FlagArity::Switch,
        meaning,
    }
}

/// A flag that takes one value.
pub const fn value(name: &'static str, meaning: &'static str) -> FlagSpec {
    FlagSpec {
        name,
        arity: FlagArity::Value,
        meaning,
    }
}

/// The `--workspace` flag, declared by every command that resolves a workspace.
pub const WORKSPACE_FLAG: FlagSpec = value(
    "--workspace",
    "the workspace root to operate on, instead of discovering it from the current directory",
);

/// The help flags the dispatch loop answers ahead of every command.
pub const HELP_FLAGS: [&str; 2] = ["--help", "-h"];

/// The exit code every usage error in the binary uses.
pub const USAGE_EXIT_CODE: i32 = 2;

/// The top-level usage line, used when no command was named.
pub const BINARY_USAGE: &str = "napl <command> [arguments]";

/// A command's full declared grammar.
#[derive(Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    /// One line saying what the command does.
    pub summary: &'static str,
    /// The exact usage line a usage error restates.
    pub usage: &'static str,
    /// The closed table of flags this command accepts.
    pub flags: &'static [FlagSpec],
    /// True when the command forwards its arguments verbatim to another
    /// program, so its grammar is that program's and strict parsing does not
    /// apply. Help is still answered ahead of it.
    pub passthrough: bool,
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
        Err(err) if err.code == OutcomeCode::Usage => {
            emit_usage(&usage_json(None, &err.detail, None, None))
        }
        Err(err) => CliResult {
            stdout: canonical_bytes(&error_payload(&err, false, false)),
            exit_code: outcome_exit_code(err.code),
        },
    }
}

fn dispatch(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let registry = crate::registry();
    let Some(command) = command_word(args) else {
        if args.iter().any(|arg| is_help_token(arg)) {
            return Ok(ok_bytes(&help_all_json(&registry)));
        }
        return Ok(emit_usage(&usage_json(None, "no command given", None, None)));
    };
    if command == "help" {
        return Ok(help_command_or_all(&registry, args));
    }
    let Some(spec) = registry.iter().find(|spec| spec.name == command).copied() else {
        let names = command_names(&registry);
        return Ok(emit_usage(&usage_json(
            None,
            &format!("unknown command {command:?}"),
            Some(&command),
            nearest(&command, &names).as_deref(),
        )));
    };
    // Help is answered ahead of the command and is a pure read: no store
    // access, no filesystem write, no state change of any kind.
    if wants_help(&spec, args) {
        return Ok(ok_bytes(&help_command_json(&spec)));
    }
    if !spec.passthrough {
        if let Some(problem) = strict_parse(&spec, args) {
            return Ok(emit_usage(&problem));
        }
    }
    match (spec.run)(cwd, args) {
        Err(err) if err.code == OutcomeCode::Usage => {
            Ok(emit_usage(&usage_json(Some(&spec), &err.detail, None, None)))
        }
        other => other,
    }
}

/// The first non-flag token, which names the command. Flag values are skipped
/// so `napl --workspace /w status` still names `status`.
fn command_word(args: &[String]) -> Option<String> {
    positionals_from(args, 0).into_iter().next()
}

fn is_help_token(arg: &str) -> bool {
    HELP_FLAGS.contains(&arg)
}

/// True when a help flag appears among the command's arguments. Flag values are
/// skipped, so a `-h` that is the value of a declared flag is not a help request.
fn wants_help(spec: &CommandSpec, args: &[String]) -> bool {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            return false;
        }
        if is_help_token(arg) {
            return true;
        }
        if let Some(flag) = declared_flag(spec, arg) {
            if flag.arity == FlagArity::Value && !arg.contains('=') {
                index += 2;
                continue;
            }
        }
        index += 1;
    }
    false
}

/// The flag table entry an argument names, if the command declares it.
fn declared_flag(spec: &CommandSpec, arg: &str) -> Option<&'static FlagSpec> {
    let name = arg.split('=').next().unwrap_or(arg);
    spec.flags.iter().find(|flag| flag.name == name)
}

/// Refuse any `--flag` the command's table does not name, before it executes.
///
/// The refusal names the unknown flag, lists the valid ones, suggests the
/// nearest declared flag when one is close, and restates the exact usage line,
/// so the error itself teaches the grammar.
fn strict_parse(spec: &CommandSpec, args: &[String]) -> Option<Value> {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            return None;
        }
        if !arg.starts_with("--") {
            index += 1;
            continue;
        }
        match declared_flag(spec, arg) {
            Some(flag) => {
                if flag.arity == FlagArity::Value && !arg.contains('=') {
                    if index + 1 >= args.len() {
                        return Some(usage_json(
                            Some(spec),
                            &format!("{} needs a value", flag.name),
                            None,
                            None,
                        ));
                    }
                    index += 2;
                    continue;
                }
                if flag.arity == FlagArity::Switch && arg.contains('=') {
                    return Some(usage_json(
                        Some(spec),
                        &format!("{} takes no value", flag.name),
                        None,
                        None,
                    ));
                }
                index += 1;
            }
            None => {
                let unknown = arg.split('=').next().unwrap_or(arg).to_string();
                let names: Vec<String> =
                    spec.flags.iter().map(|flag| flag.name.to_string()).collect();
                return Some(usage_json(
                    Some(spec),
                    &format!(
                        "unknown flag {unknown:?} for command {:?}",
                        spec.name
                    ),
                    Some(&unknown),
                    nearest(&unknown, &names).as_deref(),
                ));
            }
        }
    }
    None
}

/// The nearest candidate by edit distance, when one is close enough to mean it.
fn nearest(given: &str, candidates: &[String]) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for candidate in candidates {
        let distance = edit_distance(given, candidate);
        if best.as_ref().is_none_or(|(seen, _)| distance < *seen) {
            best = Some((distance, candidate.clone()));
        }
    }
    let (distance, candidate) = best?;
    let ceiling = std::cmp::max(2, given.chars().count() / 3);
    (distance <= ceiling).then_some(candidate)
}

/// Levenshtein distance over characters.
fn edit_distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current: Vec<usize> = vec![0; right.len() + 1];
    for (i, l) in left.iter().enumerate() {
        current[0] = i + 1;
        for (j, r) in right.iter().enumerate() {
            let cost = usize::from(l != r);
            current[j + 1] = std::cmp::min(
                std::cmp::min(current[j] + 1, previous[j + 1] + 1),
                previous[j] + cost,
            );
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}

fn command_names(registry: &[CommandSpec]) -> Vec<String> {
    let mut names: Vec<String> = registry.iter().map(|spec| spec.name.to_string()).collect();
    names.sort();
    names.dedup();
    names
}

/// `napl help` and `napl help <command>`.
fn help_command_or_all(registry: &[CommandSpec], args: &[String]) -> CliResult {
    let topic = positionals_from(args, 1).into_iter().next();
    let Some(topic) = topic else {
        return ok_bytes(&help_all_json(registry));
    };
    match registry.iter().find(|spec| spec.name == topic) {
        Some(spec) => ok_bytes(&help_command_json(spec)),
        None => {
            let names = command_names(registry);
            emit_usage(&usage_json(
                None,
                &format!("unknown command {topic:?}"),
                Some(&topic),
                nearest(&topic, &names).as_deref(),
            ))
        }
    }
}

/// The canonical body `napl help` prints: every registered command with its
/// one-line summary.
pub fn help_all_json(registry: &[CommandSpec]) -> Value {
    let mut listed: Vec<&CommandSpec> = registry.iter().collect();
    listed.sort_by_key(|spec| spec.name);
    let commands: Vec<Value> = listed
        .iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "summary": spec.summary,
                "usage": spec.usage,
            })
        })
        .collect();
    json!({
        "commands": commands,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "usage": BINARY_USAGE,
    })
}

/// The canonical body per-command help prints: the summary, the exact usage
/// line, and the closed flag table with arity and meaning.
pub fn help_command_json(spec: &CommandSpec) -> Value {
    json!({
        "command": spec.name,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "flags": flag_table_json(spec),
        "summary": spec.summary,
        "usage": spec.usage,
    })
}

fn flag_table_json(spec: &CommandSpec) -> Vec<Value> {
    let mut flags: Vec<&FlagSpec> = spec.flags.iter().collect();
    flags.sort_by_key(|flag| flag.name);
    flags
        .iter()
        .map(|flag| {
            json!({
                "arity": match flag.arity {
                    FlagArity::Switch => 0,
                    FlagArity::Value => 1,
                },
                "meaning": flag.meaning,
                "name": flag.name,
            })
        })
        .collect()
}

/// The canonical body of a usage error: what was wrong, the exact usage line,
/// the valid flags, and the nearest declared flag when one is close.
pub fn usage_json(
    spec: Option<&CommandSpec>,
    detail: &str,
    unknown: Option<&str>,
    suggestion: Option<&str>,
) -> Value {
    let mut payload = serde_json::Map::new();
    payload.insert("contractVersion".into(), json!(crate::version::CONTRACT_VERSION));
    payload.insert("detail".into(), json!(detail));
    payload.insert("exitCode".into(), json!(USAGE_EXIT_CODE));
    payload.insert("outcome".into(), json!("usage"));
    match spec {
        Some(spec) => {
            payload.insert("command".into(), json!(spec.name));
            payload.insert("usage".into(), json!(spec.usage));
            payload.insert("validFlags".into(), json!(flag_table_json(spec)));
        }
        None => {
            payload.insert("command".into(), Value::Null);
            payload.insert("usage".into(), json!(BINARY_USAGE));
            payload.insert("validCommands".into(), json!(command_names(&crate::registry())));
        }
    }
    payload.insert(
        "unknown".into(),
        unknown.map_or(Value::Null, |name| json!(name)),
    );
    payload.insert(
        "suggestion".into(),
        suggestion.map_or(Value::Null, |name| json!(name)),
    );
    Value::Object(payload)
}

/// Write a usage error to stderr as canonical JSON and exit with the pinned
/// usage-error code. Nothing goes to stdout, so a caller piping output never
/// mistakes a refusal for a result.
fn emit_usage(payload: &Value) -> CliResult {
    let bytes = canonical_bytes(payload);
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = lock.write_all(&bytes);
    let _ = lock.flush();
    CliResult {
        stdout: Vec::new(),
        exit_code: USAGE_EXIT_CODE,
    }
}

fn ok_bytes(value: &Value) -> CliResult {
    CliResult {
        stdout: canonical_bytes(value),
        exit_code: 0,
    }
}

pub(crate) fn ok(value: &Value) -> Result<CliResult> {
    Ok(ok_bytes(value))
}

/// A usage failure raised from inside a command body: a missing required flag,
/// a missing positional, a malformed value. It carries the pinned usage code and
/// the dispatch loop restates the command's exact usage line around it.
pub(crate) fn usage(detail: &str) -> CompilerError {
    error(OutcomeCode::Usage, detail.to_string())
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

/// True when a flag name is declared as a switch by some command in the
/// registry, so the argument walk knows it consumes no value. Switch names are
/// unique across the registry by construction; a name declared as a switch
/// anywhere is a switch everywhere.
fn is_switch(arg: &str) -> bool {
    let name = arg.split('=').next().unwrap_or(arg);
    if HELP_FLAGS.contains(&name) {
        return true;
    }
    crate::registry().iter().any(|spec| {
        spec.flags
            .iter()
            .any(|flag| flag.name == name && flag.arity == FlagArity::Switch)
    })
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
