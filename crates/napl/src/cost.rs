//! `napl cost`: pure calculation over an explicit receipt set and a pinned
//! pricing table.
//!
//! The price table is the store's: `napl-store` already owns it, already pins a
//! version, and already returns `None` for a model it does not know. That
//! `None` is reported as `unknown` and never as zero, and a receipt that
//! reported no usage at all is reported as `unavailable`. The distinction
//! matters: one says the run cost something we cannot price, the other says we
//! do not know what it ran.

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
        return Ok(CostLine {
            receipt: receipt.to_string(),
            module: module.to_string(),
            model: None,
            tokens: None,
            cost_usd: None,
        });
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
    })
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
        let usage = &value["usage"];
        let Some(model) = value["model"].as_str().filter(|name| *name != UNAVAILABLE) else {
            out.push(CostLine {
                receipt,
                module: session.to_string(),
                model: None,
                tokens: None,
                cost_usd: None,
            });
            continue;
        };
        let Some(input) = usage["input_tokens"].as_u64() else {
            out.push(CostLine {
                receipt,
                module: session.to_string(),
                model: None,
                tokens: None,
                cost_usd: None,
            });
            continue;
        };
        let tokens = TokenUsage {
            input,
            output: usage["output_tokens"].as_u64().unwrap_or_default(),
            cache_read: usage["cache_read_input_tokens"].as_u64(),
            cache_write: usage["cache_creation_input_tokens"].as_u64(),
        };
        let cost_usd = estimate_cost(model, &tokens);
        out.push(CostLine {
            receipt,
            module: session.to_string(),
            model: Some(model.to_string()),
            tokens: Some(tokens),
            cost_usd,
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
            let cost = match (&line.model, &line.cost_usd) {
                (None, _) => {
                    unavailable += 1;
                    json!(UNAVAILABLE)
                }
                (Some(_), None) => {
                    unknown += 1;
                    json!(UNKNOWN)
                }
                (Some(_), Some(cost)) => {
                    priced_total += parse_micro_usd(cost);
                    json!(cost)
                }
            };
            json!({
                "costUsd": cost,
                "model": line.model.clone().map_or(json!(UNAVAILABLE), Value::String),
                "module": line.module,
                "receipt": line.receipt,
                "tokens": line.tokens.as_ref().map_or(json!(UNAVAILABLE), token_json),
            })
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
