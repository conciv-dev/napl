//! The `napl blame` command.
//!
//! The I/O shell for `napl blame`: it reads the generation journal and the
//! generated file off disk, then either prints one gen's summary or blames the
//! file line by line. Every user-facing `napl blame:` diagnostic is printed and
//! paired with an exit code; only journal and file reads return `Err`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use blame::blame_file;
use blame_render::{format_blame_row, render_blame_gen, why_line};
use paths_core::{rel_to, resolve_paths};
use schemas_journal::file_history;
use state_io::read_journal;

/// The arguments of `napl blame`.
pub struct BlameArgs<'a> {
    /// The generated file to blame, relative or absolute.
    pub file: Option<&'a str>,
    /// Restrict output to this single 1-based line.
    pub line: Option<usize>,
    /// Print this gen's summary instead of blaming a file.
    pub gen: Option<i64>,
    /// Also show the prompt edit that caused each line.
    pub verbose: bool,
}

/// Render `file` relative to `root`, resolving it against `root` when relative.
fn relative_file(root: &Path, file: &str) -> String {
    let raw = PathBuf::from(file);
    let absolute = if raw.is_absolute() {
        raw
    } else {
        root.join(raw)
    };
    rel_to(root, &absolute)
}

/// Run `napl blame`, emitting each output line through `out`.
fn blame(root: &Path, args: &BlameArgs, out: &mut dyn FnMut(&str)) -> Result<i32, String> {
    let paths = resolve_paths(root);
    let (entries, warnings) = read_journal(&paths.journal_path)?;
    for warning in &warnings {
        out(warning);
    }

    if entries.is_empty() {
        out("napl blame: no gen journal found — run `napl gen` to start recording line history.");
        return Ok(1);
    }

    if let Some(gen) = args.gen {
        let render = render_blame_gen(&entries, gen);
        out(&render.text);
        return Ok(render.exit_code);
    }

    let Some(file) = args.file else {
        out("napl blame: provide a generated file path, or --gen <n>.");
        return Ok(1);
    };

    let rel_path = relative_file(root, file);
    let history = file_history(&entries, &rel_path);
    if history.is_empty() {
        out(&format!(
            "napl blame: no journal history for {rel_path} — is it a generated file under .napl/src/?"
        ));
        return Ok(1);
    }

    let absolute = root.join(&rel_path);
    if !absolute.exists() {
        out(&format!("napl blame: file not found on disk: {rel_path}"));
        return Ok(1);
    }

    let content = std::fs::read_to_string(&absolute).map_err(|e| e.to_string())?;
    let blamed = blame_file(&history, &content);

    let rows: Vec<&blame::BlameLine> = match args.line {
        Some(line) => blamed.iter().filter(|row| row.line == line).collect(),
        None => blamed.iter().collect(),
    };

    if let Some(line) = args.line {
        if rows.is_empty() {
            let count = blamed.len();
            out(&format!(
                "napl blame: line {line} is out of range for {rel_path} ({count} line(s))."
            ));
            return Ok(1);
        }
    }

    let mut explained: HashSet<i64> = HashSet::new();
    for row in rows {
        out(&format_blame_row(row));
        if args.verbose && explained.insert(row.gen) {
            let prompt_diff = history
                .iter()
                .find(|h| h.gen == row.gen)
                .map(|h| h.prompt_diff.as_str())
                .unwrap_or("");
            out(&format!(
                "    why (gen #{}): {}",
                row.gen,
                why_line(prompt_diff)
            ));
        }
    }

    Ok(0)
}

