//! Body directive blocks: `directiveVersion 1`.
//!
//! A prompt body may pin exact corners next to the prose that sharpens them with
//! `::: test` blocks. Recognizing them is part of the identity contract: text an
//! older binary read as inert prose can be a compile error here, which is why
//! this recognition rides a CONTRACT_VERSION bump. The block content is an exact
//! value grammar that maps 1:1 onto canonical JSON, so two binaries cannot
//! disagree on a value. Extraction is a pure function of the normalized body
//! bytes and the directive version: the same bytes always yield the same cases.

use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::error::{error, CompilerError, OutcomeCode, Result};

/// One directive case, with its block range in body-normalized 1-based inclusive
/// lines. `given` is `null` when the block omits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveCase {
    pub name: String,
    pub given: Value,
    pub expect: Value,
    pub line_start: u32,
    pub line_end: u32,
}

/// A candidate diagnostic, ranked by the precedence the grammar pins.
struct Diag {
    rank: u8,
    line: u32,
    msg: String,
}

/// The precedence ranks, lowest number wins:
/// 1 unclosed, 2 unknown name, 3 nested, 4 grammar, 5 name, 6 expect, 7 duplicate.
fn worst(diags: Vec<Diag>) -> Option<Diag> {
    diags
        .into_iter()
        .min_by(|a, b| (a.rank, a.line).cmp(&(b.rank, b.line)))
}

fn compile_error(diag: &Diag) -> CompilerError {
    error(
        OutcomeCode::MappingIntegrity,
        format!("body line {}: {}", diag.line, diag.msg),
    )
}

/// A normalized line of the body with its 1-based number, its leading-space
/// indent, and the text with that indent stripped.
struct Line {
    no: u32,
    indent: usize,
    text: String,
}

/// Extract every `::: test` case from a normalized body, or the highest
/// precedence compile error naming the exact body line.
pub fn extract_cases(normalized_body: &str) -> Result<Vec<DirectiveCase>> {
    let lines: Vec<&str> = normalized_body.lines().collect();
    let mut diags: Vec<Diag> = Vec::new();
    let mut cases: Vec<DirectiveCase> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let lineno = (i + 1) as u32;
        let line = lines[i];
        let Some(rest) = line.strip_prefix(":::") else {
            i += 1;
            continue;
        };
        if rest.is_empty() {
            // A closer with no opener is a misplaced directive marker.
            diags.push(Diag {
                rank: 2,
                line: lineno,
                msg: "closer `:::` has no matching `::: test` opener".into(),
            });
            i += 1;
            continue;
        }
        if rest != " test" {
            diags.push(Diag {
                rank: 2,
                line: lineno,
                msg: format!("unknown directive opener {line:?}; only `::: test` is defined"),
            });
            i += 1;
            continue;
        }
        // A `::: test` opener: scan to the closer.
        let opener = lineno;
        let mut j = i + 1;
        let mut nested: Option<u32> = None;
        let mut content: Vec<(u32, &str)> = Vec::new();
        let mut closed_at: Option<u32> = None;
        while j < lines.len() {
            let l = lines[j];
            if l == ":::" {
                closed_at = Some((j + 1) as u32);
                break;
            }
            if l.starts_with(":::") {
                if nested.is_none() {
                    nested = Some((j + 1) as u32);
                }
            } else {
                content.push(((j + 1) as u32, l));
            }
            j += 1;
        }
        let Some(closer) = closed_at else {
            diags.push(Diag {
                rank: 1,
                line: opener,
                msg: "`::: test` block is never closed by a `:::` line".into(),
            });
            break;
        };
        if let Some(nested_line) = nested {
            diags.push(Diag {
                rank: 3,
                line: nested_line,
                msg: "a `:::` opener is nested inside a `::: test` block".into(),
            });
            i = closer as usize;
            continue;
        }
        match parse_case(&content, opener, closer) {
            Ok(case) => cases.push(case),
            Err(diag) => diags.push(diag),
        }
        i = closer as usize;
    }
    if let Some(diag) = worst(diags) {
        return Err(compile_error(&diag));
    }
    Ok(cases)
}

/// Extract the cases and prove no case name collides, across the frontmatter
/// `tests:` names and the body cases, after NFC normalization and whitespace
/// trim. A duplicate is the lowest precedence compile error.
pub fn extract_validated(
    normalized_body: &str,
    frontmatter_names: &[String],
) -> Result<Vec<DirectiveCase>> {
    let cases = extract_cases(normalized_body)?;
    let mut seen: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for name in frontmatter_names {
        seen.entry(normalize_case_name(name)).or_insert(0);
    }
    for case in &cases {
        let key = normalize_case_name(&case.name);
        if seen.contains_key(&key) {
            return Err(compile_error(&Diag {
                rank: 7,
                line: case.line_start,
                msg: format!("duplicate case name {:?} within the module", case.name),
            }));
        }
        seen.insert(key, case.line_start);
    }
    Ok(cases)
}

