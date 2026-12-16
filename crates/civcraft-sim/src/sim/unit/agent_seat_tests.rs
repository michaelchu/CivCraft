//! Unit commands for an agent seat that is not on
//! screen: the commands act through `apply_for`.

use crate::sim::{
    AgentId, Command, ControlMode, HUMAN, Pact, Resource, Simulation, Tech, Terrain, UnitId,
    UnitKind, UnitState, WorkKind,
};

/// The agent seat; the viewer stays `HUMAN`.
const SEAT: usize = 1;

/// An empty world where seat 1 is an agent. The viewer keeps a city, so the
/// game is not over for it.
fn agent_world() -> Simulation {
    let mut game = Simulation::empty_grassland_world();
    game.players[SEAT].control = ControlMode::Agent(AgentId(1));
    game.create_city(HUMAN, 20, 40);
    game
}

fn at(game: &Simulation, id: UnitId) -> (i32, i32) {
    let unit = game.unit_by_id(id).expect("the unit is alive");
    (unit.x, unit.y)
}

#[test]
fn unit_commands_work_for_a_seat_off_screen() {
    let mut game = agent_world();
    assert!(!game.is_viewer(SEAT));
    game.create_city(SEAT, 10, 20);

    let walker = game.spawn_unit(SEAT, UnitKind::Warrior, 14, 20);
    assert!(game.apply_for(SEAT, Command::MoveByDirection(walker, 2)));
    assert_eq!(at(&game, walker), game.east_by((14, 20), 1));

    let traveller = game.spawn_unit(SEAT, UnitKind::Warrior, 14, 24);
    let goal = game.east_by((14, 24), 4);
    assert!(game.apply_for(SEAT, Command::GoTo(traveller, goal.0, goal.1)));
    assert_eq!(at(&game, traveller), game.east_by((14, 24), 1));
    assert!(
        game.goto_orders.has(traveller),
        "the rest waits for later turns"
    );

    let settler = game.spawn_unit(SEAT, UnitKind::Settler, 30, 20);
    assert!(game.apply_for(SEAT, Command::FoundCity(settler)));
    assert_eq!(game.city_at(30, 20).map(|city| city.owner), Some(SEAT));

    let worker = game.spawn_unit(SEAT, UnitKind::Worker, 14, 28);
    assert!(game.apply_for(SEAT, Command::Work(worker, WorkKind::Road)));
    assert_eq!(
        game.unit_by_id(worker).unwrap().work_kind,
        Some(WorkKind::Road)
    );

    let sentinel = game.spawn_unit(SEAT, UnitKind::Warrior, 18, 28);
    assert!(game.apply_for(SEAT, Command::Fortify(sentinel)));
    assert_ne!(game.unit_by_id(sentinel).unwrap().state, UnitState::Idle);

    let target = game.east_by((40, 20), 1);
    game.create_city(2, target.0, target.1);
    game.sign_pact(SEAT, 2, Pact::War);
    let catapult = game.spawn_unit(SEAT, UnitKind::Catapult, 40, 20);
    // The agent aims at what it sees now.
    game.refresh_visibility();
    let moves = game.unit_by_id(catapult).unwrap().moves_left;
    assert!(game.apply_for(SEAT, Command::Bombard(catapult, target.0, target.1)));
    assert!(game.unit_by_id(catapult).unwrap().moves_left < moves);

    let spare = game.spawn_unit(SEAT, UnitKind::Warrior, 22, 28);
    assert!(game.apply_for(
        SEAT,
        Command::Disband {
            unit_id: spare,
            city_id: None,
        }
    ));
    assert!(game.unit_by_id(spare).is_none());

    game.players[SEAT]
        .known
        .extend([Tech::IRON_WORKING, Tech::INVENTION]);
    game.players[SEAT].gold = 200;
    game.cities
        .iter_mut()
        .find(|c| c.owner == SEAT && (c.x, c.y) == (10, 20))
        .unwrap()
        .buildings
        .push(crate::sim::Building::BARRACKS);
    let tile = game.tile_mut(10, 20);
    (tile.terrain, tile.resource) = (Terrain::Hills, Some(Resource::Iron));
    let veteran = game.spawn_unit(SEAT, UnitKind::Warrior, 10, 20);
    let (target, price) = game
        .paid_upgrade(game.unit_by_id(veteran).unwrap())
        .expect("a Warrior in its own city can upgrade");
    assert!(game.apply_for(
        SEAT,
        Command::UpgradeUnit {
            unit_id: veteran,
            target,
            price,
        }
    ));
    assert_eq!(game.unit_by_id(veteran).unwrap().kind, target);
    assert_eq!(game.players[SEAT].gold, 200 - price);
}

