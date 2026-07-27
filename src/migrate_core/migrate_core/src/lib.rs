//! Migrate core: the audit classifier, the sanction report, and the migration plan.
//!
//! The pure brain of the one-shot ledger migration. It reads the legacy journal
//! as data, classifies how faithfully each file's history can be reconstructed,
//! renders the audit report the maintainer sanctions, and assembles the
//! content-addressed objects the migrated store is built from. No filesystem, no
//! clock, no randomness: the same inputs always produce the same bytes.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use store_hash::ObjectKind;
use store_objects::{
    Event, EventPayload, LegacyClassification, LegacyFields, ModuleState, RootEntry, Snapshot,
    StateRef,
};

#[cfg(test)]
mod tests;

const REPORT_HEADER: &str = "napl migrate audit v1";

const VERDICT_CLEAN: &str = "verdict clean";

const VERDICT_ANOMALIES: &str = "verdict anomalies";

const CORRUPT_KEY_PREFIX: &str = "line:";

const CURRENT_STATE_ONLY_TOKEN: &str = "current-state-only";

/// One file's recorded before and after hashes inside one journal entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStep {
    /// The generated file's path, as the ledger recorded it.
    pub path: String,
    /// The recorded hash before the step, absent at a creation.
    pub hash_before: Option<String>,
    /// The recorded hash after the step, absent at a deletion.
    pub hash_after: Option<String>,
}

/// One parseable journal line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    /// The one-based line number in the journal file.
    pub line: u64,
    /// The entry's recorded gen number.
    pub gen: u64,
    /// The module the entry belongs to.
    pub module: String,
    /// The target, present only where the entry recorded one.
    pub target: Option<String>,
    /// The entry's per-file steps, in recorded order.
    pub files: Vec<FileStep>,
    /// The line's exact original text, without its terminating newline.
    pub raw: String,
}

/// One journal line that could not be read as an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorruptLine {
    /// The one-based line number in the journal file.
    pub line: u64,
    /// The line's exact original text, without its terminating newline.
    pub raw: String,
}

/// A whole parsed journal: its entries and its corrupt lines, in line order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedJournal {
    /// The parseable entries, in ascending line order.
    pub entries: Vec<JournalEntry>,
    /// The corrupt lines, in ascending line order.
    pub corrupt: Vec<CorruptLine>,
}

/// One step of a single path's chain, carrying the entry's gen number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainStep {
    /// The gen number of the entry the step came from.
    pub gen: u64,
    /// The recorded hash before the step.
    pub hash_before: Option<String>,
    /// The recorded hash after the step.
    pub hash_after: Option<String>,
}

/// The audit of a whole journal against the current working files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditResult {
    /// The count of parseable entries.
    pub entries: u64,
    /// The one-based line numbers of corrupt lines, ascending.
    pub corrupt_lines: Vec<u64>,
    /// Each distinct path mapped to its chain classification, in sorted order.
    pub chains: BTreeMap<String, LegacyClassification>,
    /// The inventory modules named by no parseable entry, ascending and deduplicated.
    pub current_state_only: Vec<String>,
}

/// A built object: its content-addressed name and its full envelope bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedObject {
    /// The object's SHA-256 name.
    pub name: String,
    /// The object's full envelope bytes, ready to write.
    pub envelope: Vec<u8>,
}

/// Every object the migration writes, plus the name its `HEAD` is set to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedStore {
    /// Every object to write, keyed by name to its envelope bytes.
    pub objects: BTreeMap<String, Vec<u8>>,
    /// The name of the final snapshot.
    pub head: String,
}

/// Whether a live migration may proceed against the sanctioned audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrateDecision {
    /// The live ledger is no worse than the sanctioned report anywhere.
    Proceed,
    /// The live ledger is worse at these keys, in ascending byte order.
    Abort(Vec<String>),
}

