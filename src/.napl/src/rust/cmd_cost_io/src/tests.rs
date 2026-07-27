use super::*;

use store_objects::{GenFields, GenMode, GenOutcome, TokenUsage};

fn usage(
    attempt: u32,
    outcome: &str,
    requested: &str,
    resolved: &str,
    source: &str,
    cost: Option<&str>,
    input: u64,
    output: u64,
) -> AttemptUsage {
    AttemptUsage {
        attempt,
        outcome: outcome.to_string(),
        requested_model: requested.to_string(),
        resolved_model: resolved.to_string(),
        source: source.to_string(),
        engine: "claude".to_string(),
        tokens: TokenUsage {
            input,
            output,
            cache_read: Some(10),
            cache_write: None,
        },
        cost_usd: cost.map(|value| value.to_string()),
        duration_ms: 1_000,
        num_turns: 3,
    }
}

fn gen_event(module: &str, ordinal: u64, timestamp: &str, usage: Vec<AttemptUsage>) -> Event {
    Event {
        parents: Vec::new(),
        module: module.to_string(),
        target: Some("rust".to_string()),
        ordinal,
        timestamp: timestamp.to_string(),
        engine: "claude".to_string(),
        state_before: None,
        state_after: None,
        payload: EventPayload::Gen(GenFields {
            mode: GenMode::Full,
            outcome: GenOutcome::Ok,
            attempts: usage.len() as u32,
            task_bundle: "a".repeat(64),
            diagnostics: Vec::new(),
            provenance: None,
            usage,
        }),
        attempt_id: None,
    }
}

fn non_gen_event(module: &str, ordinal: u64) -> Event {
    Event {
        parents: Vec::new(),
        module: module.to_string(),
        target: None,
        ordinal,
        timestamp: "2026-07-27T10:00:00Z".to_string(),
        engine: String::new(),
        state_before: None,
        state_after: None,
        payload: EventPayload::Audit(store_objects::AuditFields { noop: true }),
        attempt_id: None,
    }
}

fn two_module_campaign() -> Vec<Event> {
    vec![
        gen_event(
            "alpha",
            1,
            "2026-07-26T09:30:00Z",
            vec![
                usage(1, "burned", "opus", "opus-5", "lock", Some("0.25"), 100, 20),
                usage(2, "ok", "opus", "opus-5", "lock", Some("0.5"), 200, 40),
            ],
        ),
        gen_event(
            "beta",
            2,
            "2026-07-27T11:00:00Z",
            vec![usage(
                1,
                "ok",
                "sonnet",
                "sonnet-5",
                "lock",
                Some("0.125"),
                50,
                10,
            )],
        ),
        non_gen_event("beta", 3),
    ]
}

#[test]
fn campaign_aggregates_modules_totals_and_burned_cost() {
    let report = aggregate(&two_module_campaign(), 5, false);

    assert_eq!(report.by_module.len(), 2);
    let alpha = &report.by_module[0];
    assert_eq!(alpha.module, "alpha");
    assert_eq!(alpha.cost_usd, "0.75");
    assert_eq!(alpha.gens, 1);
    assert_eq!(alpha.attempts, 2);
    assert_eq!(alpha.burned_attempts, 1);
    assert_eq!(alpha.input_tokens, 300);
    assert_eq!(alpha.output_tokens, 60);
    assert_eq!(alpha.cache_read_tokens, 20);
    assert_eq!(alpha.cache_write_tokens, 0);

    let beta = &report.by_module[1];
    assert_eq!(beta.module, "beta");
    assert_eq!(beta.cost_usd, "0.125");
    assert_eq!(beta.gens, 1);
    assert_eq!(beta.attempts, 1);
    assert_eq!(beta.burned_attempts, 0);

    assert_eq!(report.campaign.cost_usd, "0.875");
    assert_eq!(report.campaign.gens, 2);
    assert_eq!(report.campaign.attempts, 3);
    assert_eq!(report.campaign.burned_attempts, 1);
    assert_eq!(report.campaign.burned_cost_usd, "0.25");
    assert_eq!(report.campaign.input_tokens, 350);
    assert_eq!(report.campaign.output_tokens, 70);

    assert_eq!(
        report.by_day.iter().map(|row| row.date.as_str()).collect::<Vec<&str>>(),
        vec!["2026-07-26", "2026-07-27"]
    );
    assert_eq!(report.by_day[0].cost_usd, "0.75");
    assert_eq!(report.by_day[1].cost_usd, "0.125");
    assert_eq!(report.by_day[1].gens, 1);

    assert_eq!(report.top[0].module, "alpha");
    assert_eq!(report.top[0].cost_usd, "0.75");
}