/// A go-to an agent gave keeps going on later turns, as a person's does.
#[test]
fn an_agent_goto_continues_on_later_turns() {
    let mut game = agent_world();
    let traveller = game.spawn_unit(SEAT, UnitKind::Warrior, 14, 24);
    let full = game.unit_by_id(traveller).unwrap().moves_left;
    let goal = game.east_by((14, 24), 3);
    assert!(game.apply_for(SEAT, Command::GoTo(traveller, goal.0, goal.1)));
    for _ in 0..2 {
        game.units
            .iter_mut()
            .find(|unit| unit.id == traveller)
            .unwrap()
            .moves_left = full;
        game.continue_orders_of(&[HUMAN, SEAT]);
    }
    assert_eq!(at(&game, traveller), goal);
    assert!(!game.goto_orders.has(traveller));
}

/// Go-to stacks are grouped per owner: the viewer's spent unit on the same
/// tile and goal does not hold an agent's unit back.
#[test]
fn go_to_stacks_of_two_seats_do_not_share_moves() {
    let mut game = agent_world();
    let start = (14, 24);
    let goal = game.east_by(start, 3);
    let ours = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
    game.units.last_mut().unwrap().moves_left = 0;
    let theirs = game.spawn_unit(SEAT, UnitKind::Warrior, start.0, start.1);
    game.set_goto_order(ours, goal);
    game.set_goto_order(theirs, goal);
    game.continue_orders_of(&[HUMAN, SEAT]);
    assert_eq!(at(&game, ours), start);
    assert_eq!(at(&game, theirs), game.east_by(start, 1));
}

#[test]
fn a_command_cannot_touch_another_seats_unit() {
    let mut game = agent_world();
    let theirs = game.spawn_unit(HUMAN, UnitKind::Warrior, 14, 20);
    assert!(!game.apply_for(
        SEAT,
        Command::Disband {
            unit_id: theirs,
            city_id: None,
        }
    ));
    assert!(game.unit_by_id(theirs).is_some());
    let goal = game.east_by((14, 20), 3);
    assert!(!game.apply_for(SEAT, Command::GoToGroup(vec![theirs], goal.0, goal.1)));
    assert_eq!(at(&game, theirs), (14, 20));
}

/// An agent's unit commands post nothing to the viewer's events.
#[test]
fn another_seats_unit_commands_post_no_events_to_the_viewer() {
    let mut game = agent_world();
    game.create_city(SEAT, 10, 20);
    let city = game.cities.last().unwrap().id;
    // The empty world's seats without cities are announced as destroyed
    // the first time anyone checks; get that out of the way.
    game.check_game_over();
    let notices = game.notifications.len();

    let tired = game.spawn_unit(SEAT, UnitKind::Warrior, 14, 20);
    game.units.last_mut().unwrap().moves_left = 0;
    assert!(!game.apply_for(SEAT, Command::MoveByDirection(tired, 2)));
    let spare = game.spawn_unit(SEAT, UnitKind::Warrior, 14, 24);
    assert!(game.apply_for(
        SEAT,
        Command::Disband {
            unit_id: spare,
            city_id: None,
        }
    ));
    let home = game.spawn_unit(SEAT, UnitKind::Warrior, 10, 20);
    assert!(game.apply_for(
        SEAT,
        Command::Disband {
            unit_id: home,
            city_id: Some(city),
        }
    ));
    assert_eq!(game.notifications.len(), notices);

    // The same refusal for the viewer's own unit is explained.
    let ours = game.spawn_unit(HUMAN, UnitKind::Warrior, 22, 40);
    game.units.last_mut().unwrap().moves_left = 0;
    assert!(!game.apply(Command::MoveByDirection(ours, 2)));
    assert!(game.notifications.len() > notices);
}

/// Fifty turns at seed 42 with seat 1 on the stub brain.
fn fifty_turns_with_an_agent_seat() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.enable_all_civilizations_as_ai();
    game.players[SEAT].control = ControlMode::Agent(AgentId(1));
    for _ in 0..50 {
        game.simulate_turn();
    }
    game
}

