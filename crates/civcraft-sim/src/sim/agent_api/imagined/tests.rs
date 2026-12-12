//! Imagined games: built only from what the seat knows, run without any AI,
//! bounded by one shared budget, and switchable off.

use super::*;
use crate::sim::agent_api::{AgentEntry, AgentMemory, AgentRegistry, Prompt, SeatAgent, SeatTurn};
use crate::sim::{AgentId, Production, UnitKind};
use std::cell::RefCell;

const SEAT: usize = 1;
const RIVAL: usize = 2;
const HIDDEN: usize = 3;
const HOME: (i32, i32) = (10, 24);

/// An unexplored grassland world: seat 1 an agent with a city, a warrior
/// and a worker; a rival warrior in its sight; the viewer's city far away.
fn fogged_world() -> Simulation {
    let mut sim = Simulation::flat_world(Terrain::Grassland);
    sim.observed_map = Default::default();
    sim.seat_views = Default::default();
    for tile in &mut sim.tiles {
        tile.known_by.fill(false);
        tile.owner = None;
        tile.border_city = None;
        tile.resource = None;
        tile.hut = false;
    }
    sim.players[SEAT].control = ControlMode::Agent(AgentId(1));
    sim.create_city(SEAT, HOME.0, HOME.1);
    sim.spawn_unit(SEAT, UnitKind::Warrior, HOME.0, HOME.1);
    sim.spawn_unit(SEAT, UnitKind::Worker, HOME.0, HOME.1);
    let near = sim.east_by(HOME, 2);
    sim.spawn_unit(RIVAL, UnitKind::Warrior, near.0, near.1);
    sim.create_city(crate::sim::HUMAN, 50, 40);
    sim.refresh_visibility();
    sim
}

/// A budget of `turns` imagined turns, outside any real turn.
fn budget(turns: u32) -> (Rc<Cell<u32>>, trace::ProfileHandle) {
    (
        Rc::new(Cell::new(turns)),
        trace::Collector::default().profiler(),
    )
}

/// The seat's agent view of `sim`, holding `budget`.
fn agent_view<'a>(
    sim: &'a Simulation,
    budget: &'a (Rc<Cell<u32>>, trace::ProfileHandle),
) -> SeatView<'a> {
    let planning = Planning {
        budget: &budget.0,
        profiler: &budget.1,
    };
    SeatView::planning(sim, SEAT, planning)
}

fn imagine(sim: &Simulation, turns: u32) -> ImaginedGame {
    agent_view(sim, &budget(turns))
        .imagine(&Assumptions::default())
        .expect("imagining is on and the budget unspent")
}

/// Everything the seat's view shows, tile by tile.
fn everything(view: &SeatView<'_>) -> String {
    let wrap = view.sim().map_wrap;
    let tiles: Vec<_> = (0..wrap.height())
        .flat_map(|y| (0..wrap.width()).map(move |x| (x, y)))
        .map(|(x, y)| view.tile(x, y))
        .collect();
    let jobs: Vec<_> = view
        .units()
        .iter()
        .map(|unit| view.worker_jobs(unit.id))
        .collect();
    format!(
        "{:?} {:?}",
        (
            view.turn(),
            view.treasury(),
            view.government(),
            view.researching(),
            view.research_choices(),
            view.available_governments(),
        ),
        (
            view.cities(),
            view.units(),
            view.seen_units(),
            view.known_cities(),
            view.pending(),
            jobs,
            tiles,
        ),
    )
}

