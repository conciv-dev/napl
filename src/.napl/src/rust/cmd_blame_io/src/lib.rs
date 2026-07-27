//! The `napl blame` command over the content-addressed store.
//!
//! The store-backed I/O shell for `napl blame`: it reads a generated file's
//! history through the store's derived-view reducer and the generated file off
//! disk, then either prints one gen's summary or blames the file line by line.
//! Every user-facing `napl blame:` diagnostic is printed and paired with an
//! exit code; only store and file reads return `Err`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use blame::{blame_file, BlameSourceEntry};
use blame_render::{format_blame_row, not_found_gen_render, why_line, BlameGenRender};
use paths_core::{rel_to, resolve_paths};
use store_reduce::ObjectProvider;

/// The arguments of `napl blame`.
pub struct BlameArgs<'a> {
    /// The generated file to blame, relative or absolute.
    pub file: Option<&'a str>,
    /// Restrict output to this single 1-based line.
    pub line: Option<usize>,
    /// Print this gen's summary instead of blaming a file.
    pub gen: Option<i64>,
    /// Also show the prompt edit that caused each line.
    pub verbose: bool,
}

fn relative_file(root: &Path, file: &str) -> String {
    let raw = PathBuf::from(file);
    let absolute = if raw.is_absolute() {
        raw
    } else {
        root.join(raw)
    };
    rel_to(root, &absolute)
}

fn tree_path_of(rel_path: &str, target: &str) -> String {
    let prefix = format!(".napl/src/{target}/");
    rel_path
        .strip_prefix(&prefix)
        .unwrap_or(rel_path)
        .to_string()
}

fn blob_content<P: ObjectProvider>(provider: &P, name: &str) -> Result<String, String> {
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| format!("missing object {name}"))?;
    let verified = store_hash::verify_object(name, &bytes).map_err(|error| error.to_string())?;
    if !matches!(verified.kind, store_hash::ObjectKind::Blob) {
        return Err(format!("object {name} is not a blob"));
    }
    String::from_utf8(verified.payload).map_err(|error| error.to_string())
}

fn blob_content_or_empty<P: ObjectProvider>(
    provider: &P,
    name: Option<&String>,
) -> Result<String, String> {
    match name {
        Some(found) => blob_content(provider, found),
        None => Ok(String::new()),
    }
}

fn assemble_history<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    tree_path: &str,
    render_prompt_diff: &dyn Fn(u64) -> Result<String, String>,
) -> Result<Vec<BlameSourceEntry>, String> {
    let changes = store_reduce::file_history(provider, module, target, tree_path)
        .map_err(|error| error.to_string())?;

    let mut history = Vec::with_capacity(changes.len());
    for change in changes.iter().rev() {
        let old_content = blob_content_or_empty(provider, change.old_hash.as_ref())?;
        let new_content = blob_content_or_empty(provider, change.new_hash.as_ref())?;
        let event = store_reduce::event_by_ordinal(provider, change.seq)
            .map_err(|error| error.to_string())?;
        let (timestamp, event_module) = match &event {
            Some(found) => (found.timestamp.clone(), found.module.clone()),
            None => (String::new(), String::new()),
        };
        history.push(BlameSourceEntry {
            gen: change.seq as i64,
            timestamp,
            module: event_module,
            patch: text_diff::unified_diff(&old_content, &new_content),
            prompt_diff: render_prompt_diff(change.seq)?,
        });
    }
    Ok(history)
}

