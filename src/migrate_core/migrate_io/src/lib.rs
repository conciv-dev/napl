//! Migrate io: the command shell that reads the legacy ledger and writes the
//! staged store.
//!
//! The filesystem shell over the pure `migrate_core` brain: it reads the legacy
//! `journal.jsonl` and `map.json`, renders the audit the maintainer sanctions,
//! seeds module-states from the current working files, and materializes the
//! staged store into a fresh sibling directory.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

#[cfg(test)]
mod tests;

/// The store-wide genesis sentinel: the all-zeros object name, shape-valid and
/// absent from every store by construction.
pub const GENESIS_PARENT: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Everything that can go wrong in this module's disk-facing surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrateIoError {
    /// A filesystem read or write failure, carrying its display string, or a
    /// relative path refused because it is not contained by the injected root.
    Io(String),
    /// A `map.json` text that does not carry the shape this module reads.
    MalformedMap(String),
}

/// One prompt entry of the legacy map, reduced to what the migration seeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleView {
    /// The module name the map records.
    pub module: String,
    /// The map's `prompts` entry key, retained verbatim as the module's prompt
    /// identifier for provenance. In the live ledger this key is the bare
    /// module name, not a filesystem path, so it is a label this module never
    /// resolves a prompt through: the authored source is addressed by the
    /// injected module-name-to-path mapping handed to `run_migrate`.
    pub prompt_path: String,
    /// Each declared target mapped to its list of generated file paths.
    pub targets: BTreeMap<String, Vec<String>>,
}

/// The legacy map reduced to the current hashes and the module views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapView {
    /// Every `files` path mapped to its bare content hash.
    pub current_hashes: BTreeMap<String, String>,
    /// One view per `prompts` entry, in ascending prompt-path order.
    pub modules: Vec<ModuleView>,
}

/// One generated file handed to the seeder, bytes and all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    /// The generated file's tree-relative path.
    pub path: String,
    /// The file's exact content.
    pub bytes: Vec<u8>,
    /// The file's mode.
    pub mode: u32,
}

/// A seeded module-state plus every component object it references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeededModule {
    /// The seeded module-state value.
    pub state: store_objects::ModuleState,
    /// Every component object, keyed by object name to its envelope bytes.
    pub objects: BTreeMap<String, Vec<u8>>,
}

/// What a `napl migrate` run did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrateOutcome {
    /// The store was written: its head snapshot and its object count.
    Migrated { head: String, object_count: usize },
    /// The migration refused because the working tree is dirty.
    RefusedDirty,
    /// The migration aborted, carrying the offending keys in byte order.
    Aborted(Vec<String>),
}

#[derive(Deserialize)]
struct RawMap {
    files: BTreeMap<String, RawFile>,
    prompts: BTreeMap<String, RawPrompt>,
}

#[derive(Deserialize)]
struct RawFile {
    hash: String,
}

#[derive(Deserialize)]
struct RawPrompt {
    module: String,
    targets: BTreeMap<String, RawTarget>,
}

#[derive(Deserialize)]
struct RawTarget {
    files: Vec<String>,
}

/// Read the fields of `map.json` this module needs, ignoring every other field
/// of the foreign document.
pub fn parse_map(map_text: &str) -> Result<MapView, MigrateIoError> {
    let raw: RawMap = serde_json::from_str(map_text)
        .map_err(|error| MigrateIoError::MalformedMap(error.to_string()))?;

    let current_hashes = raw
        .files
        .into_iter()
        .map(|(path, file)| (path, file.hash))
        .collect();

    let modules = raw
        .prompts
        .into_iter()
        .map(|(prompt_path, prompt)| ModuleView {
            module: prompt.module,
            prompt_path,
            targets: prompt
                .targets
                .into_iter()
                .map(|(target, entry)| (target, entry.files))
                .collect(),
        })
        .collect();

    Ok(MapView {
        current_hashes,
        modules,
    })
}