#[test]
fn games_differing_only_in_hidden_state_imagine_identically() {
    let plain = fogged_world();
    let mut hidden = plain.clone();
    // A rival unit and city the seat has never seen, a rival's research and
    // treasury, the id counters and the dice.
    let far = (40, 10);
    hidden.spawn_unit(RIVAL, UnitKind::Settler, far.0, far.1);
    hidden.create_city(HIDDEN, 44, 30);
    hidden.players[RIVAL].gold += 5000;
    hidden.players[RIVAL].research += 300;
    hidden.players[RIVAL].known.push(Tech::BRONZE_WORKING);
    for _ in 0..7 {
        hidden.ids.next_unit_id();
        hidden.ids.next_city_id();
    }
    hidden.set_random_seed(99);
    hidden.refresh_visibility();
    assert_eq!(
        everything(&SeatView::new(&plain, SEAT)),
        everything(&SeatView::new(&hidden, SEAT)),
        "the seat sees no difference"
    );

    let mut first = imagine(&plain, 20);
    let mut second = imagine(&hidden, 20);
    assert_eq!(first.view().seen_units().len(), 1, "the rival is known");
    assert!(
        second
            .sim
            .units
            .iter()
            .all(|unit| unit.kind != UnitKind::Settler)
    );
    assert!(second.sim.cities.iter().all(|city| city.owner != HIDDEN));
    // The whole built game, not only what its view shows.
    let whole = |game: &ImaginedGame| game.sim.encode_campaign().unwrap();
    assert_eq!(whole(&first), whole(&second));
    assert_eq!(everything(&first.view()), everything(&second.view()));
    for turn in 0..20 {
        assert!(first.advance_turn() && second.advance_turn());
        assert_eq!(
            everything(&first.view()),
            everything(&second.view()),
            "imagined turn {turn}"
        );
    }
    assert_eq!(whole(&first), whole(&second));
}

#[test]
fn imagining_leaves_the_real_game_and_its_dice_unchanged() {
    let mut sim = fogged_world();
    sim.set_random_seed(7);
    let saved = sim.encode_campaign().unwrap();
    let dice = sim.random_snapshot();
    let mut game = imagine(&sim, 10);
    let warrior = game.view().units()[0].id;
    game.apply(Command::MoveByDirection(warrior, 2));
    let copy = game.clone();
    for _ in 0..5 {
        assert!(game.advance_turn());
    }
    drop(copy);
    assert_eq!(sim.random_snapshot(), dice);
    assert_eq!(sim.encode_campaign().unwrap(), saved);
}

/// During its turn the seat's memory is out of the game and its turn is
/// open; a copy taken then is the copy taken between turns.
#[test]
fn a_copy_taken_mid_turn_matches_one_taken_between_turns() {
    let mut between = fogged_world();
    between.players[SEAT].agent_memory = vec![1, 2, 3];
    let mut during = between.clone();
    during.players[SEAT].agent_memory.clear();
    during.agent_turn = Some(SEAT);
    let whole = |game: &ImaginedGame| game.sim.encode_campaign().unwrap();
    assert_eq!(whole(&imagine(&between, 1)), whole(&imagine(&during, 1)));
}

#[test]
fn copies_share_one_budget() {
    let sim = fogged_world();
    let mut game = imagine(&sim, IMAGINED_TURNS_PER_TURN);
    let mut copy = game.clone();
    for _ in 0..6 {
        assert!(game.advance_turn());
    }
    for _ in 0..4 {
        assert!(copy.advance_turn());
    }
    let turn = copy.view().turn();
    assert!(!copy.advance_turn(), "the budget is spent");
    assert!(!game.advance_turn());
    assert_eq!(
        copy.view().turn(),
        turn,
        "a refused advance changes nothing"
    );
    assert!(
        game.view().imagine(&Assumptions::default()).is_none(),
        "nor may a spent budget build another"
    );
}

#[test]
fn the_budget_is_per_seat_per_real_turn() {
    let mut sim = fogged_world();
    let budget = sim.open_imagining(SEAT);
    assert_eq!(budget.get(), IMAGINED_TURNS_PER_TURN);
    budget.set(3);
    sim.close_imagining(SEAT, &budget);
    assert_eq!(budget.get(), 0, "a closed budget can advance nothing more");
    assert_eq!(sim.open_imagining(SEAT).get(), 3, "the answers share it");
    assert_eq!(sim.open_imagining(RIVAL).get(), IMAGINED_TURNS_PER_TURN);
    sim.turn += 1;
    assert_eq!(sim.open_imagining(SEAT).get(), IMAGINED_TURNS_PER_TURN);
}

