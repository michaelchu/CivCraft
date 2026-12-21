//! Sonata in mixed games against the classic AI: it settles, researches and
//! keeps its own rules (every military unit assigned, no plan past expiry),
//! deterministically and across a save.

use civcraft_agents::{AGENTS, sonata};
use civcraft_sim::agent_api::{
    AgentEntry, AgentId, AgentMemory, AgentRegistry, Command, Prompt, SeatAgent, SeatTurn,
    SeatView, Tech,
};
use civcraft_sim::scenario::{Simulation, fixtures::WorldBuilder};
use std::fs;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Sonata's seat; every other civilization is classic.
const SEAT: usize = 1;

fn sonata_agent() -> &'static dyn SeatAgent {
    AGENTS.by_name("sonata").unwrap().agent
}

fn mixed_game(seed: u64, registry: AgentRegistry) -> Simulation {
    let mut game = Simulation::new(civcraft_mapgen::generate(seed));
    game.enable_all_civilizations_as_ai();
    game.attach_agents(registry).unwrap();
    assert!(game.set_agent_seat(SEAT, AgentId(2)));
    game
}

fn run(game: &mut Simulation, turns: u32) {
    for _ in 0..turns {
        game.simulate_turn();
    }
}

fn saved_bytes(game: &Simulation, label: &str) -> Vec<u8> {
    let path = std::env::temp_dir().join(format!(
        "civcraft-sonata-{label}-{}.save",
        std::process::id()
    ));
    game.save_campaign(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    fs::remove_file(path).unwrap();
    bytes
}

static FAULTS: AtomicUsize = AtomicUsize::new(0);
static TURNS: AtomicU32 = AtomicU32::new(0);
static COMMANDS: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU32 = AtomicU32::new(0);

/// Sonata, with its faults and command counts checked after every turn.
struct Checked;

impl SeatAgent for Checked {
    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        sonata_agent().take_turn(turn);
        let memory = turn.memory().clone();
        let faults = sonata::faults(&turn.view(), &memory);
        assert!(faults.is_empty(), "turn {}: {faults:?}", turn.view().turn());
        FAULTS.fetch_add(faults.len(), Ordering::Relaxed);
        let stats = sonata::turn_stats(&memory).expect("Sonata's memory decodes");
        TURNS.fetch_add(1, Ordering::Relaxed);
        COMMANDS.fetch_add(stats.commands, Ordering::Relaxed);
        REFUSED.fetch_add(stats.refused, Ordering::Relaxed);
    }

    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command {
        sonata_agent().answer(view, memory, prompt)
    }
}

static CHECKED: [AgentEntry; 1] = [AgentEntry {
    id: AgentId(2),
    name: "sonata",
    agent: &Checked,
}];

#[test]
fn sonata_settles_researches_and_keeps_every_unit_assigned() {
    let mut game = mixed_game(42, AgentRegistry::new(&CHECKED));
    run(&mut game, 60);
    assert_eq!(game.seat_agent_name(SEAT), Some("sonata"));
    let cities = game.cities_owned_by(SEAT).count();
    assert!(cities >= 3, "the Sonata seat holds {cities} cities");
    let techs = Tech::all()
        .filter(|&tech| game.has_tech(SEAT, tech))
        .count();
    assert!(techs >= 5, "the Sonata seat knows {techs} advances");
    assert_eq!(FAULTS.load(Ordering::Relaxed), 0);
    assert!(TURNS.load(Ordering::Relaxed) >= 55);
    let (commands, refused) = (
        COMMANDS.load(Ordering::Relaxed),
        REFUSED.load(Ordering::Relaxed),
    );
    eprintln!(
        "Sonata: {cities} cities, {techs} advances, {refused} of {commands} commands refused"
    );
    assert!(
        refused * 10 <= commands,
        "{refused} of {commands} commands refused"
    );
}

/// A Scientific Leader is born in the capital; Sonata spends him there on an
/// Age of Science, and keeps the next one while it runs.
#[test]
fn sonata_starts_an_age_of_science_with_its_scientific_leader() {
    let mut game = mixed_game(42, AGENTS);
    run(&mut game, 3);
    let capital = game.cities_owned_by(SEAT).next().expect("a capital");
    let place = (capital.x, capital.y);
    let leaders = [(); 2].map(|()| WorldBuilder::new(&mut game).scientific_leader(SEAT, place));
    run(&mut game, 1);
    let left = leaders.map(|id| game.unit_by_id(id).is_some());
    assert_eq!(left.iter().filter(|&&left| left).count(), 1);
}

#[test]
fn two_sonata_runs_with_the_same_seed_match() {
    let [first, second] = ["first", "second"].map(|label| {
        let mut game = mixed_game(42, AGENTS);
        run(&mut game, 40);
        saved_bytes(&game, label)
    });
    assert!(first == second, "the two runs saved different games");
}

#[test]
fn a_sonata_game_saves_loads_and_continues_identically() {
    check_resume(
        "science",
        include_str!("../../../data/agents/sonata/science-50.toml"),
    );
}

#[test]
fn combined_planning_policy_resumes_without_the_source_toml() {
    check_resume(
        "planning",
        include_str!("../../../data/agents/sonata/planning.toml"),
    );
}

