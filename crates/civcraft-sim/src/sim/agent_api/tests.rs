//! The agent interface end to end, with recording test agents.

use super::*;
use crate::sim::io::save::tests::temporary_save;
use crate::sim::{AgentId, Brain, ControlMode, HUMAN, Simulation, trace};
use std::cell::RefCell;
use std::collections::BTreeSet;

const SEAT: usize = 1;
const RIVAL: usize = 2;

/// What the test agents saw and did on this thread.
#[derive(Default)]
struct Log {
    /// (seat, turn) for every `take_turn`.
    turns: Vec<(usize, u32)>,
    /// (seat, prompt) for every `answer`.
    prompts: Vec<(usize, Prompt)>,
    /// The seat whose `take_turn` is running.
    in_turn: Option<usize>,
    /// A prompt reached a seat during its own turn.
    prompted_in_turn: bool,
    /// The seat's pending items at the start of each turn, then after each
    /// scripted command.
    pending: Vec<Vec<Pending>>,
    /// Whether each scripted command was accepted.
    applied: Vec<bool>,
    /// Commands the scripted agent sends on its next turn.
    script: Vec<Command>,
    /// The seat's diplomatic news at the start of each turn.
    news: Vec<Vec<DiplomaticNews>>,
}

thread_local! {
    static LOG: RefCell<Log> = RefCell::new(Log::default());
}

fn log<T>(f: impl FnOnce(&mut Log) -> T) -> T {
    LOG.with(|log| f(&mut log.borrow_mut()))
}