/// Resolve `rel` against `root` purely lexically, refusing any path that is
/// absolute or that climbs to or above `root`.
pub fn contained_path(root: &Path, rel: &str) -> Result<PathBuf, MigrateIoError> {
    let candidate = Path::new(rel);
    if candidate.is_absolute() {
        return Err(MigrateIoError::Io(format!(
            "refusing an absolute path outside the migration root: {rel}"
        )));
    }

    let mut normalized = PathBuf::new();
    let mut depth = 0usize;
    for component in candidate.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                return Err(MigrateIoError::Io(format!(
                    "refusing a rooted path outside the migration root: {rel}"
                )));
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if depth == 0 {
                    return Err(MigrateIoError::Io(format!(
                        "refusing a path that climbs above the migration root: {rel}"
                    )));
                }
                depth -= 1;
                normalized.pop();
            }
            Component::Normal(part) => {
                depth += 1;
                normalized.push(part);
            }
        }
    }

    if depth == 0 {
        return Err(MigrateIoError::Io(format!(
            "refusing a path that does not stay within the migration root: {rel}"
        )));
    }

    Ok(root.join(normalized))
}

/// Read the contained file at `root` joined with `rel` as text.
pub fn read_to_string_at(root: &Path, rel: &str) -> Result<String, MigrateIoError> {
    let path = contained_path(root, rel)?;
    std::fs::read_to_string(path).map_err(|error| MigrateIoError::Io(error.to_string()))
}

/// Read the contained file at `root` joined with `rel` as raw bytes.
pub fn read_bytes_at(root: &Path, rel: &str) -> Result<Vec<u8>, MigrateIoError> {
    let path = contained_path(root, rel)?;
    std::fs::read(path).map_err(|error| MigrateIoError::Io(error.to_string()))
}

/// Read an optional contained artifact: a definite absence is `None`, and any
/// error while probing its existence is an error, never an absence.
pub fn read_optional_at(root: &Path, rel: &str) -> Result<Option<Vec<u8>>, MigrateIoError> {
    let path = contained_path(root, rel)?;
    let exists = path
        .try_exists()
        .map_err(|error| MigrateIoError::Io(error.to_string()))?;
    if !exists {
        return Ok(None);
    }
    std::fs::read(path)
        .map(Some)
        .map_err(|error| MigrateIoError::Io(error.to_string()))
}

fn module_inventory(map: &MapView) -> BTreeSet<String> {
    map.modules
        .iter()
        .map(|module| module.module.clone())
        .collect()
}

/// Render the audit report from the two legacy texts, touching no disk.
pub fn audit_report_from(journal_text: &str, map_text: &str) -> Result<String, MigrateIoError> {
    let map = parse_map(map_text)?;
    let journal = migrate_core::parse_journal(journal_text);
    let result = migrate_core::audit(&journal, &map.current_hashes, &module_inventory(&map));
    Ok(migrate_core::render_audit_report(&result))
}

/// The whole body of the read-only `napl migrate --audit` command.
pub fn run_audit(root: &Path) -> Result<String, MigrateIoError> {
    let journal_text = read_to_string_at(root, "journal.jsonl")?;
    let map_text = read_to_string_at(root, "map.json")?;
    audit_report_from(&journal_text, &map_text)
}

/// The object's store-relative path under the two-character fan-out.
pub fn object_path(name: &str) -> String {
    let split = name
        .char_indices()
        .nth(2)
        .map(|(index, _)| index)
        .unwrap_or(name.len());
    let (shard, rest) = name.split_at(split);
    format!("objects/{shard}/{rest}")
}

/// Bulk-write a staged store into a fresh single-writer directory.
pub fn materialize_staged_store(
    staged: &migrate_core::StagedStore,
    dest: &Path,
) -> Result<(), MigrateIoError> {
    for (name, envelope) in &staged.objects {
        let path = dest.join(object_path(name));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| MigrateIoError::Io(error.to_string()))?;
        }
        publish_atomically(&path, envelope)?;
    }
    let head = format!("{}\n", staged.head);
    publish_atomically(&dest.join("HEAD"), head.as_bytes())
}

fn publish_atomically(path: &Path, bytes: &[u8]) -> Result<(), MigrateIoError> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, bytes).map_err(|error| MigrateIoError::Io(error.to_string()))?;
    std::fs::rename(&temp, path).map_err(|error| MigrateIoError::Io(error.to_string()))
}