/// Read a legacy journal's text into its entries and its corrupt lines.
pub fn parse_journal(text: &str) -> ParsedJournal {
    let mut entries = Vec::new();
    let mut corrupt = Vec::new();
    if text.is_empty() {
        return ParsedJournal { entries, corrupt };
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    for (index, raw) in body.split('\n').enumerate() {
        let line = index as u64 + 1;
        match parse_entry(line, raw) {
            Some(entry) => entries.push(entry),
            None => corrupt.push(CorruptLine {
                line,
                raw: raw.to_string(),
            }),
        }
    }
    ParsedJournal { entries, corrupt }
}

fn parse_entry(line: u64, raw: &str) -> Option<JournalEntry> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let object = value.as_object()?;
    let gen = object.get("gen")?.as_u64()?;
    let module = object.get("module")?.as_str()?;
    if module.is_empty() {
        return None;
    }
    let recorded = object.get("files")?.as_array()?;
    let mut files = Vec::with_capacity(recorded.len());
    for item in recorded {
        let file = item.as_object()?;
        let path = file.get("path")?.as_str()?.to_string();
        let hash_before = parse_hash_field(file.get("hashBefore"))?;
        let hash_after = parse_hash_field(file.get("hashAfter"))?;
        files.push(FileStep {
            path,
            hash_before,
            hash_after,
        });
    }
    let target = object
        .get("target")
        .and_then(Value::as_str)
        .map(str::to_string);
    Some(JournalEntry {
        line,
        gen,
        module: module.to_string(),
        target,
        files,
        raw: raw.to_string(),
    })
}

fn parse_hash_field(field: Option<&Value>) -> Option<Option<String>> {
    match field {
        Some(Value::Null) => Some(None),
        Some(Value::String(text)) => Some(Some(text.clone())),
        Some(_) | None => None,
    }
}

/// The total severity order the classifier and the abort comparison share.
pub fn classification_severity(classification: LegacyClassification) -> u8 {
    match classification {
        LegacyClassification::Exact => 0,
        LegacyClassification::MissingPrefix => 1,
        LegacyClassification::InconsistentBefore => 2,
        LegacyClassification::InconsistentAfter => 3,
        LegacyClassification::Unreconstructable => 4,
    }
}

fn worse(left: LegacyClassification, right: LegacyClassification) -> LegacyClassification {
    if classification_severity(right) > classification_severity(left) {
        right
    } else {
        left
    }
}

/// Classify one path's chain against the file's current hash, taking the worst
/// condition that holds. A path chain is never unreconstructable.
pub fn classify_chain(steps: &[ChainStep], current_hash: Option<&str>) -> LegacyClassification {
    let mut result = LegacyClassification::Exact;
    let first = match steps.first() {
        Some(step) => step,
        None => return result,
    };
    if first.hash_before.is_some() {
        result = worse(result, LegacyClassification::MissingPrefix);
    }
    for pair in steps.windows(2) {
        if pair[1].hash_before != pair[0].hash_after {
            result = worse(result, LegacyClassification::InconsistentBefore);
        }
    }
    let last = &steps[steps.len() - 1];
    if last.hash_after.as_deref() != current_hash {
        result = worse(result, LegacyClassification::InconsistentAfter);
    }
    result
}

/// Audit a parsed journal against the current working files' hashes.
pub fn audit(
    journal: &ParsedJournal,
    current_hashes: &BTreeMap<String, String>,
    inventory: &BTreeSet<String>,
) -> AuditResult {
    let mut grouped: BTreeMap<String, Vec<ChainStep>> = BTreeMap::new();
    for entry in &journal.entries {
        for file in &entry.files {
            grouped
                .entry(file.path.clone())
                .or_default()
                .push(ChainStep {
                    gen: entry.gen,
                    hash_before: file.hash_before.clone(),
                    hash_after: file.hash_after.clone(),
                });
        }
    }
    let mut chains = BTreeMap::new();
    for (path, mut steps) in grouped {
        steps.sort_by_key(|step| step.gen);
        let current = current_hashes.get(&path).map(String::as_str);
        let classification = classify_chain(&steps, current);
        chains.insert(path, classification);
    }
    let recorded: BTreeSet<&str> = journal
        .entries
        .iter()
        .map(|entry| entry.module.as_str())
        .collect();
    let current_state_only = inventory
        .iter()
        .filter(|module| !recorded.contains(module.as_str()))
        .cloned()
        .collect();
    AuditResult {
        entries: journal.entries.len() as u64,
        corrupt_lines: journal.corrupt.iter().map(|line| line.line).collect(),
        chains,
        current_state_only,
    }
}