/// A test agent built from two functions; it records every call.
struct TestAgent {
    turn: fn(&mut SeatTurn<'_>),
    answer: fn(&SeatView<'_>, &mut AgentMemory, &Prompt) -> Command,
}

impl SeatAgent for TestAgent {
    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        let (seat, number, pending, news) = {
            let view = turn.view();
            (
                view.seat(),
                view.turn(),
                view.pending(),
                view.diplomatic_news().to_vec(),
            )
        };
        log(|log| {
            log.turns.push((seat, number));
            log.news.push(news);
            log.in_turn = Some(seat);
            log.pending.push(pending);
        });
        (self.turn)(turn);
        log(|log| log.in_turn = None);
    }

    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command {
        log(|log| {
            log.prompted_in_turn |= log.in_turn == Some(view.seat());
            log.prompts.push((view.seat(), prompt.clone()));
        });
        (self.answer)(view, memory, prompt)
    }
}

/// Reads every view method, as an agent deciding its move would.
fn read_everything(view: &SeatView<'_>) {
    let _ = (view.treasury(), view.government(), view.researching());
    let _ = (view.available_governments(), view.research_choices());
    for tech in view.research_choices() {
        let _ = view.tech_cost(tech);
    }
    let _ = (view.cities(), view.seen_units(), view.known_cities());
    for unit in view.units() {
        let _ = view.worker_jobs(unit.id);
        let _ = view.move_path(unit.id, unit.x + 1, unit.y);
        let _ = (view.tile(unit.x, unit.y), view.can_found_at(unit.x, unit.y));
        let _ = (
            view.tile_yield(unit.x, unit.y),
            view.travel_turns(unit.id, 0, 0),
        );
        for seen in view.seen_units() {
            let _ = view.combat_odds(unit.id, seen.id);
            let _ = view.combat_odds(seen.id, unit.id);
            let _ = view.bombard_odds(unit.id, seen.id);
            let _ = view.travel_turns(seen.id, unit.x, unit.y);
        }
    }
    for city in view.cities() {
        let _ = view.city_details(city.id);
    }
    let _ = (view.map_size(), view.known_tiles().count(), view.rates());
    let _ = (
        view.mood_forecast(view.rates()),
        view.government_estimates(),
    );
    let _ = (view.relations(), view.deals(), view.diplomatic_news().len());
    for rival in view.rivals_met() {
        let _ = (
            view.civilization(rival),
            view.pact_between(view.seat(), rival),
        );
    }
    let _ = view.pending();
}

/// A legal answer of the prompt's kind.
fn good_answer(view: &SeatView<'_>, _: &mut AgentMemory, prompt: &Prompt) -> Command {
    read_everything(view);
    match prompt {
        Prompt::ChooseProduction { city } => {
            let choice = view
                .cities()
                .into_iter()
                .find(|own| own.id == *city)
                .and_then(|own| own.build_choices.first().copied())
                .unwrap_or(Production::Building(Building::COINAGE));
            Command::Produce(*city, choice)
        }
        Prompt::ChooseResearch => Command::Research(
            view.research_choices()
                .first()
                .copied()
                .unwrap_or(Tech::FUTURE),
        ),
        Prompt::ChooseGovernment => Command::Government(
            view.available_governments()
                .first()
                .copied()
                .unwrap_or(view.government()),
        ),
        Prompt::DealOffered { from, .. } => Command::DeclineOffer(*from),
        Prompt::CaptureCity { .. } => Command::AnswerCapture(false),
        Prompt::FreeAdvance => {
            let choice = view.pending().into_iter().find_map(|item| match item {
                Pending::FreeAdvance(choices) => choices.first().copied(),
                Pending::Capture(_) => None,
            });
            Command::ChooseFreeAdvance(choice.unwrap_or(Tech::FUTURE))
        }
        Prompt::HoldElection => Command::HoldElection(false),
        Prompt::Vote { .. } => Command::Vote(None),
    }
}

/// Founds a city with every settler.
fn found_cities(turn: &mut SeatTurn<'_>) {
    read_everything(&turn.view());
    let settlers: Vec<UnitId> = turn
        .view()
        .units()
        .into_iter()
        .filter(|unit| unit.kind == UnitKind::Settler)
        .map(|unit| unit.id)
        .collect();
    for settler in settlers {
        turn.apply(Command::FoundCity(settler));
    }
}

/// Sends the queued script, noting each result and what is then pending.
fn run_script(turn: &mut SeatTurn<'_>) {
    for command in log(|log| std::mem::take(&mut log.script)) {
        let applied = turn.apply(command);
        let view = turn.view();
        read_everything(&view);
        let pending = view.pending();
        log(|log| {
            log.applied.push(applied);
            log.pending.push(pending);
        });
    }
}

static RECORDER: TestAgent = TestAgent {
    turn: found_cities,
    answer: good_answer,
};
static WRONG: TestAgent = TestAgent {
    turn: |_| {},
    answer: |_, _, _| Command::EndTurn,
};
static SCRIPTED: TestAgent = TestAgent {
    turn: run_script,
    answer: good_answer,
};
/// Notes each turn's number, and 0xA0 for each answer.
static MEMO: TestAgent = TestAgent {
    turn: |turn| {
        let number = turn.view().turn() as u8;
        turn.memory().push(number);
    },
    answer: |view, memory, prompt| {
        memory.push(0xA0);
        good_answer(view, memory, prompt)
    },
};
/// Tries to keep one byte more than allowed.
static HOARDER: TestAgent = TestAgent {
    turn: |turn| turn.memory().resize(MAX_MEMORY_BYTES + 1, 7),
    answer: |view, memory, prompt| {
        memory.resize(MAX_MEMORY_BYTES + 1, 7);
        good_answer(view, memory, prompt)
    },
};
static ENTRIES: [AgentEntry; 5] = [
    AgentEntry {
        id: AgentId(1),
        name: "recorder",
        agent: &RECORDER,
    },
    AgentEntry {
        id: AgentId(2),
        name: "wrong",
        agent: &WRONG,
    },
    AgentEntry {
        id: AgentId(3),
        name: "scripted",
        agent: &SCRIPTED,
    },
    AgentEntry {
        id: AgentId(4),
        name: "memo",
        agent: &MEMO,
    },
    AgentEntry {
        id: AgentId(5),
        name: "hoarder",
        agent: &HOARDER,
    },
];
const RECORDING: AgentId = AgentId(1);
const ANSWERS_WRONG: AgentId = AgentId(2);
const FOLLOWS_SCRIPT: AgentId = AgentId(3);
const TAKES_NOTES: AgentId = AgentId(4);
const HOARDS: AgentId = AgentId(5);

fn agents() -> AgentRegistry {
    AgentRegistry::new(&ENTRIES)
}

/// The seeded campaign, every seat classic, bound to the test agents.
fn campaign() -> Simulation {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.enable_all_civilizations_as_ai();
    sim.attach_agents(agents()).unwrap();
    sim
}

/// An empty grassland world bound to the test agents, `SEAT` played by
/// `id`. The viewer keeps a city, so the game goes on.
fn empty_world(id: AgentId) -> Simulation {
    let mut sim = Simulation::empty_grassland_world();
    sim.attach_agents(agents()).unwrap();
    sim.create_city(HUMAN, 20, 40);
    assert!(sim.set_agent_seat(SEAT, id));
    sim
}

fn trace_agent_events(sim: &mut Simulation) {
    sim.set_trace(trace::Collector::enabled(
        BTreeSet::from(["agent.*".to_owned()]),
        1_000,
    ));
}

fn agent_events(sim: &Simulation, kind: &str) -> Vec<serde_json::Value> {
    sim.trace()
        .pending_events()
        .iter()
        .filter(|event| event.kind == kind)
        .map(|event| event.payload.clone())
        .collect()
}

#[test]
fn take_turn_is_called_once_per_turn_for_each_agent_seat() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    assert!(sim.set_agent_seat(RIVAL, RECORDING));
    for _ in 0..5 {
        sim.simulate_turn();
    }
    let turns = log(|log| log.turns.clone());
    for seat in [SEAT, RIVAL] {
        let numbers: Vec<u32> = turns
            .iter()
            .filter(|(owner, _)| *owner == seat)
            .map(|&(_, turn)| turn)
            .collect();
        assert_eq!(numbers, vec![2, 3, 4, 5, 6], "seat {seat}");
    }
    assert_eq!(turns.len(), 10, "no other seat runs an agent");
}

