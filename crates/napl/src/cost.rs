//! `napl cost`: pure calculation over an explicit receipt set and a pinned
//! pricing table.
//!
//! The price table is the store's: `napl-store` already owns it, already pins a
//! version, and already returns `None` for a model it does not know. That
//! `None` is reported as `unknown` and never as zero, and a receipt that
//! reported no usage at all is reported as `unavailable`. The distinction
//! matters: one says the run cost something we cannot price, the other says we
//! do not know what it ran.
//!
//! Edits price the way generations price. A record the capture verbs staged
//! reports a session window rather than a total, so its numbers are read here,
//! at read time, out of the named log's own bytes and under the same pinned
//! table. Every row that prices nothing says why it priced nothing, and no row
//! is ever silently zero.

use napl_store::store_objects::{estimate_cost, TokenUsage, PRICE_TABLE_VERSION};
use serde_json::{json, Value};

use crate::error::{error, OutcomeCode, Result};
use crate::receipt::UNAVAILABLE;

/// The marker for a model the pinned table does not price.
pub const UNKNOWN: &str = "unknown";

/// One receipt's contribution to a cost report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostLine {
    /// The receipt object's name.
    pub receipt: String,
    pub module: String,
    /// The model the receipt reported, or `None` when it reported no usage.
    pub model: Option<String>,
    pub tokens: Option<TokenUsage>,
    /// The priced cost, `None` when the model is unknown or usage is absent.
    pub cost_usd: Option<String>,
    /// Why this line could not be priced, when it could not. A row that reads
    /// `unavailable` or `unknown` always says which of the reasons it is, because
    /// an unpriced row that explains nothing is indistinguishable from a bug.
    pub reason: Option<String>,
}

/// A line that prices nothing and says why.
fn unpriced(receipt: &str, module: &str, why: String) -> CostLine {
    CostLine {
        receipt: receipt.to_string(),
        module: module.to_string(),
        model: None,
        tokens: None,
        cost_usd: None,
        reason: Some(why),
    }
}

/// The pricing table's provenance object: what priced this report.
pub fn pricing_provenance() -> Value {
    json!({
        "source": "napl-store",
        "version": PRICE_TABLE_VERSION,
    })
}

/// Read a receipt's reported usage into a cost line.
///
/// A reported usage block must name a model and integer input and output token
/// counts; anything else is a malformed receipt rather than a zero.
pub fn line_from_reported(receipt: &str, module: &str, reported: &Value) -> Result<CostLine> {
    let usage = &reported["usage"];
    if usage.as_str() == Some(UNAVAILABLE) || usage.is_null() {
        return Ok(unpriced(
            receipt,
            module,
            "the record reports no usage and names no session window".to_string(),
        ));
    }
    let bad = |why: &str| error(OutcomeCode::InvalidReceipt, format!("{receipt}: {why}"));
    let model = usage["model"]
        .as_str()
        .ok_or_else(|| bad("reported usage has no model"))?
        .to_string();
    let count = |name: &str| -> Result<u64> {
        usage[name]
            .as_u64()
            .ok_or_else(|| bad(&format!("reported usage has no integer {name}")))
    };
    let tokens = TokenUsage {
        input: count("input")?,
        output: count("output")?,
        cache_read: usage["cacheRead"].as_u64(),
        cache_write: usage["cacheWrite"].as_u64(),
    };
    let cost_usd = estimate_cost(&model, &tokens);
    Ok(CostLine {
        receipt: receipt.to_string(),
        module: module.to_string(),
        model: Some(model),
        tokens: Some(tokens),
        cost_usd,
        reason: None,
    })
}

/// A session window as a receipt's reported usage names it: the reference the
/// capture verbs record, never a total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRef {
    pub media_type: String,
    /// The log's path, workspace-relative, exactly as the record names it.
    pub log_path: String,
    pub session: String,
    pub line_start: u32,
    pub line_end: u32,
}