/// The parts of the classic AI's memory that hold something for `seat` or
/// one of its units.
fn classic_memory_for(game: &Simulation, seat: usize) -> Vec<&'static str> {
    let owned = |id: &UnitId| game.unit_by_id(*id).is_some_and(|unit| unit.owner == seat);
    let memory = &game.ai.memory;
    let pair = |(first, _): &(usize, usize)| *first == seat;
    [
        (
            "purchase_reserve",
            memory.purchase_reserve.contains_key(&seat),
        ),
        ("tech_wants", memory.tech_wants.contains_key(&seat)),
        (
            "government_cache",
            memory.government_cache.contains_key(&seat),
        ),
        ("war_plans", memory.war_plans.keys().any(pair)),
        ("space_warnings", memory.space_warnings.keys().any(pair)),
        ("air_raid_turn", memory.air_raid_turn.keys().any(pair)),
        (
            "relationship_memory",
            memory.relationship_memory.keys().any(pair),
        ),
        (
            "diplomatic_memory",
            // First contact and treaties note the strongest pact of every pair;
            // the rest is the classic AI's own.
            memory.diplomatic_memory.iter().any(|(key, held)| {
                pair(key)
                    && (held.spam, held.asked_peace, held.asked_clause_after)
                        != (((key.0 + key.1) % 5) as i32, 0, 0)
            }),
        ),
        ("diplomatic_intel", memory.diplomatic_intel.keys().any(pair)),
        ("ground_targets", memory.ground_targets.keys().any(owned)),
        (
            "settlement_targets",
            memory.settlement_targets.keys().any(owned),
        ),
        ("guard_targets", memory.guard_targets.keys().any(owned)),
        ("unit_guards", memory.unit_guards.keys().any(owned)),
        ("worker_tasks", memory.worker_tasks.iter().any(owned)),
        (
            "ferries",
            memory.ferries.boats.values().any(|boat| boat.owner == seat)
                || memory
                    .ferries
                    .passengers
                    .values()
                    .any(|rider| rider.owner == seat),
        ),
    ]
    .into_iter()
    .filter_map(|(name, held)| held.then_some(name))
    .collect()
}

/// Nothing panics, and the classic AI keeps no memory for the agent seat.
#[test]
fn an_agent_seat_plays_fifty_turns_with_no_classic_memory() {
    let game = fifty_turns_with_an_agent_seat();
    let held = classic_memory_for(&game, SEAT);
    assert!(
        held.is_empty(),
        "classic memory for the agent seat: {held:?}"
    );
}

/// An agent aims a bombardment at what it sees now, as the person at the
/// screen does: a remembered tile out of sight is refused whether it holds an
/// enemy or lies empty, so the answer tells nothing about it.
#[test]
fn an_agent_cannot_bombard_a_remembered_tile_out_of_sight() {
    for enemy_there in [false, true] {
        let mut game = agent_world();
        let from = (40, 20);
        let target = game.east_by(from, 2);
        game.tile_mut(target.0, target.1).road = true;
        game.tile_mut(target.0, target.1).known_by.set(SEAT, true);
        game.create_city(2, 60, 40);
        game.sign_pact(SEAT, 2, Pact::War);
        if enemy_there {
            game.spawn_unit(2, UnitKind::Warrior, target.0, target.1);
        }
        let gun = game.spawn_unit(SEAT, UnitKind::Artillery, from.0, from.1);
        game.refresh_visibility();
        assert!(!game.seat_sees_at(SEAT, target.0, target.1));
        assert!(
            !game.apply_for(SEAT, Command::Bombard(gun, target.0, target.1)),
            "enemy there: {enemy_there}"
        );
        assert!(!game.apply_for(SEAT, Command::AutoBombard(gun, target.0, target.1)));
        assert!(game.tile(target.0, target.1).road);

        // In sight, the same shot is allowed.
        let scout = game.spawn_unit(SEAT, UnitKind::Warrior, target.0 - 1, target.1);
        game.refresh_visibility();
        assert!(game.seat_sees_at(SEAT, target.0, target.1));
        let _ = scout;
        assert!(game.apply_for(SEAT, Command::Bombard(gun, target.0, target.1)));
    }
}

/// Precision bombing likewise needs the target city in the agent's sight.
#[test]
fn an_agent_cannot_precision_bomb_a_remembered_city_out_of_sight() {
    let mut game = agent_world();
    let from = (40, 20);
    game.create_city(SEAT, from.0, from.1);
    let target = game.east_by(from, 6);
    game.create_city(2, target.0, target.1);
    let index = game.cities.len() - 1;
    game.cities[index].size = 4;
    game.tile_mut(target.0, target.1).known_by.set(SEAT, true);
    game.sign_pact(SEAT, 2, Pact::War);
    game.players[SEAT].known.push(Tech::SMART_WEAPONS);
    let bomber = game.spawn_unit(SEAT, UnitKind::StealthBomber, from.0, from.1);
    game.refresh_visibility();
    assert!(!game.seat_sees_at(SEAT, target.0, target.1));
    assert!(
        game.precision_bombardable_targets_in_range(bomber)
            .is_empty()
    );
    assert!(!game.apply_for(SEAT, Command::PrecisionBombard(bomber, target.0, target.1)));

    game.spawn_unit(SEAT, UnitKind::Warrior, target.0 - 1, target.1);
    game.refresh_visibility();
    assert!(game.seat_sees_at(SEAT, target.0, target.1));
    assert_eq!(
        game.precision_bombardable_targets_in_range(bomber),
        vec![target]
    );
}
