use super::*;
use crate::sim::{Resource, Tech, Terrain};

const OWNER: usize = 1;

/// Two cities of a computer on one road, on open grassland.
fn game() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.diplomacy.relations.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.owner = None;
        tile.river = false;
        tile.resource = None;
        tile.road = false;
        tile.railroad = false;
        tile.pollution = false;
        tile.fallout = false;
        tile.hut = false;
        tile.base = None;
        tile.known_by.set(OWNER, true);
    }
    game.players[OWNER].known.clear();
    game.players[OWNER].known.push(Tech::BRONZE_WORKING);
    let mut at = (20, 20);
    game.create_city(OWNER, at.0, at.1);
    for _ in 0..4 {
        at = east(&game, at, 1);
        game.tile_mut(at.0, at.1).road = true;
    }
    game.create_city(OWNER, at.0, at.1);
    for tile in &mut game.tiles {
        tile.owner = None;
    }
    game
}

fn east(game: &Simulation, mut at: (i32, i32), steps: i32) -> (i32, i32) {
    for _ in 0..steps {
        at = game.map_wrap.eight_way_neighbor(at.0, at.1, 2).unwrap();
    }
    at
}

fn job(game: &Simulation, worker: crate::sim::UnitId) -> Option<((i32, i32), WorkKind)> {
    let actor = game.unit_by_id(worker).unwrap().clone();
    game.colony_job(&actor, true)
        .or_else(|| game.colony_job(&actor, false))
        .map(|plan| (plan.destination, plan.activity))
}

#[test]
fn a_colony_gets_its_road_then_a_fortress_then_itself() {
    let mut game = game();
    let (near, site) = (east(&game, (20, 20), 5), east(&game, (20, 20), 6));
    game.tile_mut(site.0, site.1).resource = Some(Resource::Horses);
    game.players[OWNER].known.extend([Tech::HORSEBACK_RIDING]);
    let worker = game.spawn_unit(OWNER, UnitKind::Worker, near.0, near.1);
    if !game.resource_visible_to(OWNER, Resource::Horses) {
        game.players[OWNER].known = Tech::all().collect();
    }
    assert_eq!(job(&game, worker), Some((near, WorkKind::Road)));
    for (x, y) in [near, site] {
        game.tile_mut(x, y).road = true;
    }
    game.players[OWNER].known.push(Tech::CONSTRUCTION);
    let fort = WorkKind::BuildBase(Base::Fortress);
    assert_eq!(job(&game, worker), Some((site, fort)));
    game.tile_mut(site.0, site.1).base = Some(Base::Fortress);
    assert_eq!(job(&game, worker), Some((site, WorkKind::Colony)));

    // A nation with one city here founds no colony.
    game.cities.pop();
    game.rebuild_city_ownership();
    assert_ne!(
        job(&game, worker).map(|(_, kind)| kind),
        Some(WorkKind::Colony)
    );
}

/// The worked example: a hill beside three tiles that are not ours scores
/// 1350, a fifth of it with our tower three tiles away, and nothing within
/// that tower's range.
#[test]
fn radar_towers_keep_their_distance() {
    let mut game = game();
    let at = (30, 40);
    let around: Vec<_> = game.map_wrap.eight_way_neighbors(at.0, at.1).collect();
    for &(x, y) in &around[3..] {
        game.tile_mut(x, y).owner = Some(OWNER);
    }
    game.tile_mut(at.0, at.1).terrain = Terrain::Hills;
    let score = |game: &Simulation| game.radar_tower_score(OWNER, at);
    assert_eq!(score(&game), Some(1350));
    for (steps, expected) in [(2, None), (3, Some(270)), (4, Some(675)), (5, Some(1350))] {
        let mut game = game.clone();
        let tower = east(&game, at, steps);
        game.tile_mut(tower.0, tower.1).base = Some(Base::RadarTower);
        game.structures.insert(tower, OWNER);
        assert_eq!(score(&game), expected, "{steps} tiles away");
    }
}

/// One tile that joins lands of 49 and 49 tiles is a pass. With nine on one
/// side it is not, and neither is open land.
#[test]
fn a_narrow_pass_parts_two_lands() {
    let pass = (30, 40);
    assert!(!game().is_narrow_pass(pass));
    for (reach, expected) in [(3, true), (1, false)] {
        let mut game = game();
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Sea;
        }
        game.tile_mut(pass.0, pass.1).terrain = Terrain::Grassland;
        for (direction, reach) in [(3, 3), (7, reach)] {
            let mut center = pass;
            for _ in 0..=reach {
                center = game
                    .map_wrap
                    .eight_way_neighbor(center.0, center.1, direction)
                    .unwrap();
            }
            for (x, y, _) in game.map_wrap.tiles_within_steps(center.0, center.1, reach) {
                game.tile_mut(x, y).terrain = Terrain::Grassland;
            }
            game.tile_mut(center.0, center.1).terrain = Terrain::Grassland;
        }
        assert_eq!(game.is_narrow_pass(pass), expected, "{reach}");
    }
}

/// On the pass a defending unit holds, the Worker builds once nothing else
/// is left.
#[test]
fn a_held_pass_gets_a_fortress() {
    let mut game = game();
    let pass = (30, 40);
    game.players[OWNER].known.push(Tech::CONSTRUCTION);
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Sea;
    }
    for direction in [3, 7] {
        let mut center = pass;
        for _ in 0..4 {
            center = game
                .map_wrap
                .eight_way_neighbor(center.0, center.1, direction)
                .unwrap();
        }
        for (x, y, _) in game.map_wrap.tiles_within_steps(center.0, center.1, 3) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.tile_mut(center.0, center.1).terrain = Terrain::Grassland;
    }
    let tile = game.tile_mut(pass.0, pass.1);
    tile.terrain = Terrain::Grassland;
    tile.owner = Some(OWNER);
    tile.road = true;
    let worker = game.spawn_unit(OWNER, UnitKind::Worker, pass.0, pass.1);
    let pass_job = |game: &Simulation| {
        let actor = game.unit_by_id(worker).unwrap().clone();
        game.pass_job(&actor)
            .map(|plan| (plan.destination, plan.activity))
    };
    assert_eq!(pass_job(&game), None, "nobody holds it");
    game.spawn_unit(OWNER, UnitKind::Spearman, pass.0, pass.1);
    let fort = WorkKind::BuildBase(Base::Fortress);
    assert_eq!(pass_job(&game), Some((pass, fort)));
}

#[test]
fn an_idle_worker_joins_its_city() {
    let mut game = game();
    let worker = game.spawn_unit(OWNER, UnitKind::Worker, 20, 20);
    let size = game.cities[0].size;
    let actor = game.unit_by_id(worker).unwrap().clone();
    let fits = game.can_join_city(&actor, &game.cities[0]);
    game.retire_worker(&actor);
    assert_eq!(game.unit_by_id(worker).is_none(), fits);
    assert_eq!(game.cities[0].size, size + i32::from(fits));
    assert!(fits, "a new city has room and food");
}