fn check_resume(label: &str, source: &str) {
    let mut game = mixed_game(7, AGENTS);
    let profile = game.configure_agent_profile(SEAT, Some(source)).unwrap();
    run(&mut game, 25);
    let path = std::env::temp_dir().join(format!(
        "civcraft-sonata-mixed-{label}-{}.save",
        std::process::id()
    ));
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, AGENTS).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.seat_agent_name(SEAT), Some("sonata"));
    assert_eq!(loaded.configure_agent_profile(SEAT, None).unwrap(), profile);
    run(&mut game, 25);
    run(&mut loaded, 25);
    assert!(
        saved_bytes(&game, &format!("original-{label}"))
            == saved_bytes(&loaded, &format!("loaded-{label}")),
        "the loaded game diverged"
    );
}

/// The Tiny preset matches the generated headless game. Losing the Classic
/// worker task markers changed paths on the first resumed turn, then production in
/// another city, before any difference was visible in Sonata's score.
#[test]
fn mixed_seats_resume_with_worker_tasks_and_orders_intact() {
    let map = civcraft_mapgen::generate_for_map_size(10, civcraft_mapgen::MapSize::Tiny);
    let mut direct = Simulation::new(map);
    direct.enable_all_civilizations_as_ai();
    direct.attach_agents(AGENTS).unwrap();
    assert!(direct.set_agent_seat(SEAT, AgentId(2)));
    run(&mut direct, 120);
    let path = std::env::temp_dir().join(format!(
        "civcraft-mixed-workers-{}.save",
        std::process::id()
    ));
    direct.save_campaign(&path).unwrap();
    let mut resumed = Simulation::load_campaign_with_agents(&path, AGENTS).unwrap();
    fs::remove_file(path).unwrap();
    for step in 0..=20 {
        if step > 0 {
            direct.simulate_turn();
            resumed.simulate_turn();
        }
        assert!(
            direct.encode_campaign().unwrap() == resumed.encode_campaign().unwrap(),
            "different campaign after {step} resumed turns"
        );
    }
}

/// Records every turn's Sonata stats and serialized memory bytes so we can
/// verify exact turn-by-turn decision and memory determinism across seeds.
#[test]
fn sonata_turn_traces_and_memory_are_deterministic_across_seeds() {
    use std::sync::Mutex;

    type TurnRecord = (u32, u32, u32, Vec<u8>);

    struct Recorder {
        log: Mutex<Vec<TurnRecord>>,
    }

    impl SeatAgent for Recorder {
        fn take_turn(&self, turn: &mut SeatTurn<'_>) {
            sonata_agent().take_turn(turn);
            let memory = turn.memory().clone();
            let faults = sonata::faults(&turn.view(), &memory);
            assert!(faults.is_empty(), "turn {}: {faults:?}", turn.view().turn());
            let stats = sonata::turn_stats(&memory).expect("Sonata's memory decodes");
            self.log.lock().unwrap().push((
                turn.view().turn(),
                stats.commands,
                stats.refused,
                memory,
            ));
        }

        fn answer(
            &self,
            view: &SeatView<'_>,
            memory: &mut AgentMemory,
            prompt: &Prompt,
        ) -> Command {
            sonata_agent().answer(view, memory, prompt)
        }
    }

    static REC_A: Recorder = Recorder {
        log: Mutex::new(Vec::new()),
    };
    static REC_B: Recorder = Recorder {
        log: Mutex::new(Vec::new()),
    };
    static REG_A: [AgentEntry; 1] = [AgentEntry {
        id: AgentId(2),
        name: "sonata",
        agent: &REC_A,
    }];
    static REG_B: [AgentEntry; 1] = [AgentEntry {
        id: AgentId(2),
        name: "sonata",
        agent: &REC_B,
    }];

    for seed in [7_u64, 42] {
        REC_A.log.lock().unwrap().clear();
        REC_B.log.lock().unwrap().clear();

        let mut a = mixed_game(seed, AgentRegistry::new(&REG_A));
        let mut b = mixed_game(seed, AgentRegistry::new(&REG_B));
        run(&mut a, 35);
        run(&mut b, 35);

        let log_a = REC_A.log.lock().unwrap().clone();
        let log_b = REC_B.log.lock().unwrap().clone();
        assert!(!log_a.is_empty());
        assert_eq!(
            log_a, log_b,
            "Sonata turn stats or memory diverged on seed {seed}"
        );
        assert_eq!(
            a.encode_campaign().unwrap(),
            b.encode_campaign().unwrap(),
            "encoded campaign diverged on seed {seed}"
        );
    }
}

/// An old Sonata and a Director can share a campaign. Their registrations,
/// strategic history and optional policy survive the same save without a
/// profile file or an external planning service.
#[test]
fn director_and_original_resume_together_without_a_policy_file() {
    let mut direct = mixed_game(50, AGENTS);
    let entry = AGENTS.by_name("sonata-director").unwrap();
    assert_eq!(entry.id, AgentId(3));
    assert!(direct.set_agent_seat(0, entry.id));
    let profile = direct
        .configure_agent_profile(
            0,
            Some(include_str!("../../../data/agents/sonata/wartime.toml")),
        )
        .unwrap();
    run(&mut direct, 24);
    let path = std::env::temp_dir().join(format!("civcraft-director-{}.save", std::process::id()));
    direct.save_campaign(&path).unwrap();
    let mut resumed = Simulation::load_campaign_with_agents(&path, AGENTS).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(resumed.seat_agent_name(0), Some("sonata-director"));
    assert_eq!(resumed.seat_agent_name(SEAT), Some("sonata"));
    assert_eq!(resumed.configure_agent_profile(0, None).unwrap(), profile);
    assert!(direct.cities_owned_by(0).count() > 0);
    for _ in 0..12 {
        direct.simulate_turn();
        resumed.simulate_turn();
        assert!(direct.encode_campaign().unwrap() == resumed.encode_campaign().unwrap());
    }
}
