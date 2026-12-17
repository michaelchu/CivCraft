//! Compare the profiled spans and operation counts of two headless reports.
//!
//! Usage: profile_diff [--allow-mismatch] BASE.json NEW.json [LIMIT]
//!
//! Mismatched workloads fail unless --allow-mismatch is supplied. Checkpoints
//! are compared by recorded path only. Keep the input save immutable.
//! Reads `turn_profiles` directly, so it works on any report that was run
//! with profiling enabled, including reports made before `profile_summary`.

use civcraft_tools::{ProfileReport, RunInfo};
use std::{collections::BTreeMap, env, fs, process::ExitCode};

#[derive(Default, Clone, Copy)]
struct SpanTotal {
    calls: u64,
    exclusive_seconds: f64,
}

#[derive(Default)]
struct Side {
    run: RunInfo,
    detailed_turns: Vec<i64>,
    seconds: f64,
    spans: BTreeMap<String, SpanTotal>,
    operations: BTreeMap<String, u64>,
}

fn load(path: &str) -> Result<Side, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let report = ProfileReport::from_json_str(&text).map_err(|error| format!("{path}: {error}"))?;
    let profiles = report
        .profiles()
        .map_err(|error| format!("{path}: {error}"))?;
    let mut side = Side::default();
    for profile in profiles.iter().filter(|p| p.details_recorded) {
        side.detailed_turns.push(profile.turn);
        side.seconds += profile.elapsed_seconds;
        for span in &profile.spans {
            let total = side
                .spans
                .entry(span.name.clone().into_owned())
                .or_default();
            total.calls += span.calls;
            total.exclusive_seconds += span.exclusive_seconds;
        }
        for (name, &count) in &profile.operations {
            *side
                .operations
                .entry(name.clone().into_owned())
                .or_default() += count;
        }
    }
    if side.detailed_turns.is_empty() {
        return Err(format!(
            "{path}: no turn recorded span detail (use --profile-turns true)"
        ));
    }
    side.run = report.run;
    Ok(side)
}

fn render(base: &Side, new: &Side, limit: usize) -> String {
    let mut out = format!(
        "turns: base {} ({:.2}s), new {} ({:.2}s)\n\nspans by change in self time:\n{:>10} {:>10} {:>10} {:>8} {:>17}  span\n",
        base.detailed_turns.len(),
        base.seconds,
        new.detailed_turns.len(),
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

// Compare the workload, leaving elapsed times, revisions and measured results free to differ.
fn differences(base: &Side, new: &Side) -> Vec<String> {
    let mut issues = Vec::new();
    let a = &base.run;
    let b = &new.run;
    for key in [
        "seed",
        "map_generator",
        "map_size",
        "world_settings",
        "load_campaign",
        "scenario",
        "profile_mode",
        "profile_start_turn",
        "profile_end_turn",
        "profile_prefixes",
    ] {
        let left = &a.configuration[key];
        let right = &b.configuration[key];
        if left != right {
            issues.push(format!("{key}: {left} vs {right}"));
        }
    }
    // The runner omits this key when imagining is enabled.
    let imagining = |run: &RunInfo| run.configuration["imagining"].as_bool().unwrap_or(true);
    if imagining(a) != imagining(b) {
        issues.push("imagining settings differ".into());
    }
    if a.scenario.agents != b.scenario.agents {
        issues.push(format!(
            "agent seats: {:?} vs {:?}",
            a.scenario.agents, b.scenario.agents
        ));
    }
    if a.scenario.name != b.scenario.name || a.scenario.version != b.scenario.version {
        issues.push("scenario name or version differs".into());
    }
    if a.status != b.status {
        issues.push(format!("run status: {:?} vs {:?}", a.status, b.status));
    }
    if base.detailed_turns != new.detailed_turns {
        let describe = |side: &Side| {
            format!(
                "{} turns from {} to {}",
                side.detailed_turns.len(),
                side.detailed_turns[0],
                side.detailed_turns.last().unwrap()
            )
        };
        issues.push(format!(
            "profiled turn sequences differ ({} vs {})",
            describe(base),
            describe(new)
        ));
    }
    issues
}

fn run(args: &[String]) -> Result<String, String> {
    let allow = args.iter().any(|arg| arg == "--allow-mismatch");
    let args: Vec<_> = args
        .iter()
        .filter(|arg| *arg != "--allow-mismatch")
        .collect();
    let (base, new) = match args.as_slice() {
        [base, new] | [base, new, _] => (base, new),
        _ => {
            return Err(USAGE.to_owned());
        }
    };
    let limit = match args.get(2) {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| "LIMIT must be a whole number".to_owned())?,
        None => 25,
    };
    let base = load(base)?;
    let new = load(new)?;
    let issues = differences(&base, &new);
    if !issues.is_empty() {
        let message = format!("incompatible profiles: {}", issues.join("; "));
        if !allow {
            return Err(format!(
                "{message}. Use --allow-mismatch for an intentional comparison."
            ));
        }
        eprintln!("warning: {message}");
    }
    if [&base, &new]
        .iter()
        .any(|side| side.run.configuration.get("seed").is_none())
    {
        eprintln!("warning: missing run metadata limits compatibility checks");
    }
    Ok(render(&base, &new, limit))
}

const USAGE: &str = "usage: profile_diff [--allow-mismatch] BASE.json NEW.json [LIMIT]";

fn main() -> ExitCode {
    if env::args().skip(1).eq(["--help"]) {
        println!("{USAGE}\n       profile_diff --help");
        return ExitCode::SUCCESS;
    }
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
            detailed_turns: vec![1],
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
    fn checks_workload_and_exact_recorded_turns_even_when_counts_match() {
        let mut base = side(&[], &[]);
        base.detailed_turns = vec![1, 2, 4];
        base.run.configuration = json!({"seed":42, "map_generator":"fractal", "load_campaign":"a.save", "profile_prefixes":["city"]});
        let mut new = side(&[], &[]);
        new.detailed_turns = vec![1, 3, 4];
        new.run.configuration = json!({"seed":7, "map_generator":"genesis", "load_campaign":"b.save", "profile_prefixes":["unit"], "imagining":false});
        new.run.scenario.agents.insert("1".into(), "other".into());
        let issues = differences(&base, &new).join(" ");
        for key in [
            "seed",
            "map_generator",
            "load_campaign",
            "profile_prefixes",
            "imagining",
            "agent seats",
            "turn sequences",
        ] {
            assert!(issues.contains(key), "{issues}");
        }
        new.run = base.run.clone();
        new.run.git_commit = json!("new revision");
        new.run.configuration["imagining"] = json!(true);
        new.detailed_turns.clone_from(&base.detailed_turns);
        assert!(differences(&base, &new).is_empty());
    }

    #[test]
    fn incompatible_inputs_require_explicit_override() {
        let dir = env::temp_dir().join(format!("profile-diff-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut args = Vec::new();
        for generator in ["fractal", "genesis"] {
            let path = dir.join(generator);
            let report = json!({"run":{"configuration":{"seed":42,"map_generator":generator},
                "scenario":{"agents":{"1":"scripted"}}},
                "turn_profiles":[{"turn":1,"elapsed_seconds":1.0}]});
            fs::write(&path, report.to_string()).unwrap();
            args.push(path.to_string_lossy().into_owned());
        }
        assert!(run(&args).unwrap_err().contains("map_generator"));
        args.extend(["5".into(), "--allow-mismatch".into()]);
        assert!(run(&args).unwrap().contains("turns: base 1"));
        fs::remove_dir_all(dir).unwrap();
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