fn wire_token(classification: LegacyClassification) -> &'static str {
    match classification {
        LegacyClassification::Exact => "exact",
        LegacyClassification::MissingPrefix => "missing-prefix",
        LegacyClassification::InconsistentBefore => "inconsistent-before",
        LegacyClassification::InconsistentAfter => "inconsistent-after",
        LegacyClassification::Unreconstructable => "unreconstructable",
    }
}

/// Render the maintainer's sanction artifact, deterministic and fully sorted.
pub fn render_audit_report(result: &AuditResult) -> String {
    let corrupt_count = result.corrupt_lines.len() as u64;
    let chain_count = result.chains.len() as u64 + corrupt_count;

    let mut counts: BTreeMap<u8, u64> = BTreeMap::new();
    for classification in result.chains.values() {
        *counts
            .entry(classification_severity(*classification))
            .or_insert(0) += 1;
    }

    let mut out = String::new();
    out.push_str(REPORT_HEADER);
    out.push('\n');
    out.push_str(&format!("entries {}\n", result.entries));
    out.push_str(&format!("corrupt-lines {corrupt_count}\n"));
    out.push_str(&format!("chains {chain_count}\n"));
    for class in [
        LegacyClassification::Exact,
        LegacyClassification::MissingPrefix,
        LegacyClassification::InconsistentBefore,
        LegacyClassification::InconsistentAfter,
    ] {
        let count = counts
            .get(&classification_severity(class))
            .copied()
            .unwrap_or(0);
        out.push_str(&format!("{} {count}\n", wire_token(class)));
    }
    out.push_str(&format!(
        "{} {corrupt_count}\n",
        wire_token(LegacyClassification::Unreconstructable)
    ));
    out.push('\n');

    let mut anomalies: Vec<String> = Vec::new();
    for (path, classification) in &result.chains {
        if *classification != LegacyClassification::Exact {
            anomalies.push(format!("{} {path}", wire_token(*classification)));
        }
    }
    for line in &result.corrupt_lines {
        anomalies.push(format!(
            "{} {CORRUPT_KEY_PREFIX}{line}",
            wire_token(LegacyClassification::Unreconstructable)
        ));
    }
    anomalies.sort();
    let mut scars: Vec<&str> = result
        .current_state_only
        .iter()
        .map(String::as_str)
        .collect();
    scars.sort_unstable();
    let verdict = if anomalies.is_empty() && scars.is_empty() {
        VERDICT_CLEAN
    } else {
        VERDICT_ANOMALIES
    };
    for anomaly in anomalies {
        out.push_str(&anomaly);
        out.push('\n');
    }
    for module in scars {
        out.push_str(&format!("{CURRENT_STATE_ONLY_TOKEN} {module}\n"));
    }
    out.push_str(verdict);
    out.push('\n');
    out
}

/// Frame one verbatim journal line as a blob object.
pub fn line_blob(raw_line: &str) -> StagedObject {
    let payload = raw_line.as_bytes();
    StagedObject {
        name: store_hash::object_name(ObjectKind::Blob, payload),
        envelope: store_hash::envelope_bytes(ObjectKind::Blob, payload),
    }
}

/// Build the legacy event for one journal line. No historical module-state can
/// be reconstructed, so both state sides carry the unknown sentinel.
pub fn legacy_event(
    module: &str,
    target: Option<&str>,
    ordinal: u64,
    classification: LegacyClassification,
    original_line: &str,
    timestamp: &str,
    parents: Vec<String>,
) -> Event {
    Event {
        parents,
        module: module.to_string(),
        target: target.map(str::to_string),
        ordinal,
        timestamp: timestamp.to_string(),
        engine: String::new(),
        state_before: Some(StateRef::Unknown),
        state_after: Some(StateRef::Unknown),
        payload: EventPayload::Legacy(LegacyFields {
            original_line: original_line.to_string(),
            classification,
        }),
        attempt_id: None,
    }
}

fn framed<T: serde::Serialize>(kind: ObjectKind, value: &T) -> StagedObject {
    let json = serde_json::to_value(value).expect("store object serializes to JSON");
    let payload = store_hash::canonical_json(&json);
    StagedObject {
        name: store_hash::object_name(kind, &payload),
        envelope: store_hash::envelope_bytes(kind, &payload),
    }
}