/// Run `napl blame` against `root`, printing to standard output.
pub fn run(root: &Path, args: &BlameArgs) -> Result<i32, String> {
    blame(root, args, &mut |line| println!("{line}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_journal::{file_patch, JournalEntry, JournalFile, JournalMode};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "napl-cmd-blame-io-{}-{}-{}",
            std::process::id(),
            label,
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    /// Escape one string as a JSON string body.
    fn esc(value: &str) -> String {
        let mut out = String::new();
        for ch in value.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ => out.push(ch),
            }
        }
        out
    }

    fn entry_json(entry: &JournalEntry) -> String {
        let files: Vec<String> = entry
            .files
            .iter()
            .map(|f| {
                format!(
                    r#"{{"path":"{}","patch":"{}","hashBefore":null,"hashAfter":"{}"}}"#,
                    esc(&f.path),
                    esc(&f.patch),
                    esc(&f.hash_after)
                )
            })
            .collect();
        format!(
            r#"{{"gen":{},"timestamp":"{}","module":"{}","target":"{}","promptHash":"{}","promptDiff":"{}","mode":"{}","files":[{}]}}"#,
            entry.gen,
            esc(&entry.timestamp),
            esc(&entry.module),
            esc(&entry.target),
            esc(&entry.prompt_hash),
            esc(&entry.prompt_diff),
            blame_render::mode_str(entry.mode),
            files.join(",")
        )
    }

    fn entry(
        gen: i64,
        prompt_diff: &str,
        path: &str,
        before: Option<&str>,
        after: &str,
    ) -> JournalEntry {
        JournalEntry {
            gen,
            timestamp: format!("2024-01-0{gen}T00:00:00Z"),
            module: "demo".to_string(),
            target: "rust".to_string(),
            prompt_hash: format!("hash{gen}"),
            prompt_diff: prompt_diff.to_string(),
            mode: if before.is_none() {
                JournalMode::Full
            } else {
                JournalMode::Incremental
            },
            files: vec![JournalFile {
                path: path.to_string(),
                patch: file_patch(before, after),
                hash_before: None,
                hash_after: format!("after{gen}"),
            }],
        }
    }

    fn write_journal(root: &Path, entries: &[JournalEntry]) {
        let path = resolve_paths(root).journal_path;
        fs::create_dir_all(path.parent().expect("journal parent")).expect("mkdir");
        let mut body = String::new();
        for e in entries {
            body.push_str(&entry_json(e));
            body.push('\n');
        }
        fs::write(&path, body).expect("write journal");
    }

    fn write_journal_raw(root: &Path, raw: &str) {
        let path = resolve_paths(root).journal_path;
        fs::create_dir_all(path.parent().expect("journal parent")).expect("mkdir");
        fs::write(&path, raw).expect("write journal");
    }

    fn write_generated(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().expect("file parent")).expect("mkdir");
        fs::write(&path, content).expect("write generated");
    }

    fn capture(root: &Path, args: &BlameArgs) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let code = blame(root, args, &mut |line| lines.push(line.to_string()));
        (code, lines)
    }

    fn args<'a>(file: Option<&'a str>) -> BlameArgs<'a> {
        BlameArgs {
            file,
            line: None,
            gen: None,
            verbose: false,
        }
    }

    const REL: &str = ".napl/src/rust/demo/src/lib.rs";
    const V1: &str = "alpha\nbeta\n";
    const V2: &str = "alpha\ngamma\ndelta\n";

    /// A root with two gens of `REL` and the second version on disk.
    fn two_gen_root(label: &str) -> PathBuf {
        let root = temp_root(label);
        write_journal(
            &root,
            &[
                entry(1, "", REL, None, V1),
                entry(
                    2,
                    "@@ -1,1 +1,2 @@\n+say gamma\n+say delta",
                    REL,
                    Some(V1),
                    V2,
                ),
            ],
        );
        write_generated(&root, REL, V2);
        root
    }

    #[test]
    fn an_empty_journal_reports_no_history_and_exits_one() {
        let root = temp_root("empty");
        let (code, lines) = capture(&root, &args(Some(REL)));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![
                "napl blame: no gen journal found — run `napl gen` to start recording line history."
            ]
        );
    }

    #[test]
    fn skip_warnings_print_before_the_empty_journal_notice() {
        let root = temp_root("warn");
        write_journal_raw(&root, "not json\n");
        let (code, lines) = capture(&root, &args(Some(REL)));
        assert_eq!(code, Ok(1));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "journal: skipping corrupt line 1 (invalid JSON)");
        assert!(lines[1].starts_with("napl blame: no gen journal found"));
    }

    #[test]
    fn a_gen_summary_is_rendered_and_carries_its_exit_code() {
        let root = two_gen_root("gen");
        let (code, lines) = capture(
            &root,
            &BlameArgs {
                file: None,
                line: None,
                gen: Some(2),
                verbose: false,
            },
        );
        assert_eq!(code, Ok(0));
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].starts_with("gen #2  2024-01-02T00:00:00Z  demo (rust)  mode: incremental")
        );
    }

    #[test]
    fn an_unknown_gen_reports_and_exits_one() {
        let root = two_gen_root("unknown-gen");
        let (code, lines) = capture(
            &root,
            &BlameArgs {
                file: None,
                line: None,
                gen: Some(9),
                verbose: false,
            },
        );
        assert_eq!(code, Ok(1));
        assert_eq!(lines, vec!["napl blame: no journal entry for gen #9"]);
    }

    #[test]
    fn a_missing_file_argument_reports_the_usage_line() {
        let root = two_gen_root("no-file");
        let (code, lines) = capture(&root, &args(None));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec!["napl blame: provide a generated file path, or --gen <n>."]
        );
    }

    #[test]
    fn a_file_without_history_reports_and_exits_one() {
        let root = two_gen_root("no-history");
        let (code, lines) = capture(&root, &args(Some("src/other.rs")));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![
                "napl blame: no journal history for src/other.rs — is it a generated file under .napl/src/?"
            ]
        );
    }

    #[test]
    fn an_absolute_file_argument_normalizes_to_the_relative_path() {
        let root = two_gen_root("absolute");
        let absolute = root.join(REL);
        let (code, lines) = capture(&root, &args(Some(absolute.to_str().expect("utf8"))));
        assert_eq!(code, Ok(0));
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn a_journaled_file_missing_from_disk_reports_and_exits_one() {
        let root = temp_root("gone");
        write_journal(&root, &[entry(1, "", REL, None, V1)]);
        let (code, lines) = capture(&root, &args(Some(REL)));
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![format!("napl blame: file not found on disk: {REL}")]
        );
    }

    #[test]
    fn every_line_is_blamed_to_the_gen_that_last_wrote_it() {
        let root = two_gen_root("rows");
        let (code, lines) = capture(&root, &args(Some(REL)));
        assert_eq!(code, Ok(0));
        assert_eq!(
            lines,
            vec![
                "gen #1  2024-01-01T00:00:00Z  demo  alpha",
                "gen #2  2024-01-02T00:00:00Z  demo  gamma",
                "gen #2  2024-01-02T00:00:00Z  demo  delta",
            ]
        );
    }

    #[test]
    fn a_line_filter_keeps_only_that_row() {
        let root = two_gen_root("line");
        let (code, lines) = capture(
            &root,
            &BlameArgs {
                file: Some(REL),
                line: Some(2),
                gen: None,
                verbose: false,
            },
        );
        assert_eq!(code, Ok(0));
        assert_eq!(lines, vec!["gen #2  2024-01-02T00:00:00Z  demo  gamma"]);
    }

    #[test]
    fn an_out_of_range_line_reports_the_total_count_and_exits_one() {
        let root = two_gen_root("range");
        let (code, lines) = capture(
            &root,
            &BlameArgs {
                file: Some(REL),
                line: Some(99),
                gen: None,
                verbose: false,
            },
        );
        assert_eq!(code, Ok(1));
        assert_eq!(
            lines,
            vec![format!(
                "napl blame: line 99 is out of range for {REL} (3 line(s))."
            )]
        );
    }

    #[test]
    fn verbose_explains_each_gen_once_in_first_appearance_order() {
        let root = two_gen_root("verbose");
        let (code, lines) = capture(
            &root,
            &BlameArgs {
                file: Some(REL),
                line: None,
                gen: None,
                verbose: true,
            },
        );
        assert_eq!(code, Ok(0));
        assert_eq!(
            lines,
            vec![
                "gen #1  2024-01-01T00:00:00Z  demo  alpha",
                "    why (gen #1): initial generation",
                "gen #2  2024-01-02T00:00:00Z  demo  gamma",
                "    why (gen #2): say gamma",
                "gen #2  2024-01-02T00:00:00Z  demo  delta",
            ]
        );
    }
}
