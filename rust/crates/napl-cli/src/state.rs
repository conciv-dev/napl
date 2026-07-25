//! On-disk state readers: the lock. The filesystem I/O and the parsing it wraps
//! are the generated `state_io` crate (which the generated command crates compose
//! for the map and journal); this shell maps its message strings to `CliError` and
//! preserves the public signature the gen and reconcile shells still call.

use std::path::Path;

use napl_core::schemas::HlLock;

use crate::error::{CliError, CliResult};

/// Read and validate the lock, mirroring `readLock`.
pub fn read_lock(lock_path: &Path) -> CliResult<HlLock> {
    state_io::read_lock(lock_path).map_err(CliError::new)
}