/// Frame an event as its canonical-JSON object.
pub fn event_object(event: &Event) -> StagedObject {
    framed(ObjectKind::Event, event)
}

/// Frame a module-state as its canonical-JSON object.
pub fn module_state_object(state: &ModuleState) -> StagedObject {
    framed(ObjectKind::ModuleState, state)
}

/// Frame a snapshot as its canonical-JSON object.
pub fn snapshot_object(snapshot: &Snapshot) -> StagedObject {
    framed(ObjectKind::Snapshot, snapshot)
}

fn entry_classification(entry: &JournalEntry, audit: &AuditResult) -> LegacyClassification {
    let mut result = LegacyClassification::Exact;
    for file in &entry.files {
        if let Some(classification) = audit.chains.get(&file.path) {
            result = worse(result, *classification);
        }
    }
    result
}

fn entry_timestamp(raw: &str) -> String {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|value| {
            value
                .get("timestamp")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default()
}

/// Assemble every object the migrated store is built from, plus its `HEAD`. A
/// seeded module with no legacy event roots its `event_head` at `genesis_parent`.
pub fn build_staged_store(
    journal: &ParsedJournal,
    audit: &AuditResult,
    seeds: &BTreeMap<String, ModuleState>,
    genesis_parent: &str,
) -> StagedStore {
    let mut objects: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut heads: BTreeMap<String, String> = BTreeMap::new();
    let mut greatest_gen = 0u64;

    for entry in &journal.entries {
        let blob = line_blob(&entry.raw);
        objects.insert(blob.name.clone(), blob.envelope);
        let parents = match heads.get(&entry.module) {
            Some(head) => vec![head.clone()],
            None => Vec::new(),
        };
        let event = legacy_event(
            &entry.module,
            entry.target.as_deref(),
            entry.gen,
            entry_classification(entry, audit),
            &blob.name,
            &entry_timestamp(&entry.raw),
            parents,
        );
        let staged = event_object(&event);
        objects.insert(staged.name.clone(), staged.envelope);
        heads.insert(entry.module.clone(), staged.name);
        if entry.gen > greatest_gen {
            greatest_gen = entry.gen;
        }
    }

    for corrupt in &journal.corrupt {
        let blob = line_blob(&corrupt.raw);
        objects.insert(blob.name.clone(), blob.envelope);
    }

    let mut root: BTreeMap<String, RootEntry> = BTreeMap::new();
    for (module, state) in seeds {
        let staged = module_state_object(state);
        objects.insert(staged.name.clone(), staged.envelope);
        let event_head = heads
            .get(module)
            .cloned()
            .unwrap_or_else(|| genesis_parent.to_string());
        root.insert(
            module.clone(),
            RootEntry {
                module_state: staged.name,
                event_head,
            },
        );
    }

    let seq = if journal.entries.is_empty() {
        1
    } else {
        greatest_gen
    };
    let snapshot = Snapshot {
        parents: vec![genesis_parent.to_string()],
        seq,
        root,
    };
    let staged = snapshot_object(&snapshot);
    objects.insert(staged.name.clone(), staged.envelope);

    StagedStore {
        objects,
        head: staged.name,
    }
}

/// Decide whether a live migration may proceed against a sanctioned audit.
pub fn compare_to_sanctioned(current: &AuditResult, sanctioned: &AuditResult) -> MigrateDecision {
    let mut offending: Vec<String> = Vec::new();
    for (path, classification) in &current.chains {
        let allowed = sanctioned
            .chains
            .get(path)
            .copied()
            .unwrap_or(LegacyClassification::Exact);
        if classification_severity(*classification) > classification_severity(allowed) {
            offending.push(path.clone());
        }
    }
    for line in &current.corrupt_lines {
        if !sanctioned.corrupt_lines.contains(line) {
            offending.push(format!("{CORRUPT_KEY_PREFIX}{line}"));
        }
    }
    for module in &current.current_state_only {
        if !sanctioned.current_state_only.contains(module) {
            offending.push(format!("{CURRENT_STATE_ONLY_TOKEN}:{module}"));
        }
    }
    if offending.is_empty() {
        return MigrateDecision::Proceed;
    }
    offending.sort();
    MigrateDecision::Abort(offending)
}
