//! The docs envelope: `napl q --output=markdown`.
//!
//! One JSON envelope carrying every docs consumer's three needs at once: prose
//! rendered as markdown, sections with stable identities, and the code each
//! section attributes. Everything here is a pure read over the canonical
//! document and the committed blobs it names: no store writes, no clock, no
//! network.
//!
//! Rendering walks recorded structure, the fence split and the document's own
//! payloads, and never regexes prose. What it emits is CommonMark plus GFM and
//! nothing else: no JSX, no raw HTML, no directive syntax.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::disk::{self, Store};
use crate::error::Result;
use crate::objects::{read_module_state, snapshot_states};
use crate::store_view::{get_blob, has_object};

/// The envelope schema version. Bumped only when the shape changes.
pub const DOCS_VERSION: u32 = 1;

/// The refusal a result of any other shape is served, naming all three shapes
/// the flag accepts so the next expression is a correction rather than a guess.
pub const ACCEPTED_SHAPES: &str = "--output=markdown evaluates its expression against the canonical document and renders what it selects: the result must be the document itself, one module value, or an array of module values";

/// The modules an expression result selects, or the refusal naming the shapes.
pub fn select_modules(results: &[Value]) -> std::result::Result<Vec<Value>, String> {
    let [result] = results else {
        return Err(ACCEPTED_SHAPES.to_string());
    };
    let mut selected = if is_document(result) {
        result["modules"].as_array().cloned().unwrap_or_default()
    } else if is_module(result) {
        vec![result.clone()]
    } else if let Some(values) = result.as_array().filter(|v| v.iter().all(is_module)) {
        values.clone()
    } else {
        return Err(ACCEPTED_SHAPES.to_string());
    };
    selected.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(selected)
}

fn is_document(value: &Value) -> bool {
    value.is_object() && value.get("docVersion").is_some() && value["modules"].is_array()
}

fn is_module(value: &Value) -> bool {
    value.is_object() && value["name"].is_string() && value["sections"].is_array()
}

/// Build the envelope for the selected modules, reading every excerpt from the
/// committed blob its reference names.
pub fn build_envelope(workspace: &Path, head: &Value, modules: &[Value]) -> Result<Value> {
    let store = disk::open(workspace);
    let states = match head.as_str() {
        Some(head) => snapshot_states(&store, head)?,
        None => BTreeMap::new(),
    };
    let mut rendered: Vec<Value> = Vec::new();
    for module in modules {
        let name = module["name"].as_str().unwrap_or_default();
        let mut blobs: BTreeMap<String, String> = BTreeMap::new();
        let mut anchors: BTreeMap<(u64, u64), u64> = BTreeMap::new();
        if let Some(state) = states.get(&("rust".to_string(), name.to_string())) {
            let state = read_module_state(&store, state)?;
            if has_object(&store, &state.output_tree) {
                for (path, (blob, _mode)) in
                    crate::store_view::flatten_tree(&store, &state.output_tree)?
                {
                    blobs.insert(path, blob);
                }
            }
            let (fences, _preamble) = crate::document::committed_docs(&store, Some(&state))?;
            for fence in &fences {
                anchors.insert(
                    (u64::from(fence.line_start), u64::from(fence.line_end)),
                    u64::from(fence.anchor),
                );
            }
        }
        rendered.push(build_module(&store, &blobs, &anchors, module)?);
    }
    Ok(json!({
        "docsVersion": DOCS_VERSION,
        "head": head,
        "modules": rendered,
    }))
}

fn build_module(
    store: &Store,
    blobs: &BTreeMap<String, String>,
    anchors: &BTreeMap<(u64, u64), u64>,
    module: &Value,
) -> Result<Value> {
    let name = module["name"].as_str().unwrap_or_default();
    let preamble = module["docs"].as_array().and_then(|docs| docs.first());
    let body = preamble
        .and_then(|fence| fence["body"].as_str())
        .unwrap_or_default();
    let (title, description) = title_and_description(body);
    let sections = build_sections(store, blobs, anchors, name, module)?;
    Ok(json!({
        "description": description,
        "markdown": preamble.map(render_fence).unwrap_or_default(),
        "name": name,
        "promptPath": module["promptPath"],
        "sections": sections,
        "title": title,
    }))
}

