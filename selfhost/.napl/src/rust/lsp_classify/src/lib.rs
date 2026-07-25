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
