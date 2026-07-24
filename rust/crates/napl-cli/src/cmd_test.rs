//! `napl test [target]`: run a target's test command without regenerating.
//!
//! Stage1: the whole command is the NAPL-generated `cmd_test_io` crate, wrapped
//! here behind the unchanged public surface. The generated crate returns a bare
//! message string on failure, which this adapter maps into `CliError` unchanged.

use std::path::Path;

use crate::error::{CliError, CliResult};

/// Run the target test command and pass through its output and exit code.
pub fn run(root: &Path, target: &str) -> CliResult<i32> {
    cmd_test_io::run(root, target).map_err(CliError::new)
}