#[test]
fn top_is_truncated_to_the_requested_bound() {
    let report = aggregate(&two_module_campaign(), 1, false);
    assert_eq!(report.top.len(), 1);
    assert_eq!(report.top[0].module, "alpha");
    assert_eq!(report.by_module.len(), 2);
}

#[test]
fn decimal_summation_is_exact_and_ordering_uses_scaled_values() {
    let costs = vec![
        "0.9".to_string(),
        "0.12".to_string(),
        "0.006".to_string(),
    ];
    assert_eq!(sum_costs(&costs), "1.026");
    assert_eq!(sum_costs(&[]), "0");
    assert_eq!(sum_costs(&["0.10".to_string(), "0.20".to_string()]), "0.3");
    assert_eq!(sum_costs(&["0.000".to_string()]), "0");
    assert_eq!(sum_costs(&["1.500".to_string(), "2".to_string()]), "3.5");

    assert_eq!(compare_costs("0.12", "0.9"), std::cmp::Ordering::Less);
    assert_eq!(compare_costs("0.9", "0.12"), std::cmp::Ordering::Greater);
    assert_eq!(compare_costs("0.50", "0.5"), std::cmp::Ordering::Equal);

    let mut sorted = vec!["0.9".to_string(), "0.12".to_string()];
    sorted.sort_by(|left, right| compare_costs(right, left));
    assert_eq!(sorted, vec!["0.9".to_string(), "0.12".to_string()]);
}

#[test]
fn a_gen_with_no_usage_counts_as_one_gen_with_zero_cost() {
    let report = aggregate(
        &[gen_event("alpha", 1, "2026-07-27T10:00:00Z", Vec::new())],
        5,
        true,
    );
    assert_eq!(report.campaign.gens, 1);
    assert_eq!(report.campaign.attempts, 0);
    assert_eq!(report.campaign.cost_usd, "0");
    assert_eq!(report.campaign.burned_cost_usd, "0");
    assert_eq!(report.by_module.len(), 1);
    assert_eq!(report.by_module[0].attempts, 0);
    assert_eq!(report.by_module[0].cost_usd, "0");
    assert_eq!(report.pin_rot.as_deref(), Some(&[][..]));
    assert!(render_text(&report).ends_with("pin-rot  (none)\n"));
}

#[test]
fn model_slices_group_across_modules_and_fold_the_empty_model_under_unknown() {
    let events = vec![
        gen_event(
            "alpha",
            1,
            "2026-07-27T10:00:00Z",
            vec![usage(1, "ok", "opus", "opus-5", "lock", Some("0.2"), 10, 1)],
        ),
        gen_event(
            "beta",
            2,
            "2026-07-27T11:00:00Z",
            vec![
                usage(1, "ok", "opus", "opus-5", "lock", Some("0.3"), 20, 2),
                usage(2, "burned", "opus", "", "lock", Some("0.1"), 5, 1),
            ],
        ),
    ];
    let report = aggregate(&events, 5, false);

    assert_eq!(report.by_model.len(), 2);
    let opus = &report.by_model[0];
    assert_eq!(opus.model, "opus-5");
    assert_eq!(opus.cost_usd, "0.5");
    assert_eq!(opus.attempts, 2);
    assert_eq!(opus.burned_attempts, 0);
    assert_eq!(opus.input_tokens, 30);

    let unknown = &report.by_model[1];
    assert_eq!(unknown.model, "unknown");
    assert_eq!(unknown.cost_usd, "0.1");
    assert_eq!(unknown.attempts, 1);
    assert_eq!(unknown.burned_attempts, 1);
}

fn pin_rot_events() -> Vec<Event> {
    vec![
        gen_event(
            "retrier",
            1,
            "2026-07-27T10:00:00Z",
            vec![
                usage(1, "burned", "haiku", "haiku-4-5", "frontmatter", Some("0.01"), 5, 1),
                usage(2, "ok", "haiku", "haiku-4-5", "frontmatter", Some("0.02"), 5, 1),
            ],
        ),
        gen_event(
            "retrier",
            2,
            "2026-07-27T12:00:00Z",
            vec![
                usage(1, "burned", "haiku", "haiku-4-5", "frontmatter", Some("0.01"), 5, 1),
                usage(2, "burned", "haiku", "haiku-4-5", "frontmatter", Some("0.01"), 5, 1),
                usage(3, "ok", "sonnet-pin", "sonnet-5", "frontmatter", Some("0.05"), 5, 1),
            ],
        ),
        gen_event(
            "steady",
            3,
            "2026-07-27T13:00:00Z",
            vec![usage(
                1,
                "ok",
                "opus",
                "opus-5",
                "frontmatter",
                Some("0.4"),
                5,
                1,
            )],
        ),
        gen_event(
            "unpinned",
            4,
            "2026-07-27T14:00:00Z",
            vec![
                usage(1, "burned", "opus", "opus-5", "lock", Some("0.1"), 5, 1),
                usage(2, "ok", "opus", "opus-5", "lock", Some("0.1"), 5, 1),
            ],
        ),
    ]
}

