//! The `.napl` source model: frontmatter, normalized body, and discovery.
//!
//! A source file is YAML frontmatter (`module`, `deps`, `targets`, `tests`)
//! followed by a markdown body. The frontmatter grammar is a deliberately small
//! subset: a scalar and three string sequences, in either flow or block form.
//! Anything else is an error rather than a guess, because a guess would make the
//! dependency graph depend on parser mood.

use std::collections::BTreeSet;
use std::path::Path;

use crate::error::{error, io_error, OutcomeCode, Result};
use crate::hash::{hash_envelope, ObjectKind};
use crate::paths::{check_canonical_path, normalize_path_key, relative_canonical};

/// The file extension discovery looks for.
pub const SOURCE_EXTENSION: &str = "napl";

/// Largest source file discovery will accept, in bytes.
pub const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;

/// One parsed `.napl` source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceModule {
    /// Declared module name; also the placement directory for built-in targets.
    pub module: String,
    /// Workspace-relative canonical path of the source file.
    pub path: String,
    /// Declared direct dependencies, sorted and deduplicated.
    pub deps: Vec<String>,
    /// Declared targets, sorted and deduplicated.
    pub targets: Vec<String>,
    /// Declared test identifiers, sorted and deduplicated.
    pub tests: Vec<String>,
    /// The body after normalization.
    pub normalized_body: String,
    /// Blob hash of the normalized body.
    pub normalized_source_hash: String,
}

/// Normalize a body for hashing: LF line endings, no trailing blanks, one final newline.
pub fn normalize_body(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = unified
        .split('\n')
        .map(|line| line.trim_end_matches([' ', '\t']))
        .collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Validate a module name: lowercase ASCII, starting with a letter.
pub fn check_module_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(error(
            OutcomeCode::MappingIntegrity,
            format!("module name {name:?} is not [a-z][a-z0-9_]*"),
        ))
    }
}

/// Parse one `.napl` file already read into memory.
pub fn parse_source(path: &str, text: &str) -> Result<SourceModule> {
    let reject = |why: String| error(OutcomeCode::MappingIntegrity, format!("{path}: {why}"));
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let rest = unified
        .strip_prefix("---\n")
        .ok_or_else(|| reject("missing opening frontmatter fence".into()))?;
    let end = find_fence(rest).ok_or_else(|| reject("missing closing frontmatter fence".into()))?;
    let front = &rest[..end.0];
    let body = &rest[end.1..];

    let fields = parse_frontmatter(front).map_err(|why| reject(why))?;
    let module = fields
        .scalar
        .ok_or_else(|| reject("frontmatter has no `module:` key".into()))?;
    check_module_name(&module)?;

    let deps = sorted_unique(fields.deps);
    let targets = sorted_unique(fields.targets);
    let tests = sorted_unique(fields.tests);
    if targets.is_empty() {
        return Err(reject("frontmatter declares no targets".into()));
    }
    for dep in &deps {
        check_module_name(dep)?;
        if *dep == module {
            return Err(reject(format!("module {module:?} depends on itself")));
        }
    }

    let normalized_body = normalize_body(body);
    let normalized_source_hash = hash_envelope(ObjectKind::Blob, normalized_body.as_bytes());
    Ok(SourceModule {
        module,
        path: path.to_string(),
        deps,
        targets,
        tests,
        normalized_body,
        normalized_source_hash,
    })
}

