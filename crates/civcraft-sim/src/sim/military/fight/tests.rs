use super::*;
use crate::sim::{HUMAN, Terrain, UnitState};

const FROM: (i32, i32) = (10, 20);
const DIRECTION: usize = 2;

/// Grassland, and the tile the fights are over.
fn world() -> (Simulation, (i32, i32)) {
    let mut game = Simulation::empty_grassland_world();
    for tile in &mut game.tiles {
        tile.river = false;
        tile.river_edges = 0;
        tile.base = None;
    }
    let at = game
        .map_wrap
        .eight_way_neighbor(FROM.0, FROM.1, DIRECTION)
        .unwrap();
    (game, at)
}

fn unit(game: &Simulation, owner: usize, kind: UnitKind, rank: usize, at: (i32, i32)) -> Unit {
    let mut unit = game.make_unit(UnitId::new(900 + owner as u32), owner, kind, at.0, at.1);
    unit.set_experience_rank(rank);
    unit.hp = unit.max_hit_points();
    unit
}

fn fortified(mut unit: Unit) -> Unit {
    unit.state = UnitState::Fortified;
    unit
}

fn army(game: &mut Simulation, owner: usize, members: &[(UnitKind, usize)]) -> Unit {
    let army = game.spawn_unit(owner, UnitKind::Army, FROM.0, FROM.1);
    for &(kind, rank) in members {
        let member = game.spawn_unit(owner, kind, FROM.0, FROM.1);
        let unit = game.units.iter_mut().find(|u| u.id == member).unwrap();
        unit.set_experience_rank(rank);
        unit.hp = unit.max_hit_points();
        assert!(game.board_specific_ship(member, army));
    }
    game.unit_by_id(army).unwrap().clone()
}

/// A chance in percent, to the tenth the audit gives.
fn assert_percent(chance: f64, expected: f64) {
    assert!(
        (chance * 100.0 - expected).abs() < 0.051,
        "{:.3}% is not {expected}%",
        chance * 100.0
    );
}

#[test]
fn a_fortified_spearman_behind_a_river_on_a_hill_city() {
    let (mut game, at) = world();
    game.tile_mut(at.0, at.1).terrain = Terrain::Hills;
    game.create_city(1, at.0, at.1);
    let city = game.cities.last_mut().unwrap();
    city.size = 8;
    city.buildings.push(Building::CITY_WALLS);
    game.tile_mut(FROM.0, FROM.1).river_edges = 1 << DIRECTION;
    let sword = unit(&game, HUMAN, UnitKind::Swordsman, 2, FROM);
    let spear = fortified(unit(&game, 1, UnitKind::Spearman, 1, at));

    let fight = game.fight(&sword, &spear, at.0, at.1);
    assert_eq!(fight.strengths(), (300, 500));
    assert_eq!(fight.odds(4, 3), 640);
    assert_percent(1.0 - 640.0 / 1024.0, 37.5);
    assert_percent(fight.forecast().win, 40.4);

    // Not across the river: 25% less.
    game.tile_mut(FROM.0, FROM.1).river_edges = 0;
    assert_eq!(game.fight(&sword, &spear, at.0, at.1).strengths().1, 450);
}

#[test]
fn an_army_of_three_elite_knights() {
    let (mut game, at) = world();
    let knights = army(&mut game, HUMAN, &[(UnitKind::Knight, 3); 3]);
    let pike = fortified(unit(&game, 1, UnitKind::Pikeman, 2, at));
    let fight = game.fight(&knights, &pike, at.0, at.1);
    assert_eq!(knights.hp, 15);
    assert_eq!(fight.strengths(), (600, 405));
    assert_eq!(fight.odds(15, 4), 412);
    assert_percent(1.0 - 412.0 / 1024.0, 59.8);
    let forecast = fight.forecast();
    assert!((forecast.win - 0.9998).abs() < 0.00006, "{forecast:?}");
}