fn blame<P: ObjectProvider>(
    root: &Path,
    provider: &P,
    args: &BlameArgs,
    resolve_owner: &dyn Fn(&str) -> Result<Option<(String, String)>, String>,
    render_gen: &dyn Fn(u64) -> Result<Option<BlameGenRender>, String>,
    render_prompt_diff: &dyn Fn(u64) -> Result<String, String>,
    out: &mut dyn FnMut(&str),
) -> Result<i32, String> {
    let first = store_reduce::event_by_ordinal(provider, 1).map_err(|error| error.to_string())?;
    if first.is_none() {
        out("napl blame: no gen journal found — run `napl gen` to start recording line history.");
        return Ok(1);
    }

    if let Some(gen) = args.gen {
        let ordinal = gen as u64;
        let render = render_gen(ordinal)?.unwrap_or_else(|| not_found_gen_render(ordinal));
        out(&render.text);
        return Ok(render.exit_code);
    }

    let Some(file) = args.file else {
        out("napl blame: provide a generated file path, or --gen <n>.");
        return Ok(1);
    };

    let rel_path = relative_file(root, file);
    let history = match resolve_owner(&rel_path)? {
        Some((module, target)) => {
            let tree_path = tree_path_of(&rel_path, &target);
            assemble_history(provider, &module, &target, &tree_path, render_prompt_diff)?
        }
        None => Vec::new(),
    };
    if history.is_empty() {
        out(&format!(
            "napl blame: no journal history for {rel_path} — is it a generated file under .napl/src/?"
        ));
        return Ok(1);
    }

    let absolute = root.join(&rel_path);
    if !absolute.exists() {
        out(&format!("napl blame: file not found on disk: {rel_path}"));
        return Ok(1);
    }

    let content = std::fs::read_to_string(&absolute).map_err(|e| e.to_string())?;
    let blamed = blame_file(&history, &content);

    let rows: Vec<&blame::BlameLine> = match args.line {
        Some(line) => blamed.iter().filter(|row| row.line == line).collect(),
        None => blamed.iter().collect(),
    };

    if let Some(line) = args.line {
        if rows.is_empty() {
            let count = blamed.len();
            out(&format!(
                "napl blame: line {line} is out of range for {rel_path} ({count} line(s))."
            ));
            return Ok(1);
        }
    }

    let mut explained: HashSet<i64> = HashSet::new();
    for row in rows {
        out(&format_blame_row(row));
        if args.verbose && explained.insert(row.gen) {
            let prompt_diff = render_prompt_diff(row.gen as u64)?;
            out(&format!(
                "    why (gen #{}): {}",
                row.gen,
                why_line(&prompt_diff)
            ));
        }
    }

    Ok(0)
}

