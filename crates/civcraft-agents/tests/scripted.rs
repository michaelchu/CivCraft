//! The scripted agent against the classic AI, and its boundary.

use civcraft_agents::AGENTS;
use civcraft_sim::agent_api::{
    AgentEntry, AgentId, AgentMemory, AgentRegistry, Assumptions, Command, IMAGINED_TURNS_PER_TURN,
    Prompt, SeatAgent, SeatTurn, SeatView,
};
use civcraft_sim::scenario::{
    Simulation,
    trace::{Collector, ProfileSelection},
};
use std::{collections::BTreeSet, fs, path::Path};

/// The scripted agent's seat; every other civilization is classic.
const SEAT: usize = 1;

fn mixed_game(seed: u64) -> Simulation {
    let mut game = Simulation::new(civcraft_mapgen::generate(seed));
    game.enable_all_civilizations_as_ai();
    game.attach_agents(AGENTS).unwrap();
    let id = AGENTS.by_name("scripted").unwrap().id;
    assert!(game.set_agent_seat(SEAT, id));
    game
}

fn run(game: &mut Simulation, turns: u32) {
    for _ in 0..turns {
        game.simulate_turn();
    }
}

fn saved_bytes(game: &Simulation, label: &str) -> Vec<u8> {
    let path = std::env::temp_dir().join(format!(
        "civcraft-scripted-{label}-{}.save",
        std::process::id()
    ));
    game.save_campaign(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    fs::remove_file(path).unwrap();
    bytes
}

#[test]
fn scripted_founds_cities_and_survives_to_turn_100() {
    for seed in [42, 7, 99] {
        let mut game = mixed_game(seed);
        // The most cities held at once: a war may take some before turn 100.
        let mut most = 0;
        for _ in 0..100 {
            run(&mut game, 1);
            most = most.max(game.cities_owned_by(SEAT).count());
        }
        assert!(
            most >= 3,
            "seed {seed}: the scripted seat held {most} cities at most"
        );
        assert!(game.cities_owned_by(SEAT).next().is_some());
        assert_eq!(game.seat_agent_name(SEAT), Some("scripted"));
    }
}

#[test]
fn two_runs_with_the_same_seed_match() {
    let [first, second] = ["first", "second"].map(|label| {
        let mut game = mixed_game(42);
        run(&mut game, 60);
        saved_bytes(&game, label)
    });
    assert!(first == second, "the two runs saved different games");
}

#[test]
fn a_mixed_game_saves_loads_and_continues_identically() {
    // Use a checkpoint without pending routes. Loading cancels goto orders.
    let mut game = mixed_game(42);
    run(&mut game, 30);
    let path = std::env::temp_dir().join(format!(
        "civcraft-scripted-mixed-{}.save",
        std::process::id()
    ));
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, AGENTS).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.seat_agent_name(SEAT), Some("scripted"));

    run(&mut game, 30);
    run(&mut loaded, 30);
    assert!(
        saved_bytes(&game, "original") == saved_bytes(&loaded, "loaded"),
        "the loaded game diverged"
    );
}

/// Records which turns build or play an imagined game.
fn profile_imagining(game: &mut Simulation) {
    game.set_trace(Collector::enabled(
        BTreeSet::from(["agent.trace".into()]),
        100,
    ));
    game.trace_mut().configure_profiling(ProfileSelection {
        timing_only: false,
        start_turn: None,
        end_turn: None,
        prefixes: vec!["agent.imagine".into()],
    });
}

/// Runs one turn and counts the calls that built or played an imagined game.
fn imagining_calls(game: &mut Simulation) -> u64 {
    game.simulate_turn();
    let profiles = game.trace_mut().drain_profiles();
    assert!(!profiles.is_empty(), "the turn was not profiled");
    profiles
        .iter()
        .flat_map(|profile| &profile.spans)
        .filter(|span| span.name == "agent.imagine")
        .map(|span| span.calls)
        .sum()
}

/// Runs one turn and says whether an agent imagined in it.
fn imagines_in_turn(game: &mut Simulation) -> bool {
    imagining_calls(game) > 0
}

fn imagining_turns(game: &mut Simulation, turns: u32) -> usize {
    (0..turns).filter(|_| imagines_in_turn(game)).count()
}

#[test]
fn scripted_imagines_in_one_turn_of_a_game() {
    for seed in [42, 7, 99, 33] {
        let mut game = mixed_game(seed);
        profile_imagining(&mut game);
        assert_eq!(imagining_turns(&mut game, 100), 1, "seed {seed}");
    }
}

