use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use blame::blame_file;
use extensions::machine_extensions;
use hash::content_hash;
use lsp_classify::{finish, prepare, PromptStatus};
use lsp_context::{prompt_location_from_text, rel_to, GeneratedContext, Mechanical};
use reverse::{parse_generated_path, AttributionSource, GeneratedPathInfo, ReverseMatch};
use schemas_attribution::{validate_attribution, Attribution};
use schemas_ir::{validate_ir, Ir};
use schemas_journal::{file_history, read_journal_str};
use schemas_map::{empty_map, parse_map, prompts_for_module, NaplMap, PromptRecord};
use schemas_ml::{validate_ml, Ml};
use tower_lsp_server::ls_types::Location;

fn yaml_to_json(raw: &str) -> Option<serde_json::Value> {
    let value: serde_yaml::Value = serde_yaml::from_str(raw).ok()?;
    serde_json::to_value(value).ok()
}

/// The nearest ancestor of `start` that directly contains a `.napl` directory.
pub fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .skip(1)
        .find(|dir| dir.join(".napl").is_dir())
        .map(Path::to_path_buf)
}

/// The project map under `root`, falling back to the empty map.
pub fn read_map(root: &Path) -> NaplMap {
    match fs::read_to_string(root.join(".napl").join("map.json")) {
        Ok(raw) => parse_map(&raw).unwrap_or_else(|_| empty_map()),
        Err(_) => empty_map(),
    }
}

/// The attribution document of `module`, or `None` when it is missing or invalid.
pub fn load_attribution(root: &Path, module: &str) -> Option<Attribution> {
    let path = root
        .join(".napl")
        .join("attribution")
        .join(format!("{module}.yaml"));
    let raw = fs::read_to_string(path).ok()?;
    validate_attribution(yaml_to_json(&raw)?).ok()
}

/// The machine-layer document of `module`, or `None` when it is missing or invalid.
pub fn load_ml(root: &Path, module: &str) -> Option<Ml> {
    for ext in machine_extensions() {
        let path = root.join(".napl").join("mapl").join(format!("{module}{ext}"));
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        return validate_ml(yaml_to_json(&raw)?).ok();
    }
    None
}

/// The IR document of `module`, or `None` when it is missing or invalid.
pub fn load_ir(root: &Path, module: &str) -> Option<Ir> {
    let path = root.join(".napl").join("ir").join(format!("{module}.yaml"));
    let raw = fs::read_to_string(path).ok()?;
    validate_ir(yaml_to_json(&raw)?).ok()
}

/// Every module's attribution under `root`, tagged with its contributing prompts.
pub fn load_attribution_sources(root: &Path, map: &NaplMap) -> Vec<AttributionSource> {
    let dir = root.join(".napl").join("attribution");
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "yaml"))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();

    names
        .iter()
        .filter_map(|name| {
            let module = name.strip_suffix(".yaml").unwrap_or(name);
            let attribution = load_attribution(root, module)?;
            let prompt_files = prompts_for_module(map, &attribution.module);
            Some(AttributionSource {
                module: attribution.module,
                target: attribution.target,
                entries: attribution.entries,
                prompt_files,
            })
        })
        .collect()
}

/// The blame lines and per-generation prompt diffs of a generated file.
pub fn load_mechanical(root: &Path, info: &GeneratedPathInfo) -> Option<Mechanical> {
    let raw = fs::read_to_string(root.join(".napl").join("journal.jsonl")).ok()?;
    let (entries, _warnings) = read_journal_str(&raw);
    if entries.is_empty() {
        return None;
    }
    let rel_full = format!(".napl/src/{}/{}", info.target, info.target_rel_path);
    let history = file_history(&entries, &rel_full);
    if history.is_empty() {
        return None;
    }
    let content = fs::read_to_string(root.join(&rel_full)).ok()?;
    let blamed = blame_file(&history, &content);
    let prompt_diff_by_gen: HashMap<i64, String> = history
        .iter()
        .map(|entry| (entry.gen, entry.prompt_diff.clone()))
        .collect();
    Some(Mechanical {
        blamed,
        prompt_diff_by_gen,
    })
}

