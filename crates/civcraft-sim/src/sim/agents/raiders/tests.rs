//! Who raids, and what for.

use super::*;
use crate::sim::{Building, CityId, HUMAN, Pact, Resource, Tech, Terrain, UnitKind};

const HOME: (i32, i32) = (10, 24);
const TOWN: (i32, i32) = (30, 24);

/// War on open ground. The enemy town has a road to Iron.
fn war() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for tile in &mut game.tiles {
        tile.owner = None;
        tile.resource = None;
        tile.road = false;
        tile.river = false;
        tile.river_edges = 0;
        tile.hut = false;
        tile.known_by.fill(true);
    }
    for player in &mut game.players {
        player.known = Tech::all().collect();
    }
    game.create_city(1, HOME.0, HOME.1);
    game.create_city(HUMAN, TOWN.0, TOWN.1);
    game.cities[1].buildings.push(Building::PALACE);
    put(&mut game, HUMAN, UnitKind::Spearman, TOWN);
    game.sign_pact(1, HUMAN, Pact::War);
    game.make_diplomatic_contact(1, HUMAN);
    resource(&mut game, Resource::Iron, Terrain::Hills, 28);
    game
}

/// Puts a resource west of the town, with a road from the town to it.
fn resource(game: &mut Simulation, resource: Resource, terrain: Terrain, x: i32) {
    for x in x..=TOWN.0 {
        let tile = game.tile_mut(x, TOWN.1);
        tile.road = true;
        tile.owner = Some(HUMAN);
    }
    let tile = game.tile_mut(x, TOWN.1);
    tile.terrain = terrain;
    tile.resource = Some(resource);
}

fn put(game: &mut Simulation, owner: usize, kind: UnitKind, at: (i32, i32)) -> UnitId {
    game.spawn_unit(owner, kind, at.0, at.1)
}

fn refill(game: &mut Simulation) {
    let rates: Vec<i32> = game
        .units
        .iter()
        .map(|unit| game.unit_move_rate(unit))
        .collect();
    for (unit, rate) in game.units.iter_mut().zip(rates) {
        unit.moves_left = rate;
        unit.attacked = false;
    }
}

fn raid(game: &mut Simulation, id: UnitId) -> bool {
    let unit = game.unit_by_id(id).unwrap().clone();
    game.goes_raiding(&unit)
}

fn march_on(game: &mut Simulation, city: Option<CityId>) {
    game.ai.memory.land_targets = city.map(|city| (1, city)).into_iter().collect();
}

#[test]
fn a_landmass_with_a_city_to_take_has_one_raider_or_two_defenders() {
    let mut game = war();
    let at = (20, 24);
    let units: Vec<UnitId> = [
        UnitKind::Spearman,
        UnitKind::Horseman,
        UnitKind::Spearman,
        UnitKind::Spearman,
    ]
    .into_iter()
    .map(|kind| put(&mut game, 1, kind, at))
    .collect();
    march_on(&mut game, None);
    assert!(!raid(&mut game, units[0]));
    let town = game.cities[1].id;
    march_on(&mut game, Some(town));
    assert!(raid(&mut game, units[0]));
    // An attacker goes only as the first, a defender also as the second.
    assert!(!raid(&mut game, units[1]));
    assert!(raid(&mut game, units[2]));
    assert!(!raid(&mut game, units[3]));
    assert_eq!(game.ai.memory.raiders, [units[0], units[2]].into());
}

#[test]
fn a_raider_goes_to_the_resource_and_wrecks_it() {
    let mut game = war();
    let town = game.cities[1].id;
    march_on(&mut game, Some(town));
    let raider = put(&mut game, 1, UnitKind::Horseman, (24, 24));
    assert!(raid(&mut game, raider));
    for _ in 0..4 {
        refill(&mut game);
        if !game.raids(raider) {
            break;
        }
    }
    let unit = game.unit_by_id(raider).unwrap();
    assert_eq!((unit.x, unit.y), (28, 24));
    assert!(unit.work_left > 0 || !game.tile(28, 24).road);
}

#[test]
fn a_luxury_counts_four_times_as_far_and_a_guarded_tile_not_at_all() {
    let mut game = war();
    resource(&mut game, Resource::Wine, Terrain::Grassland, 26);
    let raider = put(&mut game, 1, UnitKind::Horseman, (23, 24));
    let unit = game.unit_by_id(raider).unwrap().clone();
    let land = game.landmass(23, 24).unwrap();
    let goal = |game: &Simulation| game.raided_tile(&unit, land).map(|(at, _)| at);
    assert_eq!(goal(&game), Some((28, 24)));
    put(&mut game, HUMAN, UnitKind::Spearman, (28, 24));
    assert_eq!(goal(&game), Some((26, 24)));
    // Nor one that supplies nobody.
    game.tile_mut(27, 24).road = false;
    assert_eq!(goal(&game), None);
}

#[test]
fn a_raider_fights_only_what_it_cannot_lose_to() {
    let mut game = war();
    let raider = put(&mut game, 1, UnitKind::Horseman, (20, 24));
    let worker = put(&mut game, HUMAN, UnitKind::Worker, (21, 24));
    let unit = game.unit_by_id(raider).unwrap().clone();
    let land = game.landmass(20, 24).unwrap();
    assert!(game.wins_for_sure(&unit, land));
    assert!(game.unit_by_id(worker).is_none_or(|unit| unit.owner == 1));
    let mut game = war();
    put(&mut game, 1, UnitKind::Horseman, (20, 24));
    put(&mut game, HUMAN, UnitKind::Spearman, (21, 24));
    assert!(!game.wins_for_sure(&unit, land));
}
