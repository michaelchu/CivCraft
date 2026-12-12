//! Seat agents through the whole runner, with a test registry: the binary
//! registers no agent yet.

use super::run_cli;
use civcraft_sim::agent_api::{
    AgentEntry, AgentId, AgentMemory, AgentRegistry, Command, Prompt, SeatAgent, SeatTurn, SeatView,
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

thread_local! {
    /// The seat of every turn the probe took on this thread.
    static TURNS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

struct Probe;

impl SeatAgent for Probe {
    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        TURNS.with_borrow_mut(|turns| turns.push(turn.view().seat()));
    }

    // Never the prompt's kind, so every decision takes its default.
    fn answer(&self, _: &SeatView<'_>, _: &mut AgentMemory, _: &Prompt) -> Command {
        Command::EndTurn
    }
}

static ENTRIES: [AgentEntry; 1] = [AgentEntry {
    id: AgentId(1),
    name: "probe",
    agent: &Probe,
}];
const AGENTS: AgentRegistry = AgentRegistry::new(&ENTRIES);

fn directory(label: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "civcraft-seat-agent-{label}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Runs `args`, writing the report to `report`; the seats the probe played.
fn run(args: &[&str], report: &Path) -> Result<Vec<usize>, String> {
    let args: Vec<String> = args
        .iter()
        .copied()
        .chain(["--report", report.to_str().unwrap()])
        .map(String::from)
        .collect();
    TURNS.take();
    run_cli(&args, AGENTS)?;
    Ok(TURNS.take())
}

fn scenario_of(report: &Path) -> serde_json::Value {
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    report["run"]["scenario"].clone()
}

#[test]
fn seat_agent_is_reported() {
    let directory = directory("reported");
    let report = directory.join("report.json");
    let seats = run(&["--turns", "2", "--seat-agent", "1=probe"], &report).unwrap();
    assert_eq!(seats, [1, 1]);
    assert_eq!(
        scenario_of(&report)["agents"],
        serde_json::json!({"1": "probe"})
    );

    // A classic run's report has no such key.
    assert!(run(&["--turns", "1"], &report).unwrap().is_empty());
    assert!(scenario_of(&report).get("agents").is_none());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn an_unknown_seat_or_name_lists_the_valid_ones() {
    let directory = directory("unknown");
    let report = directory.join("report.json");
    let seat = run(&["--seat-agent", "99=probe"], &report).unwrap_err();
    assert!(
        seat.starts_with("unknown seat 99 for agent probe; seats are 0-"),
        "{seat}"
    );
    let name = run(&["--seat-agent", "1=nobody"], &report).unwrap_err();
    assert_eq!(name, "unknown agent nobody for seat 1; available: probe");
    assert!(!report.exists());
    std::fs::remove_dir_all(directory).unwrap();
}

/// Scripted scenario actions finish by running every civilization as AI, which
/// leaves the run's agents in their seats.
#[test]
fn an_agent_keeps_its_seat_after_scenario_actions() {
    let directory = directory("actions");
    let report = directory.join("report.json");
    let args = [
        "--scenario",
        "lifecycle-history",
        "--turns",
        "2",
        "--seat-agent",
        "1=probe",
    ];
    assert_eq!(run(&args, &report).unwrap(), [1, 1]);
    assert_eq!(scenario_of(&report)["agents"]["1"], "probe");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_loaded_campaign_keeps_its_agent_seats() {
    let directory = directory("loaded");
    let report = directory.join("report.json");
    let save = directory.join("campaign.save");
    let save = save.to_str().unwrap();
    let first = [
        "--turns",
        "1",
        "--seat-agent",
        "1=probe",
        "--save-campaign",
        save,
    ];
    assert_eq!(run(&first, &report).unwrap(), [1]);
    let next = ["--turns", "2", "--load-campaign", save];
    assert_eq!(run(&next, &report).unwrap(), [1, 1]);
    assert_eq!(
        scenario_of(&report)["agents"],
        serde_json::json!({"1": "probe"})
    );
    std::fs::remove_dir_all(directory).unwrap();
}