#[test]
fn apply_refuses_other_seats_but_apply_as_moves_them() {
    let sim = fogged_world();
    let mut game = imagine(&sim, 1);
    let theirs = game.view().seen_units()[0].clone();
    assert_eq!(theirs.owner, RIVAL);
    assert!(!game.apply(Command::MoveByDirection(theirs.id, 2)));
    assert!(!game.apply_as(RIVAL, Command::EndTurn));
    assert!(game.apply_as(RIVAL, Command::MoveByDirection(theirs.id, 2)));
    let moved = game.sim.unit_by_id(theirs.id).unwrap();
    assert_ne!((moved.x, moved.y), (theirs.x, theirs.y));
    let ours = game.view().units()[0].id;
    assert!(game.apply(Command::Fortify(ours)));
}

#[test]
fn imagining_on_turn_one_without_a_city_advances() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[SEAT].control = ControlMode::Agent(AgentId(1));
    sim.refresh_visibility();
    assert!(sim.cities.iter().all(|city| city.owner != SEAT));
    let mut game = imagine(&sim, 10);
    for _ in 0..10 {
        assert!(game.advance_turn());
    }
    assert_eq!(game.sim.game_over, None);
    assert_eq!(game.view().turn(), 11);
    assert!(!game.view().units().is_empty());
}

// What the imagining agent saw: (seat, real turn, imagined turns advanced),
// and how many answers it gave.
thread_local! {
    static LOG: RefCell<Vec<(usize, u32, u32)>> = const { RefCell::new(Vec::new()) };
    static ANSWERS: RefCell<usize> = const { RefCell::new(0) };
}

/// Founds a city with every settler, then imagines and advances as far as
/// its budget allows. Its own moves never depend on what it imagined.
struct Imaginer;

impl SeatAgent for Imaginer {
    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        let settlers: Vec<UnitId> = turn
            .view()
            .units()
            .iter()
            .filter(|unit| unit.kind == UnitKind::Settler)
            .map(|unit| unit.id)
            .collect();
        for settler in settlers {
            turn.apply(Command::FoundCity(settler));
        }
        let view = turn.view();
        let mut advanced = 0;
        if let Some(mut game) = view.imagine(&Assumptions::default()) {
            while game.advance_turn() {
                advanced += 1;
            }
        }
        LOG.with(|log| log.borrow_mut().push((view.seat(), view.turn(), advanced)));
    }

    fn answer(&self, view: &SeatView<'_>, _: &mut AgentMemory, prompt: &Prompt) -> Command {
        ANSWERS.with(|answers| *answers.borrow_mut() += 1);
        match prompt {
            Prompt::ChooseProduction { city } => {
                Command::Produce(*city, Production::Unit(UnitKind::Warrior))
            }
            Prompt::ChooseResearch => Command::Research(view.research_choices()[0]),
            _ => Command::EndTurn,
        }
    }
}

static IMAGINER: Imaginer = Imaginer;
static ENTRIES: [AgentEntry; 1] = [AgentEntry {
    id: AgentId(7),
    name: "imaginer",
    agent: &IMAGINER,
}];

/// The seeded campaign, every other seat classic, seat 1 the imaginer.
fn campaign() -> Simulation {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.enable_all_civilizations_as_ai();
    sim.attach_agents(AgentRegistry::new(&ENTRIES)).unwrap();
    assert!(sim.set_agent_seat(SEAT, AgentId(7)));
    sim
}

