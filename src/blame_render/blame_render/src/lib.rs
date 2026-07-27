use std::collections::BTreeMap;

use blame::BlameLine;
use schemas_journal::{JournalEntry, JournalMode};
use store_objects::{EventPayload, GenMode};
use store_reduce::ObjectProvider;

/// Map a journal mode to its lowercase label.
pub fn mode_str(mode: JournalMode) -> &'static str {
    match mode {
        JournalMode::Full => "full",
        JournalMode::Incremental => "incremental",
        JournalMode::Reconcile => "reconcile",
        JournalMode::Move => "move",
    }
}

/// Render one blame row.
pub fn format_blame_row(entry: &BlameLine) -> String {
    format!(
        "gen #{}  {}  {}  {}",
        entry.gen, entry.timestamp, entry.module, entry.text
    )
}

/// Explain why a line exists.
pub fn why_line(prompt_diff: &str) -> String {
    let line = blame::first_prompt_diff_line(prompt_diff);
    if line.is_empty() {
        "initial generation".to_string()
    } else {
        line
    }
}

/// The result of rendering a single-generation blame summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameGenRender {
    pub text: String,
    pub exit_code: i32,
}

/// Render the single-generation summary for `napl blame --gen <n>`.
pub fn render_blame_gen(entries: &[JournalEntry], gen: i64) -> BlameGenRender {
    let Some(entry) = entries.iter().find(|e| e.gen == gen) else {
        return BlameGenRender {
            text: format!("napl blame: no journal entry for gen #{gen}"),
            exit_code: 1,
        };
    };

    let mut lines: Vec<String> = Vec::new();

    lines.push(format!(
        "gen #{}  {}  {} ({})  mode: {}",
        entry.gen,
        entry.timestamp,
        entry.module,
        entry.target,
        mode_str(entry.mode)
    ));
    lines.push(String::new());
    lines.push("prompt edit:".to_string());

    if entry.prompt_diff.trim().is_empty() {
        lines.push("  initial generation".to_string());
    } else {
        for piece in entry.prompt_diff.split('\n') {
            lines.push(format!("  {piece}"));
        }
    }

    lines.push(String::new());
    lines.push("files touched:".to_string());

    if entry.files.is_empty() {
        lines.push("  (none)".to_string());
    } else {
        for file in &entry.files {
            lines.push(format!("  {}", file.path));
        }
    }

    BlameGenRender {
        text: lines.join("\n"),
        exit_code: 0,
    }
}

fn store_mode_label(payload: &EventPayload) -> &'static str {
    match payload {
        EventPayload::Gen(fields) => match fields.mode {
            GenMode::Full => "full",
            GenMode::Incremental => "incremental",
            GenMode::Force => "full",
        },
        EventPayload::Reword(_) => "reword",
        EventPayload::Reconcile(_) => "reconcile",
        EventPayload::Move(_) => "move",
        EventPayload::Derivation(_) => "derivation",
        EventPayload::Audit(_) => "audit",
        EventPayload::Revert(_) => "revert",
        EventPayload::Legacy(_) => "legacy",
    }
}

/// The summary the shell prints when no event is committed at an ordinal.
pub fn not_found_gen_render(ordinal: u64) -> BlameGenRender {
    BlameGenRender {
        text: format!("napl blame: no journal entry for gen #{ordinal}"),
        exit_code: 1,
    }
}

fn legacy_prompt_diff<P: ObjectProvider>(provider: &P, name: &str) -> Result<String, String> {
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| format!("missing object {name}"))?;
    let verified =
        store_hash::verify_object(name, &bytes).map_err(|error| error.to_string())?;
    if !matches!(verified.kind, store_hash::ObjectKind::Blob) {
        return Err(format!("object {name} is not a blob"));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&verified.payload).map_err(|error| error.to_string())?;
    Ok(value
        .get("promptDiff")
        .and_then(|field| field.as_str())
        .unwrap_or_default()
        .to_string())
}

