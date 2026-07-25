//! The `napl` binary: clap parsing and command dispatch. All user-facing errors
//! are printed to stderr as `napl: {message}` with exit code 1, matching the
//! TypeScript CLI's behavior.

mod clock;
mod cmd_build;
mod cmd_gen;
mod cmd_reconcile;
mod cmd_watch;
mod driftdetect;
mod error;
mod fsutil;
mod paths;
mod process;
mod snapshot;
mod state;
mod statusclass;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "napl",
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create the .napl/ structure, lock.json, and an example prompt.
    Init,
    /// Deprecated — gen now works directly from prompts.
    Build,
    /// Run a coding agent that writes target code from prompts, then lock and derive IR + attribution.
    Gen {
        /// Target language (e.g. typescript, react).
        target: String,
        /// Regenerate every prompt even when the prompt has not changed.
        #[arg(short = 'f', long)]
        force: bool,
        /// Force from-scratch generation instead of automatic incremental mode.
        #[arg(long)]
        full: bool,
        /// Scope the run to a single module by name.
        #[arg(short = 'm', long)]
        module: Option<String>,
    },
    /// Git-blame-style line history for a generated file.
    Blame {
        /// A generated file under .napl/src/<target>/.
        file: Option<String>,
        /// Blame only a single 1-based line.
        #[arg(short = 'l', long)]
        line: Option<usize>,
        /// Print the summary of a single gen journal entry.
        #[arg(short = 'g', long)]
        gen: Option<i64>,
        /// Also show the prompt edit that caused each line.
        #[arg(short = 'v', long)]
        verbose: bool,
    },
    /// Fold drifted src edits back into the prompt, then leave the module stale for regen.
    Reconcile {
        /// Target language (e.g. typescript, react).
        target: String,
        /// Scope the run to a single module by name.
        #[arg(short = 'm', long)]
        module: Option<String>,
    },
    /// Watch prompt files and auto-run gen for changed modules on save.
    Watch {
        /// Target language (e.g. typescript, react).
        target: String,
        /// Scope the run to a single module by name.
        #[arg(short = 'm', long)]
        module: Option<String>,
        /// Debounce window in milliseconds before a settled change triggers gen.
        #[arg(long, default_value_t = 400)]
        debounce: u64,
        /// Process the currently-pending changes once, then exit.
        #[arg(long)]
        once: bool,
    },
    /// Report clean / prompt-stale / DRIFT / unattributed per prompt.
    Status,
    /// Run generated tests for a target without regenerating.
    Test {
        /// Target language.
        #[arg(default_value = "typescript")]
        target: String,
    },
    /// Start the language server over stdio (used by editor extensions).
    Lsp,
}

fn main() {
    std::process::exit(real_main());
}

