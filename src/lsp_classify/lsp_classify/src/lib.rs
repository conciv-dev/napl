use hash::content_hash;
use schemas_frontmatter::{parse_frontmatter, FrontmatterError};
use schemas_map::NaplMap;

/// The diagnostic-facing status of a single prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptStatus {
    Clean,
    PromptStale { detail: String },
    Drift { target: String, file: String },
    Unattributed,
}

/// Stage-one state: everything the classifier can decide without sampling drift.
#[derive(Debug, Clone)]
pub struct Prepared {
    prompt_hash: String,
    targets: Vec<String>,
    has_record: bool,
}

impl Prepared {
    /// Whether the read path must sample drift before calling [`finish`].
    pub fn needs_drift(&self) -> bool {
        self.has_record
    }
}

fn frontmatter_message(err: FrontmatterError) -> String {
    match err {
        FrontmatterError::MissingFrontmatter => {
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
                .to_string()
        }
        FrontmatterError::InvalidYaml(inner) => format!("invalid YAML frontmatter: {inner}"),
        FrontmatterError::EmptyModule => "module must not be empty".to_string(),
        FrontmatterError::InvalidTestField { field, .. } => format!("{field} must be a mapping"),
    }
}

/// Store-era preparation state: the prompt's declared module and targets.
#[derive(Debug, Clone)]
pub struct PreparedAtHead {
    module: String,
    targets: Vec<String>,
}

impl PreparedAtHead {
    /// The prompt's declared module name.
    pub fn module(&self) -> &str {
        &self.module
    }

    /// The prompt's declared targets, in declaration order.
    pub fn targets(&self) -> &[String] {
        &self.targets
    }
}

/// Parse a prompt into the module-and-target identity the store read path resolves over.
pub fn prepare_at_head(
    _rel_path: &str,
    raw: &str,
    _map: &NaplMap,
) -> Result<PreparedAtHead, String> {
    let parsed = parse_frontmatter(raw).map_err(frontmatter_message)?;

    Ok(PreparedAtHead {
        module: parsed.frontmatter.module,
        targets: parsed.frontmatter.targets,
    })
}

/// Map one store reducer verdict for one target onto the observable prompt status.
pub fn status_for(
    classification: store_reduce::Classification,
    module_present: bool,
    target: &str,
    drift_file: Option<&str>,
) -> PromptStatus {
    match classification {
        store_reduce::Classification::NeverGenerated => {
            let detail = if module_present {
                format!("{target}: not generated")
            } else {
                "never generated".to_string()
            };
            PromptStatus::PromptStale { detail }
        }
        store_reduce::Classification::PromptStale => PromptStatus::PromptStale {
            detail: "prompt changed since gen".to_string(),
        },
        store_reduce::Classification::Drifted => PromptStatus::Drift {
            target: target.to_string(),
            file: drift_file.unwrap_or_default().to_string(),
        },
        store_reduce::Classification::Unattributed => PromptStatus::Unattributed,
        store_reduce::Classification::Clean
        | store_reduce::Classification::CurrentStateOnly
        | store_reduce::Classification::Moved
        | store_reduce::Classification::Reworded
        | store_reduce::Classification::Interrupted => PromptStatus::Clean,
    }
}

/// Parse and validate a prompt, capturing the state stage two needs.
pub fn prepare(rel_path: &str, raw: &str, map: &NaplMap) -> Result<Prepared, String> {
    let parsed = parse_frontmatter(raw).map_err(frontmatter_message)?;

    Ok(Prepared {
        prompt_hash: content_hash(raw),
        targets: parsed.frontmatter.targets,
        has_record: map.prompts.contains_key(rel_path),
    })
}

