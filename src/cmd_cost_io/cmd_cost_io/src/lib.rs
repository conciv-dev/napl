//! The cost report: aggregating gen usage from the store event graph.
//!
//! The read-only I/O shell for `napl cost`: it walks each module's committed
//! event chain from HEAD, collects the per-attempt usage every gen event
//! carries, and renders an aggregated report. It never writes to the store and
//! never mutates any state.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use store_objects::{AttemptUsage, Event, EventPayload, Snapshot};
use store_reduce::ObjectProvider;

/// The literal model id used for an attempt whose engine reported no resolved
/// model.
const UNKNOWN_MODEL: &str = "unknown";

/// The usage source that marks a module as pinning its own tier.
const FRONTMATTER_SOURCE: &str = "frontmatter";

/// The attempt outcome that is not a burned attempt.
const OK_OUTCOME: &str = "ok";

/// The report's output format, resolved by the CLI shell from an explicit
/// `--format` flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Json,
}

/// Campaign-wide totals over every gen event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CampaignTotals {
    #[serde(rename = "costUsd")]
    pub cost_usd: String,
    #[serde(rename = "gens")]
    pub gens: u64,
    #[serde(rename = "attempts")]
    pub attempts: u64,
    #[serde(rename = "burnedAttempts")]
    pub burned_attempts: u64,
    #[serde(rename = "burnedCostUsd")]
    pub burned_cost_usd: String,
    #[serde(rename = "inputTokens")]
    pub input_tokens: u64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: u64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: u64,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: u64,
}

/// One module's totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleRow {
    #[serde(rename = "module")]
    pub module: String,
    #[serde(rename = "costUsd")]
    pub cost_usd: String,
    #[serde(rename = "gens")]
    pub gens: u64,
    #[serde(rename = "attempts")]
    pub attempts: u64,
    #[serde(rename = "burnedAttempts")]
    pub burned_attempts: u64,
    #[serde(rename = "inputTokens")]
    pub input_tokens: u64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: u64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: u64,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: u64,
}

/// One day's totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayRow {
    #[serde(rename = "date")]
    pub date: String,
    #[serde(rename = "costUsd")]
    pub cost_usd: String,
    #[serde(rename = "gens")]
    pub gens: u64,
    #[serde(rename = "attempts")]
    pub attempts: u64,
    #[serde(rename = "burnedAttempts")]
    pub burned_attempts: u64,
}

/// One resolved model's slice of the campaign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelRow {
    #[serde(rename = "model")]
    pub model: String,
    #[serde(rename = "costUsd")]
    pub cost_usd: String,
    #[serde(rename = "attempts")]
    pub attempts: u64,
    #[serde(rename = "burnedAttempts")]
    pub burned_attempts: u64,
    #[serde(rename = "inputTokens")]
    pub input_tokens: u64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: u64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: u64,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: u64,
}

/// One of the top-N most expensive modules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopRow {
    #[serde(rename = "module")]
    pub module: String,
    #[serde(rename = "costUsd")]
    pub cost_usd: String,
    #[serde(rename = "gens")]
    pub gens: u64,
    #[serde(rename = "attempts")]
    pub attempts: u64,
}

/// One module whose pinned tier retries enough to look too weak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PinRotRow {
    #[serde(rename = "module")]
    pub module: String,
    #[serde(rename = "tier")]
    pub tier: String,
    #[serde(rename = "gens")]
    pub gens: u64,
    #[serde(rename = "attempts")]
    pub attempts: u64,
    #[serde(rename = "meanAttempts")]
    pub mean_attempts: String,
}

/// The whole aggregated report: a pure function of the gen event list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CostReport {
    #[serde(rename = "campaign")]
    pub campaign: CampaignTotals,
    #[serde(rename = "byModule")]
    pub by_module: Vec<ModuleRow>,
    #[serde(rename = "byDay")]
    pub by_day: Vec<DayRow>,
    #[serde(rename = "byModel")]
    pub by_model: Vec<ModelRow>,
    #[serde(rename = "top")]
    pub top: Vec<TopRow>,
    #[serde(rename = "pinRot", skip_serializing_if = "Option::is_none")]
    pub pin_rot: Option<Vec<PinRotRow>>,
}