/// Run `napl blame` against `root` over the store, printing to standard output.
/// `resolve_owner` maps a generated path to its owning module and target,
/// `render_gen` renders one gen's summary, and `render_prompt_diff` renders one
/// gen's prompt diff.
pub fn run(
    root: &Path,
    args: &BlameArgs,
    resolve_owner: &dyn Fn(&str) -> Result<Option<(String, String)>, String>,
    render_gen: &dyn Fn(u64) -> Result<Option<BlameGenRender>, String>,
    render_prompt_diff: &dyn Fn(u64) -> Result<String, String>,
) -> Result<i32, String> {
    let paths = resolve_paths(root);
    let provider = store_io::DiskProvider::open(&paths.store_root);
    blame(
        root,
        &provider,
        args,
        resolve_owner,
        render_gen,
        render_prompt_diff,
        &mut |line| println!("{line}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use store_objects::{EventPayload, GenFields, GenMode, GenOutcome, StateRef};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    const MODULE: &str = "demo";
    const TARGET: &str = "rust";
    const TREE_PATH: &str = "demo/src/lib.rs";
    const REL: &str = ".napl/src/rust/demo/src/lib.rs";
    const V1: &str = "alpha\nbeta\n";
    const V2: &str = "alpha\ngamma\ndelta\n";
    const PROMPT: &str = "The demo module.\n";
    const TS1: &str = "2024-01-01T00:00:00Z";
    const TS2: &str = "2024-01-02T00:00:00Z";
    const ENGINE: &str = "napl-test";
    const ABSENT_PARENT: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    const SAMPLE_HASH: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const FILE_MODE: u32 = 0o100644;
    const DIR_MODE: u32 = 0o040000;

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

        fn provider(self, head: Option<String>) -> MapProvider {
            MapProvider {
                objects: self.objects,
                head,
            }
        }
    }

    enum FixtureNode {
        File(String),
        Dir(BTreeMap<String, FixtureNode>),
    }

    fn insert_node(dir: &mut BTreeMap<String, FixtureNode>, components: &[&str], blob: String) {
        match components {
            [name] => {
                dir.insert((*name).to_string(), FixtureNode::File(blob));
            }
            [name, rest @ ..] => {
                let child = dir
                    .entry((*name).to_string())
                    .or_insert_with(|| FixtureNode::Dir(BTreeMap::new()));
                if let FixtureNode::Dir(inner) = child {
                    insert_node(inner, rest, blob);
                }
            }
            [] => {}
        }
    }

    fn publish_tree(builder: &mut Builder, dir: &BTreeMap<String, FixtureNode>) -> String {
        let mut entries = Vec::new();
        for (name, node) in dir {
            let entry = match node {
                FixtureNode::File(hash) => serde_json::json!({
                    "name": name,
                    "kind": "file",
                    "hash": hash,
                    "mode": FILE_MODE,
                }),
                FixtureNode::Dir(inner) => {
                    let subtree = publish_tree(builder, inner);
                    serde_json::json!({
                        "name": name,
                        "kind": "dir",
                        "hash": subtree,
                        "mode": DIR_MODE,
                    })
                }
            };
            entries.push(entry);
        }
        builder.publish_json(
            store_hash::ObjectKind::Tree,
            &serde_json::json!({ "entries": entries }),
        )
    }

    fn build_state(builder: &mut Builder, files: &[(&str, &str)]) -> String {
        let prompt_blob = builder.publish_blob(PROMPT.as_bytes());
        let block_index = builder.publish_blob(b"block index\n");
        let mut root_dir: BTreeMap<String, FixtureNode> = BTreeMap::new();
        for (path, body) in files {
            let blob = builder.publish_blob(body.as_bytes());
            let components: Vec<&str> = path.split('/').collect();
            insert_node(&mut root_dir, &components, blob);
        }
        let root = publish_tree(builder, &root_dir);
        let state = store_objects::ModuleState {
            prompt_blob,
            block_index,
            mapl: None,
            ir: None,
            targets: BTreeMap::from([(
                TARGET.to_string(),
                store_objects::TargetArtifacts {
                    generated_tree: root,
                    attribution: None,
                },
            )]),
        };
        let value = serde_json::to_value(&state).expect("a module state serializes");
        builder.publish_json(store_hash::ObjectKind::ModuleState, &value)
    }

    fn publish_event(
        builder: &mut Builder,
        parents: Vec<String>,
        ordinal: u64,
        timestamp: &str,
        state_before: Option<StateRef>,
        state_after: StateRef,
    ) -> String {
        let event = store_objects::Event {
            parents,
            module: MODULE.to_string(),
            target: Some(TARGET.to_string()),
            ordinal,
            timestamp: timestamp.to_string(),
            engine: ENGINE.to_string(),
            state_before,
            state_after: Some(state_after),
            payload: EventPayload::Gen(GenFields {
                mode: GenMode::Full,
                outcome: GenOutcome::Ok,
                attempts: 1,
                task_bundle: SAMPLE_HASH.to_string(),
                diagnostics: Vec::new(),
                provenance: None,
                usage: Vec::new(),
            }),
            attempt_id: None,
        };
        let value = serde_json::to_value(&event).expect("an event serializes");
        builder.publish_json(store_hash::ObjectKind::Event, &value)
    }

    fn publish_snapshot(
        builder: &mut Builder,
        seq: u64,
        parent: &str,
        module_state: &str,
        event_head: &str,
    ) -> String {
        let snapshot = store_objects::Snapshot {
            parents: vec![parent.to_string()],
            seq,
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

    fn two_gen_provider() -> MapProvider {
        let mut builder = builder();
        let first = build_state(&mut builder, &[(TREE_PATH, V1)]);
        let second = build_state(&mut builder, &[(TREE_PATH, V2)]);
        let first_event = publish_event(
            &mut builder,
            Vec::new(),
            1,
            TS1,
            None,
            StateRef::State(first.clone()),
        );
        let second_event = publish_event(
            &mut builder,
            vec![first_event.clone()],
            2,
            TS2,
            Some(StateRef::State(first.clone())),
            StateRef::State(second.clone()),
        );
        let first_snapshot = publish_snapshot(&mut builder, 1, ABSENT_PARENT, &first, &first_event);
        let head = publish_snapshot(&mut builder, 2, &first_snapshot, &second, &second_event);
        builder.provider(Some(head))
    }

    fn empty_provider() -> MapProvider {
        builder().provider(None)
    }

    fn current_state_only_provider() -> MapProvider {
        let mut builder = builder();
        let state = build_state(&mut builder, &[(TREE_PATH, V1)]);
        let head = publish_snapshot(&mut builder, 1, ABSENT_PARENT, &state, ABSENT_PARENT);
        builder.provider(Some(head))
    }

    fn temp_root(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "napl-cmd-blame-io-{}-{}-{}",
            std::process::id(),
            label,
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    fn write_generated(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().expect("file parent")).expect("mkdir");
        fs::write(&path, content).expect("write generated");
    }

    fn root_with_file(label: &str) -> PathBuf {
        let root = temp_root(label);
        write_generated(&root, REL, V2);
        root
    }

    fn owner(_path: &str) -> Result<Option<(String, String)>, String> {
        Ok(Some((MODULE.to_string(), TARGET.to_string())))
    }

    fn no_owner(_path: &str) -> Result<Option<(String, String)>, String> {
        Ok(None)
    }

    fn gen_render(ordinal: u64) -> Result<Option<BlameGenRender>, String> {
        if ordinal == 2 {
            Ok(Some(BlameGenRender {
                text: format!("gen #2  {TS2}  demo (rust)  mode: full"),
                exit_code: 0,
            }))
        } else {
            Ok(None)
        }
    }

    fn prompt_diff(ordinal: u64) -> Result<String, String> {
        match ordinal {
            2 => Ok("@@ -1,1 +1,2 @@\n+say gamma\n+say delta".to_string()),
            _ => Ok(String::new()),
        }
    }

    fn capture<P: ObjectProvider>(
        root: &Path,
        provider: &P,
        args: &BlameArgs,
    ) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let code = blame(
            root,
            provider,
            args,
            &owner,
            &gen_render,
            &prompt_diff,
            &mut |line| lines.push(line.to_string()),
        );
        (code, lines)
    }

    fn args<'a>(file: Option<&'a str>) -> BlameArgs<'a> {
        BlameArgs {
            file,
            line: None,
            gen: None,
            verbose: false,
        }
    }

    const NO_HISTORY: &str =
        "napl blame: no gen journal found — run `napl gen` to start recording line history.";

    #[test]
    fn a_store_without_head_reports_no_history_and_exits_one() {
        let root = temp_root("no-head");
        let (code, lines) = capture(&root, &empty_provider(), &args(Some(REL)));
        assert_eq!(code, Ok(1));
        assert_eq!(lines, vec![NO_HISTORY]);
    }

    #[test]
    fn a_current_state_only_store_reports_no_history_and_exits_one() {
        let root = temp_root("current-state-only");
        let (code, lines) = capture(&root, &current_state_only_provider(), &args(Some(REL)));
        assert_eq!(code, Ok(1));
        assert_eq!(lines, vec![NO_HISTORY]);
    }

    #[test]
    fn a_store_with_a_committed_first_event_passes_the_guard() {
        let root = temp_root("guard-passes");
        let (code, lines) = capture(&root, &two_gen_provider(), &args(None));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec!["napl blame: provide a generated file path, or --gen <n>."]
        );
    }

    #[test]
    fn a_gen_summary_is_rendered_and_carries_its_exit_code() {
        let root = temp_root("gen");
        let (code, lines) = capture(
            &root,
            &two_gen_provider(),
            &BlameArgs {
                file: None,
                line: None,
                gen: Some(2),
                verbose: false,
            },
        );
        assert_eq!(code, Ok(0));
        assert_eq!(
            lines,
            vec![format!("gen #2  {TS2}  demo (rust)  mode: full")]
        );
    }

    #[test]
    fn an_unknown_gen_reports_and_exits_one() {
        let root = temp_root("unknown-gen");
        let (code, lines) = capture(
            &root,
            &two_gen_provider(),
            &BlameArgs {
                file: None,
                line: None,
                gen: Some(9),
                verbose: false,
            },
        );
        assert_eq!(code, Ok(1));
        assert_eq!(lines, vec!["napl blame: no journal entry for gen #9"]);
    }

    #[test]
    fn an_unowned_file_reports_and_exits_one() {
        let root = temp_root("no-owner");
        let provider = two_gen_provider();
        let mut lines = Vec::new();
        let code = blame(
            &root,
            &provider,
            &args(Some("src/other.rs")),
            &no_owner,
            &gen_render,
            &prompt_diff,
            &mut |line| lines.push(line.to_string()),
        );
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![
                "napl blame: no journal history for src/other.rs — is it a generated file under .napl/src/?"
            ]
        );
    }

    #[test]
    fn an_owned_file_without_store_history_reports_and_exits_one() {
        let root = temp_root("no-history");
        let (code, lines) = capture(&root, &two_gen_provider(), &args(Some("src/other.rs")));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![
                "napl blame: no journal history for src/other.rs — is it a generated file under .napl/src/?"
            ]
        );
    }

    #[test]
    fn an_absolute_file_argument_normalizes_to_the_relative_path() {
        let root = root_with_file("absolute");
        let absolute = root.join(REL);
        let (code, lines) = capture(
            &root,
            &two_gen_provider(),
            &args(Some(absolute.to_str().expect("utf8"))),
        );
        assert_eq!(code, Ok(0));
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn a_recorded_file_missing_from_disk_reports_and_exits_one() {
        let root = temp_root("gone");
        let (code, lines) = capture(&root, &two_gen_provider(), &args(Some(REL)));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![format!("napl blame: file not found on disk: {REL}")]
        );
    }

    #[test]
    fn every_line_is_blamed_to_the_gen_that_last_wrote_it() {
        let root = root_with_file("rows");
        let (code, lines) = capture(&root, &two_gen_provider(), &args(Some(REL)));
        assert_eq!(code, Ok(0));
        assert_eq!(
            lines,
            vec![
                format!("gen #1  {TS1}  demo  alpha"),
                format!("gen #2  {TS2}  demo  gamma"),
                format!("gen #2  {TS2}  demo  delta"),
            ]
        );
    }

    #[test]
    fn a_line_filter_keeps_only_that_row() {
        let root = root_with_file("line");
        let (code, lines) = capture(
            &root,
            &two_gen_provider(),
            &BlameArgs {
                file: Some(REL),
                line: Some(2),
                gen: None,
                verbose: false,
            },
        );
        assert_eq!(code, Ok(0));
        assert_eq!(lines, vec![format!("gen #2  {TS2}  demo  gamma")]);
    }

    #[test]
    fn an_out_of_range_line_reports_the_total_count_and_exits_one() {
        let root = root_with_file("range");
        let (code, lines) = capture(
            &root,
            &two_gen_provider(),
            &BlameArgs {
                file: Some(REL),
                line: Some(99),
                gen: None,
                verbose: false,
            },
        );
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![format!(
                "napl blame: line 99 is out of range for {REL} (3 line(s))."
            )]
        );
    }

    #[test]
    fn verbose_explains_each_gen_once_in_first_appearance_order() {
        let root = root_with_file("verbose");
        let (code, lines) = capture(
            &root,
            &two_gen_provider(),
            &BlameArgs {
                file: Some(REL),
                line: None,
                gen: None,
                verbose: true,
            },
        );
        assert_eq!(code, Ok(0));
        assert_eq!(
            lines,
            vec![
                format!("gen #1  {TS1}  demo  alpha"),
                "    why (gen #1): initial generation".to_string(),
                format!("gen #2  {TS2}  demo  gamma"),
                "    why (gen #2): say gamma".to_string(),
                format!("gen #2  {TS2}  demo  delta"),
            ]
        );
    }

    #[test]
    fn the_assembled_history_reconstructs_each_entry_oldest_first() {
        let provider = two_gen_provider();
        let history = assemble_history(&provider, MODULE, TARGET, TREE_PATH, &prompt_diff)
            .expect("the history assembles");

        let changes = store_reduce::file_history(&provider, MODULE, TARGET, TREE_PATH)
            .expect("the reducer answers");
        assert_eq!(history.len(), changes.len());
        assert_eq!(history.len(), 2);

        assert_eq!(history[0].gen, 1);
        assert_eq!(history[0].patch, text_diff::unified_diff("", V1));
        assert_eq!(history[0].timestamp, TS1);
        assert_eq!(history[0].module, MODULE);
        assert_eq!(history[0].prompt_diff, "");

        assert_eq!(history[1].gen, 2);
        assert_eq!(history[1].patch, text_diff::unified_diff(V1, V2));
        assert_eq!(history[1].timestamp, TS2);
        assert_eq!(history[1].module, MODULE);
        assert_eq!(
            history[1].prompt_diff,
            "@@ -1,1 +1,2 @@\n+say gamma\n+say delta"
        );

        let gens: Vec<i64> = history.iter().map(|entry| entry.gen).collect();
        let head_first: Vec<i64> = changes.iter().map(|change| change.seq as i64).collect();
        assert_eq!(gens, vec![1, 2]);
        assert_eq!(head_first, vec![2, 1]);
    }

    #[test]
    fn only_the_target_relative_tree_path_drives_the_history() {
        let provider = two_gen_provider();
        let stripped = tree_path_of(REL, TARGET);
        assert_eq!(stripped, TREE_PATH);

        let assembled = assemble_history(&provider, MODULE, TARGET, &stripped, &prompt_diff)
            .expect("the history assembles");
        assert!(!assembled.is_empty());

        let unstripped = assemble_history(&provider, MODULE, TARGET, REL, &prompt_diff)
            .expect("the history assembles");
        assert!(unstripped.is_empty());
    }
}
