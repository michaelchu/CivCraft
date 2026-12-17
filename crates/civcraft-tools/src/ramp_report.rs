//! Summarize opt-in headless turn profiles for repeatable ramp comparisons.

use civcraft_tools::{ProfileReport, TurnProfile};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, env, fs, process::ExitCode};

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    } else {
        sorted[middle]
    }
}

fn window(profiles: &[TurnProfile]) -> Value {
    let elapsed: Vec<f64> = profiles.iter().map(|p| p.elapsed_seconds).collect();
    let cities: Vec<f64> = profiles.iter().map(|p| p.city_count as f64).collect();
    let units: Vec<f64> = profiles.iter().map(|p| p.unit_count as f64).collect();
    json!({
        "turn_start": profiles.first().map(|p| p.turn),
        "turn_end": profiles.last().map(|p| p.turn),
        "mean_seconds": mean(&elapsed),
        "median_seconds": median(&elapsed),
        "mean_city_count": mean(&cities),
        "mean_unit_count": mean(&units),
    })
}

fn phase_means(profiles: &[TurnProfile]) -> BTreeMap<String, f64> {
    let mut totals = BTreeMap::<String, f64>::new();
    for profile in profiles {
        for phase in &profile.phases {
            *totals.entry(phase.phase.clone()).or_default() += phase.elapsed_seconds;
        }
    }
    for total in totals.values_mut() {
        *total /= profiles.len() as f64;
    }
    totals
}

fn span_means(
    profiles: &[TurnProfile],
    extract: impl Fn(&civcraft_tools::SpanProfile) -> f64,
) -> BTreeMap<String, f64> {
    let detailed: Vec<&TurnProfile> = profiles.iter().filter(|p| p.details_recorded).collect();
    if detailed.is_empty() {
        return BTreeMap::new();
    }
    let mut totals = BTreeMap::<String, f64>::new();
    for profile in &detailed {
        for span in &profile.spans {
            *totals.entry(span.name.clone().into_owned()).or_default() += extract(span);
        }
    }
    for total in totals.values_mut() {
        *total /= detailed.len() as f64;
    }
    totals
}

fn operation_means(profiles: &[TurnProfile]) -> BTreeMap<String, f64> {
    let detailed: Vec<&TurnProfile> = profiles.iter().filter(|p| p.details_recorded).collect();
    if detailed.is_empty() {
        return BTreeMap::new();
    }
    let mut totals = BTreeMap::<String, f64>::new();
    for profile in &detailed {
        for (name, &count) in &profile.operations {
            *totals.entry(name.clone().into_owned()).or_default() += count as f64;
        }
    }
    for total in totals.values_mut() {
        *total /= detailed.len() as f64;
    }
    totals
}

fn summarize(report: &ProfileReport, source: &str) -> Result<Value, String> {
    let profiles = report.profiles()?;
    if profiles.len() < 20 {
        return Err(format!(
            "report needs at least 20 turn profiles; found {}",
            profiles.len()
        ));
    }
    let early = &profiles[..10];
    let late = &profiles[profiles.len() - 10..];
    let early_window = window(early);
    let late_window = window(late);
    let early_mean = early_window["mean_seconds"].as_f64().unwrap();
    let late_mean = late_window["mean_seconds"].as_f64().unwrap();
    let (worst_index, worst) = profiles
        .iter()
        .enumerate()
        .map(|(index, profile)| (index, profile.elapsed_seconds))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let mut detail = Map::new();
    detail.insert("early_phase_mean_seconds".into(), json!(phase_means(early)));
    detail.insert("late_phase_mean_seconds".into(), json!(phase_means(late)));
    detail.insert(
        "early_span_mean_inclusive_seconds".into(),
        json!(span_means(early, |s| s.inclusive_seconds)),
    );
    detail.insert(
        "late_span_mean_inclusive_seconds".into(),
        json!(span_means(late, |s| s.inclusive_seconds)),
    );
    detail.insert(
        "early_span_mean_exclusive_seconds".into(),
        json!(span_means(early, |s| s.exclusive_seconds)),
    );
    detail.insert(
        "late_span_mean_exclusive_seconds".into(),
        json!(span_means(late, |s| s.exclusive_seconds)),
    );
    detail.insert(
        "early_span_mean_calls".into(),
        json!(span_means(early, |s| s.calls as f64)),
    );
    detail.insert(
        "late_span_mean_calls".into(),
        json!(span_means(late, |s| s.calls as f64)),
    );
    detail.insert(
        "early_operation_means".into(),
        json!(operation_means(early)),
    );
    detail.insert("late_operation_means".into(), json!(operation_means(late)));
    Ok(json!({
        "source": source,
        "git_commit": report.run.git_commit,
        "working_tree_dirty": report.run.working_tree_dirty,
        "turn_profiles": profiles.len(),
        "early": early_window,
        "late": late_window,
        "late_early_mean_ratio": late_mean / early_mean,
        "worst_turn": profiles[worst_index].turn,
        "worst_turn_seconds": worst,
        "detail": detail,
    }))
}