fn fractional_digits(cost: &str) -> usize {
    match cost.split_once('.') {
        Some((_, fraction)) => fraction.len(),
        None => 0,
    }
}

fn scale_cost(cost: &str, scale: usize) -> i128 {
    let trimmed = cost.trim();
    let (whole, fraction) = match trimmed.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (trimmed, ""),
    };
    let (sign, whole) = match whole.strip_prefix('-') {
        Some(rest) => (-1i128, rest),
        None => (1i128, whole),
    };
    let mut digits = String::new();
    digits.push_str(if whole.is_empty() { "0" } else { whole });
    let mut fraction_digits: String = fraction.chars().take(scale).collect();
    while fraction_digits.len() < scale {
        fraction_digits.push('0');
    }
    digits.push_str(&fraction_digits);
    digits.parse::<i128>().map(|value| sign * value).unwrap_or(0)
}

fn render_scaled(total: i128, scale: usize) -> String {
    if total == 0 {
        return "0".to_string();
    }
    if scale == 0 {
        return total.to_string();
    }
    let negative = total < 0;
    let magnitude = total.unsigned_abs().to_string();
    let padded = if magnitude.len() <= scale {
        format!("{}{}", "0".repeat(scale + 1 - magnitude.len()), magnitude)
    } else {
        magnitude
    };
    let split = padded.len() - scale;
    let mut rendered = format!("{}.{}", &padded[..split], &padded[split..]);
    while rendered.ends_with('0') {
        rendered.pop();
    }
    if rendered.ends_with('.') {
        rendered.pop();
    }
    if rendered.is_empty() || rendered == "0" {
        return "0".to_string();
    }
    if negative {
        format!("-{rendered}")
    } else {
        rendered
    }
}

/// Sum decimal cost strings exactly, with no floating point, and render the
/// total in the report's one canonical decimal form.
pub fn sum_costs(costs: &[String]) -> String {
    let scale = costs
        .iter()
        .map(|cost| fractional_digits(cost))
        .max()
        .unwrap_or(0);
    let total: i128 = costs.iter().map(|cost| scale_cost(cost, scale)).sum();
    render_scaled(total, scale)
}

/// Compare two decimal cost strings by their scaled integer value.
pub fn compare_costs(left: &str, right: &str) -> std::cmp::Ordering {
    let scale = fractional_digits(left).max(fractional_digits(right));
    scale_cost(left, scale).cmp(&scale_cost(right, scale))
}

fn event_date(timestamp: &str) -> String {
    if timestamp.len() >= 10 {
        timestamp[..10].to_string()
    } else {
        timestamp.to_string()
    }
}

fn is_burned(usage: &AttemptUsage) -> bool {
    usage.outcome != OK_OUTCOME
}

fn model_key(usage: &AttemptUsage) -> String {
    if usage.resolved_model.is_empty() {
        UNKNOWN_MODEL.to_string()
    } else {
        usage.resolved_model.clone()
    }
}

#[derive(Default)]
struct TokenTotals {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
}

impl TokenTotals {
    fn add(&mut self, usage: &AttemptUsage) {
        self.input += usage.tokens.input;
        self.output += usage.tokens.output;
        self.cache_read += usage.tokens.cache_read.unwrap_or(0);
        self.cache_write += usage.tokens.cache_write.unwrap_or(0);
    }
}

#[derive(Default)]
struct Bucket {
    costs: Vec<String>,
    tokens: TokenTotals,
    gens: u64,
    attempts: u64,
    burned_attempts: u64,
}

impl Bucket {
    fn add_attempt(&mut self, usage: &AttemptUsage) {
        if let Some(cost) = usage.cost_usd.as_ref() {
            self.costs.push(cost.clone());
        }
        self.tokens.add(usage);
        self.attempts += 1;
        if is_burned(usage) {
            self.burned_attempts += 1;
        }
    }
}

#[derive(Default)]
struct PinBucket {
    pinned: bool,
    tier: String,
    tier_ordinal: u64,
    gens: u64,
    attempts: u64,
}

