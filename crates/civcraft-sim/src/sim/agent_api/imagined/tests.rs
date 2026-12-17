//! Imagined games: built only from what the seat knows, run without any AI,
//! bounded by one shared budget, and switchable off.

use super::*;
use crate::sim::agent_api::{AgentEntry, AgentMemory, AgentRegistry, Prompt, SeatAgent, SeatTurn};
use crate::sim::{AgentId, Production, UnitKind};
use std::cell::RefCell;

const SEAT: usize = 1;
const RIVAL: usize = 2;
/// A nation the seat has never met.
const HIDDEN: usize = 3;
/// A nation the seat has met but sees nothing of now.
const MET: usize = 4;
const HOME: (i32, i32) = (10, 24);
/// A tile the seat remembers but does not see now.
const REMEMBERED: (i32, i32) = (30, 24);

/// An unexplored grassland world: seat 1 an agent with a city, a warrior
/// and a worker; a met rival's warrior in its sight; another met rival it
/// sees nothing of; one remembered tile out of sight; the viewer's city far
/// away.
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
    sim.create_city(MET, 56, 8);
    sim.set_scenario_diplomacy(SEAT, RIVAL, crate::sim::Pact::Peace, 1, [0, 0]);
    sim.set_scenario_diplomacy(SEAT, MET, crate::sim::Pact::Peace, 1, [0, 0]);
    sim.refresh_visibility();
    remember(&mut sim, REMEMBERED, None);
    sim
}

/// Gives the seat a remembered copy of the tile at `at`, with `resource`.
fn remember(sim: &mut Simulation, at: (i32, i32), resource: Option<crate::sim::Resource>) {
    let index = sim.map_wrap.index(at.0, at.1);
    assert!(!sim.seat_sees(SEAT, index));
    let mut tile = sim.tiles[index].clone();
    tile.resource = resource;
    tile.known_by.set(SEAT, true);
    sim.tiles[index].known_by.set(SEAT, true);
    sim.observed_map.tiles.insert((SEAT, index), (1, tile));
}

/// A budget of `turns` imagined turns, outside any real turn.
fn budget(turns: u32) -> (Rc<Budget>, trace::ProfileHandle) {
    (
        Rc::new(Budget::with_turns(turns)),
        trace::Collector::default().profiler(),
    )
}

/// The seat's agent view of `sim`, holding `budget`.
fn agent_view<'a>(
    sim: &'a Simulation,
    budget: &'a (Rc<Budget>, trace::ProfileHandle),
) -> SeatView<'a> {
    let planning = Planning {
        budget: &budget.0,
        profiler: &budget.1,
    };
    SeatView::planning(sim, SEAT, planning)
}

fn imagine(sim: &Simulation, turns: u32) -> ImaginedGame {
    imagine_with(sim, turns, &Assumptions::default())
}

