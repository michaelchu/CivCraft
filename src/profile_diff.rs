//! Compare the profiled spans and operation counts of two headless reports.
//!
//! Usage: profile_diff BASE.json NEW.json [LIMIT]
//!
//! Reads `turn_profiles` directly, so it works on any report that was run
//! with profiling enabled, including reports made before `profile_summary`.

use serde_json::Value;
use std::{collections::BTreeMap, env, fs, process::ExitCode};

#[derive(Default, Clone, Copy)]
struct SpanTotal {
    calls: u64,
    exclusive_seconds: f64,
}

#[derive(Default)]
struct Side {
    turns: usize,
    seconds: f64,
    spans: BTreeMap<String, SpanTotal>,
    operations: BTreeMap<String, u64>,
}

fn load(path: &str) -> Result<Side, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let report: Value =
        serde_json::from_str(&text).map_err(|error| format!("{path}: invalid JSON: {error}"))?;
    let profiles = report["turn_profiles"]
        .as_array()
        .ok_or_else(|| format!("{path}: report is missing turn_profiles"))?;
    let mut side = Side::default();
    for profile in profiles.iter().filter(|p| p["details_recorded"] == true) {
        side.turns += 1;
        side.seconds += profile["elapsed_seconds"].as_f64().unwrap_or(0.0);
        for span in profile["spans"].as_array().into_iter().flatten() {
            let Some(name) = span["name"].as_str() else {
                continue;
            };
            let total = side.spans.entry(name.to_owned()).or_default();
            total.calls += span["calls"].as_u64().unwrap_or(0);
            total.exclusive_seconds += span["exclusive_seconds"].as_f64().unwrap_or(0.0);
        }
        for (name, count) in profile["operations"].as_object().into_iter().flatten() {
            *side.operations.entry(name.clone()).or_default() += count.as_u64().unwrap_or(0);
        }
    }
    if side.turns == 0 {
        return Err(format!(
            "{path}: no turn recorded span detail (use --profile-turns true)"
        ));
    }
    Ok(side)
}

fn render(base: &Side, new: &Side, limit: usize) -> String {
    let mut out = format!(
        "turns: base {} ({:.2}s), new {} ({:.2}s)\n\nspans by change in self time:\n{:>10} {:>10} {:>10} {:>8} {:>17}  span\n",
        base.turns,
        base.seconds,
        new.turns,
        new.seconds,
        "base_s",
        "new_s",
        "delta_s",
        "delta%",
        "calls base->new",
    );
    let mut names: Vec<&String> = base.spans.keys().chain(new.spans.keys()).collect();
    names.sort();
    names.dedup();
    let mut rows: Vec<_> = names
        .into_iter()
        .map(|name| {
            let b = base.spans.get(name).copied().unwrap_or_default();
            let n = new.spans.get(name).copied().unwrap_or_default();
            (name, b, n)
        })
        .collect();
    rows.sort_by(|a, b| {
        (b.2.exclusive_seconds - b.1.exclusive_seconds)
            .abs()
            .total_cmp(&(a.2.exclusive_seconds - a.1.exclusive_seconds).abs())
    });
    for (name, b, n) in rows.iter().take(limit) {
        let delta = n.exclusive_seconds - b.exclusive_seconds;
        let pct = if b.exclusive_seconds > 0.0 {
            format!("{:+.1}%", delta / b.exclusive_seconds * 100.0)
        } else {
            "new".to_owned()
        };
        out.push_str(&format!(
            "{:>10.3} {:>10.3} {:>+10.3} {:>8} {:>8} -> {:<7}  {}\n",
            b.exclusive_seconds, n.exclusive_seconds, delta, pct, b.calls, n.calls, name,
        ));
    }
    let mut ops: Vec<_> = base
        .operations
        .keys()
        .chain(new.operations.keys())
        .collect();
    ops.sort();
    ops.dedup();
    let mut op_rows: Vec<_> = ops
        .into_iter()
        .map(|name| {
            let b = base.operations.get(name).copied().unwrap_or(0);
            let n = new.operations.get(name).copied().unwrap_or(0);
            (name, b, n)
        })
        .collect();
    op_rows.sort_by_key(|row| std::cmp::Reverse(row.2.abs_diff(row.1)));
    out.push_str("\noperations by change in count:\n");
    for (name, b, n) in op_rows.iter().take(limit) {
        out.push_str(&format!(
            "{b:>14} {n:>14} {:>+14}  {name}\n",
            *n as i64 - *b as i64
        ));
    }
    out
}

fn run(args: &[String]) -> Result<String, String> {
    let (base, new) = match args {
        [base, new] | [base, new, _] => (base, new),
        _ => return Err("usage: profile_diff BASE.json NEW.json [LIMIT]".to_owned()),
    };
    let limit = match args.get(2) {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| "LIMIT must be a whole number".to_owned())?,
        None => 25,
    };
    Ok(render(&load(base)?, &load(new)?, limit))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("profile_diff: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn side(seconds: &[(&str, u64, f64)], ops: &[(&str, u64)]) -> Side {
        let mut side = Side {
            turns: 1,
            seconds: 1.0,
            ..Side::default()
        };
        for &(name, calls, exclusive) in seconds {
            side.spans.insert(
                name.to_owned(),
                SpanTotal {
                    calls,
                    exclusive_seconds: exclusive,
                },
            );
        }
        for &(name, count) in ops {
            side.operations.insert(name.to_owned(), count);
        }
        side
    }

    #[test]
    fn ranks_spans_by_absolute_change_and_handles_missing_names() {
        let base = side(&[("a", 2, 1.0), ("b", 5, 4.0)], &[("ops", 10)]);
        let new = side(&[("a", 2, 1.5), ("c", 1, 0.25)], &[("ops", 4)]);
        let text = render(&base, &new, 10);
        let b_line = text.lines().position(|l| l.ends_with("  b")).unwrap();
        let a_line = text.lines().position(|l| l.ends_with("  a")).unwrap();
        assert!(
            b_line < a_line,
            "b changed most (-4.0s) and must rank first"
        );
        assert!(text.contains("new"), "c has no base time");
        assert!(text.contains("-6"), "operation change shows in counts");
    }

    #[test]
    fn rejects_reports_without_span_detail() {
        let report =
            json!({"turn_profiles": [{"details_recorded": false, "elapsed_seconds": 1.0}]});
        let path = env::temp_dir().join("profile_diff_no_detail.json");
        fs::write(&path, report.to_string()).unwrap();
        assert!(load(path.to_str().unwrap()).is_err());
        fs::remove_file(path).ok();
    }
}