/// Combine the stage-one state with the sampled drift into a final status.
pub fn finish(
    prepared: &Prepared,
    rel_path: &str,
    map: &NaplMap,
    drift: Option<(String, String)>,
) -> PromptStatus {
    let Some(record) = map.prompts.get(rel_path) else {
        return PromptStatus::PromptStale {
            detail: "never generated".to_string(),
        };
    };

    if let Some((target, file)) = drift {
        return PromptStatus::Drift { target, file };
    }

    if record
        .targets
        .values()
        .any(|target_record| target_record.unattributed == Some(true))
    {
        return PromptStatus::Unattributed;
    }

    for target in &prepared.targets {
        let Some(target_record) = record.targets.get(target) else {
            return PromptStatus::PromptStale {
                detail: format!("{target}: not generated"),
            };
        };
        if target_record.prompt_hash_at_gen.as_deref() != Some(prepared.prompt_hash.as_str()) {
            return PromptStatus::PromptStale {
                detail: "prompt changed since gen".to_string(),
            };
        }
    }

    PromptStatus::Clean
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_map::{empty_map, PromptRecord, PromptTargetRecord};
    use store_reduce::Classification;

    const DRIFT_FILE: &str = "greeting/src/lib.rs";

    #[test]
    fn never_generated_without_module_state_is_never_generated() {
        assert_eq!(
            status_for(Classification::NeverGenerated, false, "rust", None),
            PromptStatus::PromptStale {
                detail: "never generated".to_string()
            }
        );
    }

    #[test]
    fn never_generated_with_module_state_names_the_target() {
        assert_eq!(
            status_for(Classification::NeverGenerated, true, "rust", None),
            PromptStatus::PromptStale {
                detail: "rust: not generated".to_string()
            }
        );
    }

    #[test]
    fn prompt_stale_is_prompt_changed_since_gen() {
        assert_eq!(
            status_for(Classification::PromptStale, true, "rust", None),
            PromptStatus::PromptStale {
                detail: "prompt changed since gen".to_string()
            }
        );
    }

    #[test]
    fn drifted_carries_the_sampled_head_tree_file() {
        assert_eq!(
            status_for(Classification::Drifted, true, "rust", Some(DRIFT_FILE)),
            PromptStatus::Drift {
                target: "rust".to_string(),
                file: "greeting/src/lib.rs".to_string()
            }
        );
    }

    #[test]
    fn unattributed_maps_to_unattributed() {
        assert_eq!(
            status_for(Classification::Unattributed, true, "rust", None),
            PromptStatus::Unattributed
        );
    }

    #[test]
    fn clean_maps_to_clean() {
        assert_eq!(
            status_for(Classification::Clean, true, "rust", None),
            PromptStatus::Clean
        );
    }

    #[test]
    fn current_state_only_folds_to_clean() {
        assert_eq!(
            status_for(Classification::CurrentStateOnly, true, "rust", None),
            PromptStatus::Clean
        );
    }

    #[test]
    fn moved_folds_to_clean() {
        assert_eq!(
            status_for(Classification::Moved, true, "rust", None),
            PromptStatus::Clean
        );
    }

    #[test]
    fn reworded_folds_to_clean() {
        assert_eq!(
            status_for(Classification::Reworded, true, "rust", None),
            PromptStatus::Clean
        );
    }

    #[test]
    fn interrupted_folds_to_clean() {
        assert_eq!(
            status_for(Classification::Interrupted, true, "rust", None),
            PromptStatus::Clean
        );
    }

    #[test]
    fn prepare_at_head_exposes_the_declared_module_and_targets() {
        let raw = "---\nmodule: greeting\ntargets: [rust, ts]\n---\nSay hello.\n";
        let prepared = prepare_at_head(REL, raw, &empty_map()).unwrap();
        assert_eq!(prepared.module(), "greeting");
        assert_eq!(
            prepared.targets(),
            &["rust".to_string(), "ts".to_string()][..]
        );
    }

    #[test]
    fn prepare_at_head_rejects_missing_frontmatter() {
        let err = prepare_at_head(REL, "no frontmatter here", &empty_map()).unwrap_err();
        assert_eq!(
            err,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
        );
    }

    #[test]
    fn prepare_at_head_rejects_empty_module() {
        let err = prepare_at_head(REL, "---\nmodule: \"\"\n---\nbody\n", &empty_map()).unwrap_err();
        assert_eq!(err, "module must not be empty");
    }

    #[test]
    fn prepare_at_head_rejects_invalid_yaml_with_the_inner_message() {
        let err = prepare_at_head(REL, "---\ndeps: []\n---\nbody\n", &empty_map()).unwrap_err();
        assert!(err.starts_with("invalid YAML frontmatter: "));
        assert!(err.len() > "invalid YAML frontmatter: ".len());
    }

    #[test]
    fn prepare_at_head_rejects_a_non_mapping_test_field() {
        let raw = "---\nmodule: m\ntests:\n  - name: t\n    given: [1, 2]\n---\nbody\n";
        let err = prepare_at_head(REL, raw, &empty_map()).unwrap_err();
        assert_eq!(err, "given must be a mapping");
    }

    const REL: &str = "prompts/greeting.napl";
    const RAW: &str = "---\nmodule: greeting\ntargets: [ts]\n---\nSay hello.\n";

    fn target_record(hash_at_gen: Option<&str>, unattributed: Option<bool>) -> PromptTargetRecord {
        PromptTargetRecord {
            prompt_hash_at_gen: hash_at_gen.map(|h| h.to_string()),
            files: vec!["src/ts/greeting.ts".to_string()],
            unattributed,
        }
    }

    fn map_with(targets: &[(&str, PromptTargetRecord)]) -> NaplMap {
        let mut map = empty_map();
        let mut record = PromptRecord {
            module: "greeting".to_string(),
            prompt_hash: content_hash(RAW),
            declared_targets: vec!["ts".to_string()],
            targets: Default::default(),
        };
        for (name, target) in targets {
            record.targets.insert(name.to_string(), target.clone());
        }
        map.prompts.insert(REL.to_string(), record);
        map
    }

    fn clean_map() -> NaplMap {
        map_with(&[("ts", target_record(Some(&content_hash(RAW)), None))])
    }

    #[test]
    fn prepare_reports_no_drift_sampling_without_a_record() {
        let prepared = prepare(REL, RAW, &empty_map()).unwrap();
        assert!(!prepared.needs_drift());
    }

    #[test]
    fn prepare_reports_drift_sampling_when_a_record_exists() {
        let prepared = prepare(REL, RAW, &clean_map()).unwrap();
        assert!(prepared.needs_drift());
    }

    #[test]
    fn prepare_rejects_missing_frontmatter() {
        let err = prepare(REL, "no frontmatter here", &empty_map()).unwrap_err();
        assert_eq!(
            err,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
        );
    }

    #[test]
    fn prepare_rejects_empty_module() {
        let err = prepare(REL, "---\nmodule: \"\"\n---\nbody\n", &empty_map()).unwrap_err();
        assert_eq!(err, "module must not be empty");
    }

    #[test]
    fn prepare_rejects_invalid_yaml_with_the_inner_message() {
        let raw = "---\ndeps: []\n---\nbody\n";
        let err = prepare(REL, raw, &empty_map()).unwrap_err();
        assert!(err.starts_with("invalid YAML frontmatter: "));
        assert!(err.len() > "invalid YAML frontmatter: ".len());
    }

    #[test]
    fn prepare_rejects_a_non_mapping_test_field() {
        let raw = "---\nmodule: m\ntests:\n  - name: t\n    given: [1, 2]\n---\nbody\n";
        let err = prepare(REL, raw, &empty_map()).unwrap_err();
        assert_eq!(err, "given must be a mapping");

        let raw = "---\nmodule: m\ntests:\n  - name: t\n    expect: 5\n---\nbody\n";
        let err = prepare(REL, raw, &empty_map()).unwrap_err();
        assert_eq!(err, "expect must be a mapping");
    }

    #[test]
    fn missing_record_is_never_generated() {
        let map = empty_map();
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(
            finish(&prepared, REL, &map, None),
            PromptStatus::PromptStale {
                detail: "never generated".to_string()
            }
        );
    }

    #[test]
    fn sampled_drift_wins_over_unattributed() {
        let map = map_with(&[(
            "ts",
            target_record(Some(&content_hash(RAW)), Some(true)),
        )]);
        let prepared = prepare(REL, RAW, &map).unwrap();
        let drift = Some(("ts".to_string(), "src/ts/greeting.ts".to_string()));
        assert_eq!(
            finish(&prepared, REL, &map, drift),
            PromptStatus::Drift {
                target: "ts".to_string(),
                file: "src/ts/greeting.ts".to_string()
            }
        );
    }

    #[test]
    fn unattributed_flag_beats_a_stale_hash() {
        let map = map_with(&[("ts", target_record(Some("stale"), Some(true)))]);
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(finish(&prepared, REL, &map, None), PromptStatus::Unattributed);
    }

    #[test]
    fn unattributed_is_detected_on_any_target() {
        let map = map_with(&[
            ("ts", target_record(Some(&content_hash(RAW)), None)),
            ("rust", target_record(Some(&content_hash(RAW)), Some(true))),
        ]);
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(finish(&prepared, REL, &map, None), PromptStatus::Unattributed);
    }

    #[test]
    fn a_declared_target_without_a_record_is_not_generated() {
        let map = map_with(&[("rust", target_record(Some(&content_hash(RAW)), None))]);
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(
            finish(&prepared, REL, &map, None),
            PromptStatus::PromptStale {
                detail: "ts: not generated".to_string()
            }
        );
    }

    #[test]
    fn a_differing_recorded_hash_is_a_changed_prompt() {
        let map = map_with(&[("ts", target_record(Some("other-hash"), None))]);
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(
            finish(&prepared, REL, &map, None),
            PromptStatus::PromptStale {
                detail: "prompt changed since gen".to_string()
            }
        );
    }

    #[test]
    fn an_absent_recorded_hash_is_a_changed_prompt() {
        let map = map_with(&[("ts", target_record(None, None))]);
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(
            finish(&prepared, REL, &map, None),
            PromptStatus::PromptStale {
                detail: "prompt changed since gen".to_string()
            }
        );
    }

    #[test]
    fn declared_targets_are_walked_in_order() {
        let raw = "---\nmodule: greeting\ntargets: [ts, rust]\n---\nSay hello.\n";
        let mut map = empty_map();
        let mut record = PromptRecord {
            module: "greeting".to_string(),
            prompt_hash: content_hash(raw),
            declared_targets: vec!["ts".to_string(), "rust".to_string()],
            targets: Default::default(),
        };
        record
            .targets
            .insert("rust".to_string(), target_record(Some("other"), None));
        map.prompts.insert(REL.to_string(), record);

        let prepared = prepare(REL, raw, &map).unwrap();
        assert_eq!(
            finish(&prepared, REL, &map, None),
            PromptStatus::PromptStale {
                detail: "ts: not generated".to_string()
            }
        );
    }

    #[test]
    fn every_target_matching_its_recorded_hash_is_clean() {
        let map = clean_map();
        let prepared = prepare(REL, RAW, &map).unwrap();
        assert_eq!(finish(&prepared, REL, &map, None), PromptStatus::Clean);
    }

    #[test]
    fn a_prompt_declaring_no_targets_is_clean_once_recorded() {
        let raw = "---\nmodule: greeting\n---\nSay hello.\n";
        let mut map = empty_map();
        map.prompts.insert(
            REL.to_string(),
            PromptRecord {
                module: "greeting".to_string(),
                prompt_hash: content_hash(raw),
                declared_targets: Vec::new(),
                targets: Default::default(),
            },
        );
        let prepared = prepare(REL, raw, &map).unwrap();
        assert_eq!(finish(&prepared, REL, &map, None), PromptStatus::Clean);
    }

    #[test]
    fn drift_is_ignored_when_there_is_no_record() {
        let map = empty_map();
        let prepared = prepare(REL, RAW, &map).unwrap();
        let drift = Some(("ts".to_string(), "src/ts/greeting.ts".to_string()));
        assert_eq!(
            finish(&prepared, REL, &map, drift),
            PromptStatus::PromptStale {
                detail: "never generated".to_string()
            }
        );
    }
}