fn imagine_with(sim: &Simulation, turns: u32, assumptions: &Assumptions) -> ImaginedGame {
    agent_view(sim, &budget(turns))
        .imagine(assumptions)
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
    // A nation it never met: another civilization, name and advances.
    hidden.players[HIDDEN].civilization_id = hidden.players[6].civilization_id.clone();
    hidden.players[HIDDEN].name = "Somebody Else".to_owned();
    hidden.players[HIDDEN].known.push(Tech::MONARCHY);
    // A resource it cannot see yet, in sight and remembered.
    let in_sight = hidden.east_by(HOME, 1);
    let index = hidden.map_wrap.index(in_sight.0, in_sight.1);
    hidden.tiles[index].resource = Some(crate::sim::Resource::Coal);
    remember(&mut hidden, REMEMBERED, Some(crate::sim::Resource::Uranium));
    // What a rival keeps to itself in its relation with the seat, a pact
    // between two rivals, and who founded a faith where.
    let pair = crate::sim::diplomacy::DiplomacyState::relation_key(SEAT, RIVAL);
    hidden
        .diplomacy
        .relations
        .get_mut(&pair)
        .unwrap()
        .fill_private_for_test(1);
    hidden.set_scenario_diplomacy(RIVAL, MET, crate::sim::Pact::Peace, 1, [-1, -1]);
    let faith = crate::sim::religion::rules().faiths[0].id;
    let founded = |founder: usize, city: u32| crate::sim::religion::Religion {
        id: faith,
        name: "faith".to_owned(),
        emblem: 0,
        founder,
        holy_city: CityId::new(city),
    };
    hidden.add_deal(crate::sim::diplomacy::deals::Deal {
        parties: (RIVAL, MET),
        gold_per_turn: [3, 0],
        started: 1,
        ..Default::default()
    });
    hidden
        .diplomacy
        .vassalage
        .agreements
        .insert(RIVAL, vassal_of(MET));
    let mut plain = plain;
    plain.religion.religions.push(founded(RIVAL, 900));
    hidden.religion.religions.push(founded(MET, 901));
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
    let copy = game.copy().unwrap();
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
    let mut copy = game.copy().unwrap();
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
fn the_budget_is_per_seat_per_end_turn() {
    let mut sim = fogged_world();
    let budget = sim.open_imagining(SEAT);
    assert_eq!(budget.turns(), IMAGINED_TURNS_PER_TURN);
    for _ in 0..IMAGINED_TURNS_PER_TURN - 3 {
        assert!(budget.spend_turn());
    }
    assert!(budget.spend_game() && budget.spend_command());
    sim.close_imagining(SEAT, &budget);
    assert_eq!(
        budget.turns(),
        0,
        "a closed budget can advance nothing more"
    );
    let answers = sim.open_imagining(SEAT);
    assert_eq!(answers.turns(), 3, "the answers share it");
    assert_eq!(answers.games.get(), IMAGINED_GAMES_PER_TURN - 1);
    assert_eq!(answers.commands.get(), IMAGINED_COMMANDS_PER_TURN - 1);
    assert_eq!(sim.open_imagining(RIVAL).turns(), IMAGINED_TURNS_PER_TURN);
    sim.turn += 1;
    assert_eq!(
        sim.open_imagining(SEAT).turns(),
        3,
        "the clock alone renews nothing"
    );
    sim.end_turn();
    assert_eq!(sim.open_imagining(SEAT).turns(), IMAGINED_TURNS_PER_TURN);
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
    assert_eq!(held.0.turns(), IMAGINED_TURNS_PER_TURN, "nothing spent");
    assert_eq!(held.0.games.get(), IMAGINED_GAMES_PER_TURN, "nothing built");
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

/// No value of the agent's assumptions may break the real game.
#[test]
fn no_assumption_panics() {
    let sim = fogged_world();
    let mut odd = vec![Assumptions {
        unseen_terrain: Terrain::Grassland,
        seed: u64::MAX,
        advances_known_elsewhere: vec![Tech(usize::MAX), Tech::UNSET, Tech::FUTURE],
        wonders_built_elsewhere: vec![Building(9999), Building::GRANARY],
        religions_founded_elsewhere: vec![0, u32::MAX],
    }];
    for terrain in Terrain::ALL {
        odd.push(Assumptions {
            unseen_terrain: terrain,
            ..Assumptions::default()
        });
    }
    for assumptions in &odd {
        let mut game = imagine_with(&sim, 2, assumptions);
        assert!(
            game.advance_turn() && game.advance_turn(),
            "{assumptions:?}"
        );
        assert!(
            game.sim
                .global_advances
                .iter()
                .all(|&tech| tech.data().is_some()),
            "only catalog advances are taken as known"
        );
    }
}

/// A rival it has met but sees nothing of now is not taken for gone.
#[test]
fn a_met_rival_out_of_sight_stays_alive() {
    let sim = fogged_world();
    let mut game = imagine(&sim, 3);
    for _ in 0..3 {
        assert!(game.advance_turn());
    }
    assert!(game.sim.player_alive(MET));
    assert_eq!(game.sim.players[MET].destroyed, Some(false));
    assert_eq!(
        game.sim.contacted_pact(SEAT, MET),
        Some(crate::sim::Pact::Peace)
    );
    // One it never met is a nation it knows nothing of.
    let unmet = &game.sim.players[HIDDEN];
    assert_eq!(unmet.civilization_id, None);
    assert!(unmet.known.is_empty());
    assert_ne!(unmet.name, sim.players[HIDDEN].name);
}

/// New unit ids count on past every id the seat's units hold, home orders
/// included (they are drawn from the unit-id sequence).
#[test]
fn new_unit_ids_clear_known_home_orders() {
    let mut sim = fogged_world();
    let index = sim
        .units
        .iter()
        .position(|unit| unit.owner == SEAT)
        .unwrap();
    sim.units[index].home_order = 900;
    let mut game = imagine(&sim, 1);
    assert!(game.sim.ids.next_unit_id().get() > 900);
}

fn vassal_of(master: usize) -> crate::sim::diplomacy::vassalage::VassalAgreement {
    crate::sim::diplomacy::vassalage::VassalAgreement {
        master,
        kind: crate::sim::VassalKind::Voluntary,
        started: 1,
        starting_land: 0,
        independence_eligible: false,
    }
}

/// The seat's own standing deals and vassal links carry over; those between
/// others do not.
#[test]
fn its_own_deals_and_vassal_links_carry_over() {
    let mut sim = fogged_world();
    let ours = crate::sim::diplomacy::deals::Deal {
        parties: (SEAT, MET),
        gold_per_turn: [2, 0],
        started: 1,
        ..Default::default()
    };
    sim.add_deal(crate::sim::diplomacy::deals::Deal {
        parties: (RIVAL, MET),
        gold_per_turn: [5, 0],
        started: 1,
        ..Default::default()
    });
    let id = sim.add_deal(ours.clone());
    sim.diplomacy
        .vassalage
        .agreements
        .insert(MET, vassal_of(SEAT));
    sim.diplomacy
        .vassalage
        .agreements
        .insert(RIVAL, vassal_of(HIDDEN));
    let game = imagine(&sim, 1);
    let deals = &game.sim.diplomacy.deals.deals;
    assert_eq!(deals.len(), 1);
    assert_eq!(deals[0], crate::sim::diplomacy::deals::Deal { id, ..ours });
    assert_eq!(game.sim.diplomacy.vassal_master(MET), Some(SEAT));
    assert_eq!(game.sim.diplomacy.vassal_master(RIVAL), None);
}

/// Building and copying draw on one per-turn count of games, so an agent
/// that only builds still stops.
#[test]
fn building_and_copying_share_a_cap_on_games() {
    let sim = fogged_world();
    let held = budget(IMAGINED_TURNS_PER_TURN);
    let view = agent_view(&sim, &held);
    let first = view.imagine(&Assumptions::default()).unwrap();
    let copy = first.copy().unwrap();
    let mut built = 2;
    while let Some(_game) = view.imagine(&Assumptions::default()) {
        built += 1;
        assert!(built <= IMAGINED_GAMES_PER_TURN, "the loop must end");
    }
    assert_eq!(built, IMAGINED_GAMES_PER_TURN);
    assert!(first.copy().is_none() && copy.copy().is_none());
    assert!(copy.view().imagine(&Assumptions::default()).is_none());
}

/// Commands to imagined games are counted over all of them, refused ones
/// too, and refused once the count is spent.
#[test]
fn imagined_commands_share_a_cap() {
    let sim = fogged_world();
    let held = budget(IMAGINED_TURNS_PER_TURN);
    held.0.commands.set(3);
    let mut game = agent_view(&sim, &held)
        .imagine(&Assumptions::default())
        .unwrap();
    let mut copy = game.copy().unwrap();
    let units = game.view().units();
    let (warrior, worker) = (units[0].id, units[1].id);
    assert!(game.apply(Command::MoveByDirection(warrior, 2)));
    assert!(!copy.apply(Command::EndTurn), "refused, and counted");
    assert!(copy.apply(Command::MoveByDirection(warrior, 2)));
    let mut spare = game.copy().unwrap();
    assert!(!game.apply(Command::MoveByDirection(worker, 2)), "spent");
    // The same move with commands left is accepted.
    spare.budget.commands.set(1);
    assert!(spare.apply(Command::MoveByDirection(worker, 2)));
}

/// Once the turn's budget is closed, nothing kept from it builds, copies,
/// advances or takes a command.
#[test]
fn a_closed_budget_refuses_everything() {
    let mut sim = fogged_world();
    let budget = sim.open_imagining(SEAT);
    let profiler = trace::Collector::default().profiler();
    let mut game = {
        let planning = Planning {
            budget: &budget,
            profiler: &profiler,
        };
        SeatView::planning(&sim, SEAT, planning)
            .imagine(&Assumptions::default())
            .unwrap()
    };
    sim.close_imagining(SEAT, &budget);
    let warrior = game.view().units()[0].id;
    assert!(!game.apply(Command::MoveByDirection(warrior, 2)));
    assert!(!game.advance_turn());
    assert!(game.copy().is_none());
    assert!(game.view().imagine(&Assumptions::default()).is_none());
}

// What the answering imaginer could advance: (real turn, imagined turns) for
// each turn it took and each answer it gave.
thread_local! {
    static ANSWER_LOG: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
}

/// Advances one imagined game as far as the budget allows and logs it.
fn imagine_all(view: &SeatView<'_>) -> u32 {
    let mut advanced = 0;
    if let Some(mut game) = view.imagine(&Assumptions::default()) {
        while game.advance_turn() {
            advanced += 1;
        }
    }
    ANSWER_LOG.with(|log| log.borrow_mut().push((view.turn(), advanced)));
    advanced
}

/// Founds a city with every settler and imagines in its turn and in every
/// answer; what it builds depends on what it could imagine.
struct AnswerImaginer;

impl SeatAgent for AnswerImaginer {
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
        imagine_all(&turn.view());
    }

    fn answer(&self, view: &SeatView<'_>, _: &mut AgentMemory, prompt: &Prompt) -> Command {
        let advanced = imagine_all(view);
        match prompt {
            Prompt::ChooseProduction { city } => {
                let kind = if advanced > 0 {
                    UnitKind::Warrior
                } else {
                    UnitKind::Settler
                };
                Command::Produce(*city, Production::Unit(kind))
            }
            Prompt::ChooseResearch => Command::Research(view.research_choices()[0]),
            _ => Command::EndTurn,
        }
    }
}

static ANSWER_IMAGINER: AnswerImaginer = AnswerImaginer;
static ANSWER_ENTRIES: [AgentEntry; 1] = [AgentEntry {
    id: AgentId(8),
    name: "answer-imaginer",
    agent: &ANSWER_IMAGINER,
}];

/// The budget is spent per `end_turn` call and nothing of it outlives one,
/// so after a save between any two turns the loaded game's agent can
/// imagine exactly as much, in its turn and in every answer. (State a save
/// does not keep lets even a classic-only game drift after a load, so only
/// what the agent was given is compared.)
#[test]
fn an_agent_imagining_in_answers_plays_the_same_after_a_load() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.enable_all_civilizations_as_ai();
    sim.attach_agents(AgentRegistry::new(&ANSWER_ENTRIES))
        .unwrap();
    assert!(sim.set_agent_seat(SEAT, AgentId(8)));
    let path = crate::sim::io::save::tests::temporary_save("imagining-answers");
    let play = |sim: &mut Simulation| {
        ANSWER_LOG.with(|log| log.borrow_mut().clear());
        sim.simulate_turn();
        ANSWER_LOG.with(|log| log.borrow().clone())
    };
    let mut entries = 0;
    for turn in 0..16 {
        sim.save_campaign(&path).unwrap();
        let mut loaded =
            Simulation::load_campaign_with_agents(&path, AgentRegistry::new(&ANSWER_ENTRIES))
                .unwrap();
        let played = play(&mut sim);
        let replayed = play(&mut loaded);
        assert_eq!(played, replayed, "end_turn {turn}");
        entries += played.len();
    }
    let _ = std::fs::remove_file(&path);
    assert!(entries > 16, "it answered prompts as well as taking turns");
}

