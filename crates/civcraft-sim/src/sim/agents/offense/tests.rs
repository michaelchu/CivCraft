//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::Tech;
use crate::sim::{Government, HUMAN, Pact, Terrain, offset_native_by_map};
fn island_fixture() -> (Simulation, City, Unit, (i32, i32)) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.prune_unit_ai_state();
    game.players[1].known = vec![Tech::WARRIOR_CODE];
    game.players[1].government = Government::DESPOTISM;
    // Coast, so a Galley may cross it before Astronomy (see sea_hazard).
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Coast;
        tile.known_by.fill(true);
        tile.owner = None;
        tile.hut = false;
        tile.resource = None;
        tile.river = false;
        tile.base = None;
    }
    let home = (10, 24);
    let enemy = offset_native_by_map(home.0, home.1, 8, 0);
    let beach = offset_native_by_map(enemy.0, enemy.1, -1, 0);
    for (x, y) in [home, enemy, beach] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
    }
    game.create_city(1, home.0, home.1);
    game.create_city(HUMAN, enemy.0, enemy.1);
    game.sign_pact(1, HUMAN, Pact::War);
    let city = game.cities[0].clone();
    game.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
    let mut seed = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Archer, home.0, home.1);
    seed.home_city = Some(city.id);
    seed.set_experience_rank(1);
    (game, city, seed, enemy)
}

#[test]
fn a_distant_city_remains_a_production_fallback_only() {
    let (mut game, city, mut attacker, enemy) = island_fixture();
    game.flatten_terrain(Terrain::Grassland);
    game.spawn_unit(HUMAN, UnitKind::Spearman, enemy.0, enemy.1);
    (attacker.x, attacker.y) = offset_native_by_map(enemy.0, enemy.1, -16, 0);
    let fallback = game.offensive_target(&city, &attacker).unwrap();
    assert_eq!(fallback.city, Some(game.cities[1].id));
    assert_eq!(fallback.want, 0.0);

    attacker.id = game.spawn_unit(attacker.owner, attacker.kind, attacker.x, attacker.y);
    assert!(game.offensive_target(&city, &attacker).is_none());
}

#[test]
fn combined_ferry_search_finds_remote_boat_but_seed_rejects_an_unreachable_rendezvous() {
    let (mut game, city, seed, _) = island_fixture();
    let sea = offset_native_by_map(seed.x, seed.y, 4, 0);
    let boat_id = game.spawn_unit(1, UnitKind::Galleon, sea.0, sea.1);
    let boat = game
        .offensive_find_ferry(&seed)
        .expect("sea EC search reaches remote ferry");
    assert_eq!(boat.id, boat_id);
    let mut walk = NormalPaths::attack_map(&game, &seed);
    assert!(walk.position_turn(&game, boat.x, boat.y).is_none());
    assert!(
        game.offensive_target(&city, &seed).is_none(),
        "seed cannot board remote ship"
    );
}

#[test]
fn literal_c_kill_desire_and_amortization_vectors_preserve_float_assignments() {
    // Literal extracted native expressions compiled as C (float adv_want,
    // double pow, MORT24), not values calculated by the Rust routine.
    assert_eq!(kill_desire(80.25, 1600, 40, 625, 3).to_bits(), 1153282254);
    assert_eq!(kill_desire(30.0, 400, 20, 225, 1).to_bits(), 1129054208);
    assert_eq!(
        Simulation::amortize_attack(1234.5, 7, 0, 1).to_bits(),
        1147477144
    );
}

#[test]
fn a_live_attacker_can_use_an_existing_ferry_but_cannot_plan_with_a_hypothetical_one() {
    let (mut game, city, mut attacker, enemy) = island_fixture();
    let planned = game.offensive_target(&city, &attacker).unwrap();
    assert_eq!(planned.ferry.unwrap().id, UnitId::VIRTUAL);
    attacker.id = game.spawn_unit(1, attacker.kind, city.x, city.y);
    assert!(game.offensive_target(&city, &attacker).is_none());
    let ship = game.spawn_unit(1, UnitKind::Galleon, city.x, city.y);
    let target = game.offensive_target(&city, &attacker).unwrap();
    assert_eq!((target.x, target.y), enemy);
    assert_eq!(target.ferry.unwrap().id, ship);
}