/// The comparison key for a case name: NFC normalized and whitespace trimmed.
pub fn normalize_case_name(name: &str) -> String {
    name.trim().nfc().collect::<String>()
}

/// Parse a single inline value in the directive value grammar (a scalar or a
/// flow mapping or sequence), returning `None` when it is not well-formed. Used
/// to read the `given`/`expect` flow values of frontmatter `tests:` cases with
/// the same grammar the body directives use.
pub fn parse_inline_value(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    parse_flow_full(trimmed, 0).ok()
}

fn parse_case(content: &[(u32, &str)], opener: u32, closer: u32) -> std::result::Result<DirectiveCase, Diag> {
    let mut ls: Vec<Line> = Vec::new();
    for (no, text) in content {
        if text.trim().is_empty() {
            continue;
        }
        let indent = leading_spaces(text, *no)?;
        ls.push(Line {
            no: *no,
            indent,
            text: text[indent..].to_string(),
        });
    }
    if ls.is_empty() {
        return Err(Diag {
            rank: 4,
            line: opener,
            msg: "`::: test` block has no case mapping".into(),
        });
    }
    let value = parse_block(&ls, 0)?;
    let obj = value.as_object().ok_or(Diag {
        rank: 4,
        line: opener,
        msg: "case content is not a mapping".into(),
    })?;
    let mut diags: Vec<Diag> = Vec::new();
    for key in obj.keys() {
        if key != "name" && key != "given" && key != "expect" {
            diags.push(Diag {
                rank: 4,
                line: opener,
                msg: format!("case mapping has an unknown key {key:?}"),
            });
        }
    }
    let name = match obj.get("name") {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
        Some(_) => {
            diags.push(Diag {
                rank: 5,
                line: opener,
                msg: "case `name` must be a non-empty single-line string".into(),
            });
            None
        }
        None => {
            diags.push(Diag {
                rank: 5,
                line: opener,
                msg: "case is missing its `name`".into(),
            });
            None
        }
    };
    let expect = match obj.get("expect") {
        Some(v @ Value::Object(_)) => Some(v.clone()),
        Some(_) => {
            diags.push(Diag {
                rank: 4,
                line: opener,
                msg: "case `expect` must be a mapping".into(),
            });
            None
        }
        None => {
            diags.push(Diag {
                rank: 6,
                line: opener,
                msg: "case is missing its `expect`".into(),
            });
            None
        }
    };
    let given = match obj.get("given") {
        Some(v @ Value::Object(_)) => v.clone(),
        None => Value::Null,
        Some(_) => {
            diags.push(Diag {
                rank: 4,
                line: opener,
                msg: "case `given` must be a mapping".into(),
            });
            Value::Null
        }
    };
    if let Some(diag) = worst(diags) {
        return Err(diag);
    }
    Ok(DirectiveCase {
        name: name.expect("name is present when no diagnostic outranks it"),
        given,
        expect: expect.expect("expect is present when no diagnostic outranks it"),
        line_start: opener,
        line_end: closer,
    })
}

fn leading_spaces(text: &str, no: u32) -> std::result::Result<usize, Diag> {
    let mut count = 0usize;
    for ch in text.chars() {
        match ch {
            ' ' => count += 1,
            '\t' => {
                return Err(Diag {
                    rank: 4,
                    line: no,
                    msg: "indentation uses a tab; the grammar indents by two spaces".into(),
                })
            }
            _ => break,
        }
    }
    Ok(count)
}

fn parse_block(lines: &[Line], base: usize) -> std::result::Result<Value, Diag> {
    let first = &lines[0];
    if first.indent != base {
        return Err(Diag {
            rank: 4,
            line: first.no,
            msg: "unexpected indentation".into(),
        });
    }
    if first.text == "-" || first.text.starts_with("- ") {
        parse_seq(lines, base)
    } else {
        parse_map(lines, base)
    }
}