/// Read a session window out of a receipt's reported block, when it names one.
///
/// A verb-staged record reports its window instead of a total, so this is what
/// tells the reader to go price the log rather than read a number that is not
/// there. A reported block naming no window, or naming one whose fields are the
/// wrong shape, is not a window and falls through to the reported-usage path.
pub fn window_from_reported(reported: &Value) -> Option<WindowRef> {
    let window = reported["usage"].get("window")?;
    let text = |key: &str| -> Option<String> {
        window[key]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let number = |key: &str| -> Option<u32> { window[key].as_u64().map(|value| value as u32) };
    Some(WindowRef {
        media_type: text("mediaType")?,
        log_path: text("logPath")?,
        session: text("session")?,
        line_start: number("lineStart")?,
        line_end: number("lineEnd")?,
    })
}

/// Price one recorded session window against the log's bytes, at read time.
///
/// The verb summed nothing at record time, so the window's own lines become the
/// number here: every log line inside the recorded span that belongs to the
/// recorded session, summed under the same pinned pricing table a generation is
/// summed under. `log` is `None` when the named file is not there.
///
/// Nothing is ever silently zero. An absent log, a span that holds no line of
/// the session, or a line whose usage the proxy could not read leaves the row
/// `unavailable` naming which of those it was; a model the table does not name
/// leaves the row `unknown` and never a partial sum.
pub fn line_from_window(
    receipt: &str,
    module: &str,
    window: &WindowRef,
    log: Option<&str>,
) -> CostLine {
    let Some(text) = log else {
        return unpriced(
            receipt,
            module,
            format!(
                "the recorded log {:?} is absent, so session {:?} cannot be priced",
                window.log_path, window.session
            ),
        );
    };
    let mut models: Vec<String> = Vec::new();
    let mut totals = TokenUsage {
        input: 0,
        output: 0,
        cache_read: None,
        cache_write: None,
    };
    let mut found = 0u32;
    let mut unreadable = 0u32;
    let mut micro_usd = 0u128;
    let mut unpriced_model: Option<String> = None;
    for (index, line) in text.lines().enumerate() {
        let number = (index + 1) as u32;
        if number < window.line_start || number > window.line_end {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["session"].as_str() != Some(window.session.as_str()) {
            continue;
        }
        found += 1;
        let Some((model, tokens)) = call_usage(&value) else {
            unreadable += 1;
            continue;
        };
        match estimate_cost(&model, &tokens) {
            Some(cost) => micro_usd += parse_micro_usd(&cost),
            None => unpriced_model = Some(model.clone()),
        }
        if !models.contains(&model) {
            models.push(model);
        }
        totals.input += tokens.input;
        totals.output += tokens.output;
        totals.cache_read = add_optional(totals.cache_read, tokens.cache_read);
        totals.cache_write = add_optional(totals.cache_write, tokens.cache_write);
    }
    if found == 0 {
        return unpriced(
            receipt,
            module,
            format!(
                "the log names no line of session {:?} at lines {}-{}",
                window.session, window.line_start, window.line_end
            ),
        );
    }
    if unreadable > 0 {
        return unpriced(
            receipt,
            module,
            format!(
                "{unreadable} of the {found} log lines of session {:?} report no usage",
                window.session
            ),
        );
    }
    models.sort();
    let model = models.join(", ");
    match unpriced_model {
        Some(named) => CostLine {
            receipt: receipt.to_string(),
            module: module.to_string(),
            model: Some(model),
            tokens: Some(totals),
            cost_usd: None,
            reason: Some(format!(
                "the pinned pricing table does not name model {named:?}"
            )),
        },
        None => CostLine {
            receipt: receipt.to_string(),
            module: module.to_string(),
            model: Some(model),
            tokens: Some(totals),
            cost_usd: Some(render_micro_usd(micro_usd)),
            reason: None,
        },
    }
}

/// The model and token counts of one usage-proxy log line, or `None` when the
/// line reports neither.
fn call_usage(value: &Value) -> Option<(String, TokenUsage)> {
    let model = value["model"]
        .as_str()
        .filter(|name| *name != UNAVAILABLE)?
        .to_string();
    let usage = &value["usage"];
    let input = usage["input_tokens"].as_u64()?;
    let tokens = TokenUsage {
        input,
        output: usage["output_tokens"].as_u64().unwrap_or_default(),
        cache_read: usage["cache_read_input_tokens"].as_u64(),
        cache_write: usage["cache_creation_input_tokens"].as_u64(),
    };
    Some((model, tokens))
}

/// Add an optional count into a running optional total, so a field no line
/// reported stays absent rather than becoming a zero.
fn add_optional(total: Option<u64>, next: Option<u64>) -> Option<u64> {
    match (total, next) {
        (None, None) => None,
        (Some(value), None) => Some(value),
        (None, Some(value)) => Some(value),
        (Some(value), Some(more)) => Some(value + more),
    }
}

/// The cost lines of one usage-proxy session window, priced at read time.
///
/// A capture verb records the window as a reference (media type, log path,
/// session, line span) and sums nothing at record time, so this is where the
/// log's own lines become numbers. One line per logged call keeps the report
/// honest about what it is pricing: a call whose usage the proxy could not read
/// is `unavailable`, and a model the table does not know is `unknown`.
pub fn lines_from_session(log: &str, session: &str) -> Vec<CostLine> {
    let mut out: Vec<CostLine> = Vec::new();
    for (index, line) in log.lines().enumerate() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value["session"].as_str() != Some(session) {
            continue;
        }
        let receipt = format!("{session}:{}", index + 1);
        let Some((model, tokens)) = call_usage(&value) else {
            out.push(unpriced(
                &receipt,
                session,
                "the log line reports no model or no token counts".to_string(),
            ));
            continue;
        };
        let cost_usd = estimate_cost(&model, &tokens);
        out.push(CostLine {
            receipt,
            module: session.to_string(),
            model: Some(model),
            tokens: Some(tokens),
            cost_usd,
            reason: None,
        });
    }
    out
}

/// The canonical JSON body of a cost report over an explicit receipt set.
///
/// The total is the sum of the priced lines only, and the report says how many
/// lines it could not price rather than folding them in as zero.
pub fn cost_report(lines: &[CostLine]) -> Value {
    let mut sorted: Vec<&CostLine> = lines.iter().collect();
    sorted.sort_by(|a, b| (&a.receipt, &a.module).cmp(&(&b.receipt, &b.module)));

    let mut priced_total = 0u128;
    let mut unknown = 0u64;
    let mut unavailable = 0u64;
    let entries: Vec<Value> = sorted
        .iter()
        .map(|line| {
            let (cost, reason) = match (&line.model, &line.cost_usd) {
                (None, _) => {
                    unavailable += 1;
                    (json!(UNAVAILABLE), Some(reason_or(line, "the record reports no usage")))
                }
                (Some(model), None) => {
                    unknown += 1;
                    let stated = format!("the pinned pricing table does not name model {model:?}");
                    (json!(UNKNOWN), Some(line.reason.clone().unwrap_or(stated)))
                }
                (Some(_), Some(cost)) => {
                    priced_total += parse_micro_usd(cost);
                    (json!(cost), None)
                }
            };
            let mut entry = json!({
                "costUsd": cost,
                "model": line.model.clone().map_or(json!(UNAVAILABLE), Value::String),
                "module": line.module,
                "receipt": line.receipt,
                "tokens": line.tokens.as_ref().map_or(json!(UNAVAILABLE), token_json),
            });
            if let (Some(object), Some(why)) = (entry.as_object_mut(), reason) {
                object.insert("reason".to_string(), Value::String(why));
            }
            entry
        })
        .collect();

    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "lines": entries,
        "pricing": pricing_provenance(),
        "totals": {
            "pricedUsd": render_micro_usd(priced_total),
            "unavailableLines": unavailable,
            "unknownModelLines": unknown,
        },
    })
}

/// The reason a line carries, or the plain default for its shape.
fn reason_or(line: &CostLine, default: &str) -> String {
    line.reason.clone().unwrap_or_else(|| default.to_string())
}

fn token_json(tokens: &TokenUsage) -> Value {
    json!({
        "cacheRead": tokens.cache_read.map_or(json!(UNAVAILABLE), |v| json!(v)),
        "cacheWrite": tokens.cache_write.map_or(json!(UNAVAILABLE), |v| json!(v)),
        "input": tokens.input,
        "output": tokens.output,
    })
}

/// The scale decimal cost strings are summed at: twelve fractional digits, the
/// same resolution the store's table renders.
const COST_SCALE: u128 = 1_000_000_000_000;

fn parse_micro_usd(text: &str) -> u128 {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    let mut padded = frac.to_string();
    padded.truncate(12);
    while padded.len() < 12 {
        padded.push('0');
    }
    whole.parse::<u128>().unwrap_or(0) * COST_SCALE + padded.parse::<u128>().unwrap_or(0)
}

fn render_micro_usd(units: u128) -> String {
    let whole = units / COST_SCALE;
    let frac = units % COST_SCALE;
    if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{}", format!("{frac:012}").trim_end_matches('0'))
    }
}
