use assert_cmd::{Command, cargo::cargo_bin_cmd};
use std::path::{Path, PathBuf};

fn headless() -> Command {
    cargo_bin_cmd!("headless_sim")
}

fn report_directory(label: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "civcraft-headless-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn read_report(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn lists_registered_scenarios() {
    let output = headless().arg("--list-scenarios").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for scenario in [
        "generated-ai",
        "city-healing",
        "settlement-ferry",
        "ai-paradrops",
    ] {
        assert!(stdout.lines().any(|line| line == scenario), "{stdout}");
    }
}

#[test]
fn rejects_conflicting_scenario_inputs() {
    let output = headless()
        .args([
            "--scenario",
            "city-healing",
            "--load-campaign",
            "ignored.save",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("mutually exclusive")
    );
}

#[test]
fn a_completed_game_reports_the_winning_seat_and_victory_condition() {
    let directory = report_directory("victory");
    let report = directory.join("report.json");
    headless()
        .args([
            "--scenario",
            "culture-empire-victory",
            "--report",
            report.to_str().unwrap(),
        ])
        .assert()
        .success();
    let result = read_report(&report);
    assert_eq!(result["run"]["game_result"]["kind"], "Culture");
    assert_eq!(result["run"]["game_result"]["winner"], 1);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn runs_a_named_scenario_and_publishes_its_checks() {
    let directory = report_directory("passing");
    let report = directory.join("report.json");
    let output = headless()
        .args([
            "--scenario",
            "settlement-ferry",
            "--turns",
            "80",
            "--report",
            report.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report_json = read_report(&report);
    assert!(report_json["run"]["game_result"].is_null());
    assert_eq!(report_json["run"]["scenario"]["version"], 4);
    assert!(
        report_json["run"]["scenario"]["observations"]
            .as_array()
            .is_some_and(|rows| rows.len() == 80)
    );
    assert!(
        report_json["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["phase"] != "scenario_actions")
    );
    assert_eq!(report_json["summary"]["scenario_checks_passed"], 3);
    assert_eq!(report_json["summary"]["scenario_checks_total"], 3);
    assert!(
        report_json["run"]["scenario"]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|check| check["passed"] == true)
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn failed_scenario_publishes_its_checks_and_exits_unsuccessfully() {
    let directory = report_directory("failing");
    let report = directory.join("report.json");
    // A short normal-turn budget must publish unmet milestones and fail,
    // independent of incidental civilization selection or seed-specific AI wants.
    let output = headless()
        .args([
            "--scenario",
            "settlement-ferry",
            "--seed",
            "18",
            "--turns",
            "1",
            "--report",
        ])
        .arg(&report)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("scenario checks failed"));
    let report = read_report(&report);
    assert_eq!(report["run"]["status"], "failed");
    assert_eq!(report["run"]["stop_reason"], "scenario_check");
    assert!(
        report["summary"]["scenario_checks_passed"]
            .as_u64()
            .unwrap()
            < 3
    );
    assert_eq!(report["summary"]["scenario_checks_total"], 3);
    assert_eq!(
        report["run"]["scenario"]["checks"][0]["name"],
        "ferry_queued"
    );
    assert_eq!(report["run"]["scenario"]["checks"][2]["passed"], false);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn completed_scenario_publishes_only_required_checks_in_its_totals() {
    let directory = report_directory("completed-scenario");
    let path = directory.join("report.json");
    let output = headless()
        .args([
            "--scenario",
            "naval-ai-assault",
            "--turns",
            "30",
            "--report",
        ])
        .arg(&path)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_report(&path);
    assert_eq!(report["run"]["status"], "completed");
    assert_eq!(report["summary"]["scenario_checks_total"], 4);
    assert_eq!(report["summary"]["scenario_checks_passed"], 4);
    let turns = report["run"]["turns_simulated"].as_u64().unwrap();
    assert!(turns > 1);
    assert_eq!(
        report["run"]["scenario"]["observations"]
            .as_array()
            .unwrap()
            .len() as u64,
        turns,
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn shortened_scenario_publishes_unmet_milestones_and_fails() {
    let directory = report_directory("shortened-scenario");
    let path = directory.join("report.json");
    let output = headless()
        .args(["--scenario", "naval-ai-assault", "--turns", "1", "--report"])
        .arg(&path)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("naval_assault_captured_target"));
    let report = read_report(&path);
    assert_eq!(report["run"]["status"], "failed");
    assert_eq!(report["run"]["stop_reason"], "scenario_check");
    assert_eq!(
        report["run"]["scenario"]["observations"][0]["completed_turns"],
        1
    );
    assert_eq!(report["summary"]["scenario_checks_total"], 4);
    assert!(
        report["run"]["scenario"]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|check| {
                check["name"] == "naval_assault_captured_target" && check["passed"] == false
            })
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn lifecycle_snapshots_survive_disabled_event_output() {
    let directory = report_directory("lifecycle");
    let report = directory.join("report.json");
    let output = headless()
        .args([
            "--scenario",
            "lifecycle-history",
            "--turns",
            "1",
            "--analytics",
            "none",
            "--trace-domains",
            "none",
            "--snapshot-providers",
            "lifecycle,units",
            "--report",
        ])
        .arg(&report)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_report(&report);
    assert_eq!(report["version"], 10);
    assert_eq!(report["summary"]["lifecycle"]["history_available"], true);
    assert_eq!(report["summary"]["lifecycle"]["complete_since_start"], true);
    let snapshots = directory.join(report["evidence"]["snapshots"]["path"].as_str().unwrap());
    let snapshots = std::fs::read_to_string(snapshots).unwrap();
    let snapshots: Vec<serde_json::Value> = snapshots
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        snapshots[0]["lifecycle"]["changes"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        snapshots
            .iter()
            .any(|s| !s["lifecycle"]["changes"].as_array().unwrap().is_empty())
    );
    assert!(
        snapshots[0]["units"]
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u.get("home_city").is_some())
    );
    let events = directory.join(report["evidence"]["events"]["path"].as_str().unwrap());
    assert!(std::fs::read(events).unwrap().is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}

#[cfg(feature = "minimap-png")]
#[test]
fn minimap_exports_only_one_final_image_without_map_history() {
    let directory = report_directory("minimap with spaces");
    let report = directory.join("review #1.json");
    headless()
        .args([
            "--turns",
            "2",
            "--analytics",
            "none",
            "--trace-domains",
            "none",
            "--snapshot-providers",
            "minimap",
            "--report",
        ])
        .arg(&report)
        .assert()
        .success();
    let output = read_report(&report);
    let evidence = &output["evidence"]["minimap"];
    assert!(evidence.get("frames").is_none());
    assert!(evidence.get("viewer").is_none());
    assert_eq!(evidence["turn"], output["run"]["final_turn"]);
    let image_path = directory.join(evidence["path"].as_str().unwrap());
    let image = image::open(&image_path).unwrap();
    let snapshots = std::fs::read_to_string(
        directory.join(output["evidence"]["snapshots"]["path"].as_str().unwrap()),
    )
    .unwrap();
    let snapshots: Vec<serde_json::Value> = snapshots
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(snapshots.len(), 2);
    assert!(snapshots.iter().all(|s| s.get("minimap").is_none()));
    let width = evidence["width"].as_u64().unwrap();
    let height = evidence["height"].as_u64().unwrap();
    assert_eq!(
        image.width() as u64 * height,
        image.height() as u64 * width * 2
    );
    assert!(!directory.join("review #1.json.minimaps").exists());
    assert!(!directory.join("review #1.json.minimap.html").exists());
    assert_eq!(
        std::fs::read_dir(image_path.parent().unwrap())
            .unwrap()
            .filter(|f| f
                .as_ref()
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "png"))
            .count(),
        1
    );
    let disabled = directory.join("disabled.json");
    headless()
        .args([
            "--turns",
            "1",
            "--analytics",
            "none",
            "--trace-domains",
            "none",
            "--snapshot-providers",
            "none",
            "--report",
        ])
        .arg(&disabled)
        .assert()
        .success();
    let output = read_report(&disabled);
    assert!(output["evidence"]["minimap"].is_null());
    assert!(!directory.join("disabled.json.minimaps").exists());
    let snapshots = directory.join(output["evidence"]["snapshots"]["path"].as_str().unwrap());
    assert!(!snapshots.with_file_name("minimap.png").exists());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn retired_generators_are_rejected() {
    for name in ["fractal", "opensimplex"] {
        let output = headless()
            .args(["--turns", "1", "--map-generator", name])
            .assert()
            .failure();
        let err = String::from_utf8_lossy(&output.get_output().stderr);
        assert!(err.contains("expected genesis or civ3"), "{err}");
    }
}

#[test]
fn world_options_validate_against_the_generator_and_report_the_effective_inputs() {
    let directory = report_directory("world");
    let mut streams = Vec::new();
    for (generator, ocean, climate, age, landform, temperature) in [
        ("genesis", "60", "arid", "3", "archipelago", "cool"),
        ("genesis", "80", "wet", "5", "pangaea", "warm"),
        ("civ3", "70", "normal", "4", "continents", "temperate"),
    ] {
        let report = directory.join(format!("{generator}-{ocean}.json"));
        let run = headless()
            .args([
                "--seed",
                "42",
                "--turns",
                "3",
                "--map-generator",
                generator,
                "--ocean-coverage",
                ocean,
                "--climate",
                climate,
                "--world-age",
                age,
                "--landform",
                landform,
                "--temperature",
                temperature,
                "--report",
            ])
            .arg(&report)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let report = read_report(&report);
        assert_eq!(report["version"], 10);
        let config = &report["run"]["configuration"];
        assert_eq!(config["map_generator"], generator);
        assert_eq!(
            config["world_settings"]["ocean_coverage"],
            ocean.parse::<i32>().unwrap()
        );
        assert_eq!(config["world_settings"]["climate"], climate);
        assert_eq!(
            config["world_settings"]["world_age_billions"],
            age.parse::<i32>().unwrap()
        );
        assert_eq!(config["world_settings"]["landform"], landform);
        assert_eq!(config["world_settings"]["temperature"], temperature);
        let file = report["evidence"]["snapshots"]["path"].as_str().unwrap();
        streams.push(std::fs::read(directory.join(file)).unwrap());
    }
    assert_ne!(streams[0], streams[1]);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn research_snapshots_have_compact_ids_and_survive_disabled_events() {
    let directory = report_directory("research");
    let report = directory.join("research.json");
    headless()
        .args([
            "--scenario",
            "research-history",
            "--turns",
            "1",
            "--analytics",
            "none",
            "--trace-domains",
            "none",
            "--snapshot-providers",
            "research",
            "--report",
        ])
        .arg(&report)
        .assert()
        .success();
    let output = read_report(&report);
    assert_eq!(output["summary"]["scenario_checks_passed"], 3);
    assert!(
        output["technology_catalog"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["id"].is_number() && t["name"].is_string())
    );
    assert_eq!(output["summary"]["research"]["complete_since_start"], true);
    let stream = std::fs::read_to_string(
        directory.join(output["evidence"]["snapshots"]["path"].as_str().unwrap()),
    )
    .unwrap();
    let snapshots: Vec<serde_json::Value> = stream
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert!(
        snapshots[0]["research"]["changes"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        snapshots
            .iter()
            .any(|s| !s["research"]["changes"].as_array().unwrap().is_empty())
    );
    for s in snapshots {
        assert!(s.get("technology_catalog").is_none());
        for p in s["research"]["civilizations"].as_array().unwrap() {
            assert!(
                p["known_technology_ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|id| id.is_number())
            );
        }
    }
    assert!(
        std::fs::read(directory.join(output["evidence"]["events"]["path"].as_str().unwrap()))
            .unwrap()
            .is_empty()
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn rejects_external_engine_selection() {
    let output = headless().args(["--engine", "external"]).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown option --engine"));
}

#[test]
fn political_analytics_require_providers_and_publish_metrics_without_event_output() {
    let directory = report_directory("politics");
    let report = directory.join("report.json");
    headless()
        .args([
            "--turns",
            "1",
            "--analytics",
            "government,diplomacy",
            "--snapshot-providers",
            "none",
            "--trace-domains",
            "none",
            "--report",
        ])
        .arg(&report)
        .assert()
        .success();
    let summary = read_report(&report);
    let providers = summary["coverage"]["effective_snapshot_providers"]
        .as_array()
        .unwrap();
    assert!(providers.contains(&serde_json::json!("governments")));
    assert!(providers.contains(&serde_json::json!("diplomacy")));
    assert!(summary["analytics"]["metrics"]["government.decisions"].is_number());
    assert_eq!(
        summary["analytics"]["metrics"]["diplomacy.event_counts_complete"],
        true
    );
    let snapshots = std::fs::read_to_string(
        directory.join(summary["evidence"]["snapshots"]["path"].as_str().unwrap()),
    )
    .unwrap();
    let initial: serde_json::Value =
        serde_json::from_str(snapshots.lines().next().unwrap()).unwrap();
    assert!(initial["governments"].is_array());
    assert!(initial["diplomacy"].is_array());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn compact_events_preserve_analytics_and_snapshots_with_full_audit_opt_in() {
    let directory = report_directory("event-detail");
    let mut reports = Vec::new();
    for detail in ["lean", "verbose"] {
        let path = directory.join(format!("{detail}.json"));
        headless()
            .args([
                "--seed",
                "42",
                "--turns",
                "10",
                "--analytics",
                "government,diplomacy",
                "--snapshot-providers",
                "cities,civilizations,units,lifecycle,research,governments,diplomacy",
                "--report-detail",
                detail,
                "--report",
            ])
            .arg(&path)
            .assert()
            .success();
        reports.push(read_report(&path));
    }
    let compact = &reports[0];
    let full = &reports[1];
    assert_eq!(
        compact["analytics"]["metrics"],
        full["analytics"]["metrics"]
    );
    assert_eq!(compact["findings"], full["findings"]);
    let lean = std::fs::read_to_string(
        directory.join(compact["evidence"]["snapshots"]["path"].as_str().unwrap()),
    )
    .unwrap();
    let output = cargo_bin_cmd!("report_read")
        .arg(directory.join("verbose.json"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let verbose = String::from_utf8(output.stdout).unwrap();
    assert_eq!(lean.lines().next(), verbose.lines().next());
    assert_eq!(lean.lines().last(), verbose.lines().last());
    assert!(lean.lines().count() < verbose.lines().count());
    assert!(compact["evidence"]["changes"]["records"].as_u64().unwrap() > 0);
    assert_eq!(full["evidence"]["changes"]["records"], 0);
    assert!(
        compact["coverage"]["events_compacted_by_kind"]["economy.funding_decision"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        compact["evidence"]["events"]["bytes"].as_u64().unwrap()
            < full["evidence"]["events"]["bytes"].as_u64().unwrap()
    );
    assert_eq!(
        compact["analytics"]["metrics"]["government.ai_nations_observed"],
        4
    );
    assert_eq!(
        compact["analytics"]["metrics"]["government.nations"][0]["name"],
        "Romans"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn report_reader_expands_verbose_events_and_filters_full_snapshots() {
    let directory = report_directory("verbose-reader");
    let report = directory.join("report.json");
    // Allow the government advice to recur so the reader must expand shared values.
    headless()
        .args(["--turns", "30", "--report-detail", "verbose", "--report"])
        .arg(&report)
        .assert()
        .success();
    let summary = read_report(&report);
    assert_eq!(
        summary["evidence"]["snapshots"]["format"],
        "jsonl_snapshot_delta_v1"
    );
    assert!(
        summary["evidence"]["shared_values"]["records"]
            .as_u64()
            .unwrap()
            > 0
    );
    let output = cargo_bin_cmd!("report_read")
        .arg(&report)
        .args(["--stream", "events"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let events: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        events.len() as u64,
        summary["evidence"]["events"]["records"].as_u64().unwrap()
    );
    let decision = events
        .iter()
        .find(|event| event["kind"] == "government.decision")
        .unwrap();
    assert!(decision["payload"]["advice"]["candidates"].is_array());
    let output = cargo_bin_cmd!("report_read")
        .arg(&report)
        .args(["--turn", "5", "--phase", "turn_end"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 1);
    let snapshot: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(snapshot["turn"], 5);
    assert!(snapshot["cities"].is_array());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn replacing_a_report_keeps_the_previous_readers_evidence_intact() {
    let directory = report_directory("replacement");
    let report = directory.join("report.json");
    let previous = directory.join("previous.json");
    let run = |seed: &str, detail: &str| {
        headless()
            .args([
                "--seed",
                seed,
                "--turns",
                "1",
                "--report-detail",
                detail,
                "--report",
            ])
            .arg(&report)
            .assert()
            .success();
        read_report(&report)
    };
    let first = run("42", "verbose");
    std::fs::copy(&report, &previous).unwrap();
    let read = |stream: &str| {
        cargo_bin_cmd!("report_read")
            .arg(&previous)
            .args(["--stream", stream])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone()
    };
    let snapshots = read("snapshots");
    let events = read("events");
    assert!(!snapshots.is_empty());
    let second = run("7", "lean");
    for key in ["snapshots", "events", "shared_values", "changes", "minimap"] {
        if key == "minimap" && !cfg!(feature = "minimap-png") {
            continue;
        }
        for summary in [&first, &second] {
            let path = summary["evidence"][key]["path"].as_str().unwrap();
            assert!(Path::new(path).is_relative());
            assert!(directory.join(path).is_file());
        }
        assert_ne!(
            first["evidence"][key]["path"],
            second["evidence"][key]["path"]
        );
    }
    assert_eq!(read("snapshots"), snapshots);
    assert_eq!(read("events"), events);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn report_reader_handles_legacy_raw_streams_and_ignores_unpublished_tail() {
    let directory = report_directory("reader-checkpoint");
    let report = directory.join("report.json");
    let stream = directory.join("events.jsonl");
    let event = serde_json::json!({"turn":5,"phase":"ai_planning","sequence":1,"payload":{"score":105.95744323730469}});
    std::fs::write(&stream, format!("{event}\n{{incomplete unpublished record")).unwrap();
    std::fs::write(&report, serde_json::json!({"version":9,"evidence":{"events":{"format":"jsonl","path":"events.jsonl","records":1}}}).to_string()).unwrap();
    let output = cargo_bin_cmd!("report_read")
        .arg(&report)
        .args(["--stream", "events", "--sequence", "1"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(),
        event
    );
    std::fs::write(&stream, "").unwrap();
    cargo_bin_cmd!("report_read")
        .arg(&report)
        .args(["--stream", "events"])
        .assert()
        .failure();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn saves_and_reloads_campaign_checkpoint() {
    let directory = report_directory("save-campaign");
    let save_path = directory.join("checkpoint.save");
    let first_report = directory.join("part1.json");
    let second_report = directory.join("part2.json");
    headless()
        .args([
            "--seed",
            "42",
            "--turns",
            "2",
            "--analytics",
            "none",
            "--snapshot-providers",
            "none",
            "--trace-domains",
            "none",
            "--save-campaign",
        ])
        .arg(&save_path)
        .arg("--report")
        .arg(&first_report)
        .assert()
        .success();
    assert!(save_path.exists());
    headless()
        .args(["--load-campaign"])
        .arg(&save_path)
        .args([
            "--turns",
            "2",
            "--analytics",
            "none",
            "--snapshot-providers",
            "none",
            "--trace-domains",
            "none",
            "--report",
        ])
        .arg(&second_report)
        .assert()
        .success();
    let part2 = read_report(&second_report);
    assert_eq!(part2["run"]["turns_simulated"], 2);
    assert_eq!(
        part2["timeline"].as_array().unwrap().last().unwrap()["turn"],
        5
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn profile_modes_publish_selection_and_detail_coverage() {
    let directory = report_directory("profile-modes");
    for (mode, filters) in [
        ("false", vec![]),
        ("timing", vec![]),
        (
            "true",
            vec![
                "--profile-prefixes",
                "ai",
                "--profile-start-turn",
                "2",
                "--profile-end-turn",
                "2",
            ],
        ),
    ] {
        let path = directory.join(format!("{mode}.json"));
        headless()
            .args([
                "--seed",
                "42",
                "--turns",
                "3",
                "--profile-turns",
                mode,
                "--report",
                path.to_str().unwrap(),
            ])
            .args(filters)
            .assert()
            .success();
        let report = read_report(&path);
        let profiles = report["turn_profiles"].as_array().unwrap();
        assert_eq!(profiles.len(), if mode == "false" { 0 } else { 3 });
        assert_eq!(
            report["run"]["configuration"]["profile_mode"],
            match mode {
                "false" => "off",
                "timing" => "timing",
                _ => "full",
            }
        );
        for profile in profiles {
            let detailed = mode == "true" && profile["turn"] == 2;
            assert_eq!(profile["details_recorded"], detailed);
            assert!(!profile["phases"].as_array().unwrap().is_empty());
            let spans = profile["spans"].as_array().unwrap();
            let operations = profile["operations"].as_object().unwrap();
            if detailed {
                assert!(!spans.is_empty());
                assert!(spans.iter().all(|s| {
                    let n = s["name"].as_str().unwrap();
                    n == "ai" || n.starts_with("ai.")
                }));
                assert!(operations.keys().all(|n| n == "ai" || n.starts_with("ai.")));
            } else {
                assert!(spans.is_empty());
                assert!(operations.is_empty());
            }
        }
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn rejects_invalid_profile_filters() {
    for args in [
        vec!["--profile-turns", "bad"],
        vec!["--profile-turns", "timing", "--profile-start-turn", "2"],
        vec!["--profile-prefixes", "ai"],
        vec![
            "--profile-turns",
            "true",
            "--profile-start-turn",
            "3",
            "--profile-end-turn",
            "2",
        ],
        vec!["--profile-turns", "true", "--profile-end-turn", "-1"],
        vec![
            "--profile-turns",
            "true",
            "--profile-prefixes",
            "ai,,workers",
        ],
    ] {
        headless().args(args).assert().failure();
    }
}

#[test]
fn military_analyzer_publishes_metrics_and_tracks_leader_and_army_scenarios() {
    let list = headless().arg("--list-analyzers").output().unwrap();
    assert!(list.status.success());
    assert!(
        String::from_utf8_lossy(&list.stdout)
            .lines()
            .any(|line| line == "military")
    );

    let directory = report_directory("military-analyzer");
    for scenario in ["leader-army", "army-combat", "great-leader"] {
        let path = directory.join(format!("{scenario}.json"));
        headless()
            .args([
                "--scenario",
                scenario,
                "--turns",
                "1",
                "--analytics",
                "military",
                "--trace-domains",
                "military",
                "--report",
                path.to_str().unwrap(),
            ])
            .assert()
            .success();
        let report = read_report(&path);
        let totals = &report["analytics"]["metrics"]["military.totals"];
        let nations = report["analytics"]["metrics"]["military.nations"]
            .as_array()
            .unwrap();
        match scenario {
            "leader-army" => {
                assert_eq!(totals["armies_formed"], 3, "{totals}");
            }
            "army-combat" => {
                assert!(
                    totals["army_combats"].as_u64().unwrap_or(0) >= 1,
                    "{totals}"
                );
                let civ0 = nations.iter().find(|n| n["id"] == 0).unwrap();
                assert_eq!(
                    civ0["leaders_and_armies"]["army_members_loaded"], 4,
                    "{civ0}"
                );
                assert!(
                    civ0["leaders_and_armies"]["army_attacks"]
                        .as_u64()
                        .unwrap_or(0)
                        >= 1,
                    "{civ0}"
                );
            }
            "great-leader" => {
                let civ1 = nations.iter().find(|n| n["id"] == 1).unwrap();
                // Version 2 of the scenario: a military Leader finishes a Temple
                // and a Scientific Leader finishes the Pyramids; the military
                // Leader is first sheltered because it cannot rush a Great Wonder.
                assert_eq!(
                    civ1["leaders_and_armies"]["leader_actions"]["rushed_building"], 2,
                    "{civ1}"
                );
                assert_eq!(
                    civ1["leaders_and_armies"]["leader_actions"]["sheltered"], 1,
                    "{civ1}"
                );
            }
            _ => unreachable!(),
        }
    }

    let lean_path = directory.join("lean.json");
    let verbose_path = directory.join("verbose.json");
    for (detail, path) in [("lean", &lean_path), ("verbose", &verbose_path)] {
        headless()
            .args([
                "--seed",
                "42",
                "--turns",
                "10",
                "--analytics",
                "military",
                "--trace-domains",
                "military",
                "--report-detail",
                detail,
                "--report",
                path.to_str().unwrap(),
            ])
            .assert()
            .success();
    }
    let lean = read_report(&lean_path);
    let verbose = read_report(&verbose_path);
    assert_eq!(
        lean["analytics"]["metrics"],
        verbose["analytics"]["metrics"]
    );
    assert_eq!(lean["findings"], verbose["findings"]);
    assert!(
        lean["analytics"]["metrics"]["military.nations"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
    std::fs::remove_dir_all(directory).unwrap();
}

/// Runs the binary with `args`, expects it to fail, and returns its stderr.
/// Nothing may be written, so a bad seat list cannot clobber an old report.
fn rejected(label: &str, args: &[&str]) -> String {
    let directory = report_directory(label);
    let report = directory.join("report.json");
    let output = headless()
        .args(args)
        .args(["--report", report.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!report.exists());
    std::fs::remove_dir_all(directory).unwrap();
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn unknown_seat_agent_fails_with_the_valid_names() {
    let stderr = rejected("unknown-agent", &["--seat-agent", "1=nobody"]);
    // The binary registers `civcraft-agents`.
    assert!(
        stderr.contains("unknown agent nobody for seat 1; available: scripted"),
        "{stderr}"
    );
}

#[test]
fn seat_agent_may_be_repeated_but_other_flags_may_not() {
    let repeated = rejected(
        "repeated-seats",
        &["--seat-agent", "1=nobody", "--seat-agent", "2=nobody"],
    );
    assert!(repeated.contains("unknown agent nobody"), "{repeated}");
    assert!(!repeated.contains("duplicate option"), "{repeated}");

    let other = rejected("repeated-turns", &["--turns", "1", "--turns", "2"]);
    assert!(other.contains("duplicate option --turns"), "{other}");
}

#[test]
fn a_seat_given_twice_fails() {
    let stderr = rejected(
        "seat-twice",
        &["--seat-agent", "1=nobody", "--seat-agent", "1=other"],
    );
    assert!(
        stderr.contains("--seat-agent names seat 1 twice"),
        "{stderr}"
    );
}

#[test]
fn profiles_belong_to_their_seats_and_resume_without_the_source_files() {
    let dir = report_directory("agent-profiles");
    let file = dir.join("test=profile.toml");
    let second = dir.join("second.toml");
    std::fs::write(&file, "version = 1\n[economy]\nscience_floor = 50").unwrap();
    std::fs::write(&second, "version = 1\n[campaign]\nsiege_imagining = false").unwrap();
    let report = dir.join("report.json");
    let save = dir.join("campaign.save");
    let run = |args: &[&str]| {
        headless()
            .args(args)
            .args(["--turns", "2", "--report", report.to_str().unwrap()])
            .assert()
            .success();
        read_report(&report)
    };
    let start = run(&[
        "--agent-profile",
        &format!("1={}", file.display()),
        "--seat-agent",
        "1=sonata",
        "--seat-agent",
        "2=sonata",
        "--agent-profile",
        &format!("2={}", second.display()),
        "--seat-agent",
        "3=sonata",
        "--save-campaign",
        save.to_str().unwrap(),
    ]);
    let profiles = &start["run"]["scenario"]["agent_profiles"];
    assert_eq!(profiles["1"]["derived"]["build_tax_cap"], 50);
    assert_eq!(
        profiles["1"]["settings"]["campaign"]["siege_imagining"],
        true
    );
    assert_eq!(profiles["2"]["settings"]["economy"]["science_floor"], 40);
    assert_eq!(
        profiles["2"]["settings"]["campaign"]["siege_imagining"],
        false
    );
    assert_eq!(profiles["3"]["settings"]["name"], "baseline");
    assert_eq!(profiles["1"]["budgets"], profiles["3"]["budgets"]);
    std::fs::remove_file(&file).unwrap();
    std::fs::remove_file(&second).unwrap();
    let loaded = run(&["--load-campaign", save.to_str().unwrap()]);
    assert_eq!(&loaded["run"]["scenario"]["agent_profiles"], profiles);
    let replaced = run(&[
        "--load-campaign",
        save.to_str().unwrap(),
        "--agent-profile",
        "1=data/agents/sonata/baseline.toml",
    ]);
    let changed = &replaced["run"]["scenario"]["agent_profiles"];
    assert_eq!(changed["1"], profiles["3"]);
    assert_eq!(changed["2"], profiles["2"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_scenario_can_supply_the_seat_for_a_profile() {
    let dir = report_directory("scenario-profile");
    let report = dir.join("report.json");
    let path = "data/agents/sonata/science-50.toml";
    headless()
        .args([
            "--scenario",
            "sonata-government",
            "--seed",
            "42",
            "--agent-profile",
            &format!("1={path}"),
            "--report",
            report.to_str().unwrap(),
        ])
        .assert()
        .success();
    let data = read_report(&report);
    let run = &data["run"];
    assert_eq!(run["configuration"]["agent_profile_files"]["1"], path);
    assert_eq!(run["scenario"]["agents"]["1"], "sonata");
    assert_eq!(
        run["scenario"]["agent_profiles"]["1"]["settings"]["name"],
        "science-50"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_agent_profiles_are_refused_before_reports_are_created() {
    let profile = "1=data/agents/sonata/baseline.toml";
    let dir = report_directory("oversize-profile");
    let file = dir.join("too-big.toml");
    std::fs::write(&file, format!("version=1\n#{}", "x".repeat(64 * 1024))).unwrap();
    let too_big = format!("1={}", file.display());
    for (agent, source, expected) in [
        ("0=sonata", profile, "requires an agent on seat 1"),
        ("1=scripted", profile, "does not support"),
        ("1=sonata", "1=absent-policy.toml", "cannot read profile"),
        ("1=sonata", "1=Cargo.toml", "unknown field"),
        ("1=sonata", too_big.as_str(), "exceeds 65536 bytes"),
    ] {
        let error = rejected(
            "bad-profile",
            &["--seat-agent", agent, "--agent-profile", source],
        );
        assert!(error.contains(expected), "{error}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Runs the binary with `args` and detailed agent profiling, and returns the
/// report and whether any agent imagined a game.
fn run_profiling_agents(directory: &Path, label: &str, args: &[&str]) -> (serde_json::Value, bool) {
    let report = directory.join(format!("{label}.json"));
    headless()
        .args(args)
        .args(["--profile-turns", "true", "--profile-prefixes", "agent"])
        .args(["--report", report.to_str().unwrap()])
        .assert()
        .success();
    let report = read_report(&report);
    let profiles = report["turn_profiles"].as_array().unwrap();
    assert!(!profiles.is_empty());
    let imagined = profiles
        .iter()
        .flat_map(|profile| profile["spans"].as_array().unwrap())
        .any(|span| span["name"] == "agent.imagine");
    (report, imagined)
}

#[test]
fn no_imagine_switches_imagining_off_and_the_report_says_so() {
    let directory = report_directory("no-imagine");
    let scenario = ["--scenario", "scripted-seat-survives", "--seed", "2"];
    let (report, imagined) = run_profiling_agents(&directory, "on", &scenario);
    assert!(imagined);
    let configuration = report["run"]["configuration"].as_object().unwrap();
    assert!(!configuration.contains_key("imagining"));

    let off = [&["--no-imagine"], &scenario[..]].concat();
    let (report, imagined) = run_profiling_agents(&directory, "off", &off);
    assert!(!imagined);
    assert_eq!(report["run"]["configuration"]["imagining"], false);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn no_imagine_holds_for_a_loaded_campaign() {
    let directory = report_directory("no-imagine-loaded");
    let save = directory.join("campaign.save");
    let save = save.to_str().unwrap();
    let (_, imagined) = run_profiling_agents(
        &directory,
        "start",
        &[
            "--seed",
            "42",
            "--turns",
            "2",
            "--seat-agent",
            "1=scripted",
            "--save-campaign",
            save,
        ],
    );
    assert!(!imagined, "the seat imagined before the save");

    let load = ["--load-campaign", save, "--turns", "100"];
    let (_, imagined) = run_profiling_agents(&directory, "on", &load);
    assert!(imagined);
    let off = [&load[..], &["--no-imagine"]].concat();
    let (report, imagined) = run_profiling_agents(&directory, "off", &off);
    assert!(!imagined);
    assert_eq!(report["run"]["configuration"]["imagining"], false);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn no_imagine_takes_no_value() {
    let stderr = rejected("no-imagine-value", &["--no-imagine", "yes"]);
    assert!(stderr.contains("unknown option yes"), "{stderr}");
    let stderr = rejected("no-imagine-twice", &["--no-imagine", "--no-imagine"]);
    assert!(stderr.contains("duplicate option --no-imagine"), "{stderr}");
}

#[test]
fn seats_analyzer_publishes_a_record_for_every_seat() {
    let list = headless().arg("--list-analyzers").output().unwrap();
    assert!(
        String::from_utf8_lossy(&list.stdout)
            .lines()
            .any(|line| line == "seats")
    );

    let directory = report_directory("seats-analyzer");
    let path = directory.join("report.json");
    headless()
        .args([
            "--seed",
            "42",
            "--turns",
            "3",
            "--seat-agent",
            "1=scripted",
            "--analytics",
            "seats",
            "--report",
            path.to_str().unwrap(),
        ])
        .assert()
        .success();
    let report = read_report(&path);
    let civilizations = report["analytics"]["metrics"]["seats.civilizations"]
        .as_array()
        .unwrap();
    let civilization_count = report["summary"]["civilizations"].as_array().unwrap().len();
    assert_eq!(civilizations.len(), civilization_count);
    for civ in civilizations {
        for field in [
            "forced_upkeep_losses",
            "longest_disorder_streak",
            "research_stalled_turns",
            "science",
            "growth_cities",
            "aged_cities",
            "cities_lost",
            "agent_traces",
            "score",
            "cities",
            "techs",
        ] {
            assert!(!civ[field].is_null(), "{field} missing from {civ}");
        }
        let science = &civ["science"];
        let observed = science["observed_turns"].as_u64().unwrap();
        let zero = science["zero_turns"].as_u64().unwrap();
        let longest = science["longest_zero_streak"].as_u64().unwrap();
        assert!(longest <= zero && zero <= observed && observed <= 3);
        assert_eq!(science["longest_zero_start"].is_null(), longest == 0);
        assert!(science["total"].is_number());
    }
    assert!(civilizations.iter().any(|c| {
        c["science"]["observed_turns"]
            .as_u64()
            .is_some_and(|n| n > 0)
    }));
    std::fs::remove_dir_all(directory).unwrap();
}