fn parse_map(lines: &[Line], base: usize) -> std::result::Result<Value, Diag> {
    let mut map = Map::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        if line.indent != base {
            return Err(Diag {
                rank: 4,
                line: line.no,
                msg: "unexpected indentation in mapping".into(),
            });
        }
        let colon = line.text.find(':').ok_or(Diag {
            rank: 4,
            line: line.no,
            msg: "mapping entry has no `:`".into(),
        })?;
        let key = line.text[..colon].trim().to_string();
        if key.is_empty() {
            return Err(Diag {
                rank: 4,
                line: line.no,
                msg: "mapping key is empty".into(),
            });
        }
        if map.contains_key(&key) {
            return Err(Diag {
                rank: 4,
                line: line.no,
                msg: format!("duplicate mapping key {key:?}"),
            });
        }
        let rest = line.text[colon + 1..].trim();
        if rest.is_empty() {
            let mut k = i + 1;
            while k < lines.len() && lines[k].indent > base {
                k += 1;
            }
            let sub = &lines[i + 1..k];
            if sub.is_empty() {
                return Err(Diag {
                    rank: 4,
                    line: line.no,
                    msg: format!("key {key:?} has no value"),
                });
            }
            if sub[0].indent != base + 2 {
                return Err(Diag {
                    rank: 4,
                    line: sub[0].no,
                    msg: "a block value must indent by exactly two spaces".into(),
                });
            }
            map.insert(key, parse_block(sub, base + 2)?);
            i = k;
        } else {
            map.insert(key, parse_flow_full(rest, line.no)?);
            i += 1;
        }
    }
    Ok(Value::Object(map))
}

fn parse_seq(lines: &[Line], base: usize) -> std::result::Result<Value, Diag> {
    let mut arr: Vec<Value> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        if line.indent != base {
            return Err(Diag {
                rank: 4,
                line: line.no,
                msg: "unexpected indentation in sequence".into(),
            });
        }
        if line.text != "-" && !line.text.starts_with("- ") {
            return Err(Diag {
                rank: 4,
                line: line.no,
                msg: "sequence entry does not begin with `- `".into(),
            });
        }
        let rest = if line.text == "-" {
            ""
        } else {
            line.text[2..].trim()
        };
        if rest.is_empty() {
            let mut k = i + 1;
            while k < lines.len() && lines[k].indent > base {
                k += 1;
            }
            let sub = &lines[i + 1..k];
            if sub.is_empty() {
                return Err(Diag {
                    rank: 4,
                    line: line.no,
                    msg: "sequence entry has no value".into(),
                });
            }
            if sub[0].indent != base + 2 {
                return Err(Diag {
                    rank: 4,
                    line: sub[0].no,
                    msg: "a block value must indent by exactly two spaces".into(),
                });
            }
            arr.push(parse_block(sub, base + 2)?);
            i = k;
        } else {
            arr.push(parse_flow_full(rest, line.no)?);
            i += 1;
        }
    }
    Ok(Value::Array(arr))
}

fn parse_flow_full(text: &str, no: u32) -> std::result::Result<Value, Diag> {
    let chars: Vec<char> = text.chars().collect();
    let (value, pos) = parse_flow(&chars, 0, no)?;
    let mut end = pos;
    while end < chars.len() && chars[end] == ' ' {
        end += 1;
    }
    if end != chars.len() {
        return Err(Diag {
            rank: 4,
            line: no,
            msg: "trailing content after a value".into(),
        });
    }
    Ok(value)
}

fn parse_flow(chars: &[char], mut pos: usize, no: u32) -> std::result::Result<(Value, usize), Diag> {
    while pos < chars.len() && chars[pos] == ' ' {
        pos += 1;
    }
    if pos >= chars.len() {
        return Err(Diag {
            rank: 4,
            line: no,
            msg: "expected a value".into(),
        });
    }
    match chars[pos] {
        '{' => parse_flow_map(chars, pos + 1, no),
        '[' => parse_flow_seq(chars, pos + 1, no),
        '"' => parse_quoted(chars, pos, no),
        _ => parse_plain(chars, pos, no),
    }
}

fn parse_flow_map(chars: &[char], mut pos: usize, no: u32) -> std::result::Result<(Value, usize), Diag> {
    let mut map = Map::new();
    loop {
        while pos < chars.len() && chars[pos] == ' ' {
            pos += 1;
        }
        if pos >= chars.len() {
            return Err(Diag { rank: 4, line: no, msg: "unterminated flow mapping".into() });
        }
        if chars[pos] == '}' {
            return Ok((Value::Object(map), pos + 1));
        }
        let (key, next) = parse_flow_key(chars, pos, no)?;
        pos = next;
        while pos < chars.len() && chars[pos] == ' ' {
            pos += 1;
        }
        if pos >= chars.len() || chars[pos] != ':' {
            return Err(Diag { rank: 4, line: no, msg: "flow mapping entry has no `:`".into() });
        }
        pos += 1;
        let (value, next) = parse_flow(chars, pos, no)?;
        pos = next;
        if map.contains_key(&key) {
            return Err(Diag { rank: 4, line: no, msg: format!("duplicate mapping key {key:?}") });
        }
        map.insert(key, value);
        while pos < chars.len() && chars[pos] == ' ' {
            pos += 1;
        }
        if pos >= chars.len() {
            return Err(Diag { rank: 4, line: no, msg: "unterminated flow mapping".into() });
        }
        match chars[pos] {
            ',' => pos += 1,
            '}' => return Ok((Value::Object(map), pos + 1)),
            _ => return Err(Diag { rank: 4, line: no, msg: "expected `,` or `}` in flow mapping".into() }),
        }
    }
}