/// The text of the first heading inside a preamble docs fence, and the first
/// paragraph after it. A preamble without either part serves both empty rather
/// than inventing a name for the module out of some other line.
fn title_and_description(body: &str) -> (String, String) {
    let lines: Vec<&str> = body.lines().collect();
    let Some(index) = lines.iter().position(|line| heading_text(line).is_some()) else {
        return (String::new(), String::new());
    };
    let title = heading_text(lines[index]).unwrap_or_default();
    let mut rest = lines[index + 1..].iter().skip_while(|line| line.trim().is_empty());
    let mut paragraph: Vec<&str> = Vec::new();
    for line in rest.by_ref() {
        if line.trim().is_empty() {
            break;
        }
        paragraph.push(line.trim());
    }
    (title, paragraph.join(" "))
}

/// The text of an ATX heading, one to six hashes and a space, or `None`.
fn heading_text(line: &str) -> Option<String> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    line[hashes..]
        .strip_prefix(' ')
        .map(|text| text.trim().to_string())
}

/// One regrouped envelope section before it is served.
#[derive(Clone)]
struct Group {
    start: u64,
    end: u64,
    docs: Vec<Value>,
    cases: Vec<Value>,
    files: Vec<Value>,
    provenance: Vec<Value>,
    stale: bool,
}

impl Group {
    fn absorb(&mut self, other: &Group) {
        for fence in &other.docs {
            push_unique(&mut self.docs, fence, |fence| fence["lines"].clone());
        }
        for case in &other.cases {
            push_unique(&mut self.cases, case, |case| {
                json!([case["name"], case["lines"]])
            });
        }
        for file in &other.files {
            push_unique(&mut self.files, file, |file| {
                json!([file["path"], file["lines"]])
            });
        }
        self.provenance.extend(other.provenance.iter().cloned());
        self.stale = self.stale || other.stale;
    }
}

fn push_unique(into: &mut Vec<Value>, value: &Value, key: impl Fn(&Value) -> Value) {
    let identity = key(value);
    if into.iter().any(|held| key(held) == identity) {
        return;
    }
    into.push(value.clone());
}

/// Regroup the document's one-section-per-file-ref shape into prose shape.
///
/// Entries sharing an identical line range are one section of prose, so they
/// merge: their files concatenate deduplicated by path and lines, the merged
/// status is stale when any constituent is, and every constituent's provenance
/// record is kept. A group that owns no file and sits strictly inside exactly
/// one other section then joins it, carrying its cases, its files, and its
/// staleness, because a guarantee that arrives without its provenance reads
/// fresher than the store knows it to be. A containment that is ambiguous, one
/// range inside two others, joins nothing and stands as its own section.
fn build_sections(
    store: &Store,
    blobs: &BTreeMap<String, String>,
    anchors: &BTreeMap<(u64, u64), u64>,
    module: &str,
    module_value: &Value,
) -> Result<Vec<Value>> {
    let empty: Vec<Value> = Vec::new();
    let sections = module_value["sections"].as_array().unwrap_or(&empty);
    let mut groups: Vec<Group> = Vec::new();
    for section in sections {
        let start = section["lines"][0].as_u64().unwrap_or(0);
        let end = section["lines"][1].as_u64().unwrap_or(0);
        let incoming = Group {
            start,
            end,
            docs: section["docs"].as_array().cloned().unwrap_or_default(),
            cases: section["cases"].as_array().cloned().unwrap_or_default(),
            files: section["files"].as_array().cloned().unwrap_or_default(),
            provenance: vec![section["provenance"].clone()],
            stale: section["referenceStatus"] == json!("stale"),
        };
        match groups.iter_mut().find(|held| held.start == start && held.end == end) {
            Some(held) => held.absorb(&incoming),
            None => groups.push(incoming),
        }
    }

    let joins: Vec<(usize, usize)> = groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.files.is_empty())
        .filter_map(|(index, group)| {
            let mut containers = groups.iter().enumerate().filter(|(other, candidate)| {
                *other != index
                    && !candidate.files.is_empty()
                    && candidate.start <= group.start
                    && group.end <= candidate.end
            });
            let host = containers.next()?;
            match containers.next() {
                Some(_) => None,
                None => Some((index, host.0)),
            }
        })
        .collect();
    for (joined, host) in &joins {
        let carried = groups[*joined].clone();
        groups[*host].absorb(&carried);
    }
    let joined: Vec<usize> = joins.iter().map(|(index, _)| *index).collect();

    let mut out: Vec<Group> = Vec::new();
    for (index, group) in groups.into_iter().enumerate() {
        if joined.contains(&index) {
            continue;
        }
        out.push(group);
    }
    out.sort_by_key(|group| (group.start, group.end));

    let mut served: Vec<Value> = Vec::new();
    for group in &out {
        let mut files: Vec<Value> = Vec::new();
        for file in &group.files {
            files.push(with_excerpt(store, blobs, file)?);
        }
        let mut fences: Vec<Value> = Vec::new();
        for fence in &group.docs {
            let anchor = fence_anchor(anchors, fence).unwrap_or(group.start);
            fences.push(json!({
                "lines": fence["lines"],
                "markdown": render_fence(fence),
                "sources": fence_sources(store, blobs, sections, anchor)?,
            }));
        }
        served.push(json!({
            "cases": group.cases,
            "fences": fences,
            "files": files,
            "id": format!("{module}-{}-{}", group.start, group.end),
            "lines": [group.start, group.end],
            "markdown": render_fences(&fences),
            "provenance": group.provenance,
            "referenceStatus": if group.stale { "stale" } else { "fresh" },
        }));
    }
    Ok(served)
}