/// The generated-file context of `doc_path`, or `None` when it is not generated.
pub fn resolve_generated_context(root: &Path, doc_path: &Path) -> Option<GeneratedContext> {
    let rel_full = rel_to(root, doc_path);
    let info = parse_generated_path(&rel_full)?;
    let map = read_map(root);
    let sources = load_attribution_sources(root, &map);
    Some(GeneratedContext {
        rel_full,
        info,
        map,
        sources,
    })
}

/// The prompt-file location the reverse match `m` points to.
pub fn prompt_location(root: &Path, m: &ReverseMatch) -> Option<Location> {
    let abs = root.join(&m.prompt_file);
    let text = fs::read_to_string(&abs).ok()?;
    prompt_location_from_text(&abs, &text, m)
}

fn detect_drift(root: &Path, record: &PromptRecord, map: &NaplMap) -> Option<(String, String)> {
    for (target, target_record) in record.targets.iter() {
        if target_record.unattributed == Some(true) {
            continue;
        }
        for file_path in &target_record.files {
            let abs = root.join(file_path);
            if !abs.exists() {
                return Some((target.clone(), file_path.clone()));
            }
            let content = fs::read_to_string(&abs).unwrap_or_default();
            let actual = content_hash(&content);
            let recorded = map.files.get(file_path).map(|file| file.hash.as_str());
            if recorded != Some(actual.as_str()) {
                return Some((target.clone(), file_path.clone()));
            }
        }
    }
    None
}