#[test]
fn a_swordsman_against_a_fortified_spearman_on_four_tiles() {
    for (terrain, size, expected) in [
        (Terrain::Grassland, 0, 70.4),
        (Terrain::Hills, 0, 58.2),
        (Terrain::Grassland, 7, 55.5),
        (Terrain::Hills, 13, 36.0),
    ] {
        let (mut game, at) = world();
        game.tile_mut(at.0, at.1).terrain = terrain;
        if size > 0 {
            game.create_city(1, at.0, at.1);
            game.cities.last_mut().unwrap().size = size;
        }
        let sword = unit(&game, HUMAN, UnitKind::Swordsman, 2, FROM);
        let spear = fortified(unit(&game, 1, UnitKind::Spearman, 1, at));
        assert_percent(
            game.fight_forecast(&sword, &spear, at.0, at.1).win,
            expected,
        );
    }
}

#[test]
fn a_regent_swordsman_against_a_barbarian_warrior() {
    let (mut game, at) = world();
    game.game_rules.difficulty = Difficulty::Regent;
    let sword = unit(&game, HUMAN, UnitKind::Swordsman, 1, FROM);
    let id = game.spawn_unit(BARBARIANS, UnitKind::Warrior, at.0, at.1);
    let warrior = game.unit_by_id(id).unwrap().clone();
    let fight = game.fight(&sword, &warrior, at.0, at.1);
    assert_eq!(fight.strengths(), (900, 110));
    assert_eq!(fight.odds(3, 3), 111);
    assert_percent(1.0 - 111.0 / 1024.0, 89.2);

    // The same bonus defends us; a computer player always has Regent's.
    game.game_rules.difficulty = Difficulty::Chieftain;
    let ours = unit(&game, HUMAN, UnitKind::Swordsman, 1, at);
    let theirs = unit(&game, 1, UnitKind::Swordsman, 1, at);
    let raider = unit(&game, BARBARIANS, UnitKind::Warrior, 1, FROM);
    assert_eq!(
        game.fight(&raider, &ours, at.0, at.1).strengths(),
        (100, 2 * 910)
    );
    assert_eq!(
        game.fight(&raider, &theirs, at.0, at.1).strengths(),
        (100, 2 * 310)
    );
}

#[test]
fn a_veteran_horseman_at_even_odds_wins_retreats_or_dies() {
    let (game, at) = world();
    let horse = unit(&game, HUMAN, UnitKind::Horseman, 2, FROM);
    let spear = unit(&game, 1, UnitKind::Spearman, 1, at);
    let mut fight = game.fight(&horse, &spear, at.0, at.1);
    assert_eq!(
        fight.attacker_retreat,
        Some(RetreatOdds { own: 58, of: 100 })
    );
    assert_eq!(fight.defender_retreat, None);
    fight.defenders[0].strength = fight.attackers[0].strength;
    let forecast = fight.forecast();
    assert_percent(forecast.win, 62.0);
    assert_percent(forecast.attacker_retreats, 18.1);
    assert_percent(forecast.loss(), 19.9);
}

#[test]
fn round_odds_are_truncated_and_never_certain() {
    assert_eq!(round_odds(300, 500), 640);
    assert_eq!(round_odds(1, 1_000_000), 1023);
    assert_eq!(round_odds(1_000_000, 1), 1);
}

#[test]
fn an_armys_members_fight_in_turn_with_their_share_of_its_hit_points() {
    let (mut game, at) = world();
    let mixed = army(
        &mut game,
        HUMAN,
        &[
            (UnitKind::Spearman, 2),
            (UnitKind::Swordsman, 2),
            (UnitKind::Swordsman, 3),
        ],
    );
    assert_eq!(mixed.hp, 13);
    let spear = unit(&game, 1, UnitKind::Spearman, 1, at);
    let fight = game.fight(&mixed, &spear, at.0, at.1);
    // Total attack 7 adds 1 to each, whoever has fallen. The order is by
    // attack × hit points: 15, 12, 4.
    let side: Vec<_> = fight.attackers.iter().map(|f| (f.strength, f.hp)).collect();
    assert_eq!(side, [(400, 5), (400, 4), (200, 4)]);
    assert_eq!(fight.attacker(13).id, fight.attackers[0].id);
    assert_eq!(fight.attacker(8).id, fight.attackers[1].id);
    assert_eq!(fight.attacker(4).id, fight.attackers[2].id);
    assert_eq!(fight.attacker(1).id, fight.attackers[2].id);
}

