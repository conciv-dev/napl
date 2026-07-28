//! `napl q` and the query module's command table.
//!
//! `napl q` is shaped exactly like jq and IS jq: expressions are evaluated by an
//! embedded jq engine (the jaq crate) against the canonical document, stdin, or
//! a JSON file. Everything here is a pure read over committed records: no store
//! writes, no locks, no clock, no randomness, no network. Impure builtins are
//! refused at expression compile time so an expression is a pure function of its
//! input; a compiled-in 64 MiB output ceiling surfaces as `resource-limit`.

use std::io::Read as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use jaq_core::load::{Arena, File, Loader};
use jaq_core::{data, unwrap_valr, Compiler, Ctx, Vars};
use jaq_json::Val;
use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::cli::{resolve_workspace, CliResult, CommandSpec};
use crate::document::build_document;
use crate::error::Result;

/// The compiled-in output ceiling: exceeding it is `resource-limit`.
pub const OUTPUT_CEILING_BYTES: usize = 64 * 1024 * 1024;

/// Impure builtins refused at compile time: an expression must be a pure
/// function of its input (P1). Recursion depth is bounded by the engine's own
/// evaluation stack rather than a compiled-in constant.
const IMPURE_BUILTINS: [&str; 7] = [
    "env",
    "now",
    "input",
    "inputs",
    "debug",
    "stderr",
    "input_line_number",
];

/// The command table the `query` module contributes to the derived registry.
pub fn commands() -> &'static [CommandSpec] {
    &[
        CommandSpec { name: "q", run: run_q },
        CommandSpec { name: "prompt", run: crate::promptbuild::run_prompt },
        CommandSpec { name: "p", run: crate::promptbuild::run_prompt },
    ]
}

/// Where `napl q` reads its input.
enum Input {
    Stdin,
    File(PathBuf),
}

fn run_q(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let (expr, input) = match parse_argv(args) {
        Ok(parsed) => parsed,
        Err(msg) => return Ok(fail(2, "usage", &msg)),
    };
    if let Some(builtin) = refused_builtin(&expr) {
        return Ok(fail(
            3,
            "expression",
            &format!("impure builtin {builtin:?} is not permitted"),
        ));
    }
    let input_bytes = match &input {
        None => {
            let workspace = resolve_workspace(cwd, args)?;
            canonical_bytes(&build_document(&workspace)?)
        }
        Some(Input::Stdin) => {
            let mut buf = Vec::new();
            if std::io::stdin().read_to_end(&mut buf).is_err() {
                return Ok(fail(4, "input", "could not read stdin"));
            }
            buf
        }
        Some(Input::File(path)) => match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => return Ok(fail(4, "input", &format!("{}: {e}", path.display()))),
        },
    };
    match evaluate(&expr, &input_bytes) {
        Ok(out) => Ok(CliResult {
            stdout: out,
            exit_code: 0,
        }),
        Err((code, kind, msg)) => Ok(fail(code, kind, &msg)),
    }
}

/// Evaluate the expression over one JSON value or a stream of values, emitting
/// each result canonically, one per line, under the output ceiling.
fn evaluate(expr: &str, input_bytes: &[u8]) -> std::result::Result<Vec<u8>, (i32, &'static str, String)> {
    let defs = jaq_core::defs()
        .chain(jaq_std::defs())
        .chain(jaq_json::defs());
    let funs = jaq_core::funs()
        .chain(jaq_std::funs())
        .chain(jaq_json::funs());
    let loader = Loader::new(defs);
    let arena = Arena::default();
    let modules = loader
        .load(&arena, File { code: expr, path: () })
        .map_err(|errs| (3, "expression", format!("invalid expression: {errs:?}")))?;
    let filter = Compiler::default()
        .with_funs(funs)
        .compile(modules)
        .map_err(|errs| (3, "expression", format!("invalid expression: {errs:?}")))?;

    let mut out: Vec<u8> = Vec::new();
    for input in jaq_json::read::parse_many(input_bytes) {
        let input = input.map_err(|e| (4, "input", format!("invalid input: {e:?}")))?;
        let ctx = Ctx::<data::JustLut<Val>>::new(&filter.lut, Vars::new([]));
        for result in filter.id.run((ctx, input)).map(unwrap_valr) {
            let value =
                result.map_err(|e| (5, "runtime", format!("runtime error: {e:?}")))?;
            let line = serialize(&value);
            if out.len() + line.len() > OUTPUT_CEILING_BYTES {
                return Err((23, "resource-limit", "output exceeds the 64 MiB ceiling".into()));
            }
            out.extend_from_slice(&line);
        }
    }
    Ok(out)
}

/// Canonically serialize one jaq value: sorted keys, one trailing newline. jaq's
/// own writer emits valid JSON; re-parsing it and re-emitting canonically pins
/// the bytes.
fn serialize(value: &Val) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::new();
    let _ = jaq_json::write::write(&mut buf, &jaq_json::write::Pp::default(), 0, value);
    let parsed: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
    canonical_bytes(&parsed)
}

/// The first impure builtin the expression references, or `None`. A field
/// access such as `.input` is not a builtin call; a string literal never is.
fn refused_builtin(expr: &str) -> Option<String> {
    let bytes = expr.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == b'$' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if &expr[start..j] == "ENV" {
                return Some("$ENV".to_string());
            }
            i = j.max(i + 1);
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let name = &expr[i..j];
            if prev != Some(b'.') && IMPURE_BUILTINS.contains(&name) {
                return Some(name.to_string());
            }
            i = j;
            continue;
        }
        i += 1;
    }
    None
}

/// Parse the jq-style argv: `q [expr] [--] [input]`. More than one input is a
/// usage error; `--` is accepted before a path starting with a dash; there is
/// no shorthand for identity over a file or stdin, so a missing expression means
/// identity over the canonical document.
fn parse_argv(args: &[String]) -> std::result::Result<(String, Option<Input>), String> {
    let mut operands: Vec<String> = Vec::new();
    let mut seen_command = false;
    let mut past_dashdash = false;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if !seen_command {
            if arg == "--workspace" {
                i += 2;
                continue;
            }
            if arg.starts_with("--") {
                i += 1;
                continue;
            }
            seen_command = true;
            i += 1;
            continue;
        }
        if arg == "--" && !past_dashdash {
            past_dashdash = true;
            i += 1;
            continue;
        }
        operands.push(arg.clone());
        i += 1;
    }
    let expr = operands.first().cloned().unwrap_or_else(|| ".".to_string());
    let inputs = if operands.is_empty() {
        &operands[..]
    } else {
        &operands[1..]
    };
    if inputs.len() > 1 {
        return Err("more than one input given".to_string());
    }
    let input = inputs.first().map(|token| {
        if token == "-" {
            Input::Stdin
        } else {
            Input::File(PathBuf::from(token))
        }
    });
    Ok((expr, input))
}

/// Write a canonical error payload to stderr and return the pinned exit code.
fn fail(code: i32, kind: &str, detail: &str) -> CliResult {
    let payload = json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "detail": detail,
        "kind": kind,
        "outcome": "query-error",
    });
    let bytes = canonical_bytes(&payload);
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = lock.write_all(&bytes);
    let _ = lock.flush();
    CliResult {
        stdout: Vec::new(),
        exit_code: code,
    }
}