#[test]
fn city_menus_are_fresh_after_each_command_and_owned_by_the_caller() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    let settler = sim.spawn_unit(SEAT, UnitKind::Settler, 10, 20);
    let mut turn = SeatTurn::open(&mut sim, SEAT, vec![]);
    assert!(turn.view().cities().is_empty());
    assert!(turn.apply(Command::FoundCity(settler)));
    let mut cities = turn.view().cities();
    let city = &mut cities[0];
    let choice = city
        .build_choices
        .iter()
        .copied()
        .find(|&p| p != city.production)
        .unwrap();
    city.build_choices.clear();
    assert!(turn.view().cities()[0].build_choices.contains(&choice));
    assert!(turn.apply(Command::Produce(city.id, choice)));
    assert_eq!(turn.view().cities()[0].production, choice);
    turn.close();
    assert_eq!(SeatView::new(&sim, SEAT).cities()[0].production, choice);
}

#[test]
fn refused_commands_count_toward_the_limit() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    trace_agent_events(&mut sim);
    let warrior = sim.spawn_unit(SEAT, UnitKind::Warrior, 10, 20);
    let theirs = sim.spawn_unit(RIVAL, UnitKind::Warrior, 30, 20);
    let mut turn = SeatTurn::open(&mut sim, SEAT, AgentMemory::new());
    for _ in 0..MAX_COMMANDS_PER_TURN {
        assert!(!turn.apply(Command::Sentry(theirs)));
    }
    assert!(
        !turn.apply(Command::Sentry(warrior)),
        "a legal command past the limit"
    );
    assert!(!turn.apply(Command::Fortify(warrior)));
    turn.close();
    assert_eq!(
        sim.unit_by_id(warrior).unwrap().state,
        crate::sim::UnitState::Idle
    );
    assert_eq!(
        agent_events(&sim, "agent.command_limit").len(),
        1,
        "traced once"
    );
    // A fresh turn starts a fresh count.
    let mut turn = SeatTurn::open(&mut sim, SEAT, AgentMemory::new());
    assert!(turn.apply(Command::Sentry(warrior)));
}

#[test]
fn session_refuses_end_turn_demands_automation_governor_retire_and_dismiss() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    let city = sim.create_city(SEAT, 10, 20);
    let worker = sim.spawn_unit(SEAT, UnitKind::Worker, 12, 20);
    sim.create_city(RIVAL, 30, 20);
    sim.sign_pact(SEAT, RIVAL, Pact::War);
    let sheet = sim.governor_sheet(city);
    let turn_number = sim.turn;
    let demand = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    let refused = || {
        vec![
            Command::EndTurn,
            Command::DemandTreaty(RIVAL, demand.clone()),
            Command::Automate(worker),
            Command::SetCityGovernor {
                city_id: city,
                state: crate::sim::CityGovernor::default(),
            },
            Command::OrderGovernor {
                city_id: city,
                values: sheet,
                scopes: crate::sim::GovernorScopes::default(),
                default_for_new: false,
            },
            Command::Retire,
            Command::DismissOutbreak,
        ]
    };
    let mut turn = SeatTurn::open(&mut sim, SEAT, AgentMemory::new());
    for command in refused() {
        assert!(!turn.apply(command));
    }
    turn.close();
    assert_eq!(sim.turn, turn_number);
    assert!(!sim.unit_by_id(worker).unwrap().automated);
    assert!(sim.at_war(SEAT, RIVAL));
    // The refusal is the agent rule: a classic seat may automate its worker.
    sim.players[SEAT].control = ControlMode::Ai;
    assert!(sim.apply_for(SEAT, Command::Automate(worker)));
}

#[test]
fn session_refuses_another_seats_spaceship() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, FOLLOWS_SCRIPT));
    assert!(sim.set_agent_seat(RIVAL, FOLLOWS_SCRIPT));
    for part in 0..10 {
        sim.complete_space_part(RIVAL, part);
    }
    let mut turn = SeatTurn::open(&mut sim, SEAT, AgentMemory::new());
    assert!(!turn.apply(Command::LaunchSpaceship(RIVAL)));
    turn.close();
    assert!(sim.game_over.is_none());
    let mut turn = SeatTurn::open(&mut sim, RIVAL, AgentMemory::new());
    assert!(turn.apply(Command::LaunchSpaceship(RIVAL)));
    turn.close();
    assert!(sim.game_over.is_some());
}