/// Render one gen's prompt-diff string, reconstructed from the store with the
/// same pure function the retired journal writer recorded it with, or recovered
/// verbatim from the stored journal line of a legacy event.
pub fn render_prompt_diff<P: ObjectProvider>(
    provider: &P,
    ordinal: u64,
) -> Result<String, String> {
    let Some(event) =
        store_reduce::event_by_ordinal(provider, ordinal).map_err(|error| error.to_string())?
    else {
        return Ok(String::new());
    };

    if let EventPayload::Legacy(fields) = &event.payload {
        return legacy_prompt_diff(provider, &fields.original_line);
    }

    let target = event.target.as_deref().unwrap_or("");
    let before = store_reduce::state_view(provider, event.state_before.as_ref(), target)
        .map_err(|error| error.to_string())?;
    let after = store_reduce::state_view(provider, event.state_after.as_ref(), target)
        .map_err(|error| error.to_string())?;
    if before.legacy_partial || after.legacy_partial {
        return Ok(String::new());
    }

    let prior = match event.state_before {
        Some(_) => Some(before.prompt.as_str()),
        None => None,
    };
    Ok(gen_prompt_diff::compute_prompt_diff(prior, &after.prompt))
}

/// Render the single-gen summary for the event at an ordinal, or `None` when
/// the store commits no event there.
pub fn render_gen<P: ObjectProvider>(
    provider: &P,
    ordinal: u64,
) -> Result<Option<BlameGenRender>, String> {
    let Some(event) =
        store_reduce::event_by_ordinal(provider, ordinal).map_err(|error| error.to_string())?
    else {
        return Ok(None);
    };

    let target = event.target.as_deref().unwrap_or("");
    let before = store_reduce::state_view(provider, event.state_before.as_ref(), target)
        .map_err(|error| error.to_string())?;
    let after = store_reduce::state_view(provider, event.state_after.as_ref(), target)
        .map_err(|error| error.to_string())?;

    let mut merged: BTreeMap<String, store_tree::Tree> = before.tree_objects;
    merged.extend(after.tree_objects);
    let changes = store_tree::diff_trees(
        before.generated_tree.as_deref(),
        after.generated_tree.as_deref(),
        &merged,
    )
    .map_err(|error| error.to_string())?;

    let prompt_diff = render_prompt_diff(provider, ordinal)?;

    let mut lines: Vec<String> = Vec::new();

    lines.push(format!(
        "gen #{}  {}  {} ({})  mode: {}",
        event.ordinal,
        event.timestamp,
        event.module,
        target,
        store_mode_label(&event.payload)
    ));
    lines.push(String::new());
    lines.push("prompt edit:".to_string());

    if prompt_diff.trim().is_empty() {
        lines.push("  initial generation".to_string());
    } else {
        for piece in prompt_diff.split('\n') {
            lines.push(format!("  {piece}"));
        }
    }

    lines.push(String::new());
    lines.push("files touched:".to_string());

    if changes.is_empty() {
        lines.push("  (none)".to_string());
    } else {
        for change in &changes {
            let path = match change {
                store_tree::TreeChange::Added { path, .. }
                | store_tree::TreeChange::Removed { path, .. }
                | store_tree::TreeChange::Modified { path, .. } => path,
            };
            lines.push(format!("  {path}"));
        }
    }

    Ok(Some(BlameGenRender {
        text: lines.join("\n"),
        exit_code: 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_journal::JournalFile;
    use store_objects::{
        AuditFields, DerivationFields, DerivationOutcome, GenFields, GenOutcome,
        LegacyClassification, LegacyFields, MoveFields, ReconcileFields, RevertFields,
        RewordFields, StateRef,
    };

    fn entry(
        gen: i64,
        prompt_diff: &str,
        mode: JournalMode,
        files: Vec<JournalFile>,
    ) -> JournalEntry {
        JournalEntry {
            gen,
            timestamp: "2026-07-24T00:00:00.000Z".to_string(),
            module: "greeting".to_string(),
            target: "typescript".to_string(),
            prompt_hash: "hash".to_string(),
            prompt_diff: prompt_diff.to_string(),
            mode,
            files,
        }
    }

    fn file(path: &str) -> JournalFile {
        JournalFile {
            path: path.to_string(),
            patch: String::new(),
            hash_before: None,
            hash_after: "hash".to_string(),
        }
    }

    const MODULE: &str = "greeting";
    const TARGET: &str = "rust";
    const TIMESTAMP: &str = "2026-07-26T00:00:00Z";
    const ENGINE: &str = "napl-test";
    const PROMPT: &str = "The greeting module.\n";
    const REWORDED_PROMPT: &str = "The greeting module, restated for clarity.\n";
    const ABSENT_PARENT: &str =
        "0000000000000000000000000000000000000000000000000000000000000000";
    const SAMPLE_HASH: &str =
        "1111111111111111111111111111111111111111111111111111111111111111";

    struct MapProvider {
        objects: BTreeMap<String, Vec<u8>>,
        head: Option<String>,
    }

    impl ObjectProvider for MapProvider {
        fn object_bytes(&self, hash: &str) -> Option<Vec<u8>> {
            self.objects.get(hash).cloned()
        }

        fn head_snapshot_hash(&self) -> Option<String> {
            self.head.clone()
        }
    }

    struct Builder {
        objects: BTreeMap<String, Vec<u8>>,
    }

    fn builder() -> Builder {
        Builder {
            objects: BTreeMap::new(),
        }
    }

    impl Builder {
        fn publish(&mut self, kind: store_hash::ObjectKind, payload: Vec<u8>) -> String {
            let name = store_hash::object_name(kind, &payload);
            self.objects
                .insert(name.clone(), store_hash::envelope_bytes(kind, &payload));
            name
        }

        fn publish_blob(&mut self, payload: &[u8]) -> String {
            self.publish(store_hash::ObjectKind::Blob, payload.to_vec())
        }

        fn publish_json(
            &mut self,
            kind: store_hash::ObjectKind,
            value: &serde_json::Value,
        ) -> String {
            self.publish(kind, store_hash::canonical_json(value))
        }

        fn provider(self, head: String) -> MapProvider {
            MapProvider {
                objects: self.objects,
                head: Some(head),
            }
        }
    }

    fn gen_payload(mode: GenMode) -> EventPayload {
        EventPayload::Gen(GenFields {
            mode,
            outcome: GenOutcome::Ok,
            attempts: 1,
            task_bundle: SAMPLE_HASH.to_string(),
            diagnostics: Vec::new(),
            provenance: None,
            usage: Vec::new(),
        })
    }

    fn build_state(
        builder: &mut Builder,
        prompt_blob: &str,
        files: &[(&str, &str)],
    ) -> String {
        let block_index = builder.publish_blob(b"block index\n");
        let tree_files: Vec<store_tree::TreeFile> = files
            .iter()
            .map(|(path, body)| store_tree::TreeFile {
                path: (*path).to_string(),
                hash: builder.publish_blob(body.as_bytes()),
                mode: store_tree::FILE_MODE,
            })
            .collect();
        let built = store_tree::build_tree(&tree_files).expect("the fixture tree builds");
        for tree in built.objects.values() {
            builder.publish_json(
                store_hash::ObjectKind::Tree,
                &serde_json::to_value(tree).expect("a tree serializes"),
            );
        }
        let state = store_objects::ModuleState {
            prompt_blob: prompt_blob.to_string(),
            block_index,
            mapl: None,
            ir: None,
            targets: BTreeMap::from([(
                TARGET.to_string(),
                store_objects::TargetArtifacts {
                    generated_tree: built.root,
                    attribution: None,
                },
            )]),
        };
        let value = serde_json::to_value(&state).expect("a module state serializes");
        builder.publish_json(store_hash::ObjectKind::ModuleState, &value)
    }

    fn publish_event(
        builder: &mut Builder,
        state_before: Option<StateRef>,
        state_after: Option<StateRef>,
        payload: EventPayload,
    ) -> String {
        let event = store_objects::Event {
            parents: Vec::new(),
            module: MODULE.to_string(),
            target: Some(TARGET.to_string()),
            ordinal: 1,
            timestamp: TIMESTAMP.to_string(),
            engine: ENGINE.to_string(),
            state_before,
            state_after,
            payload,
            attempt_id: None,
        };
        let value = serde_json::to_value(&event).expect("an event serializes");
        builder.publish_json(store_hash::ObjectKind::Event, &value)
    }

    fn publish_snapshot(builder: &mut Builder, module_state: &str, event_head: &str) -> String {
        let snapshot = store_objects::Snapshot {
            parents: vec![ABSENT_PARENT.to_string()],
            seq: 1,
            root: BTreeMap::from([(
                MODULE.to_string(),
                store_objects::RootEntry {
                    module_state: module_state.to_string(),
                    event_head: event_head.to_string(),
                },
            )]),
        };
        let value = serde_json::to_value(&snapshot).expect("a snapshot serializes");
        builder.publish_json(store_hash::ObjectKind::Snapshot, &value)
    }

    fn two_state_fixture(
        before_prompt: &str,
        before_files: &[(&str, &str)],
        after_prompt: &str,
        after_files: &[(&str, &str)],
    ) -> MapProvider {
        let mut builder = builder();
        let before_blob = builder.publish_blob(before_prompt.as_bytes());
        let after_blob = builder.publish_blob(after_prompt.as_bytes());
        let before = build_state(&mut builder, &before_blob, before_files);
        let after = build_state(&mut builder, &after_blob, after_files);
        let event = publish_event(
            &mut builder,
            Some(StateRef::State(before)),
            Some(StateRef::State(after.clone())),
            gen_payload(GenMode::Full),
        );
        let head = publish_snapshot(&mut builder, &after, &event);
        builder.provider(head)
    }

    fn changed_tree_fixture() -> MapProvider {
        two_state_fixture(
            PROMPT,
            &[("greeting.rs", "pub fn greeting() {}\n")],
            PROMPT,
            &[
                ("greeting.rs", "pub fn greeting() -> u8 { 1 }\n"),
                ("extra.rs", "pub fn extra() {}\n"),
            ],
        )
    }

    fn unchanged_tree_fixture() -> MapProvider {
        two_state_fixture(
            PROMPT,
            &[("greeting.rs", "pub fn greeting() {}\n")],
            PROMPT,
            &[("greeting.rs", "pub fn greeting() {}\n")],
        )
    }

    fn changed_prompt_fixture() -> MapProvider {
        two_state_fixture(
            PROMPT,
            &[("greeting.rs", "pub fn greeting() {}\n")],
            REWORDED_PROMPT,
            &[("greeting.rs", "pub fn greeting() {}\n")],
        )
    }

    fn added_from_nothing_fixture() -> MapProvider {
        let mut builder = builder();
        let prompt_blob = builder.publish_blob(PROMPT.as_bytes());
        let after = build_state(
            &mut builder,
            &prompt_blob,
            &[("greeting.rs", "pub fn greeting() {}\n")],
        );
        let event = publish_event(
            &mut builder,
            None,
            Some(StateRef::State(after.clone())),
            gen_payload(GenMode::Full),
        );
        let head = publish_snapshot(&mut builder, &after, &event);
        builder.provider(head)
    }

    fn legacy_fixture() -> (MapProvider, String) {
        let recorded = "@@ -1,2 +1,2 @@\n-the old prompt line\n+the new prompt line\n";
        let line = serde_json::json!({
            "gen": 1,
            "module": MODULE,
            "target": TARGET,
            "promptDiff": recorded,
        });
        let mut builder = builder();
        let original_line = builder.publish_blob(
            serde_json::to_string(&line)
                .expect("the journal line serializes")
                .as_bytes(),
        );
        let prompt_blob = builder.publish_blob(PROMPT.as_bytes());
        let state = build_state(
            &mut builder,
            &prompt_blob,
            &[("greeting.rs", "pub fn greeting() {}\n")],
        );
        let event = publish_event(
            &mut builder,
            Some(StateRef::Unknown),
            Some(StateRef::Unknown),
            EventPayload::Legacy(LegacyFields {
                original_line,
                classification: LegacyClassification::Exact,
            }),
        );
        let head = publish_snapshot(&mut builder, &state, &event);
        (builder.provider(head), recorded.to_string())
    }

    #[test]
    fn mode_str_maps_all_variants() {
        assert_eq!(mode_str(JournalMode::Full), "full");
        assert_eq!(mode_str(JournalMode::Incremental), "incremental");
        assert_eq!(mode_str(JournalMode::Reconcile), "reconcile");
        assert_eq!(mode_str(JournalMode::Move), "move");
    }

    #[test]
    fn format_blame_row_renders_expected_line() {
        let line = BlameLine {
            line: 1,
            gen: 7,
            timestamp: "2026-07-24T00:00:00.000Z".to_string(),
            module: "greeting".to_string(),
            text: "export function greet() {".to_string(),
        };
        assert_eq!(
            format_blame_row(&line),
            "gen #7  2026-07-24T00:00:00.000Z  greeting  export function greet() {"
        );
    }

    #[test]
    fn why_line_empty_diff_returns_initial_generation() {
        assert_eq!(why_line(""), "initial generation");
    }

    #[test]
    fn why_line_non_empty_diff_returns_first_prompt_diff_line() {
        let diff = "--- a\n+++ b\n@@ -1,2 +1,2 @@\n-old line\n+the new behavior line\n";
        assert_eq!(why_line(diff), "the new behavior line");
    }

    #[test]
    fn render_blame_gen_no_matching_entry() {
        let entries = vec![entry(1, "", JournalMode::Full, vec![])];
        let result = render_blame_gen(&entries, 5);
        assert_eq!(result.exit_code, 1);
        assert_eq!(result.text, "napl blame: no journal entry for gen #5");
    }

    #[test]
    fn render_blame_gen_empty_diff_no_files() {
        let entries = vec![entry(1, "", JournalMode::Full, vec![])];
        let result = render_blame_gen(&entries, 1);
        assert_eq!(result.exit_code, 0);
        assert_eq!(
            result.text,
            "gen #1  2026-07-24T00:00:00.000Z  greeting (typescript)  mode: full\n\nprompt edit:\n  initial generation\n\nfiles touched:\n  (none)"
        );
    }

    #[test]
    fn render_blame_gen_whitespace_only_diff_treated_as_empty() {
        let entries = vec![entry(1, "   \n  ", JournalMode::Full, vec![])];
        let result = render_blame_gen(&entries, 1);
        assert!(result.text.contains("prompt edit:\n  initial generation"));
    }

    #[test]
    fn render_blame_gen_multiline_diff_and_files() {
        let diff = "line one\nline two";
        let entries = vec![entry(
            2,
            diff,
            JournalMode::Incremental,
            vec![file("src/a.ts"), file("src/b.ts")],
        )];
        let result = render_blame_gen(&entries, 2);
        assert_eq!(result.exit_code, 0);
        assert_eq!(
            result.text,
            "gen #2  2026-07-24T00:00:00.000Z  greeting (typescript)  mode: incremental\n\nprompt edit:\n  line one\n  line two\n\nfiles touched:\n  src/a.ts\n  src/b.ts"
        );
    }

    #[test]
    fn render_blame_gen_diff_with_trailing_newline_yields_final_blank_prefixed_line() {
        let diff = "line one\n";
        let entries = vec![entry(3, diff, JournalMode::Reconcile, vec![])];
        let result = render_blame_gen(&entries, 3);
        assert!(result.text.contains("prompt edit:\n  line one\n  \n\nfiles touched:"));
    }

    #[test]
    fn store_mode_label_gen_full_is_full() {
        assert_eq!(store_mode_label(&gen_payload(GenMode::Full)), "full");
    }

    #[test]
    fn store_mode_label_gen_incremental_is_incremental() {
        assert_eq!(
            store_mode_label(&gen_payload(GenMode::Incremental)),
            "incremental"
        );
    }

    #[test]
    fn store_mode_label_gen_force_is_full() {
        assert_eq!(store_mode_label(&gen_payload(GenMode::Force)), "full");
    }

    #[test]
    fn store_mode_label_reconcile_is_reconcile() {
        let payload = EventPayload::Reconcile(ReconcileFields {
            drift_summary: "drift".to_string(),
            amendment_bundle: SAMPLE_HASH.to_string(),
        });
        assert_eq!(store_mode_label(&payload), "reconcile");
    }

    #[test]
    fn store_mode_label_move_is_move() {
        let payload = EventPayload::Move(MoveFields {
            context: "renamed prompt".to_string(),
        });
        assert_eq!(store_mode_label(&payload), "move");
    }

    #[test]
    fn store_mode_label_reword_is_reword() {
        let payload = EventPayload::Reword(RewordFields {
            verdict: "accepted".to_string(),
            batch_id: "batch-1".to_string(),
            bundle: SAMPLE_HASH.to_string(),
        });
        assert_eq!(store_mode_label(&payload), "reword");
    }

    #[test]
    fn store_mode_label_derivation_is_derivation() {
        let payload = EventPayload::Derivation(DerivationFields {
            derivation: "mapl".to_string(),
            outcome: DerivationOutcome::Ok,
            attempts: 1,
            error: String::new(),
            diagnostic: None,
            diagnostics: Vec::new(),
            provenance: None,
        });
        assert_eq!(store_mode_label(&payload), "derivation");
    }

    #[test]
    fn store_mode_label_audit_is_audit() {
        let payload = EventPayload::Audit(AuditFields { noop: true });
        assert_eq!(store_mode_label(&payload), "audit");
    }

    #[test]
    fn store_mode_label_revert_is_revert() {
        let payload = EventPayload::Revert(RevertFields {
            reason: "reverted".to_string(),
        });
        assert_eq!(store_mode_label(&payload), "revert");
    }

    #[test]
    fn store_mode_label_legacy_is_legacy() {
        let payload = EventPayload::Legacy(LegacyFields {
            original_line: SAMPLE_HASH.to_string(),
            classification: LegacyClassification::Exact,
        });
        assert_eq!(store_mode_label(&payload), "legacy");
    }

    #[test]
    fn render_gen_missing_event_returns_none() {
        let fixture = unchanged_tree_fixture();
        assert_eq!(render_gen(&fixture, 9), Ok(None));
    }

    #[test]
    fn not_found_gen_render_reports_missing_gen() {
        let render = not_found_gen_render(9);
        assert_eq!(render.text, "napl blame: no journal entry for gen #9");
        assert_eq!(render.exit_code, 1);
    }

    #[test]
    fn render_gen_lists_touched_paths() {
        let fixture = changed_tree_fixture();
        let render = render_gen(&fixture, 1).expect("the fixture renders");
        assert_eq!(
            render,
            Some(BlameGenRender {
                text: "gen #1  2026-07-26T00:00:00Z  greeting (rust)  mode: full\n\nprompt edit:\n  initial generation\n\nfiles touched:\n  extra.rs\n  greeting.rs".to_string(),
                exit_code: 0,
            })
        );
    }

    #[test]
    fn render_gen_without_tree_change_lists_none() {
        let fixture = unchanged_tree_fixture();
        let render = render_gen(&fixture, 1).expect("the fixture renders");
        assert_eq!(
            render,
            Some(BlameGenRender {
                text: "gen #1  2026-07-26T00:00:00Z  greeting (rust)  mode: full\n\nprompt edit:\n  initial generation\n\nfiles touched:\n  (none)".to_string(),
                exit_code: 0,
            })
        );
    }

    #[test]
    fn render_prompt_diff_reconstructs_changed_prompt_bodies() {
        let fixture = changed_prompt_fixture();
        assert_eq!(
            render_prompt_diff(&fixture, 1),
            Ok(gen_prompt_diff::compute_prompt_diff(
                Some(PROMPT),
                REWORDED_PROMPT
            ))
        );
    }

    #[test]
    fn render_prompt_diff_added_from_nothing_is_empty() {
        let fixture = added_from_nothing_fixture();
        assert_eq!(render_prompt_diff(&fixture, 1), Ok(String::new()));
    }

    #[test]
    fn render_prompt_diff_extracts_legacy_prompt_diff() {
        let (fixture, recorded) = legacy_fixture();
        assert_eq!(render_prompt_diff(&fixture, 1), Ok(recorded));
    }

    #[test]
    fn render_blame_gen_picks_first_matching_gen() {
        let entries = vec![
            entry(1, "", JournalMode::Full, vec![]),
            entry(2, "", JournalMode::Full, vec![]),
        ];
        let result = render_blame_gen(&entries, 2);
        assert_eq!(result.exit_code, 0);
        assert!(result.text.starts_with("gen #2"));
    }
}