#[test]
fn advancing_never_calls_an_agent_or_the_classic_ai() {
    LOG.with(|log| log.borrow_mut().clear());
    let mut sim = campaign();
    for _ in 0..3 {
        sim.simulate_turn();
    }
    let answers = ANSWERS.with(|answers| *answers.borrow());
    let log = LOG.with(|log| log.borrow().clone());
    assert_eq!(
        log,
        vec![
            (SEAT, 2, IMAGINED_TURNS_PER_TURN),
            (SEAT, 3, IMAGINED_TURNS_PER_TURN),
            (SEAT, 4, IMAGINED_TURNS_PER_TURN),
        ],
        "one real take_turn per turn, each with its full budget"
    );

    // An imagined game of the same position, profiled: no agent is asked
    // and no classic AI span opens.
    let mut game = imagine(&sim, 10);
    game.sim.trace.enable_profiling();
    for _ in 0..10 {
        assert!(game.advance_turn());
    }
    assert_eq!(LOG.with(|log| log.borrow().len()), 3);
    assert_eq!(ANSWERS.with(|answers| *answers.borrow()), answers);
    let spans: Vec<String> = game
        .sim
        .trace
        .drain_profiles()
        .into_iter()
        .flat_map(|profile| profile.spans)
        .map(|span| span.name.into_owned())
        .collect();
    assert!(!spans.is_empty(), "the profile recorded spans");
    let classic: Vec<&String> = spans
        .iter()
        .filter(|name| name.starts_with("ai."))
        .collect();
    assert!(classic.is_empty(), "classic AI ran: {classic:?}");
}

#[test]
fn imagine_returns_none_when_switched_off() {
    let mut sim = fogged_world();
    assert!(sim.imagining(), "on by default");
    sim.set_imagining(false);
    let held = budget(IMAGINED_TURNS_PER_TURN);
    assert!(
        agent_view(&sim, &held)
            .imagine(&Assumptions::default())
            .is_none()
    );
    assert_eq!(held.0.get(), IMAGINED_TURNS_PER_TURN, "nothing spent");
    sim.set_imagining(true);
    assert!(
        agent_view(&sim, &held)
            .imagine(&Assumptions::default())
            .is_some()
    );
    // A view the game reads for itself never imagines.
    assert!(
        SeatView::new(&sim, SEAT)
            .imagine(&Assumptions::default())
            .is_none()
    );
}

#[test]
fn switching_imagining_off_changes_nothing_else_for_an_agent() {
    LOG.with(|log| log.borrow_mut().clear());
    let mut on = campaign();
    let mut off = campaign();
    off.set_imagining(false);
    for _ in 0..4 {
        on.simulate_turn();
        off.simulate_turn();
    }
    let log = LOG.with(|log| log.borrow().clone());
    let advanced = |imagined: bool| -> Vec<u32> {
        log.iter()
            .skip(usize::from(!imagined))
            .step_by(2)
            .map(|&(_, _, advanced)| advanced)
            .collect()
    };
    assert_eq!(advanced(true), vec![IMAGINED_TURNS_PER_TURN; 4]);
    assert_eq!(advanced(false), vec![0; 4]);
    assert_eq!(
        on.encode_campaign().unwrap(),
        off.encode_campaign().unwrap()
    );
}

#[test]
fn the_switch_is_not_saved_and_can_be_set_after_a_load() {
    let mut sim = campaign();
    sim.set_imagining(false);
    let path = crate::sim::io::save::tests::temporary_save("imagining-switch");
    sim.save_campaign(&path).unwrap();
    let mut loaded =
        Simulation::load_campaign_with_agents(&path, AgentRegistry::new(&ENTRIES)).unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(loaded.imagining(), "a loaded game imagines");
    loaded.set_imagining(false);
    assert!(!loaded.imagining());
    let mut on = sim.clone();
    on.set_imagining(true);
    assert_eq!(
        sim.encode_campaign().unwrap(),
        on.encode_campaign().unwrap()
    );
}
