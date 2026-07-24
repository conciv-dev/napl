//! `napl status`: classify every prompt and exit 1 on drift/unattributed.
//!
//! Stage1: the whole command is the NAPL-generated `cmd_status_io` crate, wrapped
//! here behind the unchanged public surface. The clock seam (`now`) is injected
//! from the hand-written `clock` shell; the generated crate returns a bare message
//! string on failure, which this adapter maps into `CliError` unchanged.

use std::path::Path;

use crate::error::{CliError, CliResult};

/// Run status classification across all prompts.
pub fn run(root: &Path) -> CliResult<i32> {
    cmd_status_io::run(root, &crate::clock::now).map_err(CliError::new)
}
