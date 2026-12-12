//! The scripted agent against the classic AI, and its boundary.

use civcraft_agents::AGENTS;
use civcraft_sim::scenario::Simulation;
use std::{fs, path::Path};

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
    let mut game = mixed_game(42);
    run(&mut game, 100);
    let cities = game.cities_owned_by(SEAT).count();
    assert!(cities >= 3, "the scripted seat holds {cities} cities");
    assert_eq!(game.seat_agent_name(SEAT), Some("scripted"));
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
    let mut game = mixed_game(7);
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

/// The agent reaches the game only through `agent_api`; the crate boundary
/// enforces what may be used, and this keeps the model's name out of it.
#[test]
fn scripted_never_names_the_simulation() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut scanned = 0;
    for entry in fs::read_dir(source).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("Simulation"), "{}", path.display());
        for (at, _) in text.match_indices("civcraft_sim::") {
            let used = &text[at + "civcraft_sim::".len()..];
            assert!(used.starts_with("agent_api"), "{}", path.display());
        }
        scanned += 1;
    }
    assert!(scanned >= 2);
}