#[test]
fn an_answer_of_the_wrong_kind_takes_the_default_and_is_traced() {
    let mut sim = empty_world(ANSWERS_WRONG);
    trace_agent_events(&mut sim);
    let city = sim.create_city(SEAT, 10, 20);
    sim.create_city(RIVAL, 30, 20);
    let brain = sim.brain(SEAT).unwrap();

    assert_eq!(
        brain.choose_production(&mut sim, SEAT, city),
        Production::Building(Building::COINAGE)
    );
    let cheapest = crate::sim::StubBrain.choose_research(&mut sim, SEAT);
    assert_eq!(brain.choose_research(&mut sim, SEAT), cheapest);
    assert!(!brain.consents(&mut sim, SEAT, RIVAL, &TreatyOffer::default()));
    assert!(!brain.hold_election(&mut sim, SEAT));
    assert_eq!(brain.vote(&mut sim, SEAT, &[HUMAN, RIVAL]), None);
    assert_eq!(
        brain.capture_response(&mut sim, SEAT, city),
        CaptureResponse::Keep
    );

    // Anarchy over with no government chosen: the first it may adopt.
    sim.players[SEAT].known.push(Tech::MONARCHY);
    assert!(sim.begin_revolution(SEAT));
    sim.turn = sim.players[SEAT].revolution_turn.unwrap();
    let first = SeatView::new(&sim, SEAT).available_governments()[0];
    brain.choose_government(&mut sim, SEAT);
    assert_eq!(sim.players[SEAT].government, first);

    // A free advance: the cheapest choice.
    let philosophy = Tech::from_name("Philosophy").unwrap();
    sim.players[SEAT].known.push(philosophy);
    sim.players[SEAT].pending_free_advance = Some(philosophy);
    let choices = sim.free_advance_choices(SEAT);
    assert!(!choices.is_empty());
    let cheapest = *choices
        .iter()
        .min_by_key(|&&tech| sim.target_cost(SEAT, tech))
        .unwrap();
    // Keep the free advance from completing the current research target
    // and triggering an unrelated second research prompt.
    sim.players[SEAT].researching = choices.iter().copied().find(|&t| t != cheapest).unwrap();
    brain.choose_free_advance(&mut sim, SEAT);
    assert!(sim.players[SEAT].pending_free_advance.is_none());
    assert!(sim.has_tech(SEAT, cheapest));

    let prompts: Vec<String> = agent_events(&sim, "agent.invalid_answer")
        .iter()
        .map(|payload| payload["prompt"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        prompts,
        [
            "choose_production",
            "choose_research",
            "deal_offered",
            "hold_election",
            "vote",
            "capture_city",
            "choose_government",
            "free_advance",
        ]
    );
}

/// The agent takes a city on its own turn: it is not prompted, the capture
/// waits in its view, and the default keeps it when the turn ends.
#[test]
fn no_prompt_arrives_during_the_agents_own_turn() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    sim.create_city(SEAT, 10, 4);
    let (x, y) = (30, 20);
    let target = sim.create_city(RIVAL, x, y);
    let index = sim.city_index_by_id(target).unwrap();
    sim.cities[index].size = 3;
    sim.sign_pact(SEAT, RIVAL, Pact::War);
    let west = sim.map_wrap.eight_way_neighbor(x, y, 6).unwrap();
    let warrior = sim.spawn_unit(SEAT, UnitKind::Warrior, west.0, west.1);
    sim.refresh_visibility();
    log(|log| log.script = vec![Command::MoveByDirection(warrior, 2)]);

    assert!(!sim.brain(SEAT).unwrap().plan_turn(&mut sim, SEAT));

    let (applied, pending, prompts, prompted) = log(|log| {
        (
            log.applied.clone(),
            log.pending.clone(),
            log.prompts.clone(),
            log.prompted_in_turn,
        )
    });
    assert_eq!(applied, [true]);
    assert_eq!(pending.last().unwrap(), &vec![Pending::Capture(target)]);
    assert!(prompts.is_empty() && !prompted);
    assert!(sim.city_is_held_by(target, SEAT), "kept by default");
    assert!(sim.capture_decision_for(SEAT).is_none());
}

/// Off its turn (a queued move) the same capture is asked as a prompt.
#[test]
fn a_capture_off_the_agents_turn_is_prompted() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    sim.create_city(SEAT, 10, 4);
    let (x, y) = (30, 20);
    let target = sim.create_city(RIVAL, x, y);
    let index = sim.city_index_by_id(target).unwrap();
    sim.cities[index].size = 3;
    sim.sign_pact(SEAT, RIVAL, Pact::War);
    let attacker = sim.spawn_unit(SEAT, UnitKind::Warrior, x, y);
    sim.capture_city_if_needed(attacker, x, y);
    let prompts = log(|log| log.prompts.clone());
    assert_eq!(prompts, [(SEAT, Prompt::CaptureCity { city: target })]);
    assert!(sim.city_is_held_by(target, SEAT));
    assert!(sim.capture_decision_for(SEAT).is_none(), "answered");
}

#[test]
fn a_dead_agent_seat_gets_no_turns_or_prompts() {
    let mut sim = empty_world(RECORDING);
    sim.create_city(RIVAL, 40, 20);
    assert!(!sim.player_alive(SEAT));
    for _ in 0..3 {
        sim.simulate_turn();
    }
    assert!(sim.game_over.is_none(), "the others play on");
    let brain = sim.brain(SEAT).unwrap();
    assert!(!brain.plan_turn(&mut sim, SEAT));
    let _ = brain.choose_research(&mut sim, SEAT);
    assert!(!brain.consents(&mut sim, SEAT, RIVAL, &TreatyOffer::default()));
    assert!(!brain.hold_election(&mut sim, SEAT));
    assert_eq!(brain.vote(&mut sim, SEAT, &[HUMAN, RIVAL]), None);
    let (turns, prompts) = log(|log| (log.turns.len(), log.prompts.len()));
    assert_eq!((turns, prompts), (0, 0));
}