/// One file reference with the bytes it claims: the committed blob's span at the
/// reference's recorded head, the whole file when the claim is whole, verbatim.
/// A blob the store cannot serve contributes an empty excerpt rather than bytes
/// read from a working tree nobody claimed.
fn with_excerpt(store: &Store, blobs: &BTreeMap<String, String>, file: &Value) -> Result<Value> {
    let path = file["path"].as_str().unwrap_or_default();
    let Some(blob) = blobs.get(path).filter(|blob| has_object(store, blob)) else {
        let mut served = file.clone();
        served["excerpt"] = json!("");
        return Ok(served);
    };
    let bytes = get_blob(store, blob)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let excerpt = if file["claim"] == json!("whole") {
        text
    } else {
        span(
            &text,
            file["lines"][0].as_u64().unwrap_or(0),
            file["lines"][1].as_u64().unwrap_or(0),
        )
    };
    let mut served = file.clone();
    served["excerpt"] = json!(excerpt);
    Ok(served)
}

/// The 1-based inclusive line span of a text, with every line's terminator kept
/// exactly as the committed bytes carry it.
fn span(text: &str, start: u64, end: u64) -> String {
    if start == 0 || end < start {
        return String::new();
    }
    text.split_inclusive('\n')
        .skip((start - 1) as usize)
        .take((end - start + 1) as usize)
        .collect()
}

/// The semantic line a docs fence sits at, looked up by the physical range the
/// document serves it under.
///
/// Docs `lines` are physical prompt coordinates and every attribution range is
/// semantic, so resolution needs the fence's anchor: the semantic line the fence
/// was cut out of. The committed prompt's own split carries it. A fence the split
/// cannot be matched against, which is what a document read off working-tree
/// bytes yields, resolves at its section's start rather than inventing a line.
fn fence_anchor(anchors: &BTreeMap<(u64, u64), u64>, fence: &Value) -> Option<u64> {
    let start = fence["lines"][0].as_u64()?;
    let end = fence["lines"][1].as_u64()?;
    anchors.get(&(start, end)).copied()
}