fn canonical_attribution(module: &str, yaml_bytes: &[u8]) -> Result<Vec<u8>, MigrateIoError> {
    let text = std::str::from_utf8(yaml_bytes).map_err(|error| {
        MigrateIoError::Io(format!(
            "the attribution of module {module} is not valid UTF-8: {error}"
        ))
    })?;
    let yaml: serde_yaml::Value = serde_yaml::from_str(text).map_err(|error| {
        MigrateIoError::Io(format!(
            "the attribution of module {module} is not valid YAML: {error}"
        ))
    })?;
    let value = serde_json::to_value(yaml).map_err(|error| {
        MigrateIoError::Io(format!(
            "the attribution of module {module} is not representable as json: {error}"
        ))
    })?;
    let parsed = schemas_attribution::validate_attribution(value).map_err(|error| {
        MigrateIoError::Io(format!(
            "the attribution of module {module} does not validate: {error}"
        ))
    })?;

    let document = store_diff::Attribution {
        module: parsed.module,
        target: parsed.target,
        entries: parsed
            .entries
            .iter()
            .map(|entry| store_diff::OwnershipEntry {
                prompt_lines: [entry.prompt_lines.start, entry.prompt_lines.end],
                file: entry.file.clone(),
                lines: [entry.lines.start, entry.lines.end],
                note: entry.note.clone(),
            })
            .collect(),
    };

    let ownership = serde_json::to_value(&document).map_err(|error| {
        MigrateIoError::Io(format!(
            "the ownership document of module {module} does not serialize: {error}"
        ))
    })?;
    store_diff::validate_attribution(ownership.clone()).map_err(|error| {
        MigrateIoError::Io(format!(
            "the ownership document of module {module} does not revalidate: {error:?}"
        ))
    })?;

    Ok(store_hash::canonical_json(&ownership))
}

fn blob_object(bytes: &[u8]) -> (String, Vec<u8>) {
    (
        store_hash::object_name(store_hash::ObjectKind::Blob, bytes),
        store_hash::envelope_bytes(store_hash::ObjectKind::Blob, bytes),
    )
}

/// Seed one module-state from the bytes of its current working files, plus
/// every component object that state references. The `attribution_bytes` are
/// the store's canonical attribution blob, already mapped from the on-disk
/// YAML by the caller, and are published byte for byte with no re-encoding.
pub fn seed_module_state(
    prompt_bytes: &[u8],
    mapl_bytes: Option<&[u8]>,
    ir_bytes: Option<&[u8]>,
    target: &str,
    generated: &[GeneratedFile],
    attribution_bytes: Option<&[u8]>,
) -> SeededModule {
    let mut objects: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    let (prompt_blob, prompt_envelope) = blob_object(prompt_bytes);
    objects.insert(prompt_blob.clone(), prompt_envelope);

    let prompt = String::from_utf8_lossy(prompt_bytes).into_owned();
    let index = store_blocks::segment(&prompt, store_blocks::SEG_VERSION);
    let block_index = store_blocks::block_index_object_name(&index);
    let index_value = serde_json::to_value(&index).expect("a block index always serializes");
    objects.insert(
        block_index.clone(),
        store_hash::envelope_bytes(
            store_hash::ObjectKind::BlockIndex,
            &store_hash::canonical_json(&index_value),
        ),
    );

    let mut optional_blob = |bytes: Option<&[u8]>| -> Option<String> {
        let bytes = bytes?;
        let (name, envelope) = blob_object(bytes);
        objects.insert(name.clone(), envelope);
        Some(name)
    };
    let mapl = optional_blob(mapl_bytes);
    let ir = optional_blob(ir_bytes);
    let attribution = optional_blob(attribution_bytes);

    let mut tree_files: Vec<store_tree::TreeFile> = Vec::with_capacity(generated.len());
    for file in generated {
        let (name, envelope) = blob_object(&file.bytes);
        objects.insert(name.clone(), envelope);
        tree_files.push(store_tree::TreeFile {
            path: file.path.clone(),
            hash: name,
            mode: file.mode,
        });
    }
    let built = store_tree::build_tree(&tree_files).expect("the generated file set builds a tree");
    for (name, tree) in &built.objects {
        let value = serde_json::to_value(tree).expect("a tree always serializes");
        objects.insert(
            name.clone(),
            store_hash::envelope_bytes(
                store_hash::ObjectKind::Tree,
                &store_hash::canonical_json(&value),
            ),
        );
    }

    let mut targets = BTreeMap::new();
    targets.insert(
        target.to_string(),
        store_objects::TargetArtifacts {
            generated_tree: built.root,
            attribution,
        },
    );

    SeededModule {
        state: store_objects::ModuleState {
            prompt_blob,
            block_index,
            mapl,
            ir,
            targets,
        },
        objects,
    }
}

