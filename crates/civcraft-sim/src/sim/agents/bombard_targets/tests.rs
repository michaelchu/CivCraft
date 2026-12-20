//! What computer nations' guns and aircraft fire at.

use super::*;
use crate::sim::{CityId, HUMAN, Pact, Terrain, UnitId, UnitKind};

const GUN: (i32, i32) = (14, 24);
const NEAR: (i32, i32) = (15, 24);
const FAR: (i32, i32) = (16, 24);

/// Grassland, an own city where the gun stands, and war on this landmass.
fn front(gun: UnitKind) -> (Simulation, UnitId) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
    }
    game.create_city(1, GUN.0, GUN.1);
    game.create_city(HUMAN, 26, 24);
    let target = game.cities[1].id;
    game.sign_pact(1, HUMAN, Pact::War);
    game.ai.memory.land_targets.insert((1, target));
    let id = game.spawn_unit(1, gun, GUN.0, GUN.1);
    (game, id)
}

fn best(game: &Simulation, id: UnitId) -> Option<(i32, i32)> {
    game.best_bombardment(game.unit_by_id(id).unwrap())
}

fn worth(game: &Simulation, id: UnitId, at: (i32, i32)) -> f64 {
    let unit = game.unit_by_id(id).unwrap();
    game.bombard_worth(unit, at, &game.marched_on(unit.owner))
}

fn enemy_city(game: &mut Simulation, at: (i32, i32), size: i32) -> CityId {
    game.create_city(HUMAN, at.0, at.1);
    let city = game.cities.last_mut().unwrap();
    city.size = size;
    city.id
}

#[test]
fn the_dearest_and_weakest_stack_in_range_is_hit() {
    let (mut game, gun) = front(UnitKind::Artillery);
    assert_eq!(best(&game, gun), None);
    let infantry = game.spawn_unit(HUMAN, UnitKind::Infantry, NEAR.0, NEAR.1);
    assert_eq!(best(&game, gun), Some(NEAR));
    // A Tank costs more and defends no better.
    game.spawn_unit(HUMAN, UnitKind::Tank, FAR.0, FAR.1);
    assert!(worth(&game, gun, FAR) > worth(&game, gun, NEAR));
    assert_eq!(best(&game, gun), Some(FAR));
    // One with a single hit point left cannot be hurt any more.
    game.units.retain(|unit| unit.kind != UnitKind::Tank);
    let infantry = game
        .units
        .iter_mut()
        .find(|unit| unit.id == infantry)
        .unwrap();
    infantry.hp = 1;
    assert_eq!(best(&game, gun), None);
}

#[test]
fn unseen_troops_are_known_to_computers_unless_invisible() {
    let (mut game, gun) = front(UnitKind::Artillery);
    for tile in &mut game.tiles {
        tile.known_by.set(1, false);
    }
    let target = game.spawn_unit(HUMAN, UnitKind::Infantry, FAR.0, FAR.1);
    assert_eq!(best(&game, gun), Some(FAR));
    // A person's nation goes by what it sees.
    let rival = game.spawn_unit(1, UnitKind::Infantry, 2, 10);
    assert!(!game.spots(HUMAN, game.unit_by_id(rival).unwrap()));
    assert!(game.spots(1, game.unit_by_id(target).unwrap()));
}

#[test]
fn works_are_wrecked_only_under_units_that_cannot_be_hurt() {
    let (mut game, gun) = front(UnitKind::Artillery);
    let tile = game.tile_mut(NEAR.0, NEAR.1);
    tile.owner = Some(HUMAN);
    tile.road = true;
    tile.mine = true;
    assert_eq!(best(&game, gun), None);
    game.spawn_unit(HUMAN, UnitKind::Worker, NEAR.0, NEAR.1);
    assert_eq!(worth(&game, gun, NEAR), 576.0);
    game.tile_mut(NEAR.0, NEAR.1).road = false;
    assert_eq!(worth(&game, gun, NEAR), 512.0);
    assert_eq!(best(&game, gun), Some(NEAR));
}

#[test]
fn guns_go_for_town_walls_and_aircraft_do_not() {
    for (kind, walls_first) in [(UnitKind::Artillery, true), (UnitKind::Bomber, false)] {
        let (mut game, gun) = front(kind);
        let town = enemy_city(&mut game, FAR, 4);
        assert_eq!(worth(&game, gun, FAR), 0.0, "nobody is in it");
        game.spawn_unit(HUMAN, UnitKind::Spearman, FAR.0, FAR.1);
        let open = worth(&game, gun, FAR);
        assert!(open >= 10.0);
        let at = game.city_index_by_id(town).unwrap();
        game.cities[at].buildings.push(Building::CITY_WALLS);
        assert_eq!(worth(&game, gun, FAR) > 1_000_000.0, walls_first);
        // Walls do nothing for a larger city.
        game.cities[at].size = 7;
        assert!(worth(&game, gun, FAR) < 1_000_000.0);
    }
}

#[test]
fn troops_in_the_open_matter_only_where_the_nation_has_a_fight() {
    let (mut game, gun) = front(UnitKind::Artillery);
    game.ai.memory.land_targets.clear();
    game.spawn_unit(HUMAN, UnitKind::Infantry, FAR.0, FAR.1);
    game.tile_mut(FAR.0, FAR.1).owner = None;
    assert_eq!(best(&game, gun), None);
    // They are on its land.
    game.tile_mut(FAR.0, FAR.1).owner = Some(1);
    assert_eq!(best(&game, gun), Some(FAR));
}