/// Review finding 4: the fogged world with the rival's warrior, a veteran
/// fortified, standing in a walled rival city in the seat's sight, and a
/// Temple and Granary there that no map shows.
fn walled_rival_in_sight(hidden: bool) -> (Simulation, UnitId, UnitId, CityId) {
    let mut sim = fogged_world();
    let near = sim.east_by(HOME, 2);
    let city = sim.create_city(RIVAL, near.0, near.1);
    let index = sim.city_index_by_id(city).unwrap();
    sim.cities[index].buildings.push(Building::CITY_WALLS);
    if hidden {
        sim.cities[index].buildings.push(Building::TEMPLE);
        sim.cities[index].buildings.push(Building::GRANARY);
    }
    let theirs = sim
        .units
        .iter()
        .find(|unit| unit.owner == RIVAL)
        .map(|unit| unit.id)
        .unwrap();
    let rival = sim.unit_index_by_id(theirs).unwrap();
    sim.units[rival].set_experience_rank(2);
    sim.units[rival].state = crate::sim::UnitState::Fortified;
    let ours = sim
        .units
        .iter()
        .find(|unit| unit.owner == SEAT && unit.kind == UnitKind::Warrior)
        .map(|unit| unit.id)
        .unwrap();
    sim.refresh_visibility();
    (sim, ours, theirs, city)
}

