//! `napl blame`: git-blame-style line history over the content-addressed store.
//! The history assembly and rendering flow is the NAPL-generated `cmd_blame_io`
//! store variant; this shell opens a read provider over the store root and builds
//! the three injected store seams (owner resolution over HEAD, the gen-summary
//! renderer, and the prompt-diff renderer over the `blame_render` store variant),
//! then maps the generated error string to `CliError`.

use std::path::Path;

use paths_core::resolve_paths;

use crate::error::{CliError, CliResult};

pub use cmd_blame_io::BlameArgs;

/// Resolve a workspace-relative generated path to the `(module, target)` whose
/// HEAD generated tree carries it, or `None` when no head module owns it.
///
/// A generated file lives under `.napl/src/<target>/<module>/...`: the target is
/// the path component after `.napl/src/`, and the module is the first component
/// of the remaining target-root-relative tree path (the store records tree paths
/// relative to the target root). Ownership is confirmed against HEAD by asking
/// the store reducer for that tree path's history in the module's target tree; a
/// non-empty history means HEAD carries the file, so the pair owns it. A path
/// outside `.napl/src/`, a missing module segment, or a path HEAD never recorded
/// resolves to `None`.
fn resolve_owner_at_head<P: store_reduce::ObjectProvider>(
    provider: &P,
    rel_path: &str,
) -> Result<Option<(String, String)>, String> {
    let Some(rest) = rel_path.strip_prefix(".napl/src/") else {
        return Ok(None);
    };
    let mut segments = rest.splitn(2, '/');
    let Some(target) = segments.next().filter(|segment| !segment.is_empty()) else {
        return Ok(None);
    };
    let Some(tree_path) = segments.next().filter(|segment| !segment.is_empty()) else {
        return Ok(None);
    };
    let Some(module) = tree_path
        .split('/')
        .next()
        .filter(|segment| !segment.is_empty())
    else {
        return Ok(None);
    };
    let history = store_reduce::file_history(provider, module, target, tree_path)
        .map_err(|error| format!("{error:?}"))?;
    if history.is_empty() {
        Ok(None)
    } else {
        Ok(Some((module.to_string(), target.to_string())))
    }
}

/// Run blame: open the provider, build the store seams, and delegate.
pub fn run(root: &Path, args: &BlameArgs) -> CliResult<i32> {
    let paths = resolve_paths(root);
    let provider = store_io::DiskProvider::open(&paths.store_root);

    let resolve_owner = |rel_path: &str| resolve_owner_at_head(&provider, rel_path);

    let render_gen = |ordinal: u64| -> Result<Option<blame_render::BlameGenRender>, String> {
        blame_render::render_gen(&provider, ordinal)
    };

    let render_prompt_diff =
        |ordinal: u64| -> Result<String, String> { blame_render::render_prompt_diff(&provider, ordinal) };

    cmd_blame_io::run(root, args, &resolve_owner, &render_gen, &render_prompt_diff)
        .map_err(CliError::new)
}
