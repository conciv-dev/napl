use napl_lsp::hover_render::{
    attribution_markdown, markdown_contents, module_markdown, reverse_hover_block,
};

use reverse::ReverseMatch;
use schemas_attribution::AttributionEntry;
use schemas_ir::{validate_ir, Ir};
use schemas_line_range::LineRange;
use schemas_map::{parse_map, ModuleFile, NaplMap};
use serde_json::json;
use tower_lsp_server::ls_types::{HoverContents, MarkupKind};

const PROMPT_RAW: &str = "---\nmodule: greeting\ntargets: [typescript]\n---\nGreet a user.\n\nThe greet function takes a name.\n";

fn reverse_match(note: &str, start: u32, end: u32) -> ReverseMatch {
    ReverseMatch {
        module: "greeting".to_string(),
        target: "typescript".to_string(),
        prompt_file: "examples/greeting.napl".to_string(),
        note: note.to_string(),
        prompt_lines: LineRange::new(start, end),
        code_lines: LineRange::new(1, 1),
    }
}

fn present_map() -> NaplMap {
    parse_map(
        r#"{"version":2,"prompts":{"examples/greeting.napl":{"module":"greeting","promptHash":"h","declaredTargets":["typescript"]}}}"#,
    )
    .unwrap()
}

fn no_targets_map() -> NaplMap {
    parse_map(r#"{"version":2,"prompts":{"examples/greeting.napl":{"module":"greeting","promptHash":"h"}}}"#)
        .unwrap()
}

fn ir() -> Ir {
    validate_ir(json!({
        "module": "greeting",
        "functions": [{ "name": "greet", "signature": "greet(name): string", "behavior": "returns Hello" }]
    }))
    .unwrap()
}

fn implementation() -> ModuleFile {
    ModuleFile {
        target: "typescript".to_string(),
        file_path: "src/greeting.ts".to_string(),
    }
}

fn attribution_entry(note: &str, file: &str, start: u32, end: u32) -> AttributionEntry {
    AttributionEntry {
        prompt_lines: LineRange::new(3, 3),
        file: file.to_string(),
        lines: LineRange::new(start, end),
        note: note.to_string(),
    }
}

#[test]
fn markdown_contents_wraps_as_markdown_markup() {
    match markdown_contents("hello".to_string()) {
        HoverContents::Markup(markup) => {
            assert_eq!(markup.kind, MarkupKind::Markdown);
            assert_eq!(markup.value, "hello");
        }
        other => panic!("unexpected hover contents: {other:?}"),
    }
}

#[test]
fn reverse_hover_block_renders_backlink_and_quote() {
    assert_eq!(
        reverse_hover_block(&reverse_match("greet function signature", 3, 3), PROMPT_RAW),
        vec![
            "**⇠ greeting.napl:7** — greet function signature".to_string(),
            "> The greet function takes a name.".to_string(),
            String::new(),
        ]
    );
}

#[test]
fn reverse_hover_block_uses_prompt_when_note_empty() {
    assert_eq!(
        reverse_hover_block(&reverse_match("", 3, 3), PROMPT_RAW)[0],
        "**⇠ greeting.napl:7** — prompt"
    );
}

#[test]
fn reverse_hover_block_quotes_multiline_span() {
    assert_eq!(
        reverse_hover_block(&reverse_match("spans", 1, 3), PROMPT_RAW),
        vec![
            "**⇠ greeting.napl:5** — spans".to_string(),
            "> Greet a user.\n> \n> The greet function takes a name.".to_string(),
            String::new(),
        ]
    );
}

#[test]
fn reverse_hover_block_empty_quote_past_document() {
    assert_eq!(
        reverse_hover_block(&reverse_match("gone", 100, 100), PROMPT_RAW),
        vec![
            "**⇠ greeting.napl:104** — gone".to_string(),
            "> ".to_string(),
            String::new(),
        ]
    );
}

#[test]
fn module_markdown_reports_unknown_module() {
    let map = parse_map(r#"{"version":2,"prompts":{}}"#).unwrap();
    assert_eq!(
        module_markdown("ghost", &map, None, None, None),
        "**module `ghost`** — not generated yet — run `napl gen`."
    );
}

#[test]
fn module_markdown_without_code_or_ir() {
    assert_eq!(
        module_markdown("greeting", &present_map(), None, None, None),
        "### module `greeting`\n**targets:** typescript\n\n_no generated code yet — run `napl gen`._"
    );
}

#[test]
fn module_markdown_reports_no_targets() {
    assert_eq!(
        module_markdown("greeting", &no_targets_map(), None, None, None),
        "### module `greeting`\n**targets:** (none)\n\n_no generated code yet — run `napl gen`._"
    );
}

#[test]
fn module_markdown_lists_ir_signatures() {
    assert_eq!(
        module_markdown("greeting", &present_map(), Some(&ir()), None, None),
        "### module `greeting`\n**targets:** typescript\n\n**signatures (IR)**\n- `greet(name): string`\n\n_no generated code yet — run `napl gen`._"
    );
}

#[test]
fn module_markdown_reports_missing_generated_file() {
    assert_eq!(
        module_markdown("greeting", &present_map(), None, Some(&implementation()), None),
        "### module `greeting`\n**targets:** typescript\n\n_generated file missing: `src/greeting.ts` — run `napl gen`._"
    );
}

#[test]
fn module_markdown_embeds_generated_code_fence() {
    assert_eq!(
        module_markdown(
            "greeting",
            &present_map(),
            None,
            Some(&implementation()),
            Some("export const greet = 1;")
        ),
        "### module `greeting`\n**targets:** typescript\n\n**generated (typescript) — `src/greeting.ts`**\n```ts\nexport const greet = 1;\n```"
    );
}

#[test]
fn module_markdown_truncates_beyond_forty_lines() {
    let code = (0..41).map(|i| format!("l{i}")).collect::<Vec<_>>().join("\n");
    let markdown = module_markdown(
        "greeting",
        &present_map(),
        None,
        Some(&implementation()),
        Some(&code),
    );
    let snippet = (0..40).map(|i| format!("l{i}")).collect::<Vec<_>>().join("\n");
    let expected = format!(
        "### module `greeting`\n**targets:** typescript\n\n**generated (typescript) — `src/greeting.ts`**\n```ts\n{snippet}\n…\n```"
    );
    assert_eq!(markdown, expected);
}

#[test]
fn attribution_markdown_renders_heading_and_snippet() {
    let entries = vec![attribution_entry("greet function signature", "src/greeting.ts", 1, 1)];
    let refs: Vec<&AttributionEntry> = entries.iter().collect();
    let codes = vec![Some("export const greet = 1;".to_string())];
    assert_eq!(
        attribution_markdown(&refs, &codes),
        Some(
            "**greet function signature** — `src/greeting.ts` lines 1–1\n```ts\nexport const greet = 1;\n```"
                .to_string()
        )
    );
}

#[test]
fn attribution_markdown_defaults_heading_when_note_empty() {
    let entries = vec![attribution_entry("", "src/greeting.ts", 1, 1)];
    let refs: Vec<&AttributionEntry> = entries.iter().collect();
    let codes = vec![None];
    assert_eq!(
        attribution_markdown(&refs, &codes),
        Some("**implemented by** — `src/greeting.ts` lines 1–1".to_string())
    );
}

#[test]
fn attribution_markdown_omits_snippet_when_range_empty() {
    let entries = vec![attribution_entry("note", "src/greeting.ts", 2, 2)];
    let refs: Vec<&AttributionEntry> = entries.iter().collect();
    let codes = vec![Some("only one line".to_string())];
    assert_eq!(
        attribution_markdown(&refs, &codes),
        Some("**note** — `src/greeting.ts` lines 2–2".to_string())
    );
}

#[test]
fn attribution_markdown_renders_multiple_entries() {
    let entries = vec![
        attribution_entry("first", "src/a.ts", 1, 1),
        attribution_entry("second", "src/b.ts", 1, 1),
    ];
    let refs: Vec<&AttributionEntry> = entries.iter().collect();
    let codes = vec![None, None];
    assert_eq!(
        attribution_markdown(&refs, &codes),
        Some(
            "**first** — `src/a.ts` lines 1–1\n**second** — `src/b.ts` lines 1–1".to_string()
        )
    );
}

#[test]
fn attribution_markdown_none_for_empty_entries() {
    let refs: Vec<&AttributionEntry> = Vec::new();
    let codes: Vec<Option<String>> = Vec::new();
    assert_eq!(attribution_markdown(&refs, &codes), None);
}