fn real_main() -> i32 {
    let raw: Vec<String> = std::env::args().collect();
    if raw.get(1).map(String::as_str) == Some("--version") {
        println!("0.1.0");
        return 0;
    }

    let cli = Cli::parse();
    let root = std::env::current_dir().unwrap_or_default();

    let result = match cli.command {
        Command::Init => cmd_init_io::run(&root).map_err(error::CliError::new),
        Command::Build => cmd_build::run(),
        Command::Gen {
            target,
            force,
            full,
            module,
        } => cmd_gen::run(
            &root,
            &cmd_gen::GenArgs {
                target: &target,
                force,
                full,
                module: module.as_deref(),
            },
        ),
        Command::Blame {
            file,
            line,
            gen,
            verbose,
        } => cmd_blame_io::run(
            &root,
            &cmd_blame_io::BlameArgs {
                file: file.as_deref(),
                line,
                gen,
                verbose,
            },
        )
        .map_err(error::CliError::new),
        Command::Reconcile { target, module } => cmd_reconcile::run(
            &root,
            &cmd_reconcile::ReconcileArgs {
                target: &target,
                module: module.as_deref(),
            },
        ),
        Command::Watch {
            target,
            module,
            debounce,
            once,
        } => cmd_watch::run(
            &root,
            &cmd_watch::WatchArgs {
                target: &target,
                module: module.as_deref(),
                debounce,
                once,
            },
        ),
        Command::Status => cmd_status_io::run(&root, &clock::now).map_err(error::CliError::new),
        Command::Test { target } => cmd_test_io::run(&root, &target).map_err(error::CliError::new),
        Command::Lsp => napl_lsp::run()
            .map(|()| 0)
            .map_err(|error| error::CliError::new(error.to_string())),
    };

    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("napl: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use blame_render::{format_blame_row, mode_str, render_blame_gen, why_line};
    use napl_core::blame::BlameLine;
    use napl_core::schemas::{JournalEntry, JournalFile, JournalMode};

    fn entry(gen: i64, module: &str, prompt_diff: &str, files: Vec<JournalFile>) -> JournalEntry {
        JournalEntry {
            gen,
            timestamp: "2026-07-24T00:00:00.000Z".to_string(),
            module: module.to_string(),
            target: "typescript".to_string(),
            prompt_hash: "hp".to_string(),
            prompt_diff: prompt_diff.to_string(),
            mode: JournalMode::Full,
            files,
        }
    }

    fn journal_file(path: &str) -> JournalFile {
        JournalFile {
            path: path.to_string(),
            patch: String::new(),
            hash_before: None,
            hash_after: "h".to_string(),
        }
    }

    #[test]
    fn mode_str_maps_every_variant() {
        assert_eq!(mode_str(JournalMode::Full), "full");
        assert_eq!(mode_str(JournalMode::Incremental), "incremental");
        assert_eq!(mode_str(JournalMode::Reconcile), "reconcile");
    }

    #[test]
    fn format_blame_row_is_two_space_separated() {
        let line = BlameLine {
            line: 4,
            gen: 7,
            timestamp: "2026-07-24T00:00:00.000Z".to_string(),
            module: "greeting".to_string(),
            text: "export function greet() {".to_string(),
        };
        assert_eq!(
            format_blame_row(&line),
            "gen #7  2026-07-24T00:00:00.000Z  greeting  export function greet() {"
        );
    }

    #[test]
    fn why_line_is_initial_generation_for_empty_diff() {
        assert_eq!(why_line(""), "initial generation");
    }

    #[test]
    fn why_line_reports_the_first_added_prompt_line() {
        let diff = "@@ -1,1 +1,2 @@\n context\n+the new behavior line\n";
        assert_eq!(why_line(diff), "the new behavior line");
    }

    #[test]
    fn render_blame_gen_not_found_exits_one() {
        let render = render_blame_gen(&[entry(1, "greeting", "", vec![])], 9);
        assert_eq!(render.text, "napl blame: no journal entry for gen #9");
        assert_eq!(render.exit_code, 1);
    }

    #[test]
    fn render_blame_gen_initial_generation_no_files() {
        let render = render_blame_gen(&[entry(1, "greeting", "", vec![])], 1);
        assert_eq!(
            render.text,
            "gen #1  2026-07-24T00:00:00.000Z  greeting (typescript)  mode: full\n\nprompt edit:\n  initial generation\n\nfiles touched:\n  (none)"
        );
        assert_eq!(render.exit_code, 0);
    }

    #[test]
    fn render_blame_gen_indents_prompt_diff_and_lists_files() {
        let render = render_blame_gen(
            &[entry(
                2,
                "greeting",
                "@@ -1,1 +1,2 @@\n context\n+added behavior\n",
                vec![journal_file("src/greeting.ts")],
            )],
            2,
        );
        assert_eq!(
            render.text,
            "gen #2  2026-07-24T00:00:00.000Z  greeting (typescript)  mode: full\n\nprompt edit:\n  @@ -1,1 +1,2 @@\n   context\n  +added behavior\n  \n\nfiles touched:\n  src/greeting.ts"
        );
        assert_eq!(render.exit_code, 0);
    }
}
