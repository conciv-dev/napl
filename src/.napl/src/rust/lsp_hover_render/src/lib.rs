use body_lines::prompt_body_lines;
use lsp_context::fence_lang;
use lsp_convert::split_lines;
use reverse::{prompt_absolute_lines, ReverseMatch};
use schemas_attribution::AttributionEntry;
use schemas_ir::Ir;
use schemas_map::{declared_targets_for_module, has_module, ModuleFile, NaplMap};
use tower_lsp_server::ls_types::{HoverContents, MarkupContent, MarkupKind};

const CODE_PREVIEW_LINES: usize = 40;

/// A string wrapped as Markdown hover contents.
pub fn markdown_contents(value: String) -> HoverContents {
    HoverContents::Markup(MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    })
}

fn base_name(prompt_file: &str) -> &str {
    match prompt_file.rsplit_once('/') {
        Some((_, name)) => name,
        None => prompt_file,
    }
}

/// The heading, quote, and blank-line block for one reverse match.
pub fn reverse_hover_block(m: &ReverseMatch, text: &str) -> Vec<String> {
    let body = prompt_body_lines(text);
    let (start_doc, end_doc) = prompt_absolute_lines(body.body_start_line, m.prompt_lines);
    let doc_lines = split_lines(text);
    let last = doc_lines.len().saturating_sub(1);
    let end_clamped = end_doc.min(last);
    let span = doc_lines
        .get(start_doc..=end_clamped)
        .map(|slice| slice.join("\n"))
        .unwrap_or_default();

    let note = if m.note.is_empty() {
        "prompt"
    } else {
        m.note.as_str()
    };

    let heading = format!(
        "**\u{21E0} {}:{}** \u{2014} {}",
        base_name(&m.prompt_file),
        start_doc + 1,
        note
    );
    let quote = span
        .split('\n')
        .map(|piece| format!("> {piece}"))
        .collect::<Vec<String>>()
        .join("\n");

    vec![heading, quote, String::new()]
}

/// The Markdown hover shown for a module token in a prompt.
pub fn module_markdown(
    module: &str,
    map: &NaplMap,
    ir: Option<&Ir>,
    implementation: Option<&ModuleFile>,
    code: Option<&str>,
) -> String {
    if !has_module(map, module) {
        return format!(
            "**module `{module}`** \u{2014} not generated yet \u{2014} run `napl gen`."
        );
    }

    let declared = declared_targets_for_module(map, module);
    let targets = if declared.is_empty() {
        "(none)".to_string()
    } else {
        declared.join(", ")
    };

    let mut lines = vec![format!("### module `{module}`"), format!("**targets:** {targets}")];

    if let Some(ir) = ir {
        if !ir.functions.is_empty() {
            lines.push(String::new());
            lines.push("**signatures (IR)**".to_string());
            for function in &ir.functions {
                lines.push(format!("- `{}`", function.signature));
            }
        }
    }

    let Some(implementation) = implementation else {
        lines.push(String::new());
        lines.push("_no generated code yet \u{2014} run `napl gen`._".to_string());
        return lines.join("\n");
    };

    let Some(code) = code else {
        lines.push(String::new());
        lines.push(format!(
            "_generated file missing: `{}` \u{2014} run `napl gen`._",
            implementation.file_path
        ));
        return lines.join("\n");
    };

    let code_lines = split_lines(code);
    let snippet = code_lines
        .iter()
        .take(CODE_PREVIEW_LINES)
        .copied()
        .collect::<Vec<&str>>()
        .join("\n");
    let truncation = if code_lines.len() > CODE_PREVIEW_LINES {
        "\n\u{2026}"
    } else {
        ""
    };

    lines.push(String::new());
    lines.push(format!(
        "**generated ({}) \u{2014} `{}`**",
        implementation.target, implementation.file_path
    ));
    lines.push(format!("```{}", fence_lang(&implementation.file_path)));
    lines.push(format!("{snippet}{truncation}"));
    lines.push("```".to_string());
    lines.join("\n")
}