/// The status of the prompt at `rel_path`, sampling drift only when needed.
pub fn classify_prompt(
    root: &Path,
    rel_path: &str,
    raw: &str,
    map: &NaplMap,
) -> Result<PromptStatus, String> {
    let prepared = prepare(rel_path, raw, map)?;
    let drift = if prepared.needs_drift() {
        match map.prompts.get(rel_path) {
            Some(record) => detect_drift(root, record, map),
            None => None,
        }
    } else {
        None
    };
    Ok(finish(&prepared, rel_path, map, drift))
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_line_range::LineRange;
    use schemas_map::{FileRecord, PromptTargetRecord};
    use tempfile::TempDir;

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn workspace() -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join(".napl")).unwrap();
        dir
    }

    const PROMPT_REL: &str = "prompts/greeting.napl";
    const PROMPT_RAW: &str = "---\nmodule: greeting\ntargets: [rust]\n---\nSay hello.\n";
    const GENERATED_REL: &str = ".napl/src/rust/greeting.rs";

    fn map_with_record(files: &[&str], hashes: &[(&str, &str)], unattributed: Option<bool>) -> NaplMap {
        let mut map = empty_map();
        let mut record = PromptRecord {
            module: "greeting".to_string(),
            prompt_hash: content_hash(PROMPT_RAW),
            declared_targets: vec!["rust".to_string()],
            targets: Default::default(),
        };
        record.targets.insert(
            "rust".to_string(),
            PromptTargetRecord {
                prompt_hash_at_gen: Some(content_hash(PROMPT_RAW)),
                files: files.iter().map(|f| f.to_string()).collect(),
                unattributed,
            },
        );
        map.prompts.insert(PROMPT_REL.to_string(), record);
        for (path, hash) in hashes {
            map.files.insert(
                path.to_string(),
                FileRecord {
                    target: "rust".to_string(),
                    hash: hash.to_string(),
                    prompts: vec![PROMPT_REL.to_string()],
                },
            );
        }
        map
    }

    #[test]
    fn find_workspace_root_walks_up_to_the_napl_directory() {
        let dir = workspace();
        let nested = dir.path().join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        let found = find_workspace_root(&nested.join("file.napl")).unwrap();
        assert_eq!(fs::canonicalize(found).unwrap(), fs::canonicalize(dir.path()).unwrap());
    }

    #[test]
    fn find_workspace_root_ignores_the_start_path_itself() {
        let dir = workspace();
        assert_eq!(find_workspace_root(dir.path()), None);
    }

    #[test]
    fn find_workspace_root_reports_nothing_without_a_state_tree() {
        let dir = TempDir::new().unwrap();
        let nested = dir.path().join("a");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_workspace_root(&nested), None);
    }

    #[test]
    fn read_map_parses_the_map_file() {
        let dir = workspace();
        let map = map_with_record(&[GENERATED_REL], &[], None);
        write(dir.path(), ".napl/map.json", &schemas_map::map_to_json(&map));
        assert!(read_map(dir.path()).prompts.contains_key(PROMPT_REL));
    }

    #[test]
    fn read_map_falls_back_to_the_empty_map_when_the_file_is_corrupt() {
        let dir = workspace();
        write(dir.path(), ".napl/map.json", "not json at all");
        assert_eq!(read_map(dir.path()), empty_map());
    }

    #[test]
    fn read_map_falls_back_to_the_empty_map_when_the_file_is_missing() {
        let dir = workspace();
        assert_eq!(read_map(dir.path()), empty_map());
    }

    #[test]
    fn load_attribution_reads_a_valid_document() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\ntarget: rust\nentries:\n  - promptLines: [1, 2]\n    file: greeting.rs\n    lines: [1, 3]\n    note: hello\n",
        );
        let attribution = load_attribution(dir.path(), "greeting").unwrap();
        assert_eq!(attribution.module, "greeting");
        assert_eq!(attribution.entries.len(), 1);
    }

    #[test]
    fn load_attribution_reports_nothing_for_a_missing_file() {
        let dir = workspace();
        assert!(load_attribution(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_attribution_reports_nothing_for_malformed_yaml() {
        let dir = workspace();
        write(dir.path(), ".napl/attribution/greeting.yaml", "module: [unclosed\n");
        assert!(load_attribution(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_attribution_reports_nothing_when_validation_fails() {
        let dir = workspace();
        write(dir.path(), ".napl/attribution/greeting.yaml", "module: greeting\n");
        assert!(load_attribution(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_ml_tries_the_machine_extensions_in_order() {
        let dir = workspace();
        let ext = machine_extensions()[1];
        write(
            dir.path(),
            &format!(".napl/mapl/greeting{ext}"),
            "module: greeting\ntarget: rust\nentries:\n  - promptLines: [1, 1]\n    kind: assumption\n    message: careful\n    reasoning: because\n",
        );
        let ml = load_ml(dir.path(), "greeting").unwrap();
        assert_eq!(ml.entries.len(), 1);
    }

    #[test]
    fn load_ml_commits_to_the_first_readable_extension() {
        let dir = workspace();
        let first = machine_extensions()[0];
        let second = machine_extensions()[1];
        write(dir.path(), &format!(".napl/mapl/greeting{first}"), "module: greeting\n");
        write(
            dir.path(),
            &format!(".napl/mapl/greeting{second}"),
            "module: greeting\ntarget: rust\nentries: []\n",
        );
        assert!(load_ml(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_ml_reports_nothing_without_any_document() {
        let dir = workspace();
        assert!(load_ml(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_ir_reads_a_valid_document() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/ir/greeting.yaml",
            "module: greeting\ndeps: []\ntypes: []\nfunctions: []\ntests: []\n",
        );
        assert_eq!(load_ir(dir.path(), "greeting").unwrap().module, "greeting");
    }

    #[test]
    fn load_ir_reports_nothing_for_a_missing_file() {
        let dir = workspace();
        assert!(load_ir(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_attribution_sources_aggregates_yaml_documents_in_sorted_order() {
        let dir = workspace();
        for module in ["zulu", "alpha"] {
            write(
                dir.path(),
                &format!(".napl/attribution/{module}.yaml"),
                &format!("module: {module}\ntarget: rust\nentries: []\n"),
            );
        }
        write(dir.path(), ".napl/attribution/notes.txt", "ignored");
        let sources = load_attribution_sources(dir.path(), &empty_map());
        let modules: Vec<&str> = sources.iter().map(|s| s.module.as_str()).collect();
        assert_eq!(modules, vec!["alpha", "zulu"]);
    }

    #[test]
    fn load_attribution_sources_tags_each_module_with_its_prompt_files() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\ntarget: rust\nentries: []\n",
        );
        let map = map_with_record(&[GENERATED_REL], &[], None);
        let sources = load_attribution_sources(dir.path(), &map);
        assert_eq!(sources[0].prompt_files, vec![PROMPT_REL.to_string()]);
    }

    #[test]
    fn load_attribution_sources_strips_only_one_yaml_suffix() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml.yaml",
            "module: greeting.yaml\ntarget: rust\nentries: []\n",
        );
        let sources = load_attribution_sources(dir.path(), &empty_map());
        let modules: Vec<&str> = sources.iter().map(|s| s.module.as_str()).collect();
        assert_eq!(modules, vec!["greeting.yaml"]);
    }

    #[test]
    fn load_attribution_sources_skips_documents_that_do_not_load() {
        let dir = workspace();
        write(dir.path(), ".napl/attribution/broken.yaml", "module: greeting\n");
        assert!(load_attribution_sources(dir.path(), &empty_map()).is_empty());
    }

    #[test]
    fn load_attribution_sources_is_empty_without_the_directory() {
        let dir = workspace();
        assert!(load_attribution_sources(dir.path(), &empty_map()).is_empty());
    }

    fn journal_line(gen: i64, patch: &str, prompt_diff: &str) -> String {
        let entry = serde_json::json!({
            "gen": gen,
            "timestamp": "2026-01-01T00:00:00Z",
            "module": "greeting",
            "target": "rust",
            "promptHash": "h",
            "promptDiff": prompt_diff,
            "mode": "full",
            "files": [{"path": GENERATED_REL, "patch": patch, "hashAfter": "h"}],
        });
        serde_json::to_string(&entry).unwrap()
    }

    fn info() -> GeneratedPathInfo {
        GeneratedPathInfo {
            target: "rust".to_string(),
            target_rel_path: "greeting.rs".to_string(),
        }
    }

    #[test]
    fn load_mechanical_blames_the_generated_file() {
        let dir = workspace();
        let patch = schemas_journal::file_patch(None, "fn main() {}\n");
        write(
            dir.path(),
            ".napl/journal.jsonl",
            &format!("{}\n", journal_line(1, &patch, "added main")),
        );
        write(dir.path(), GENERATED_REL, "fn main() {}\n");
        let mechanical = load_mechanical(dir.path(), &info()).unwrap();
        assert_eq!(mechanical.blamed.len(), 1);
        assert_eq!(mechanical.blamed[0].gen, 1);
        assert_eq!(
            mechanical.prompt_diff_by_gen.get(&1).map(String::as_str),
            Some("added main")
        );
    }

    #[test]
    fn load_mechanical_reports_nothing_without_a_journal() {
        let dir = workspace();
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn load_mechanical_reports_nothing_when_the_journal_is_empty() {
        let dir = workspace();
        write(dir.path(), ".napl/journal.jsonl", "");
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn load_mechanical_reports_nothing_when_the_file_has_no_history() {
        let dir = workspace();
        let patch = schemas_journal::file_patch(None, "other\n");
        let line = journal_line(1, &patch, "x").replace(GENERATED_REL, ".napl/src/rust/other.rs");
        write(dir.path(), ".napl/journal.jsonl", &format!("{line}\n"));
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn load_mechanical_reports_nothing_when_the_generated_file_is_gone() {
        let dir = workspace();
        let patch = schemas_journal::file_patch(None, "fn main() {}\n");
        write(
            dir.path(),
            ".napl/journal.jsonl",
            &format!("{}\n", journal_line(1, &patch, "added main")),
        );
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn resolve_generated_context_describes_a_generated_file() {
        let dir = workspace();
        let map = map_with_record(&[GENERATED_REL], &[], None);
        write(dir.path(), ".napl/map.json", &schemas_map::map_to_json(&map));
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\ntarget: rust\nentries: []\n",
        );
        let ctx = resolve_generated_context(dir.path(), &dir.path().join(GENERATED_REL)).unwrap();
        assert_eq!(ctx.rel_full, GENERATED_REL);
        assert_eq!(ctx.info.target, "rust");
        assert_eq!(ctx.info.target_rel_path, "greeting.rs");
        assert_eq!(ctx.sources.len(), 1);
        assert!(ctx.map.prompts.contains_key(PROMPT_REL));
    }

    #[test]
    fn resolve_generated_context_rejects_a_path_outside_the_generated_tree() {
        let dir = workspace();
        assert!(resolve_generated_context(dir.path(), &dir.path().join("src/lib.rs")).is_none());
    }

    #[test]
    fn prompt_location_resolves_the_matched_prompt_span() {
        let dir = workspace();
        write(dir.path(), PROMPT_REL, PROMPT_RAW);
        let m = ReverseMatch {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            prompt_file: PROMPT_REL.to_string(),
            note: String::new(),
            prompt_lines: LineRange::new(1, 1),
            code_lines: LineRange::new(1, 1),
        };
        let loc = prompt_location(dir.path(), &m).unwrap();
        assert_eq!(loc.range.start.line, 4);
        assert!(loc.uri.as_str().ends_with("greeting.napl"));
    }

    #[test]
    fn prompt_location_reports_nothing_for_a_missing_prompt_file() {
        let dir = workspace();
        let m = ReverseMatch {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            prompt_file: PROMPT_REL.to_string(),
            note: String::new(),
            prompt_lines: LineRange::new(1, 1),
            code_lines: LineRange::new(1, 1),
        };
        assert!(prompt_location(dir.path(), &m).is_none());
    }

    #[test]
    fn classify_prompt_reports_clean_when_the_generated_file_matches() {
        let dir = workspace();
        let content = "fn main() {}\n";
        write(dir.path(), GENERATED_REL, content);
        let map = map_with_record(&[GENERATED_REL], &[(GENERATED_REL, &content_hash(content))], None);
        assert_eq!(
            classify_prompt(dir.path(), PROMPT_REL, PROMPT_RAW, &map).unwrap(),
            PromptStatus::Clean
        );
    }

    #[test]
    fn classify_prompt_reports_drift_for_a_missing_generated_file() {
        let dir = workspace();
        let map = map_with_record(&[GENERATED_REL], &[(GENERATED_REL, "h")], None);
        assert_eq!(
            classify_prompt(dir.path(), PROMPT_REL, PROMPT_RAW, &map).unwrap(),
            PromptStatus::Drift {
                target: "rust".to_string(),
                file: GENERATED_REL.to_string(),
            }
        );
    }

    #[test]
    fn classify_prompt_reports_drift_for_a_changed_generated_file() {
        let dir = workspace();
        write(dir.path(), GENERATED_REL, "edited by hand\n");
        let map = map_with_record(&[GENERATED_REL], &[(GENERATED_REL, &content_hash("fn main() {}\n"))], None);
        assert_eq!(
            classify_prompt(dir.path(), PROMPT_REL, PROMPT_RAW, &map).unwrap(),
            PromptStatus::Drift {
                target: "rust".to_string(),
                file: GENERATED_REL.to_string(),
            }
        );
    }

    #[test]
    fn classify_prompt_skips_unattributed_targets_when_sampling_drift() {
        let dir = workspace();
        let map = map_with_record(&[GENERATED_REL], &[], Some(true));
        assert_eq!(
            classify_prompt(dir.path(), PROMPT_REL, PROMPT_RAW, &map).unwrap(),
            PromptStatus::Unattributed
        );
    }

    #[test]
    fn classify_prompt_reports_stale_without_a_record() {
        let dir = workspace();
        assert_eq!(
            classify_prompt(dir.path(), PROMPT_REL, PROMPT_RAW, &empty_map()).unwrap(),
            PromptStatus::PromptStale {
                detail: "never generated".to_string(),
            }
        );
    }

    #[test]
    fn classify_prompt_passes_the_stage_one_error_through() {
        let dir = workspace();
        let err = classify_prompt(dir.path(), PROMPT_REL, "no frontmatter", &empty_map()).unwrap_err();
        assert_eq!(
            err,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
        );
    }
}