fn gen_events(events: &[Event]) -> Vec<(&Event, &[AttemptUsage])> {
    events
        .iter()
        .filter_map(|event| match &event.payload {
            EventPayload::Gen(fields) => Some((event, fields.usage.as_slice())),
            _ => None,
        })
        .collect()
}

fn mean_attempts(attempts: u64, gens: u64) -> String {
    if gens == 0 {
        return format!("{:.2}", 0.0);
    }
    format!("{:.2}", attempts as f64 / gens as f64)
}

fn pin_rot_rows(events: &[Event]) -> Vec<PinRotRow> {
    let mut buckets: BTreeMap<String, PinBucket> = BTreeMap::new();
    for (event, usage) in gen_events(events) {
        let bucket = buckets.entry(event.module.clone()).or_default();
        bucket.gens += 1;
        bucket.attempts += usage.len() as u64;
        for attempt in usage {
            if attempt.source == FRONTMATTER_SOURCE {
                bucket.pinned = true;
                if !bucket.tier_ordinal_is_newer(event.ordinal) {
                    continue;
                }
                bucket.tier = attempt.requested_model.clone();
                bucket.tier_ordinal = event.ordinal;
            }
        }
    }

    let mut rows: Vec<PinRotRow> = buckets
        .into_iter()
        .filter(|(_, bucket)| {
            bucket.pinned && bucket.gens > 0 && bucket.attempts >= bucket.gens * 2
        })
        .map(|(module, bucket)| PinRotRow {
            module,
            tier: bucket.tier,
            gens: bucket.gens,
            attempts: bucket.attempts,
            mean_attempts: mean_attempts(bucket.attempts, bucket.gens),
        })
        .collect();
    rows.sort_by(|left, right| {
        let left_mean = left.attempts as u128 * right.gens as u128;
        let right_mean = right.attempts as u128 * left.gens as u128;
        right_mean
            .cmp(&left_mean)
            .then_with(|| left.module.cmp(&right.module))
    });
    rows
}

impl PinBucket {
    fn tier_ordinal_is_newer(&self, ordinal: u64) -> bool {
        self.tier.is_empty() || ordinal >= self.tier_ordinal
    }
}

/// Build the whole report from a list of events, bounded to the top `top`
/// modules and computing the pin-rot section only when asked.
pub fn aggregate(events: &[Event], top: usize, pin_rot: bool) -> CostReport {
    let mut modules: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut days: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut models: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut campaign = Bucket::default();
    let mut burned_costs: Vec<String> = Vec::new();

    for (event, usage) in gen_events(events) {
        let date = event_date(&event.timestamp);
        modules.entry(event.module.clone()).or_default().gens += 1;
        days.entry(date.clone()).or_default().gens += 1;
        campaign.gens += 1;
        for attempt in usage {
            modules
                .get_mut(&event.module)
                .expect("module bucket present")
                .add_attempt(attempt);
            days.get_mut(&date)
                .expect("day bucket present")
                .add_attempt(attempt);
            models
                .entry(model_key(attempt))
                .or_default()
                .add_attempt(attempt);
            campaign.add_attempt(attempt);
            if is_burned(attempt) {
                if let Some(cost) = attempt.cost_usd.as_ref() {
                    burned_costs.push(cost.clone());
                }
            }
        }
    }

    let by_module: Vec<ModuleRow> = modules
        .iter()
        .map(|(module, bucket)| ModuleRow {
            module: module.clone(),
            cost_usd: sum_costs(&bucket.costs),
            gens: bucket.gens,
            attempts: bucket.attempts,
            burned_attempts: bucket.burned_attempts,
            input_tokens: bucket.tokens.input,
            output_tokens: bucket.tokens.output,
            cache_read_tokens: bucket.tokens.cache_read,
            cache_write_tokens: bucket.tokens.cache_write,
        })
        .collect();

    let by_day: Vec<DayRow> = days
        .iter()
        .map(|(date, bucket)| DayRow {
            date: date.clone(),
            cost_usd: sum_costs(&bucket.costs),
            gens: bucket.gens,
            attempts: bucket.attempts,
            burned_attempts: bucket.burned_attempts,
        })
        .collect();

    let mut by_model: Vec<ModelRow> = models
        .iter()
        .map(|(model, bucket)| ModelRow {
            model: model.clone(),
            cost_usd: sum_costs(&bucket.costs),
            attempts: bucket.attempts,
            burned_attempts: bucket.burned_attempts,
            input_tokens: bucket.tokens.input,
            output_tokens: bucket.tokens.output,
            cache_read_tokens: bucket.tokens.cache_read,
            cache_write_tokens: bucket.tokens.cache_write,
        })
        .collect();
    by_model.sort_by(|left, right| {
        compare_costs(&right.cost_usd, &left.cost_usd).then_with(|| left.model.cmp(&right.model))
    });

    let mut ranked: Vec<&ModuleRow> = by_module.iter().collect();
    ranked.sort_by(|left, right| {
        compare_costs(&right.cost_usd, &left.cost_usd).then_with(|| left.module.cmp(&right.module))
    });
    let top: Vec<TopRow> = ranked
        .into_iter()
        .take(top)
        .map(|row| TopRow {
            module: row.module.clone(),
            cost_usd: row.cost_usd.clone(),
            gens: row.gens,
            attempts: row.attempts,
        })
        .collect();

    CostReport {
        campaign: CampaignTotals {
            cost_usd: sum_costs(&campaign.costs),
            gens: campaign.gens,
            attempts: campaign.attempts,
            burned_attempts: campaign.burned_attempts,
            burned_cost_usd: sum_costs(&burned_costs),
            input_tokens: campaign.tokens.input,
            output_tokens: campaign.tokens.output,
            cache_read_tokens: campaign.tokens.cache_read,
            cache_write_tokens: campaign.tokens.cache_write,
        },
        by_module,
        by_day,
        by_model,
        top,
        pin_rot: if pin_rot {
            Some(pin_rot_rows(events))
        } else {
            None
        },
    }
}