#[test]
fn only_fast_units_retreat_and_never_barbarians_or_from_a_city() {
    let (mut game, at) = world();
    let retreats = |game: &Simulation, a: &Unit, d: &Unit| {
        let fight = game.fight(a, d, at.0, at.1);
        (
            fight.attacker_retreat.is_some(),
            fight.defender_retreat.is_some(),
        )
    };
    let horse = unit(&game, HUMAN, UnitKind::Horseman, 1, FROM);
    let sword = unit(&game, HUMAN, UnitKind::Swordsman, 1, FROM);
    let enemy_horse = unit(&game, 1, UnitKind::Horseman, 1, at);
    let spear = unit(&game, 1, UnitKind::Spearman, 1, at);
    let raider = unit(&game, BARBARIANS, UnitKind::Horseman, 1, at);
    assert_eq!(retreats(&game, &horse, &spear), (true, false));
    assert_eq!(retreats(&game, &sword, &enemy_horse), (false, true));
    assert_eq!(retreats(&game, &horse, &enemy_horse), (false, false));
    assert_eq!(retreats(&game, &sword, &spear), (false, false));
    assert_eq!(retreats(&game, &sword, &raider), (false, false));
    // A loaded Army moves one faster than its slowest member.
    let slow = army(&mut game, HUMAN, &[(UnitKind::Swordsman, 1)]);
    assert_eq!(retreats(&game, &slow, &spear), (true, false));
    assert_eq!(retreats(&game, &slow, &enemy_horse), (false, false));
    game.create_city(1, at.0, at.1);
    assert_eq!(retreats(&game, &sword, &enemy_horse), (false, false));
}

#[test]
fn the_forecast_is_what_battles_do() {
    const TRIALS: i32 = 3000;
    let (base, at) = world();
    let mut game = base.clone();
    game.sign_pact(HUMAN, 1, crate::sim::Pact::War);
    let horse = unit(&game, HUMAN, UnitKind::Horseman, 2, FROM);
    let spear = fortified(unit(&game, 1, UnitKind::Spearman, 1, at));
    let forecast = game.fight_forecast(&horse, &spear, at.0, at.1);
    let (mut won, mut retreated) = (0, 0);
    for _ in 0..TRIALS {
        game.units = vec![horse.clone(), spear.clone()].into();
        game.resolve_combat(horse.id, spear.id, at.0, at.1, None);
        match (game.unit_by_id(horse.id), game.unit_by_id(spear.id)) {
            (Some(_), None) => won += 1,
            (Some(_), Some(_)) => retreated += 1,
            _ => {}
        }
    }
    let close = |count: i32, chance: f64| {
        let rate = f64::from(count) / f64::from(TRIALS);
        assert!((rate - chance).abs() < 0.03, "{rate} against {chance}");
    };
    close(won, forecast.win);
    close(retreated, forecast.attacker_retreats);
}

#[test]
fn a_computer_nation_reckons_its_chance_round_by_round() {
    let side = |strength, hp| {
        vec![Fighter {
            id: UnitId::new(1),
            strength,
            hp,
        }]
    };
    let win = |attack: (i32, i32), defense: (i32, i32), shot| {
        Fight {
            attackers: side(attack.0, attack.1),
            defenders: side(defense.0, defense.1),
            attacker_retreat: None,
            defender_retreat: None,
        }
        .reckoned_win(shot)
    };
    // Exactly it would be 562: every step of the sum truncates.
    assert_eq!(win((300, 3), (270, 3), false), 574);
    assert!(win((300, 3), (270, 3), true) < win((300, 3), (270, 3), false));
    assert_eq!(win((300, 3), (0, 3), false), 1024);
    assert_eq!(win((0, 3), (200, 3), false), 0);
    // Above 16 hit points both sides are scaled down together.
    assert_eq!(
        win((300, 32), (300, 16), false),
        win((300, 16), (300, 8), false)
    );
}
