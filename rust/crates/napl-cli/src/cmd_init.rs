//! `napl init`: scaffold the `.napl` layout, lock, map, guard docs, example
//! prompt, `.claude/settings.json`, and the pre-commit hook.
//!
//! Stage1: the whole command is the NAPL-generated `cmd_init_io` crate, wrapped
//! here behind the unchanged public surface. The generated crate returns a bare
//! message string on failure, which this adapter maps into `CliError` unchanged.

use std::path::Path;

use crate::error::{CliError, CliResult};

/// Run init.
pub fn run(root: &Path) -> CliResult<i32> {
    cmd_init_io::run(root).map_err(CliError::new)
}