#[test]
fn a_civil_war_rebel_is_classic() {
    let mut sim = empty_world(RECORDING);
    let capital = sim.create_city(SEAT, 10, 20);
    let index = sim.city_index_by_id(capital).unwrap();
    sim.cities[index].buildings.push(Building::PALACE);
    for x in [20, 30, 40] {
        sim.create_city(SEAT, x, 30);
    }
    let seats = sim.players.len();
    sim.split_civil_war(SEAT);
    assert_eq!(sim.players.len(), seats + 1, "the nation split");
    let rebel = seats;
    assert!(sim.is_classic(rebel));
    assert!(!sim.is_agent(rebel) && sim.seat_agent(rebel).is_none());
    assert!(sim.is_agent(SEAT));
}

#[test]
fn a_scripted_turn_leaves_the_random_stream_unchanged() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, FOLLOWS_SCRIPT));
    for _ in 0..3 {
        sim.simulate_turn();
    }
    let units: Vec<UnitId> = sim.units_owned_by(SEAT).map(|unit| unit.id).collect();
    let city = sim.cities_owned_by(SEAT).next().map(|city| city.id);
    let mut script = vec![
        Command::Research(Tech::BRONZE_WORKING),
        Command::SetRates([40, 60, 0]),
    ];
    script.extend(city.map(|city| Command::Produce(city, Production::Unit(UnitKind::Warrior))));
    for (index, &unit) in units.iter().enumerate() {
        script.push(if index % 2 == 0 {
            Command::Fortify(unit)
        } else {
            Command::Sentry(unit)
        });
    }
    log(|log| log.script = script);
    let before = sim.random_snapshot();
    assert!(!sim.brain(SEAT).unwrap().plan_turn(&mut sim, SEAT));
    assert!(log(|log| log.applied.iter().any(|&applied| applied)));
    assert!(sim.random_snapshot() == before);
}

#[test]
fn pending_capture_survives_save_and_load() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    sim.create_city(SEAT, 10, 4);
    let (x, y) = (30, 20);
    let target = sim.create_city(RIVAL, x, y);
    let index = sim.city_index_by_id(target).unwrap();
    sim.cities[index].size = 3;
    sim.sign_pact(SEAT, RIVAL, Pact::War);
    // Taken during the agent's turn and saved before it ended.
    let attacker = sim.spawn_unit(SEAT, UnitKind::Warrior, x, y);
    sim.agent_turn = Some(SEAT);
    sim.capture_city_if_needed(attacker, x, y);
    sim.agent_turn = None;
    assert_eq!(
        sim.capture_decision_for(SEAT).map(|d| d.city_id),
        Some(target)
    );

    let path = temporary_save("agent-pending-capture");
    sim.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, agents()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        loaded.capture_decision_for(SEAT).map(|d| d.city_id),
        Some(target)
    );
    // Its next turn shows the question, and the default settles it.
    assert!(!loaded.brain(SEAT).unwrap().plan_turn(&mut loaded, SEAT));
    assert_eq!(
        log(|log| log.pending.first().cloned()),
        Some(vec![Pending::Capture(target)])
    );
    assert!(loaded.capture_decision_for(SEAT).is_none());
    assert!(loaded.city_is_held_by(target, SEAT));
}

/// A free advance left waiting in a save (as if saved during the agent's
/// own turn) loads, shows in its next turn's view, and takes its choice.
#[test]
fn pending_free_advance_survives_save_and_load() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    sim.create_city(SEAT, 10, 4);
    let philosophy = Tech::from_name("Philosophy").unwrap();
    sim.players[SEAT].known.push(philosophy);
    sim.players[SEAT].pending_free_advance = Some(philosophy);
    let choices = sim.free_advance_choices(SEAT);
    assert!(choices.len() > 1, "a real choice: {choices:?}");
    let chosen = *choices.last().unwrap();
    assert!(!sim.has_tech(SEAT, chosen));

    let path = temporary_save("agent-pending-free-advance");
    sim.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, agents()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.players[SEAT].pending_free_advance, Some(philosophy));
    assert_eq!(loaded.free_advance_choices(SEAT), choices);

    log(|log| log.script = vec![Command::ChooseFreeAdvance(chosen)]);
    assert!(!loaded.brain(SEAT).unwrap().plan_turn(&mut loaded, SEAT));
    let (pending, applied) = log(|log| (log.pending.clone(), log.applied.clone()));
    assert_eq!(pending.first(), Some(&vec![Pending::FreeAdvance(choices)]));
    assert_eq!(applied, [true]);
    assert_eq!(pending.last(), Some(&vec![]), "resolved by its choice");
    assert!(loaded.players[SEAT].pending_free_advance.is_none());
    assert!(loaded.has_tech(SEAT, chosen));
}