#[test]
fn a_visible_walled_city_keeps_its_walls_when_imagined() {
    let (sim, _, _, city) = walled_rival_in_sight(false);
    let seen = SeatView::new(&sim, SEAT)
        .known_cities()
        .into_iter()
        .find(|known| known.id == city)
        .unwrap();
    assert!(seen.in_sight && seen.walls);
    let mut game = imagine(&sim, 3);
    let imagined = |game: &ImaginedGame| {
        game.view()
            .known_cities()
            .into_iter()
            .find(|known| known.id == city)
            .unwrap()
    };
    assert!(imagined(&game).walls, "walls right after imagining");
    // The Palace a first city gets shows on the map too.
    let real = sim.city_by_id(city).unwrap();
    let copy = game.sim.city_by_id(city).unwrap();
    assert_eq!(
        real.has_building(Building::PALACE),
        copy.has_building(Building::PALACE)
    );
    for _ in 0..3 {
        assert!(game.advance_turn());
    }
    assert!(imagined(&game).walls, "the walls stand while it plays on");
}

#[test]
fn combat_forecasts_match_in_the_imagined_game_before_any_move() {
    let (sim, ours, theirs, _) = walled_rival_in_sight(true);
    let real = SeatView::new(&sim, SEAT);
    let attack = real.combat_odds(ours, theirs).expect("both known");
    let defend = real.combat_odds(theirs, ours).expect("both known");
    let game = imagine(&sim, 1);
    let view = game.view();
    assert_eq!(view.combat_odds(ours, theirs), Some(attack));
    assert_eq!(view.combat_odds(theirs, ours), Some(defend));
    // The rank and fortification were carried over, not taken as new.
    let copy = game.sim.unit_by_id(theirs).unwrap();
    assert_eq!(copy.veteran, sim.unit_by_id(theirs).unwrap().veteran);
    assert_eq!(copy.state, crate::sim::UnitState::Fortified);
}