/// Walk `root`, parse every `.napl` file, and return the modules sorted by name.
///
/// Hidden directories are skipped, so the store under `.dc/` is never treated as
/// source. Filesystem enumeration order is discarded: results are sorted and
/// paths that collide after normalization are rejected.
pub fn discover_sources(root: &Path) -> Result<Vec<SourceModule>> {
    let mut files: Vec<String> = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();

    let mut seen_path_keys: BTreeSet<String> = BTreeSet::new();
    for path in &files {
        let key = normalize_path_key(path);
        if !seen_path_keys.insert(key.clone()) {
            return Err(error(
                OutcomeCode::MappingIntegrity,
                format!("source paths collide after normalization as {key:?}"),
            ));
        }
    }

    let mut modules: Vec<SourceModule> = Vec::new();
    for path in &files {
        let full = root.join(path);
        let meta = std::fs::symlink_metadata(&full)
            .map_err(|e| io_error("stat source", &full, &e))?;
        if meta.len() as usize > MAX_SOURCE_BYTES {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!("{path}: source exceeds {MAX_SOURCE_BYTES} bytes"),
            ));
        }
        let text = std::fs::read_to_string(&full)
            .map_err(|e| io_error("read source", &full, &e))?;
        modules.push(parse_source(path, &text)?);
    }
    modules.sort_by(|a, b| a.module.cmp(&b.module));
    for pair in modules.windows(2) {
        if pair[0].module == pair[1].module {
            return Err(error(
                OutcomeCode::MappingIntegrity,
                format!(
                    "module {:?} is declared by both {} and {}",
                    pair[0].module, pair[0].path, pair[1].path
                ),
            ));
        }
    }
    Ok(modules)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(io_error("read directory", dir, &e)),
    };
    let mut children: Vec<std::path::PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_error("read directory entry", dir, &e))?;
        children.push(entry.path());
    }
    children.sort();
    for child in children {
        let name = match child.file_name().and_then(|n| n.to_str()) {
            Some(name) => name.to_string(),
            None => continue,
        };
        if name.starts_with('.') {
            continue;
        }
        let meta = std::fs::symlink_metadata(&child)
            .map_err(|e| io_error("stat entry", &child, &e))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(root, &child, out)?;
        } else if meta.is_file() && child.extension().and_then(|e| e.to_str()) == Some(SOURCE_EXTENSION)
        {
            let rel = relative_canonical(root, &child, OutcomeCode::MappingIntegrity)?;
            check_canonical_path(&rel, OutcomeCode::MappingIntegrity)?;
            out.push(rel);
        }
    }
    Ok(())
}

struct Frontmatter {
    scalar: Option<String>,
    deps: Vec<String>,
    targets: Vec<String>,
    tests: Vec<String>,
}

fn find_fence(rest: &str) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.strip_suffix('\n').unwrap_or(line);
        if trimmed == "---" {
            return Some((offset, offset + line.len()));
        }
        offset += line.len();
    }
    None
}

fn parse_frontmatter(front: &str) -> std::result::Result<Frontmatter, String> {
    let mut out = Frontmatter {
        scalar: None,
        deps: Vec::new(),
        targets: Vec::new(),
        tests: Vec::new(),
    };
    let mut current: Option<&'static str> = None;
    for raw in front.split('\n') {
        if raw.trim().is_empty() {
            continue;
        }
        if let Some(item) = raw.strip_prefix("  - ") {
            let key = current.ok_or_else(|| format!("stray list item {raw:?}"))?;
            push_field(&mut out, key, parse_item(item.trim())?);
            continue;
        }
        if raw.starts_with(' ') {
            return Err(format!("unexpected indentation in {raw:?}"));
        }
        let (key, value) = raw
            .split_once(':')
            .ok_or_else(|| format!("frontmatter line {raw:?} is not `key: value`"))?;
        let value = value.trim();
        match key {
            "module" => {
                if out.scalar.is_some() {
                    return Err("duplicate `module:` key".into());
                }
                out.scalar = Some(parse_item(value)?);
                current = None;
            }
            "deps" | "targets" | "tests" => {
                let field: &'static str = match key {
                    "deps" => "deps",
                    "targets" => "targets",
                    _ => "tests",
                };
                if value.is_empty() {
                    current = Some(field);
                } else {
                    for item in parse_flow_sequence(value)? {
                        push_field(&mut out, field, item);
                    }
                    current = None;
                }
            }
            other => return Err(format!("unknown frontmatter key {other:?}")),
        }
    }
    Ok(out)
}

fn push_field(out: &mut Frontmatter, key: &str, value: String) {
    match key {
        "deps" => out.deps.push(value),
        "targets" => out.targets.push(value),
        _ => out.tests.push(value),
    }
}

fn parse_flow_sequence(value: &str) -> std::result::Result<Vec<String>, String> {
    let inner = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .ok_or_else(|| format!("expected a flow sequence, found {value:?}"))?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    inner.split(',').map(|item| parse_item(item.trim())).collect()
}

fn parse_item(item: &str) -> std::result::Result<String, String> {
    if item.is_empty() {
        return Err("empty scalar".into());
    }
    let unquoted = if (item.starts_with('"') && item.ends_with('"') && item.len() >= 2)
        || (item.starts_with('\'') && item.ends_with('\'') && item.len() >= 2)
    {
        &item[1..item.len() - 1]
    } else {
        item
    };
    if unquoted.is_empty() {
        return Err("empty scalar".into());
    }
    Ok(unquoted.to_string())
}

fn sorted_unique(values: Vec<String>) -> Vec<String> {
    let set: BTreeSet<String> = values.into_iter().collect();
    set.into_iter().collect()
}