/// A seat conquered mid-game is asked nothing more: no turns, no prompts.
#[test]
fn an_agent_seat_eliminated_mid_game_gets_no_further_turns_or_prompts() {
    let mut sim = empty_world(RECORDING);
    let (x, y) = (10, 4);
    let home = sim.create_city(SEAT, x, y);
    sim.create_city(RIVAL, 40, 20);
    for _ in 0..2 {
        sim.simulate_turn();
    }
    let turns_alive = log(|log| log.turns.len());
    assert!(turns_alive > 0, "it played while alive");
    assert!(sim.player_alive(SEAT));

    // A rival takes its only city; it holds nothing else.
    sim.sign_pact(RIVAL, SEAT, Pact::War);
    let attacker = sim.spawn_unit(RIVAL, UnitKind::Warrior, x, y);
    sim.capture_city_if_needed(attacker, x, y);
    sim.units.retain(|unit| unit.owner != SEAT);
    assert!(!sim.city_is_held_by(home, SEAT));
    assert!(!sim.player_alive(SEAT), "eliminated");

    let before = log(|log| (log.turns.len(), log.prompts.len()));
    for _ in 0..3 {
        sim.simulate_turn();
    }
    assert!(sim.game_over.is_none(), "the others play on");
    let brain = sim.brain(SEAT).unwrap();
    assert!(!brain.plan_turn(&mut sim, SEAT));
    let _ = brain.choose_research(&mut sim, SEAT);
    assert!(!brain.consents(&mut sim, SEAT, RIVAL, &TreatyOffer::default()));
    assert!(!brain.hold_election(&mut sim, SEAT));
    assert_eq!(brain.vote(&mut sim, SEAT, &[HUMAN, RIVAL]), None);
    let after = log(|log| (log.turns.len(), log.prompts.len()));
    assert_eq!(after, before, "nothing after its elimination");
}

#[test]
fn loading_an_unregistered_agent_fails() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[SEAT].control = ControlMode::Agent(AgentId(77));
    assert_eq!(
        sim.clone().attach_agents(agents()).unwrap_err(),
        MissingAgent {
            seat: SEAT,
            id: AgentId(77)
        }
    );
    let path = temporary_save("agent-unregistered");
    sim.save_campaign(&path).unwrap();
    for error in [
        Simulation::load_campaign(&path).err(),
        Simulation::load_campaign_with_agents(&path, AgentRegistry::EMPTY).err(),
        Simulation::load_campaign_with_agents(&path, agents()).err(),
    ] {
        let message = error.expect("refused").to_string();
        assert!(message.contains("77"), "{message}");
    }
    // Registered under that id, it loads and the seat runs the agent.
    sim.players[SEAT].control = ControlMode::Agent(RECORDING);
    sim.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    let loaded = Simulation::load_campaign_with_agents(&path, agents()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(loaded.seat_agent(SEAT).is_some());
}

#[test]
fn set_agent_seat_takes_only_campaign_seats_and_registered_ids() {
    let mut sim = campaign();
    sim.players[SEAT].research_goal = Tech::MONARCHY;
    assert!(!sim.set_agent_seat(SEAT, AgentId(77)));
    assert!(!sim.set_agent_seat(crate::sim::BARBARIANS, RECORDING));
    assert!(sim.is_classic(SEAT));
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    assert!(sim.is_agent(SEAT));
    assert_eq!(sim.players[SEAT].research_goal, Tech::UNSET);
    assert!(!AgentRegistry::EMPTY.entries().iter().any(|_| true));
    assert_eq!(
        agents().by_name("scripted").map(|e| e.id),
        Some(FOLLOWS_SCRIPT)
    );
}

#[test]
fn set_agent_seat_clears_memory_only_when_the_agent_changes() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    sim.players[SEAT].agent_memory = vec![1, 2, 3];
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    assert_eq!(sim.players[SEAT].agent_memory, [1, 2, 3]);
    assert!(!sim.set_agent_seat(SEAT, AgentId(77)));
    assert_eq!(sim.players[SEAT].agent_memory, [1, 2, 3], "refused");
    assert!(sim.set_agent_seat(SEAT, FOLLOWS_SCRIPT));
    assert!(sim.players[SEAT].agent_memory.is_empty());
}

#[test]
fn running_every_civilization_as_ai_leaves_agent_seats_alone() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    sim.enable_all_civilizations_as_ai();
    assert!(sim.is_agent(SEAT));
    assert_eq!(sim.seat_agent_name(SEAT), Some("recorder"));
    assert!(sim.is_classic(RIVAL) && sim.is_classic(HUMAN));
    assert_eq!(sim.seat_agent_name(RIVAL), None);
    assert_eq!(sim.seat_agent_name(usize::MAX), None);
}