#[test]
fn buildings_no_map_shows_stay_hidden_from_the_imagined_game() {
    let (plain, ..) = walled_rival_in_sight(false);
    let (hidden, _, _, city) = walled_rival_in_sight(true);
    let whole = |game: &ImaginedGame| game.sim.encode_campaign().unwrap();
    let (first, second) = (imagine(&plain, 1), imagine(&hidden, 1));
    assert_eq!(whole(&first), whole(&second));
    let copy = second.sim.city_by_id(city).unwrap();
    assert!(!copy.has_building(Building::TEMPLE) && !copy.has_building(Building::GRANARY));
}

#[test]
fn a_remembered_city_keeps_the_walls_last_seen() {
    // Seen without walls, then walled out of sight: the imagined city has
    // none. Seen walled, then out of sight: it keeps them.
    for walled_when_seen in [false, true] {
        let mut sim = fogged_world();
        let far = sim.east_by(HOME, 8);
        let city = sim.create_city(RIVAL, far.0, far.1);
        let index = sim.city_index_by_id(city).unwrap();
        if walled_when_seen {
            sim.cities[index].buildings.push(Building::CITY_WALLS);
        }
        // A scout of the seat's sees it, and leaves.
        let scout = sim.spawn_unit(SEAT, UnitKind::Scout, far.0 - 1, far.1);
        sim.refresh_visibility();
        let scout = sim.unit_index_by_id(scout).unwrap();
        sim.units.remove(scout);
        sim.refresh_visibility();
        if !walled_when_seen {
            sim.cities[index].buildings.push(Building::CITY_WALLS);
        }
        let seen = SeatView::new(&sim, SEAT)
            .known_cities()
            .into_iter()
            .find(|known| known.id == city)
            .expect("remembered");
        assert!(!seen.in_sight);
        assert_eq!(seen.walls, walled_when_seen);
        let game = imagine(&sim, 1);
        let copy = game.sim.city_by_id(city).unwrap();
        assert_eq!(copy.has_building(Building::CITY_WALLS), walled_when_seen);
    }
}