/// The Markdown hover shown for a prompt body line's attribution entries.
pub fn attribution_markdown(
    entries: &[&AttributionEntry],
    codes: &[Option<String>],
) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();

    for (entry, code) in entries.iter().zip(codes.iter()) {
        let heading = if entry.note.is_empty() {
            "implemented by"
        } else {
            entry.note.as_str()
        };
        lines.push(format!(
            "**{heading}** \u{2014} `{}` lines {}\u{2013}{}",
            entry.file, entry.lines.start, entry.lines.end
        ));

        if let Some(code) = code {
            let code_lines = split_lines(code);
            let start = entry.lines.start as usize - 1;
            let end = (entry.lines.end as usize).min(code_lines.len());
            if start < end {
                lines.push(format!("```{}", fence_lang(&entry.file)));
                lines.push(code_lines[start..end].join("\n"));
                lines.push("```".to_string());
            }
        }
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_line_range::LineRange;
    use schemas_map::parse_map;

    fn match_at(prompt_file: &str, note: &str, start: u32, end: u32) -> ReverseMatch {
        ReverseMatch {
            module: "m".to_string(),
            target: "rust".to_string(),
            prompt_file: prompt_file.to_string(),
            note: note.to_string(),
            prompt_lines: LineRange::new(start, end),
            code_lines: LineRange::new(1, 1),
        }
    }

    fn entry(file: &str, start: u32, end: u32, note: &str) -> AttributionEntry {
        AttributionEntry {
            prompt_lines: LineRange::new(1, 1),
            file: file.to_string(),
            lines: LineRange::new(start, end),
            note: note.to_string(),
        }
    }

    fn map_with(module: &str, declared: &[&str]) -> NaplMap {
        let targets = declared
            .iter()
            .map(|t| format!("\"{t}\""))
            .collect::<Vec<String>>()
            .join(",");
        let raw = format!(
            r#"{{"version":2,"prompts":{{"a.napl":{{"module":"{module}","promptHash":"h","declaredTargets":[{targets}],"targets":{{}}}}}},"files":{{}}}}"#
        );
        parse_map(&raw).expect("valid map")
    }

    #[test]
    fn markdown_contents_wraps_the_value() {
        let contents = markdown_contents("hello".to_string());
        match contents {
            HoverContents::Markup(markup) => {
                assert_eq!(markup.kind, MarkupKind::Markdown);
                assert_eq!(markup.value, "hello");
            }
            _ => panic!("expected markup contents"),
        }
    }

    #[test]
    fn reverse_block_quotes_the_prompt_span() {
        let text = "---\ntitle: x\n---\nfirst line\nsecond line\nthird line\n";
        let m = match_at("prompts/foo.napl", "does a thing", 1, 2);
        let block = reverse_hover_block(&m, text);
        assert_eq!(
            block,
            vec![
                "**\u{21E0} foo.napl:4** \u{2014} does a thing".to_string(),
                "> first line\n> second line".to_string(),
                String::new(),
            ]
        );
    }

    #[test]
    fn reverse_block_defaults_the_note_and_the_base_name() {
        let text = "alpha\nbeta\n";
        let m = match_at("foo.napl", "", 1, 1);
        let block = reverse_hover_block(&m, text);
        assert_eq!(block[0], "**\u{21E0} foo.napl:1** \u{2014} prompt");
        assert_eq!(block[1], "> alpha");
    }

    #[test]
    fn reverse_block_clamps_a_range_past_the_end() {
        let text = "alpha\nbeta";
        let m = match_at("foo.napl", "note", 1, 9);
        let block = reverse_hover_block(&m, text);
        assert_eq!(block[1], "> alpha\n> beta");
    }

    #[test]
    fn reverse_block_yields_an_empty_quote_for_an_unreachable_start() {
        let text = "alpha\nbeta";
        let m = match_at("foo.napl", "note", 9, 9);
        let block = reverse_hover_block(&m, text);
        assert_eq!(block[0], "**\u{21E0} foo.napl:9** \u{2014} note");
        assert_eq!(block[1], "> ");
    }

    #[test]
    fn module_markdown_reports_an_unknown_module() {
        let map = map_with("other", &["rust"]);
        assert_eq!(
            module_markdown("mine", &map, None, None, None),
            "**module `mine`** \u{2014} not generated yet \u{2014} run `napl gen`."
        );
    }

    #[test]
    fn module_markdown_without_an_implementation() {
        let map = map_with("mine", &["rust", "ts"]);
        assert_eq!(
            module_markdown("mine", &map, None, None, None),
            "### module `mine`\n**targets:** rust, ts\n\n_no generated code yet \u{2014} run `napl gen`._"
        );
    }

    #[test]
    fn module_markdown_reports_no_declared_targets() {
        let map = map_with("mine", &[]);
        let rendered = module_markdown("mine", &map, None, None, None);
        assert!(rendered.contains("**targets:** (none)"));
    }

    #[test]
    fn module_markdown_lists_ir_signatures() {
        let map = map_with("mine", &["rust"]);
        let ir: Ir = serde_json::from_str(
            r#"{"module":"mine","functions":[{"name":"a","signature":"fn a() -> u8","behavior":"b"},{"name":"c","signature":"fn c()","behavior":"d"}]}"#,
        )
        .expect("valid ir");
        let rendered = module_markdown("mine", &map, Some(&ir), None, None);
        assert_eq!(
            rendered,
            "### module `mine`\n**targets:** rust\n\n**signatures (IR)**\n- `fn a() -> u8`\n- `fn c()`\n\n_no generated code yet \u{2014} run `napl gen`._"
        );
    }

    #[test]
    fn module_markdown_skips_an_empty_ir_function_list() {
        let map = map_with("mine", &["rust"]);
        let ir: Ir = serde_json::from_str(r#"{"module":"mine"}"#).expect("valid ir");
        let rendered = module_markdown("mine", &map, Some(&ir), None, None);
        assert!(!rendered.contains("signatures (IR)"));
    }

    #[test]
    fn module_markdown_reports_a_missing_generated_file() {
        let map = map_with("mine", &["rust"]);
        let file = ModuleFile {
            target: "rust".to_string(),
            file_path: "src/mine.rs".to_string(),
        };
        let rendered = module_markdown("mine", &map, None, Some(&file), None);
        assert!(rendered.ends_with(
            "\n\n_generated file missing: `src/mine.rs` \u{2014} run `napl gen`._"
        ));
    }

    #[test]
    fn module_markdown_shows_the_generated_code() {
        let map = map_with("mine", &["ts"]);
        let file = ModuleFile {
            target: "ts".to_string(),
            file_path: "src/mine.ts".to_string(),
        };
        let rendered = module_markdown("mine", &map, None, Some(&file), Some("one\ntwo"));
        assert_eq!(
            rendered,
            "### module `mine`\n**targets:** ts\n\n**generated (ts) \u{2014} `src/mine.ts`**\n```ts\none\ntwo\n```"
        );
    }

    #[test]
    fn module_markdown_truncates_long_code() {
        let map = map_with("mine", &["ts"]);
        let file = ModuleFile {
            target: "ts".to_string(),
            file_path: "src/mine.ts".to_string(),
        };
        let code = (1..=45)
            .map(|n| format!("line {n}"))
            .collect::<Vec<String>>()
            .join("\n");
        let rendered = module_markdown("mine", &map, None, Some(&file), Some(&code));
        assert!(rendered.contains("line 40\n\u{2026}\n```"));
        assert!(!rendered.contains("line 41"));
    }

    #[test]
    fn attribution_markdown_renders_a_heading_and_a_snippet() {
        let e = entry("src/mine.ts", 2, 3, "the note");
        let code = Some("a\nb\nc\nd".to_string());
        assert_eq!(
            attribution_markdown(&[&e], &[code]).expect("some"),
            "**the note** \u{2014} `src/mine.ts` lines 2\u{2013}3\n```ts\nb\nc\n```"
        );
    }

    #[test]
    fn attribution_markdown_defaults_the_heading_and_omits_a_missing_snippet() {
        let e = entry("src/mine.rs", 1, 2, "");
        assert_eq!(
            attribution_markdown(&[&e], &[None]).expect("some"),
            "**implemented by** \u{2014} `src/mine.rs` lines 1\u{2013}2"
        );
    }

    #[test]
    fn attribution_markdown_clamps_the_end_index() {
        let e = entry("src/mine.ts", 1, 9, "note");
        let code = Some("a\nb".to_string());
        assert_eq!(
            attribution_markdown(&[&e], &[code]).expect("some"),
            "**note** \u{2014} `src/mine.ts` lines 1\u{2013}9\n```ts\na\nb\n```"
        );
    }

    #[test]
    fn attribution_markdown_skips_an_empty_slice() {
        let e = entry("src/mine.ts", 5, 6, "note");
        let code = Some("a\nb".to_string());
        assert_eq!(
            attribution_markdown(&[&e], &[code]).expect("some"),
            "**note** \u{2014} `src/mine.ts` lines 5\u{2013}6"
        );
    }

    #[test]
    fn attribution_markdown_walks_every_pair() {
        let first = entry("a.ts", 1, 1, "one");
        let second = entry("b.ts", 1, 1, "two");
        let rendered = attribution_markdown(
            &[&first, &second],
            &[Some("x".to_string()), Some("y".to_string())],
        )
        .expect("some");
        assert_eq!(
            rendered,
            "**one** \u{2014} `a.ts` lines 1\u{2013}1\n```ts\nx\n```\n**two** \u{2014} `b.ts` lines 1\u{2013}1\n```ts\ny\n```"
        );
    }

    #[test]
    fn attribution_markdown_is_none_when_there_is_nothing_to_show() {
        assert_eq!(attribution_markdown(&[], &[]), None);
    }
}