/// Every attribution entry whose prompt range contains one fence, narrowest
/// claim first.
///
/// Resolution runs over the module's whole entry set, not the entries of the
/// envelope section the fence happens to sit in, because a wider law and a
/// narrower file claim can both speak about the same paragraph and a hover that
/// answers with only one of them answers a question nobody asked. The order is
/// span length ascending, then path, then start line, then note, which is total
/// over any entry set. Each source carries the entry's files with their
/// excerpts, exactly as section files do.
fn fence_sources(
    store: &Store,
    blobs: &BTreeMap<String, String>,
    entries: &[Value],
    anchor: u64,
) -> Result<Vec<Value>> {
    let mut hits: Vec<&Value> = entries
        .iter()
        .filter(|entry| {
            let start = entry["lines"][0].as_u64().unwrap_or(0);
            let end = entry["lines"][1].as_u64().unwrap_or(0);
            start <= anchor && anchor <= end
        })
        .collect();
    hits.sort_by_key(|entry| entry_order(entry));
    let empty: Vec<Value> = Vec::new();
    let mut served: Vec<Value> = Vec::new();
    for entry in hits {
        let mut files: Vec<Value> = Vec::new();
        for file in entry["files"].as_array().unwrap_or(&empty) {
            files.push(with_excerpt(store, blobs, file)?);
        }
        served.push(json!({
            "files": files,
            "lines": entry["lines"],
            "note": entry["note"],
            "referenceStatus": entry["referenceStatus"],
        }));
    }
    Ok(served)
}

/// The sort key of one attribution entry as a fence source: span length, then
/// path, then start line, then note. A law owns no file and sorts under the
/// empty path.
fn entry_order(entry: &Value) -> (u64, String, u64, String) {
    let start = entry["lines"][0].as_u64().unwrap_or(0);
    let end = entry["lines"][1].as_u64().unwrap_or(0);
    let path = entry["files"][0]["path"].as_str().unwrap_or_default().to_string();
    let note = entry["note"].as_str().unwrap_or_default().to_string();
    (end.saturating_sub(start), path, start, note)
}

/// The section's markdown: its already-rendered fences in order, one blank line
/// apart. The section text and the per-fence text are the same bytes in the same
/// order because the section text is built from the fence list, never rendered a
/// second time.
fn render_fences(fences: &[Value]) -> String {
    fences
        .iter()
        .map(|fence| fence["markdown"].as_str().unwrap_or_default())
        .collect::<Vec<&str>>()
        .join("\n")
}

/// One docs payload as CommonMark plus GFM.
///
/// A docs fence body passes through as the prose it already is. A note or a
/// warning is a GFM alert blockquote. An example is a fenced code block whose
/// info string names its language and its title, and whose fence run is one
/// backtick longer than the longest run inside the body, so an example that
/// itself contains fences nests without truncation.
pub fn render_fence(fence: &Value) -> String {
    let body = fence["body"].as_str().unwrap_or_default();
    match fence["directive"].as_str().unwrap_or_default() {
        "note" => alert("NOTE", body),
        "warning" => alert("WARNING", body),
        "example" => code_block(&fence["attrs"], body),
        _ => block(body),
    }
}

/// A block of prose, always ending in exactly one newline.
fn block(body: &str) -> String {
    let trimmed = body.trim_end_matches('\n');
    if trimmed.is_empty() {
        return String::new();
    }
    format!("{trimmed}\n")
}

fn alert(kind: &str, body: &str) -> String {
    let mut out = format!("> [!{kind}]\n");
    for line in body.trim_end_matches('\n').lines() {
        if line.trim().is_empty() {
            out.push_str(">\n");
        } else {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn code_block(attrs: &Value, body: &str) -> String {
    let mut info: Vec<String> = Vec::new();
    if let Some(lang) = attrs["lang"].as_str().filter(|lang| !lang.is_empty()) {
        info.push(lang.to_string());
    }
    if let Some(name) = attrs["name"].as_str().filter(|name| !name.is_empty()) {
        info.push(format!("title=\"{name}\""));
    }
    let run = "`".repeat(longest_backtick_run(body).max(2) + 1);
    let body = body.trim_end_matches('\n');
    format!("{run}{}\n{body}\n{run}\n", info.join(" "))
}

fn longest_backtick_run(body: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for character in body.chars() {
        if character == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}
