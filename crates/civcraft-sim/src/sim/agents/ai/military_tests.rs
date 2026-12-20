//! Regression tests for ai behavior, including edge cases and interactions with the simulation.

use super::*;
use crate::sim::{CityId, UnitId};
use crate::sim::{HUMAN, Pact, Resource, Tech, Terrain, offset_native_by_map};

impl Simulation {
    pub(crate) fn ai_ground_invasion_fixture(&mut self) -> (UnitId, UnitId, CityId) {
        self.units.clear();
        self.cities.clear();
        self.ai.memory.ground_targets.clear();
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Grassland;
            tile.river = false;
            tile.road = false;
            tile.railroad = false;
            tile.base = None;
            tile.hut = false;
            tile.known_by.set(1, true);
        }
        self.sign_pact(1, HUMAN, Pact::War);
        let home = (10, 24);
        let front = offset_native_by_map(home.0, home.1, 6, 0);
        self.players[1]
            .known
            .extend([Tech::AMPHIBIOUS_WARFARE, Tech::REPLACEABLE_PARTS]);
        self.tile_mut(home.0, home.1).terrain = Terrain::Forest;
        self.tile_mut(home.0, home.1).resource = Some(Resource::Rubber);
        self.create_city(1, home.0, home.1);
        self.create_city(HUMAN, front.0, front.1);
        let city = self.cities.last().unwrap().id;
        self.spawn_unit(1, UnitKind::Warrior, home.0, home.1);
        let bomber = self.spawn_unit(1, UnitKind::Fighter, home.0, home.1);
        let departure = offset_native_by_map(home.0, home.1, 1, 0);
        let infantry = self.spawn_unit(1, UnitKind::Marine, departure.0, departure.1);
        self.spawn_unit(HUMAN, UnitKind::Warrior, front.0, front.1);
        self.units.last_mut().unwrap().hp = 2;
        self.set_random_seed(1);
        self.choose_land_targets(1);
        (infantry, bomber, city)
    }
}
#[test]
fn imported_naval_speeds_and_sea_legality_are_used_without_asserting_ai_ranking() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let destroyer = UnitKind::Destroyer.stats();
    let nuclear_sub = UnitKind::NuclearSubmarine.stats();
    assert_eq!(
        (destroyer.attack, destroyer.defense, destroyer.moves),
        (12, 8, 8)
    );
    assert_eq!(
        (nuclear_sub.attack, nuclear_sub.defense, nuclear_sub.moves),
        (8, 4, 5)
    );
    assert!(destroyer.moves > nuclear_sub.moves);

    let start = (10, 24);
    let next = offset_native_by_map(start.0, start.1, 1, 0);
    game.tile_mut(start.0, start.1).terrain = Terrain::Sea;
    game.tile_mut(next.0, next.1).terrain = Terrain::Sea;
    let id = game.spawn_unit(HUMAN, UnitKind::Destroyer, start.0, start.1);
    let ship = game.unit_by_id(id).unwrap().clone();
    assert!(game.movement_cost_for(&ship, next.0, next.1).is_some());
}

#[test]
fn distant_ground_missions_do_not_assume_a_one_way_air_sortie_is_recoverable() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (infantry, fighter, city) = game.ai_ground_invasion_fixture();
    assert!(game.ai.memory.land_targets.contains(&(1, city)));
    let target = game.city_by_id(city).unwrap();
    let unit = game.unit_by_id(infantry).unwrap();
    assert!(
        game.map_wrap
            .step_distance(unit.x, unit.y, target.x, target.y)
            > unit.kind.stats().moves
    );

    let plane = game.unit_by_id(fighter).unwrap();
    let home = game
        .cities
        .iter()
        .find(|base| base.owner == plane.owner && (base.x, base.y) == (plane.x, plane.y))
        .unwrap();
    let outbound = game
        .map_wrap
        .step_distance(home.x, home.y, target.x, target.y);
    let return_leg = game
        .map_wrap
        .step_distance(target.x, target.y, home.x, home.y);
    assert_eq!(plane.kind.operational_range(), 6);
    assert_eq!(outbound, 6);
    assert!(outbound + return_leg > i32::from(plane.kind.fuel_capacity()));
}

#[test]
fn defender_buildability_uses_imported_technology_and_connected_resources() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].known = vec![Tech::GUNPOWDER];
    let saltpeter = offset_native_by_map(10, 24, 1, 0);
    {
        let tile = game.tile_mut(saltpeter.0, saltpeter.1);
        tile.terrain = Terrain::Hills;
        tile.owner = Some(HUMAN);
        tile.resource = Some(Resource::Saltpeter);
        tile.road = true;
    }
    assert!(game.unit_buildable(&game.cities[0], UnitKind::Musketman));
    game.tile_mut(saltpeter.0, saltpeter.1).road = false;
    assert!(!game.unit_buildable(&game.cities[0], UnitKind::Musketman));
    game.tile_mut(saltpeter.0, saltpeter.1).road = true;
    game.players[HUMAN].known.clear();
    assert!(!game.unit_buildable(&game.cities[0], UnitKind::Musketman));
    let musket = UnitKind::Musketman.stats();
    assert_eq!(
        (musket.cost, musket.attack, musket.defense, musket.moves),
        (60, 2, 4, 1)
    );
}

#[test]
fn roads_reduce_legal_reinforcement_move_cost_and_grave_danger_is_observable() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let home = (10, 24);
    let front = offset_native_by_map(home.0, home.1, 3, 0);
    game.create_city(1, home.0, home.1);
    let actor_id = game.spawn_unit(1, UnitKind::Marine, home.0, home.1);
    let enemy = offset_native_by_map(home.0, home.1, 4, 0);
    game.spawn_unit(HUMAN, UnitKind::Cavalry, enemy.0, enemy.1);
    let actor = game.unit_by_id(actor_id).unwrap().clone();
    let (x, y) = offset_native_by_map(home.0, home.1, 1, 0);
    let unroaded = game.movement_cost_for(&actor, x, y).unwrap();
    for step in 0..=3 {
        let pos = offset_native_by_map(home.0, home.1, step, 0);
        game.tile_mut(pos.0, pos.1).road = true;
    }
    let roaded = game.movement_cost_for(&actor, x, y).unwrap();
    assert!(roaded < unroaded);
    assert!(game.movement_cost_for(&actor, front.0, front.1).is_some());
}

#[test]
fn planning_renews_land_orders_but_keeps_loaded_transports_until_peace() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let (marine, _, target) = game.ai_ground_invasion_fixture();
    game.tile_mut(10, 20).terrain = Terrain::Sea;
    let boat = game.spawn_unit(1, UnitKind::Transport, 10, 20);
    game.spawn_unit(1, UnitKind::Marine, 10, 20);
    game.units.last_mut().unwrap().transport = Some(boat);
    game.ai
        .memory
        .ground_targets
        .extend([(marine, target), (boat, target)]);
    game.prune_march_orders(1);
    assert_eq!(game.ai.memory.ground_targets.get(&boat), Some(&target));
    assert!(!game.ai.memory.ground_targets.contains_key(&marine));
    game.sign_pact(1, HUMAN, Pact::Peace);
    game.prune_march_orders(1);
    assert!(!game.ai.memory.ground_targets.contains_key(&boat));
}
