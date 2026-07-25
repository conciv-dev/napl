//! Read-only prompt status classification for diagnostics. This mirrors the
//! CLI's `status` classifier but returns a value instead of printing, so the
//! server can turn DRIFT / prompt-stale into squiggles without depending on the
//! CLI crate. The drift check is precomputed by the read path and passed in, so
//! this module performs no filesystem access.

use napl_core::hash::content_hash;
use napl_core::schemas::{parse_frontmatter, NaplMap, PromptRecord, SchemaError};

/// The classification of a single prompt file.
pub enum PromptStatus {
    Clean,
    PromptStale { detail: String },
    Drift { target: String, file: String },
    Unattributed,
}

fn detect_unattributed(record: &PromptRecord) -> Option<PromptStatus> {
    for (_target, target_record) in record.targets.iter() {
        if target_record.unattributed == Some(true) {
            return Some(PromptStatus::Unattributed);
        }
    }
    None
}

fn detect_prompt_stale(
    record: &PromptRecord,
    declared_targets: &[String],
    prompt_hash: &str,
) -> Option<PromptStatus> {
    for target in declared_targets {
        match record.targets.get(target) {
            None => {
                return Some(PromptStatus::PromptStale {
                    detail: format!("{target}: not generated"),
                })
            }
            Some(target_record) => {
                if target_record.prompt_hash_at_gen.as_deref() != Some(prompt_hash) {
                    return Some(PromptStatus::PromptStale {
                        detail: "prompt changed since gen".to_string(),
                    });
                }
            }
        }
    }
    None
}

/// Stage-one classification state: the parsed prompt hash and declared targets,
/// plus whether the map holds a record for this prompt (and thus whether the read
/// path must sample drift).
pub struct Prepared {
    prompt_hash: String,
    declared_targets: Vec<String>,
    has_record: bool,
}

impl Prepared {
    #[must_use]
    pub fn needs_drift(&self) -> bool {
        self.has_record
    }
}

/// Stage one: parse and validate the frontmatter, then decide whether drift must
/// be sampled. Returns the frontmatter error message on `Err`, exactly as the
/// original classifier did before any generated file was read.
pub fn prepare(rel_path: &str, raw: &str, map: &NaplMap) -> Result<Prepared, String> {
    let parsed = parse_frontmatter(raw).map_err(|error| match error {
        SchemaError::Deserialize(message) | SchemaError::Validation(message) => message,
    })?;
    Ok(Prepared {
        prompt_hash: content_hash(raw),
        declared_targets: parsed.frontmatter.targets,
        has_record: map.prompts.get(rel_path).is_some(),
    })
}

/// Stage two: complete classification given the stage-one state and the drift hit
/// (target, file) the read path sampled, or `None` when no drift or no record.
#[must_use]
pub fn finish(
    prepared: &Prepared,
    rel_path: &str,
    map: &NaplMap,
    drift: Option<(String, String)>,
) -> PromptStatus {
    let record = map.prompts.get(rel_path);

    if let Some(record) = record {
        if let Some((target, file)) = drift {
            return PromptStatus::Drift { target, file };
        }
        if let Some(unattributed) = detect_unattributed(record) {
            return unattributed;
        }
    }

    let Some(record) = record else {
        return PromptStatus::PromptStale {
            detail: "never generated".to_string(),
        };
    };

    if let Some(stale) =
        detect_prompt_stale(record, &prepared.declared_targets, &prepared.prompt_hash)
    {
        return stale;
    }

    PromptStatus::Clean
}