fn align_block(rows: &[Vec<String>]) -> Vec<String> {
    let columns = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    let mut widths = vec![0usize; columns];
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            widths[index] = widths[index].max(cell.len());
        }
    }
    rows.iter()
        .map(|row| {
            let last = row.len().saturating_sub(1);
            row.iter()
                .enumerate()
                .map(|(index, cell)| {
                    if index == last {
                        cell.clone()
                    } else {
                        format!("{cell:width$}", width = widths[index])
                    }
                })
                .collect::<Vec<String>>()
                .join("  ")
        })
        .collect()
}

fn cells(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// Render the report as plain, aligned, POSIX-friendly text.
pub fn render_text(report: &CostReport) -> String {
    let mut sections: Vec<String> = Vec::new();

    let campaign = &report.campaign;
    sections.push(format!(
        "campaign  cost {}  gens {}  attempts {}  burned {}  burnedCost {}  input {}  output {}  cacheRead {}  cacheWrite {}",
        campaign.cost_usd,
        campaign.gens,
        campaign.attempts,
        campaign.burned_attempts,
        campaign.burned_cost_usd,
        campaign.input_tokens,
        campaign.output_tokens,
        campaign.cache_read_tokens,
        campaign.cache_write_tokens
    ));

    let mut module_rows = vec![cells(&[
        "by-module", "module", "cost", "gens", "attempts", "burned", "input", "output",
    ])];
    for row in &report.by_module {
        module_rows.push(cells(&[
            "by-module",
            &row.module,
            &row.cost_usd,
            &row.gens.to_string(),
            &row.attempts.to_string(),
            &row.burned_attempts.to_string(),
            &row.input_tokens.to_string(),
            &row.output_tokens.to_string(),
        ]));
    }
    sections.push(align_block(&module_rows).join("\n"));

    let mut day_rows = vec![cells(&[
        "by-day", "date", "cost", "gens", "attempts", "burned",
    ])];
    for row in &report.by_day {
        day_rows.push(cells(&[
            "by-day",
            &row.date,
            &row.cost_usd,
            &row.gens.to_string(),
            &row.attempts.to_string(),
            &row.burned_attempts.to_string(),
        ]));
    }
    sections.push(align_block(&day_rows).join("\n"));

    let mut model_rows = vec![cells(&[
        "by-model", "model", "cost", "attempts", "burned", "input", "output",
    ])];
    for row in &report.by_model {
        model_rows.push(cells(&[
            "by-model",
            &row.model,
            &row.cost_usd,
            &row.attempts.to_string(),
            &row.burned_attempts.to_string(),
            &row.input_tokens.to_string(),
            &row.output_tokens.to_string(),
        ]));
    }
    sections.push(align_block(&model_rows).join("\n"));

    let mut top_rows = vec![cells(&["top", "module", "cost", "gens", "attempts"])];
    for row in &report.top {
        top_rows.push(cells(&[
            "top",
            &row.module,
            &row.cost_usd,
            &row.gens.to_string(),
            &row.attempts.to_string(),
        ]));
    }
    sections.push(align_block(&top_rows).join("\n"));

    if let Some(pins) = report.pin_rot.as_ref() {
        let mut pin_rows = vec![cells(&[
            "pin-rot",
            "module",
            "tier",
            "gens",
            "attempts",
            "meanAttempts",
        ])];
        for row in pins {
            pin_rows.push(cells(&[
                "pin-rot",
                &row.module,
                &row.tier,
                &row.gens.to_string(),
                &row.attempts.to_string(),
                &row.mean_attempts,
            ]));
        }
        let mut lines = align_block(&pin_rows);
        if pins.is_empty() {
            lines.push("pin-rot  (none)".to_string());
        }
        sections.push(lines.join("\n"));
    }

    format!("{}\n", sections.join("\n\n"))
}

#[derive(Serialize)]
struct JsonEnvelope<'a> {
    #[serde(rename = "cliJsonVersion")]
    cli_json_version: u32,
    #[serde(rename = "command")]
    command: &'a str,
    #[serde(rename = "ok")]
    ok: bool,
    #[serde(rename = "result")]
    result: &'a CostReport,
    #[serde(rename = "warnings")]
    warnings: Vec<String>,
}