/// The whole body of the `napl migrate` command: audit, refuse, abort, or seed
/// and materialize the staged store into `dest`. The `prompt_paths` mapping
/// carries each module's authored full `.napl` source path relative to `root`,
/// the single source both the prompt blob and the block index derive from.
pub fn run_migrate(
    root: &Path,
    dest: &Path,
    dirty: bool,
    sanctioned: &migrate_core::AuditResult,
    prompt_paths: &BTreeMap<String, String>,
) -> Result<MigrateOutcome, MigrateIoError> {
    let journal_text = read_to_string_at(root, "journal.jsonl")?;
    let map_text = read_to_string_at(root, "map.json")?;
    let map = parse_map(&map_text)?;
    let journal = migrate_core::parse_journal(&journal_text);
    let current = migrate_core::audit(&journal, &map.current_hashes, &module_inventory(&map));

    if dirty {
        return Ok(MigrateOutcome::RefusedDirty);
    }

    if let migrate_core::MigrateDecision::Abort(keys) =
        migrate_core::compare_to_sanctioned(&current, sanctioned)
    {
        return Ok(MigrateOutcome::Aborted(keys));
    }

    let mut seeds: BTreeMap<String, store_objects::ModuleState> = BTreeMap::new();
    let mut seeded_objects: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for module in &map.modules {
        let Some((target, files)) = module.targets.iter().next() else {
            continue;
        };
        let prompt_path = prompt_paths.get(&module.module).ok_or_else(|| {
            MigrateIoError::Io(format!(
                "no authored prompt source path for module {}",
                module.module
            ))
        })?;
        let prompt_bytes = read_bytes_at(root, prompt_path)?;
        let mapl_bytes = read_optional_at(root, &format!(".napl/mapl/{}.mapl", module.module))?;
        let ir_bytes = read_optional_at(root, &format!(".napl/ir/{}.yaml", module.module))?;
        let attribution_yaml =
            read_optional_at(root, &format!(".napl/attribution/{}.yaml", module.module))?;
        let attribution_bytes = match attribution_yaml {
            Some(yaml) => Some(canonical_attribution(&module.module, &yaml)?),
            None => None,
        };

        let prefix = format!(".napl/src/{target}/");
        let mut generated = Vec::with_capacity(files.len());
        for path in files {
            let tree_path = path.strip_prefix(&prefix).ok_or_else(|| {
                MigrateIoError::Io(format!(
                    "generated file path {path} does not begin with {prefix}"
                ))
            })?;
            generated.push(GeneratedFile {
                path: tree_path.to_string(),
                bytes: read_bytes_at(root, path)?,
                mode: store_tree::FILE_MODE,
            });
        }

        let seeded = seed_module_state(
            &prompt_bytes,
            mapl_bytes.as_deref(),
            ir_bytes.as_deref(),
            target,
            &generated,
            attribution_bytes.as_deref(),
        );
        seeds.insert(module.module.clone(), seeded.state);
        seeded_objects.extend(seeded.objects);
    }

    let mut staged = migrate_core::build_staged_store(&journal, &current, &seeds, GENESIS_PARENT);
    staged.objects.extend(seeded_objects);
    materialize_staged_store(&staged, dest)?;

    Ok(MigrateOutcome::Migrated {
        head: staged.head.clone(),
        object_count: staged.objects.len(),
    })
}