#[test]
fn scripted_keeps_its_choice_across_a_load() {
    // The ordinary rule can pick the same site. Observe the saved plan
    // itself when the Settler follows it on each side of the checkpoint.
    let destination = |game: &mut Simulation| {
        game.trace_mut()
            .drain()
            .into_iter()
            .find(|event| event.payload["kind"] == "scripted.second_site")
            .expect("the Settler followed its chosen site")
            .payload["detail"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut game = mixed_game(42);
    profile_imagining(&mut game);
    assert!(
        (0..100).any(|_| imagines_in_turn(&mut game)),
        "the scripted seat never imagined"
    );
    assert_eq!(game.cities_owned_by(SEAT).count(), 1);
    let chosen = destination(&mut game);
    let path = std::env::temp_dir().join(format!(
        "civcraft-scripted-imagined-{}.save",
        std::process::id()
    ));
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, AGENTS).unwrap();
    fs::remove_file(path).unwrap();
    profile_imagining(&mut loaded);
    assert!(!imagines_in_turn(&mut loaded));
    assert_eq!(destination(&mut loaded), chosen);
    assert_eq!(imagining_turns(&mut loaded, 39), 0);
    run(&mut game, 40);
    // Compare the planned settlement directly after reload.
    let second_city = |game: &Simulation| {
        let mut cities: Vec<_> = game.cities_owned_by(SEAT).collect();
        cities.sort_by_key(|city| city.id);
        assert!(cities.len() >= 2);
        (cities[1].x, cities[1].y)
    };
    assert_eq!(second_city(&loaded), second_city(&game));
}

/// The scripted agent with all but one of each turn's imagined turns already
/// spent, so it can build a game to compare sites in but not play it out.
struct ShortOfTurns;

impl SeatAgent for ShortOfTurns {
    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        if let Some(mut game) = turn.view().imagine(&Assumptions::default()) {
            for _ in 1..IMAGINED_TURNS_PER_TURN {
                assert!(game.advance_turn());
            }
        }
        AGENTS.entries()[0].agent.take_turn(turn);
    }

    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command {
        AGENTS.entries()[0].agent.answer(view, memory, prompt)
    }
}

static SHORT_OF_TURNS: [AgentEntry; 1] = [AgentEntry {
    id: AgentId(1),
    name: "scripted",
    agent: &ShortOfTurns,
}];

#[test]
fn scripted_does_not_retry_a_comparison_that_gave_no_choice() {
    let mut game = Simulation::new(civcraft_mapgen::generate(2));
    game.enable_all_civilizations_as_ai();
    game.attach_agents(AgentRegistry::new(&SHORT_OF_TURNS))
        .unwrap();
    assert!(game.set_agent_seat(SEAT, AgentId(1)));
    profile_imagining(&mut game);
    // `ShortOfTurns` itself makes this many calls every turn.
    let own_calls = u64::from(IMAGINED_TURNS_PER_TURN);
    let comparisons = (0..100)
        .filter(|_| imagining_calls(&mut game) > own_calls)
        .count();
    assert_eq!(comparisons, 1);
    assert!(game.cities_owned_by(SEAT).count() >= 3);
}

#[test]
fn scripted_plays_on_with_imagining_off() {
    let mut game = mixed_game(2);
    game.set_imagining(false);
    profile_imagining(&mut game);
    assert_eq!(imagining_turns(&mut game, 100), 0);
    assert!(game.cities_owned_by(SEAT).count() >= 3);
}

/// Every Rust source file under `dir`, subdirectories included.
fn sources(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

/// Whether `text` declares a `static` item (a `'static` lifetime is fine).
fn declares_static(text: &str) -> bool {
    text.match_indices("static ").any(|(at, _)| {
        text[..at]
            .chars()
            .next_back()
            .is_none_or(|before| !(before == '\'' || before == '_' || before.is_alphanumeric()))
    })
}

/// The agent reaches the game only through `agent_api`; the crate boundary
/// enforces what may be used, and this keeps the model's name out of it. Nor
/// may an agent keep state outside its memory slot (see `SeatAgent`): no
/// statics, thread-locals, `OnceLock`s or mutexes.
#[test]
fn scripted_never_names_the_simulation() {
    let mut paths = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut paths,
    );
    for path in &paths {
        let text = fs::read_to_string(path).unwrap();
        assert!(!text.contains("Simulation"), "{}", path.display());
        for (at, _) in text.match_indices("civcraft_sim::") {
            let used = &text[at + "civcraft_sim::".len()..];
            assert!(used.starts_with("agent_api"), "{}", path.display());
        }
        assert!(!declares_static(&text), "a static in {}", path.display());
        for state in ["thread_local!", "OnceLock", "Mutex"] {
            assert!(!text.contains(state), "{state} in {}", path.display());
        }
    }
    assert!(paths.len() >= 2);
    assert!(declares_static("static X: u8 = 0;") && declares_static("pub static Y"));
    assert!(!declares_static(
        "&'static str and a_static and non_static "
    ));
}