/// Render the report as the CLI JSON contract's uniform envelope, byte-pinned
/// like the store's canonical JSON.
pub fn render_json(report: &CostReport) -> String {
    let envelope = JsonEnvelope {
        cli_json_version: 1,
        command: "cost",
        ok: true,
        result: report,
        warnings: Vec::new(),
    };
    let value = serde_json::to_value(&envelope).expect("report serializes");
    format!("{}\n", serde_json::to_string(&value).expect("value renders"))
}

fn head_snapshot<P: ObjectProvider>(provider: &P) -> Result<Option<Snapshot>, String> {
    let Some(name) = provider.head_snapshot_hash() else {
        return Ok(None);
    };
    let bytes = provider
        .object_bytes(&name)
        .ok_or_else(|| format!("missing store object {name}"))?;
    let verified = store_hash::verify_object(&name, &bytes).map_err(|error| error.to_string())?;
    if !matches!(verified.kind, store_hash::ObjectKind::Snapshot) {
        return Err(format!("object {name} is not a snapshot"));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&verified.payload).map_err(|error| error.to_string())?;
    let snapshot = store_objects::validate_snapshot(value)
        .map_err(|error| format!("invalid snapshot {name}: {error:?}"))?;
    Ok(Some(snapshot))
}

fn collect_events<P: ObjectProvider>(provider: &P) -> Result<Vec<Event>, String> {
    let Some(snapshot) = head_snapshot(provider)? else {
        return Ok(Vec::new());
    };
    let mut events = Vec::new();
    for module in snapshot.root.keys() {
        let nodes =
            store_reduce::event_graph(provider, module).map_err(|error| error.to_string())?;
        events.extend(nodes.into_iter().map(|node| node.event));
    }
    Ok(events)
}

/// Read the committed event history, aggregate it, and print the cost report to
/// standard output.
pub fn run(
    root: &Path,
    format: OutputFormat,
    top: usize,
    pin_rot: bool,
) -> Result<i32, String> {
    let paths = paths_core::resolve_paths(root);
    let provider = store_io::DiskProvider::open(&paths.store_root);
    let events = collect_events(&provider)?;
    let report = aggregate(&events, top, pin_rot);
    let rendered = match format {
        OutputFormat::Text => render_text(&report),
        OutputFormat::Json => render_json(&report),
    };
    print!("{rendered}");
    Ok(0)
}

#[cfg(test)]
mod tests;