fn parse_flow_seq(chars: &[char], mut pos: usize, no: u32) -> std::result::Result<(Value, usize), Diag> {
    let mut arr: Vec<Value> = Vec::new();
    loop {
        while pos < chars.len() && chars[pos] == ' ' {
            pos += 1;
        }
        if pos >= chars.len() {
            return Err(Diag { rank: 4, line: no, msg: "unterminated flow sequence".into() });
        }
        if chars[pos] == ']' {
            return Ok((Value::Array(arr), pos + 1));
        }
        let (value, next) = parse_flow(chars, pos, no)?;
        arr.push(value);
        pos = next;
        while pos < chars.len() && chars[pos] == ' ' {
            pos += 1;
        }
        if pos >= chars.len() {
            return Err(Diag { rank: 4, line: no, msg: "unterminated flow sequence".into() });
        }
        match chars[pos] {
            ',' => pos += 1,
            ']' => return Ok((Value::Array(arr), pos + 1)),
            _ => return Err(Diag { rank: 4, line: no, msg: "expected `,` or `]` in flow sequence".into() }),
        }
    }
}

fn parse_flow_key(chars: &[char], pos: usize, no: u32) -> std::result::Result<(String, usize), Diag> {
    if pos < chars.len() && chars[pos] == '"' {
        let (value, next) = parse_quoted(chars, pos, no)?;
        match value {
            Value::String(s) => Ok((s, next)),
            _ => Err(Diag { rank: 4, line: no, msg: "flow mapping key is not a string".into() }),
        }
    } else {
        let mut end = pos;
        while end < chars.len() && !matches!(chars[end], ':' | ',' | '{' | '}' | '[' | ']' | '#') {
            end += 1;
        }
        let key: String = chars[pos..end].iter().collect();
        let key = key.trim().to_string();
        if key.is_empty() {
            return Err(Diag { rank: 4, line: no, msg: "flow mapping key is empty".into() });
        }
        Ok((key, end))
    }
}

fn parse_quoted(chars: &[char], pos: usize, no: u32) -> std::result::Result<(Value, usize), Diag> {
    // Consume a JSON string starting at the opening quote, honoring escapes.
    let mut end = pos + 1;
    while end < chars.len() {
        match chars[end] {
            '\\' => end += 2,
            '"' => {
                end += 1;
                let raw: String = chars[pos..end].iter().collect();
                let decoded: String = serde_json::from_str(&raw).map_err(|_| Diag {
                    rank: 4,
                    line: no,
                    msg: "string is not valid JSON with JSON escapes".into(),
                })?;
                return Ok((Value::String(decoded), end));
            }
            _ => end += 1,
        }
    }
    Err(Diag { rank: 4, line: no, msg: "unterminated string".into() })
}

fn parse_plain(chars: &[char], pos: usize, no: u32) -> std::result::Result<(Value, usize), Diag> {
    let mut end = pos;
    while end < chars.len() && !matches!(chars[end], ',' | '{' | '}' | '[' | ']' | ':' | '#') {
        end += 1;
    }
    let token: String = chars[pos..end].iter().collect();
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(Diag { rank: 4, line: no, msg: "empty scalar".into() });
    }
    let value = classify_scalar(&token);
    Ok((value, end))
}

fn classify_scalar(token: &str) -> Value {
    match token {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" => Value::Null,
        _ => match serde_json::from_str::<Value>(token) {
            Ok(v) if v.is_number() => v,
            _ => Value::String(token.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_scalar_preserves_an_embedded_double_quote() {
        let body = "::: test\nname: quote case\nexpect: { note: ab\"cd }\n:::";
        let cases = extract_cases(body).expect("the block parses");
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].expect["note"], serde_json::json!("ab\"cd"));
    }

    #[test]
    fn a_block_reports_the_rank_four_grammar_error_over_a_missing_expect() {
        let body = "::: test\nname: both wrong\ngiven: 5\n:::";
        let err = extract_cases(body).expect_err("the block is invalid");
        assert!(
            err.detail.contains("given"),
            "reports the rank-4 given grammar error: {}",
            err.detail
        );
        assert!(
            !err.detail.contains("expect"),
            "not the rank-6 missing-expect error: {}",
            err.detail
        );
    }
}
