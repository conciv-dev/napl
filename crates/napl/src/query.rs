use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::canon::canonical_bytes;
use crate::cli::{ok, positional, resolve_workspace, CliResult, CommandSpec};
use crate::error::Result;
use crate::attribution::parse as parse_attribution;
use crate::porcelain::{log, status, surface_of};
use crate::workspace::discover_sources;

/// The command table this module contributes to the derived registry.
pub fn commands() -> &'static [CommandSpec] {
    &[
        CommandSpec {
            name: "init",
            run: crate::init::run_init,
        },
        CommandSpec {
            name: "q",
            run: run_q,
        },
        CommandSpec {
            name: "watch",
            run: crate::watch::run_watch,
        },
    ]
}

/// `napl q <operation> [args]`: the stable, scriptable query surface over the
/// typed read operations the porcelain formats for humans.
///
/// Every operation emits canonical JSON and reads only; the store is never
/// written. The registry is fixed: `modules`, `history`, `surface`,
/// `attribution`, and `state`. An unknown operation is `unknown_operation`,
/// exits nonzero, and never touches the store.
pub(crate) fn run_q(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let operation = positional(args, 1)?;
    const KNOWN: [&str; 5] = ["attribution", "history", "modules", "state", "surface"];
    if !KNOWN.contains(&operation.as_str()) {
        return Ok(unknown_operation(&operation));
    }
    let workspace = resolve_workspace(cwd, args)?;
    match operation.as_str() {
        "modules" => ok(&modules(&workspace)?),
        "history" => ok(&log(&workspace, Some(&positional(args, 2)?))?),
        "surface" => ok(&surface_of(&workspace, "rust", &positional(args, 2)?)?),
        "attribution" => ok(&attribution(&workspace, &positional(args, 2)?)?),
        "state" => ok(&status(&workspace, "rust")?),
        _ => Ok(unknown_operation(&operation)),
    }
}

fn unknown_operation(operation: &str) -> CliResult {
    CliResult {
        stdout: canonical_bytes(&json!({
            "contractVersion": crate::version::CONTRACT_VERSION,
            "operation": operation,
            "outcome": "unknown_operation",
        })),
        exit_code: 2,
    }
}

/// The module list with identities, in canonical module order.
fn modules(workspace: &Path) -> Result<Value> {
    let sources = discover_sources(workspace)?;
    let state = status(workspace, "rust")?;
    let mut committed: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(entries) = state["modules"].as_array() {
        for entry in entries {
            if let Some(name) = entry["module"].as_str() {
                committed.insert(name.to_string(), entry.clone());
            }
        }
    }
    let mut names: Vec<String> = sources.iter().map(|s| s.module.clone()).collect();
    names.sort();
    names.dedup();
    let mut list: Vec<Value> = Vec::new();
    for name in &names {
        let deps: Vec<String> = sources
            .iter()
            .find(|s| &s.module == name)
            .map(|s| s.deps.clone())
            .unwrap_or_default();
        let mut record = Map::new();
        record.insert("module".into(), json!(name));
        record.insert("deps".into(), json!(deps));
        match committed.get(name) {
            Some(entry) => {
                record.insert("committed".into(), json!(true));
                record.insert("inputKey".into(), entry["inputKey"].clone());
                record.insert("surfaceHash".into(), entry["surfaceHash"].clone());
            }
            None => {
                record.insert("committed".into(), json!(false));
            }
        }
        list.push(Value::Object(record));
    }
    Ok(json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "modules": list,
        "operation": "modules",
    }))
}

/// The recorded prompt-to-code attribution for a module.
fn attribution(workspace: &Path, module: &str) -> Result<Value> {
    let path = workspace
        .join(".napl")
        .join("attribution")
        .join(format!("{module}.yaml"));
    let entries: Vec<Value> = match std::fs::read_to_string(&path) {
        Ok(text) => parse_attribution(&text)
            .map(|record| {
                record
                    .entries
                    .iter()
                    .map(|entry| {
                        json!({
                            "file": entry.file,
                            "lineEnd": entry.line_end,
                            "lineStart": entry.line_start,
                            "note": entry.note,
                            "promptEnd": entry.prompt_end,
                            "promptStart": entry.prompt_start,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    Ok(json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "entries": entries,
        "module": module,
        "operation": "attribution",
    }))
}
