//! `napl status`: classify every prompt over the content-addressed store. The
//! classify-and-report flow is the NAPL-generated `cmd_status_io` store variant;
//! this shell resolves the store root and builds the three injected seams the
//! store command needs (startup recovery over `store_io`, move healing over the
//! `healing_io` store variant committing through `cmd_gen_io`'s one pinned
//! `commit_event` entry, and the working-tree observer over the `snapshot_io`
//! store walk), then maps the generated error string to `CliError`.
//!
//! Glue choices not pinned by the corpus (reported with the candidate): the heal
//! stamps each committed `move` event with the engine resolved from the lock (the
//! same identity gen and reconcile stamp), mints a `status-{pid}-{now}` batch id,
//! and heals each target directory present under `.napl/src`.

use std::path::Path;

use napl_core::schemas::resolve_agent_config;
use napl_core::targets::get_adapter;
use paths_core::{rel_to, resolve_paths};
use snapshot_filter::make_filter;

use crate::clock;
use crate::error::{CliError, CliResult};
use crate::process::{engine_id, is_alive, resolve_engine, this_host};
use crate::state::read_lock;

/// Run status: build the store seams and delegate to the generated command.
pub fn run(root: &Path) -> CliResult<i32> {
    let paths = resolve_paths(root);
    let host = this_host();
    let provider = store_io::DiskProvider::open(&paths.store_root);

    let recover = || -> Result<(), String> {
        store_io::recover(&paths.store_root, root, &host, &is_alive)
            .map_err(|error| format!("{error:?}"))
    };

    let aliases = state_io::load_prompt_aliases(&paths.lock_path);
    let prompt_files =
        paths_walk::find_prompt_files(root, &aliases).map_err(|error| error.to_string());
    let modules = match prompt_files {
        Ok(files) => {
            let mut pairs: Vec<(String, String)> = Vec::new();
            for file in &files {
                if let Ok(raw) = std::fs::read_to_string(file) {
                    pairs.push((raw, rel_to(root, file)));
                }
            }
            discovery_core::module_paths_from(&pairs)
        }
        Err(error) => return Err(CliError::new(error)),
    };

    let engine_name = match read_lock(&paths.lock_path) {
        Ok(lock) => engine_id(&resolve_engine(&resolve_agent_config(&lock))),
        Err(_) => "claude",
    };
    let batch_id = format!("status-{}-{}", std::process::id(), clock::now());

    let targets: Vec<String> = std::fs::read_dir(&paths.src_dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();

    let commit_move = |commit: &healing_io::MoveCommit| -> Result<u64, String> {
        cmd_gen_io::commit_event(
            &paths.store_root,
            root,
            &provider,
            &batch_id,
            engine_name,
            &clock::now,
            &host,
            &is_alive,
            &cmd_gen_io::EventCommit::Move {
                module: commit.module.clone(),
                target: commit.target.clone(),
                healed_tree: commit.healed_tree.clone(),
                context: commit.context.clone(),
            },
        )
    };

    let heal = || -> Result<u64, String> {
        let mut total = 0u64;
        for target in &targets {
            let healed = healing_io::heal_moved_files_at_head(
                &provider,
                root,
                &paths,
                target,
                &modules,
                &commit_move,
            )?;
            total += healed.len() as u64;
        }
        Ok(total)
    };

    let observe = |module: &str, target: &str| -> Result<Option<String>, String> {
        let adapter = get_adapter(target)?;
        let filter = make_filter(
            &adapter.attribution_exclude_dirs,
            &adapter.attribution_exclude_files,
            &adapter.attribution_exclude_root_files,
            &adapter.attribution_exclude_suffixes,
        );
        let target_dir = paths.src_dir.join(target);
        let contents = snapshot_io::snapshot_contents(&target_dir, &filter)?;
        let module_prefix = format!("{module}/");
        let mut tree_files: Vec<store_tree::TreeFile> = Vec::new();
        for (absolute, content) in &contents {
            let path = rel_to(&target_dir, Path::new(absolute)).replace(std::path::MAIN_SEPARATOR, "/");
            if path == module || path.starts_with(&module_prefix) {
                tree_files.push(store_tree::TreeFile {
                    path,
                    hash: store_hash::object_name(store_hash::ObjectKind::Blob, content.as_bytes()),
                    mode: store_tree::FILE_MODE,
                });
            }
        }
        if tree_files.is_empty() {
            return Ok(None);
        }
        let built = store_tree::build_tree(&tree_files).map_err(|error| format!("{error:?}"))?;
        Ok(Some(built.root))
    };

    cmd_status_io::run(root, &observe, &heal, &recover).map_err(CliError::new)
}
