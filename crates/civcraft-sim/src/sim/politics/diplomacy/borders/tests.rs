use super::*;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::{Command, ControlMode, HUMAN, Terrain, UnitKind};

/// A person and a computer at peace; tiles around (16, 30) belong to `host`.
fn game(host: usize) -> Simulation {
    let mut game = war_planning_game();
    for player in &mut game.players {
        player.control = ControlMode::Ai;
    }
    game.players[HUMAN].control = ControlMode::Human;
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.units.clear();
    let around: Vec<_> = game.map_wrap.eight_way_neighbors(16, 30).collect();
    for (x, y) in around.into_iter().chain([(16, 30)]) {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.owner = Some(host);
    }
    game.set_viewer_visible_at(16, 30, true);
    game
}

fn record(game: &Simulation, owner: usize, guest: usize) -> Trespass {
    let found = game.diplomacy.trespasses.get(&(owner, guest));
    found.copied().unwrap_or_default()
}

#[test]
fn a_unit_counts_by_its_arms_and_where_it_stands() {
    assert_eq!(points(true, false, false), 128);
    assert_eq!(points(false, false, false), 16);
    assert_eq!(points(true, false, true), 256);
    assert_eq!(points(false, false, true), 32);
    assert_eq!(points(true, true, true), 32);
    assert_eq!(points(false, true, false), 4);
}

/// The worked example: one Warrior is warned on the first turn and must
/// leave on the fourth. Two beside a city hear only the last demand.
#[test]
fn patience_runs_out_at_512_points_and_returns_by_halves() {
    let mut record = Trespass::default();
    let mut said = |seen, passage| {
        record.count(seen, passage);
        (record.points, record.demand)
    };
    assert_eq!(said(128, false), (128, Some(BorderDemand::Warning)));
    assert_eq!(said(128, false), (256, None));
    assert_eq!(said(128, false), (384, None));
    assert_eq!(said(128, false), (512, Some(BorderDemand::Final)));
    assert_eq!(said(128, true), (640, None), "a Right of Passage");
    assert_eq!(said(0, false), (320, None));
    assert_eq!(said(128, false), (448, None), "no second warning");
    let mut pair = Trespass::default();
    pair.count(512, false);
    assert_eq!(pair.demand, Some(BorderDemand::Final));
}

#[test]
fn an_army_enters_foreign_land_in_peace_and_is_asked_to_leave() {
    let mut game = game(1);
    let (x, y) = game.map_wrap.eight_way_neighbors(16, 30).next().unwrap();
    let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
    assert!(!game.treaty_blocks_move(game.unit_by_id(warrior).unwrap(), 16, 30));
    let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 16, 30);

    game.grant_scenario_embassy(HUMAN, 1);
    game.set_border_demand(1, HUMAN);
    assert_eq!(game.border_demand_due(), Some(1));
    // Refusing is a declaration of war by us.
    let mut stubborn = game.clone();
    assert!(stubborn.apply(Command::AnswerBorderDemand(1, false)));
    assert!(stubborn.at_war(HUMAN, 1));
    assert_eq!(record(&stubborn, 1, HUMAN), Trespass::default());

    for player in &mut game.players {
        player.control = ControlMode::Human;
    }
    for (x, y) in [(x, y), (16, 30)] {
        game.tile_mut(x, y).known_by.set(1, true);
    }
    game.create_city(1, 16, 32);
    game.refresh_visibility();
    for (x, y) in [(x, y), (16, 30)] {
        game.tile_mut(x, y).owner = Some(1);
    }
    let seen = [warrior, worker].map(|id| {
        let unit = game.unit_by_id(id).unwrap();
        game.unit_visible_to(1, unit)
    });
    assert_eq!(seen, [true; 2]);
    assert!(game.apply(Command::AnswerBorderDemand(1, true)));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert_eq!(record(&game, 1, HUMAN).points, 0);
    for id in [warrior, worker] {
        let unit = game.unit_by_id(id).expect("there is free land to go to");
        let owner = game.tile(unit.x, unit.y).owner;
        assert!(owner.is_none_or(|owner| owner == HUMAN), "{owner:?}");
    }
}

#[test]
fn two_computers_never_count_each_others_units() {
    let mut game = game(2);
    game.sign_pact(1, 2, Pact::Peace);
    game.spawn_unit(1, UnitKind::Warrior, 16, 30);
    game.count_trespassers(2);
    assert!(game.diplomacy.trespasses.is_empty());
}

#[test]
fn a_person_told_to_leave_for_good_remembers_it() {
    let mut game = game(1);
    game.create_city(1, 16, 32);
    game.tile_mut(16, 30).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, 16, 30);
    let mut told = Vec::new();
    for _ in 0..4 {
        game.refresh_visibility();
        game.count_trespassers(1);
        let last = game.border_demand(1) == Some(BorderDemand::Final);
        told.push((last, game.diplomacy.record(HUMAN, 1)[Deed::OrderedOut]));
    }
    let first = told.iter().position(|&(last, _)| last).unwrap();
    assert!(told[..first].iter().all(|&(_, count)| count == 0));
    assert_eq!(told[first].1, 1);
}

#[test]
fn a_person_sees_and_counts_a_computers_units() {
    let mut game = game(HUMAN);
    game.spawn_unit(1, UnitKind::Warrior, 16, 30);
    game.count_trespassers(HUMAN);
    if game.unit_visible_to(HUMAN, &game.units[0]) {
        assert_eq!(game.border_complaint(1), Some(BorderDemand::Warning));
        assert!(record(&game, HUMAN, 1).points >= 128);
    }
    assert_eq!(game.border_demand_due(), None, "we are the ones to speak");
    assert!(!game.apply(Command::DemandWithdrawal(1)), "too early");
}

/// Civ III: a computer weaker than us leaves, and one set on war fights.
#[test]
fn a_computer_told_to_leave_goes_or_declares_war() {
    let demand = |aggression, attitude| {
        let mut game = game(HUMAN);
        game.game_rules.aggression = aggression;
        game.spawn_unit(1, UnitKind::Warrior, 16, 30);
        game.set_scenario_attitude(1, HUMAN, attitude);
        game.diplomacy.trespasses.insert(
            (HUMAN, 1),
            Trespass {
                points: LIMIT,
                present: true,
                demand: None,
            },
        );
        let left = game.apply(Command::DemandWithdrawal(1));
        assert_ne!(left, game.at_war(HUMAN, 1));
        let told = game.diplomacy.record(1, HUMAN)[Deed::OrderedOut];
        assert_eq!(told, 1, "the one told remembers");
        assert_eq!(game.diplomacy.record(HUMAN, 1)[Deed::OrderedOut], 0);
        left
    };
    use crate::rules::game_rules::Aggression;
    assert!(demand(Aggression::Least, -40), "gracious and meek");
    assert!(!demand(Aggression::Most, 40), "furious and fierce");
}