#[test]
fn a_recording_agent_receives_and_answers_prompts() {
    let mut sim = campaign();
    trace_agent_events(&mut sim);
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    for _ in 0..50 {
        sim.simulate_turn();
    }
    assert!(sim.player_alive(SEAT));
    let (turns, prompts, prompted) =
        log(|log| (log.turns.len(), log.prompts.clone(), log.prompted_in_turn));
    assert_eq!(turns, 50);
    assert!(!prompted, "no prompt during its own turn");
    assert!(prompts.iter().all(|(seat, _)| *seat == SEAT));
    let asked = |wanted: fn(&Prompt) -> bool| prompts.iter().any(|(_, prompt)| wanted(prompt));
    assert!(asked(|prompt| matches!(
        prompt,
        Prompt::ChooseProduction { .. }
    )));
    assert!(asked(|prompt| matches!(prompt, Prompt::ChooseResearch)));
    assert!(
        agent_events(&sim, "agent.invalid_answer").is_empty(),
        "every answer was legal"
    );
    // Its answers took effect: it builds what it chose, not the default.
    assert!(
        sim.cities_owned_by(SEAT)
            .any(|city| city.production != Production::Building(Building::COINAGE))
    );
}

#[test]
fn memory_survives_save_and_load() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, TAKES_NOTES));
    for _ in 0..3 {
        sim.simulate_turn();
    }
    let memory = sim.players[SEAT].agent_memory.clone();
    let turns: Vec<u8> = memory.iter().copied().filter(|&b| b != 0xA0).collect();
    assert_eq!(turns, [2, 3, 4]);
    assert_eq!(
        sim.clone().players[SEAT].agent_memory,
        memory,
        "clones keep it"
    );

    let path = temporary_save("agent-memory");
    sim.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, agents()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.players[SEAT].agent_memory, memory);
    // Both continue identically, the agent reading on from its notes.
    sim.simulate_turn();
    loaded.simulate_turn();
    assert!(sim.players[SEAT].agent_memory.starts_with(&memory));
    assert_eq!(
        loaded.players[SEAT].agent_memory,
        sim.players[SEAT].agent_memory
    );
    assert!(loaded.encode_campaign().unwrap() == sim.encode_campaign().unwrap());
}

#[test]
fn oversized_memory_is_refused_and_the_old_memory_kept() {
    let mut sim = empty_world(HOARDS);
    trace_agent_events(&mut sim);
    sim.create_city(SEAT, 10, 20);
    sim.create_city(RIVAL, 30, 20);
    sim.players[SEAT].agent_memory = vec![1, 2, 3];
    let brain = sim.brain(SEAT).unwrap();

    assert!(!brain.plan_turn(&mut sim, SEAT));
    assert_eq!(sim.players[SEAT].agent_memory, [1, 2, 3]);
    let _ = brain.choose_research(&mut sim, SEAT);
    assert_eq!(sim.players[SEAT].agent_memory, [1, 2, 3]);

    let refused = agent_events(&sim, "agent.memory_refused");
    assert_eq!(refused.len(), 2);
    assert!(
        refused
            .iter()
            .all(|payload| payload["bytes"] == MAX_MEMORY_BYTES + 1)
    );
    // An answer is still read when its notes are refused.
    assert!(agent_events(&sim, "agent.invalid_answer").is_empty());
}

#[test]
fn a_save_with_oversized_memory_is_rejected() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, TAKES_NOTES));
    let path = temporary_save("agent-memory-limit");
    sim.players[SEAT].agent_memory = vec![0; MAX_MEMORY_BYTES];
    sim.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign_with_agents(&path, agents()).is_ok());
    sim.players[SEAT].agent_memory.push(0);
    sim.save_campaign(&path).unwrap();
    let error = Simulation::load_campaign_with_agents(&path, agents())
        .err()
        .expect("refused");
    std::fs::remove_file(path).unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn an_agents_self_report_is_traced_for_its_seat_clipped_and_capped() {
    let mut sim = empty_world(FOLLOWS_SCRIPT);
    // Nothing listens: the report is dropped and the game is unchanged.
    let gold = sim.players[SEAT].gold;
    let mut turn = SeatTurn::open(&mut sim, SEAT, AgentMemory::new());
    turn.trace("fault_unassigned_unit", "warrior 7");
    turn.close();
    assert!(sim.trace().pending_events().is_empty());
    assert_eq!(sim.players[SEAT].gold, gold);

    trace_agent_events(&mut sim);
    let long = "é".repeat(MAX_TRACE_DETAIL_BYTES);
    let mut turn = SeatTurn::open(&mut sim, SEAT, AgentMemory::new());
    turn.trace("fault_campaign_expired", "campaign 3 past turn 40");
    turn.trace(&"k".repeat(100), &long);
    for _ in 2..MAX_TRACES_PER_TURN + 5 {
        turn.trace("note", "");
    }
    turn.close();
    let events = agent_events(&sim, "agent.trace");
    assert_eq!(events.len(), MAX_TRACES_PER_TURN);
    assert_eq!(
        events[0],
        serde_json::json!({
            "seat": SEAT,
            "kind": "fault_campaign_expired",
            "detail": "campaign 3 past turn 40",
        })
    );
    assert_eq!(
        events[1]["kind"].as_str().unwrap().len(),
        MAX_TRACE_KIND_BYTES
    );
    let detail = events[1]["detail"].as_str().unwrap();
    assert!(detail.len() <= MAX_TRACE_DETAIL_BYTES && detail.chars().all(|c| c == 'é'));
    assert_eq!(agent_events(&sim, "agent.trace_limit").len(), 1);
    let event = sim
        .trace()
        .pending_events()
        .iter()
        .find(|event| event.kind == "agent.trace")
        .unwrap();
    assert_eq!(event.entities, vec![trace::Entity::Civilization(SEAT)]);
}