#[test]
fn pin_rot_lists_only_pinned_modules_that_retry() {
    let report = aggregate(&pin_rot_events(), 5, true);
    let rows = report.pin_rot.expect("pin-rot computed");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].module, "retrier");
    assert_eq!(rows[0].tier, "sonnet-pin");
    assert_eq!(rows[0].gens, 2);
    assert_eq!(rows[0].attempts, 5);
    assert_eq!(rows[0].mean_attempts, "2.50");
}

#[test]
fn the_pin_rot_section_is_absent_from_both_renderers_when_not_requested() {
    let report = aggregate(&pin_rot_events(), 5, false);
    assert_eq!(report.pin_rot, None);
    let text = render_text(&report);
    assert!(!text.contains("pin-rot"));
    let json = render_json(&report);
    assert!(!json.contains("pinRot"));
    assert!(json.contains("\"byModel\""));
}

#[test]
fn json_renders_the_versioned_envelope_with_sorted_keys() {
    let report = aggregate(&two_module_campaign(), 2, true);
    let json = render_json(&report);

    assert!(json.ends_with('\n'));
    assert_eq!(json.matches('\n').count(), 1);
    assert!(!json.contains("\n "));
    assert!(json.starts_with("{\"cliJsonVersion\":1,\"command\":\"cost\",\"ok\":true,\"result\":{"));
    assert!(json.ends_with("\"warnings\":[]}\n"));

    let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    let envelope = value.as_object().expect("object envelope");
    assert_eq!(
        envelope.keys().map(String::as_str).collect::<Vec<&str>>(),
        vec!["cliJsonVersion", "command", "ok", "result", "warnings"]
    );
    let result = envelope["result"].as_object().expect("object result");
    assert_eq!(
        result.keys().map(String::as_str).collect::<Vec<&str>>(),
        vec!["byDay", "byModel", "byModule", "campaign", "pinRot", "top"]
    );
    assert_eq!(result["campaign"]["costUsd"], serde_json::json!("0.875"));
    assert_eq!(result["campaign"]["attempts"], serde_json::json!(3));
    assert_eq!(result["byModule"][0]["module"], serde_json::json!("alpha"));
    assert_eq!(result["top"].as_array().expect("top array").len(), 2);
}

#[test]
fn text_blocks_are_whitespace_aligned_and_separated_by_one_blank_line() {
    let report = aggregate(&pin_rot_events(), 3, true);
    let text = render_text(&report);
    assert!(text.ends_with('\n'));
    assert!(!text.contains("\n\n\n"));

    let sections: Vec<&str> = text.trim_end_matches('\n').split("\n\n").collect();
    assert_eq!(sections.len(), 6);
    assert!(sections[0].starts_with("campaign  cost "));
    assert!(sections[0].contains("  burnedCost "));

    for (index, prefix) in ["by-module", "by-day", "by-model", "top", "pin-rot"]
        .iter()
        .enumerate()
    {
        let block = sections[index + 1];
        let lines: Vec<&str> = block.lines().collect();
        assert!(lines.len() > 1, "block {prefix} has rows");
        let header_fields = lines[0].split_whitespace().count();
        for line in &lines {
            assert!(line.starts_with(prefix));
            assert_eq!(
                line.split_whitespace().count(),
                header_fields,
                "aligned field count in {prefix}: {line}"
            );
            assert_eq!(line.trim_end(), *line, "no trailing padding in {prefix}");
            assert!(
                line.split_whitespace().count() == 1 || line.contains("  "),
                "columns separated by two or more spaces in {prefix}"
            );
        }
        let widths: Vec<usize> = lines
            .iter()
            .map(|line| line.split("  ").next().expect("first column").len())
            .collect();
        assert!(widths.windows(2).all(|pair| pair[0] == pair[1]));
    }
}