fn run(args: impl Iterator<Item = String>) -> Result<Value, String> {
    let paths: Vec<_> = args.collect();
    if paths.is_empty() {
        return Err(USAGE.into());
    }
    let summaries = paths
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
            let report =
                ProfileReport::from_json_str(&text).map_err(|error| format!("{path}: {error}"))?;
            summarize(&report, path)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(if summaries.len() == 1 {
        summaries.into_iter().next().unwrap()
    } else {
        json!(summaries)
    })
}

const USAGE: &str = "usage: ramp_report REPORT.json [REPORT.json ...]";

fn main() -> ExitCode {
    if env::args().skip(1).eq(["--help"]) {
        println!("{USAGE}\n       ramp_report --help");
        return ExitCode::SUCCESS;
    }
    match run(env::args().skip(1)) {
        Ok(summary) => {
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ramp_report: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_first_and_last_ten_profiles() {
        let profiles: Vec<_> = (1..=20)
            .map(|turn| {
                json!({
                    "turn": turn,
                    "city_count": turn,
                    "unit_count": turn * 2,
                    "elapsed_seconds": turn as f64,
                    "phases": [{"phase":"ai_planning","elapsed_seconds":turn as f64 / 2.0}],
                    "spans": [{"name":"workers","inclusive_seconds":turn as f64 / 4.0,"exclusive_seconds":turn as f64 / 8.0,"calls":2}],
                    "operations": {"routes":turn},
                })
            })
            .collect();
        let report: ProfileReport = serde_json::from_value(
            json!({"run":{"git_commit":"abc","working_tree_dirty":false},"turn_profiles":profiles}),
        )
        .unwrap();
        let summary = summarize(&report, "report.json").unwrap();
        assert_eq!(summary["early"]["mean_seconds"], 5.5);
        assert_eq!(summary["late"]["median_seconds"], 15.5);
        assert_eq!(summary["late_early_mean_ratio"], 15.5 / 5.5);
        assert_eq!(summary["worst_turn"], 20);
        assert_eq!(summary["detail"]["late_operation_means"]["routes"], 15.5);
    }

    #[test]
    fn rejects_reports_without_two_full_windows() {
        let report: ProfileReport = serde_json::from_value(json!({"turn_profiles":[]})).unwrap();
        let error = summarize(&report, "short.json").unwrap_err();
        assert!(error.contains("at least 20"));
    }

    #[test]
    fn detail_means_exclude_turns_without_recorded_details() {
        let profiles: Vec<_> = (1..=20)
            .map(|turn| {
                let detailed = turn % 2 == 0;
                json!({
                    "turn": turn,
                    "city_count": 1,
                    "unit_count": 1,
                    "elapsed_seconds": 1.0,
                    "details_recorded": detailed,
                    "spans": if detailed {
                        json!([{"name":"workers","inclusive_seconds":2.0,"exclusive_seconds":1.0,"calls":4}])
                    } else {
                        json!([])
                    },
                    "operations": if detailed { json!({"routes": 10}) } else { json!({}) },
                })
            })
            .collect();
        let report: ProfileReport =
            serde_json::from_value(json!({"turn_profiles": profiles})).unwrap();
        let summary = summarize(&report, "windowed.json").unwrap();
        assert_eq!(summary["detail"]["early_span_mean_calls"]["workers"], 4.0);
        assert_eq!(summary["detail"]["early_operation_means"]["routes"], 10.0);
    }
}