#[test]
fn diplomatic_news_survives_save_and_load_and_clears_after_the_turn() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, RECORDING));
    let news = DiplomaticNews::ProposalRefused { by: RIVAL };
    sim.players[SEAT].diplomatic_news = vec![news];
    let path = temporary_save("agent-news");
    sim.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, agents()).unwrap();
    assert_eq!(SeatView::new(&loaded, SEAT).diplomatic_news(), &[news]);
    let brain = loaded.brain(SEAT).unwrap();
    assert!(!brain.plan_turn(&mut loaded, SEAT));
    assert!(SeatView::new(&loaded, SEAT).diplomatic_news().is_empty());
    // A save holding more than the limit is refused.
    sim.players[SEAT].diplomatic_news = vec![news; MAX_DIPLOMATIC_NEWS + 1];
    sim.save_campaign(&path).unwrap();
    let error = Simulation::load_campaign_with_agents(&path, agents())
        .err()
        .expect("refused");
    std::fs::remove_file(path).unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
}

/// Review finding 5: the answer to a deal the agent proposes on its own turn
/// arrives during that turn. It must reach the agent at the start of its
/// next turn, after a save and load too, and only then.
fn own_turn_answer_is_read_once(offer: TreatyOffer, answer: DiplomaticNews, accepted: bool) {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, FOLLOWS_SCRIPT));
    sim.set_scenario_diplomacy(SEAT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.players[SEAT].gold = 100;
    sim.players[RIVAL].gold = 100;
    log(|log| log.script = vec![Command::ProposeTreaty(RIVAL, offer)]);
    let brain = sim.brain(SEAT).unwrap();
    brain.plan_turn(&mut sim, SEAT);
    assert_eq!(log(|log| log.applied.clone()), vec![accepted]);
    // Told during its turn, it is kept past the turn's end.
    assert_eq!(SeatView::new(&sim, SEAT).diplomatic_news(), &[answer]);
    let path = temporary_save("agent-own-turn-news");
    sim.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign_with_agents(&path, agents()).unwrap();
    std::fs::remove_file(path).unwrap();
    for game in [&mut sim, &mut loaded] {
        log(|log| log.news.clear());
        for _ in 0..2 {
            let brain = game.brain(SEAT).unwrap();
            brain.plan_turn(game, SEAT);
        }
        // Shown at the start of the next turn, then never again.
        assert_eq!(log(|log| log.news.clone()), vec![vec![answer], vec![]]);
        assert!(SeatView::new(game, SEAT).diplomatic_news().is_empty());
    }
}

#[test]
fn a_refused_proposal_of_its_own_turn_is_read_once_on_its_next() {
    // Seat 1 asks Rome for 50 gold for nothing.
    let mut offer = TreatyOffer::default();
    offer.terms[1].gold = 50;
    own_turn_answer_is_read_once(offer, DiplomaticNews::ProposalRefused { by: RIVAL }, false);
}

#[test]
fn a_deal_made_on_its_own_turn_is_read_once_on_its_next() {
    // Seat 1 gives Rome 10 gold.
    let mut offer = TreatyOffer::default();
    offer.terms[0].gold = 10;
    own_turn_answer_is_read_once(offer, DiplomaticNews::DealMade { with: RIVAL }, true);
}

#[test]
fn news_from_before_the_turn_is_cleared_and_news_from_it_kept() {
    let mut sim = campaign();
    assert!(sim.set_agent_seat(SEAT, FOLLOWS_SCRIPT));
    sim.set_scenario_diplomacy(SEAT, RIVAL, Pact::Peace, 0, [0, 0]);
    let before = DiplomaticNews::WarPrepared { by: RIVAL };
    sim.players[SEAT].diplomatic_news = vec![before];
    let mut offer = TreatyOffer::default();
    offer.terms[1].gold = 50;
    log(|log| log.script = vec![Command::ProposeTreaty(RIVAL, offer)]);
    let brain = sim.brain(SEAT).unwrap();
    brain.plan_turn(&mut sim, SEAT);
    assert_eq!(log(|log| log.news.clone()), vec![vec![before]]);
    assert_eq!(
        SeatView::new(&sim, SEAT).diplomatic_news(),
        &[DiplomaticNews::ProposalRefused { by: RIVAL }]
    );
}
