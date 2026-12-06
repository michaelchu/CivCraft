//! Campaign-wide summaries of opt-in turn profiles, so a profiled run answers
//! "where did the time go" without post-processing macOS `sample` output.

use crate::sim::trace::TurnProfile;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
struct Totals {
    calls: u64,
    inclusive_seconds: f64,
    exclusive_seconds: f64,
}

/// Seconds spent across the profiled turns, with the share of that time.
fn profiled_seconds(profiles: &[TurnProfile]) -> f64 {
    profiles
        .iter()
        .filter(|profile| profile.details_recorded)
        .map(|profile| profile.elapsed_seconds)
        .sum()
}

fn span_totals(profiles: &[TurnProfile]) -> Vec<(&'static str, Totals)> {
    let mut totals = BTreeMap::<&'static str, Totals>::new();
    for profile in profiles {
        for span in &profile.spans {
            let total = totals.entry(span.name).or_default();
            total.calls += span.calls;
            total.inclusive_seconds += span.inclusive_seconds;
            total.exclusive_seconds += span.exclusive_seconds;
        }
    }
    let mut ordered: Vec<_> = totals.into_iter().collect();
    // Largest self time first; ties keep name order so output is stable.
    ordered.sort_by(|a, b| b.1.exclusive_seconds.total_cmp(&a.1.exclusive_seconds));
    ordered
}

fn operation_totals(profiles: &[TurnProfile]) -> Vec<(&'static str, u64)> {
    let mut totals = BTreeMap::<&'static str, u64>::new();
    for profile in profiles {
        for (&name, &count) in &profile.operations {
            *totals.entry(name).or_default() += count;
        }
    }
    let mut ordered: Vec<_> = totals.into_iter().collect();
    ordered.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    ordered
}

/// Machine-readable summary stored in the report as `profile_summary`.
pub(crate) fn summarize(profiles: &[TurnProfile]) -> Value {
    let seconds = profiled_seconds(profiles);
    let spans: Vec<Value> = span_totals(profiles)
        .into_iter()
        .map(|(name, total)| {
            json!({
                "name": name,
                "calls": total.calls,
                "inclusive_seconds": total.inclusive_seconds,
                "exclusive_seconds": total.exclusive_seconds,
                "exclusive_share": share(total.exclusive_seconds, seconds),
            })
        })
        .collect();
    let operations: Vec<Value> = operation_totals(profiles)
        .into_iter()
        .map(|(name, count)| json!({"name": name, "count": count}))
        .collect();
    json!({
        "profiled_turns": profiles.iter().filter(|p| p.details_recorded).count(),
        "profiled_seconds": seconds,
        "spans_by_exclusive_time": spans,
        "operations_by_count": operations,
    })
}

fn share(part: f64, whole: f64) -> f64 {
    if whole > 0.0 { part / whole } else { 0.0 }
}

/// Human-readable table for stderr: the top spans by self time, then the top
/// operation counts. Returns `None` when no turn recorded span detail.
pub(crate) fn table(profiles: &[TurnProfile], limit: usize) -> Option<String> {
    let seconds = profiled_seconds(profiles);
    if seconds <= 0.0 {
        return None;
    }
    let mut out = format!(
        "profile: {} turns, {:.2}s profiled\n{:>10} {:>8} {:>10} {:>7}  span\n",
        profiles.iter().filter(|p| p.details_recorded).count(),
        seconds,
        "self_s",
        "calls",
        "total_s",
        "self%",
    );
    for (name, total) in span_totals(profiles).into_iter().take(limit) {
        out.push_str(&format!(
            "{:>10.3} {:>8} {:>10.3} {:>6.1}%  {}\n",
            total.exclusive_seconds,
            total.calls,
            total.inclusive_seconds,
            share(total.exclusive_seconds, seconds) * 100.0,
            name,
        ));
    }
    let operations = operation_totals(profiles);
    if !operations.is_empty() {
        out.push_str("operations:\n");
        for (name, count) in operations.into_iter().take(limit) {
            out.push_str(&format!("{count:>10}  {name}\n"));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::trace::SpanProfile;

    fn profile(turn: i32, spans: Vec<SpanProfile>, seconds: f64) -> TurnProfile {
        TurnProfile {
            turn,
            details_recorded: true,
            city_count: 0,
            unit_count: 0,
            elapsed_seconds: seconds,
            phases: Vec::new(),
            spans,
            operations: BTreeMap::from([("ops.a", 2)]),
        }
    }

    fn span(name: &'static str, calls: u64, inclusive: f64, exclusive: f64) -> SpanProfile {
        SpanProfile {
            name,
            calls,
            inclusive_seconds: inclusive,
            exclusive_seconds: exclusive,
        }
    }

    #[test]
    fn aggregates_spans_across_turns_by_self_time() {
        let profiles = vec![
            profile(1, vec![span("a", 1, 3.0, 1.0), span("b", 4, 2.0, 2.0)], 4.0),
            profile(2, vec![span("a", 2, 1.0, 0.5)], 1.0),
        ];
        let summary = summarize(&profiles);
        let spans = summary["spans_by_exclusive_time"].as_array().unwrap();
        assert_eq!(spans[0]["name"], "b");
        assert_eq!(spans[1]["name"], "a");
        assert_eq!(spans[1]["calls"], 3);
        assert_eq!(summary["profiled_turns"], 2);
        assert!((spans[0]["exclusive_share"].as_f64().unwrap() - 2.0 / 5.0).abs() < 1e-9);
        assert_eq!(summary["operations_by_count"][0]["count"], 4);
    }

    #[test]
    fn table_is_absent_without_span_detail() {
        assert!(table(&[profile(1, Vec::new(), 0.0)], 5).is_none());
        let text = table(&[profile(1, vec![span("a", 1, 3.0, 1.0)], 4.0)], 5).unwrap();
        assert!(text.contains("25.0%"));
        assert!(text.contains("  a\n"));
    }
}
