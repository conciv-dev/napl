//! The `napl` binary.
//!
//! It reads arguments, runs one command, writes canonical bytes, and exits with
//! the contract's code. It spawns no process: the only process is `napl` itself.

use std::io::Write as _;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let result = napl::cli::run_cli(&cwd, &args);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(&result.stdout);
    let _ = stdout.flush();
    std::process::exit(result.exit_code);
}
