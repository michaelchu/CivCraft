//! Civ III's Worker choices (`0x45ea70`, `0x437630`, `0x437d60`, `0x42d390`).

use super::*;
use crate::sim::{Government, Terrain, UnitId};

const OWNER: usize = 1;
const HOME: (i32, i32) = (20, 20);

fn step(game: &Simulation, at: (i32, i32), direction: usize) -> (i32, i32) {
    game.map_wrap
        .eight_way_neighbor(at.0, at.1, direction)
        .unwrap()
}

fn along(game: &Simulation, mut at: (i32, i32), steps: i32) -> (i32, i32) {
    for _ in 0..steps {
        at = step(game, at, 3);
    }
    at
}

fn known(game: &mut Simulation) {
    for tile in &mut game.tiles {
        tile.known_by.set(OWNER, true);
    }
}

/// A computer's city on watered grassland.
fn town() -> Simulation {
    let mut game = game();
    for tile in &mut game.tiles {
        tile.river = true;
    }
    known(&mut game);
    game.create_city(OWNER, HOME.0, HOME.1);
    game.players[OWNER].known.clear();
    game.players[OWNER].known.push(Tech::BRONZE_WORKING);
    game
}

/// Gives the computer every tile of land.
fn own_land(game: &mut Simulation) {
    for tile in &mut game.tiles {
        if !tile.terrain.is_water() {
            tile.owner = Some(OWNER);
        }
    }
}

/// Sea all round a strip of the given length from the city, two tiles of it
/// inside the radius.
fn strip(length: i32) -> Simulation {
    let mut game = town();
    let land: Vec<_> = (0..=length)
        .map(|steps| along(&game, HOME, steps))
        .collect();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Sea;
        tile.river = false;
    }
    for &(x, y) in &land {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
    }
    own_land(&mut game);
    game
}

fn finish(game: &mut Simulation, (x, y): (i32, i32)) {
    let tile = game.tile_mut(x, y);
    tile.road = true;
    tile.mine = true;
}

fn worker(game: &mut Simulation, at: (i32, i32)) -> (UnitId, Unit) {
    let id = game.spawn_unit(OWNER, UnitKind::Worker, at.0, at.1);
    (id, game.unit_by_id(id).unwrap().clone())
}

#[test]
fn a_tile_is_cleaned_then_roaded_then_irrigated() {
    let mut game = town();
    let at = along(&game, HOME, 1);
    let (_, actor) = worker(&mut game, at);
    game.tile_mut(at.0, at.1).terrain = Terrain::Plains;
    game.tile_mut(at.0, at.1).pollution = true;
    let pollution = WorkKind::Clean(Contamination::Pollution);
    assert_eq!(game.job_on_tile(&actor, at), Some(pollution));
    game.tile_mut(at.0, at.1).pollution = false;
    assert_eq!(game.job_on_tile(&actor, at), Some(WorkKind::Road));
    game.tile_mut(at.0, at.1).road = true;
    let irrigation = WorkKind::Irrigation;
    assert_eq!(game.job_on_tile(&actor, at), Some(irrigation));
    game.tile_mut(at.0, at.1).irrigation = true;
    assert_eq!(game.job_on_tile(&actor, at), None);
}

#[test]
fn open_grassland_takes_turns_and_wheat_is_mined() {
    let mut game = town();
    let odd = step(&game, HOME, 1);
    let even = step(&game, HOME, 2);
    assert_eq!((odd.1.rem_euclid(2), even.1.rem_euclid(2)), (1, 0));
    let (_, actor) = worker(&mut game, even);
    let choice = |game: &mut Simulation, at: (i32, i32)| {
        let mut probe = actor.clone();
        (probe.x, probe.y) = at;
        game.irrigate_or_mine(&probe)
    };
    for government in [Government::DESPOTISM, Government::MONARCHY] {
        game.players[OWNER].government = government;
        assert_eq!(choice(&mut game, odd), Some(WorkKind::Irrigation));
        // All four neighbours of an even row would be irrigated.
        assert_eq!(choice(&mut game, even), Some(WorkKind::Mine));
    }
    for side in [1, 3] {
        let (x, y) = step(&game, even, side);
        game.tile_mut(x, y).mine = true;
    }
    assert_eq!(choice(&mut game, even), Some(WorkKind::Irrigation));
    game.tile_mut(odd.0, odd.1).resource = Some(Resource::Wheat);
    assert_eq!(choice(&mut game, odd), Some(WorkKind::Mine));
    // Without water a mine is all there is.
    game.tile_mut(odd.0, odd.1).resource = None;
    game.tile_mut(odd.0, odd.1).terrain = Terrain::Hills;
    assert_eq!(choice(&mut game, odd), Some(WorkKind::Mine));
}

#[test]
fn forest_is_cleared_where_it_pays_and_never_planted() {
    let mut game = town();
    game.players[OWNER].known = Tech::all().collect();
    let at = along(&game, HOME, 1);
    let (_, actor) = worker(&mut game, at);
    game.tile_mut(at.0, at.1).river = false;
    let job = |game: &mut Simulation, terrain| {
        game.tile_mut(at.0, at.1).terrain = terrain;
        game.job_on_tile(&actor, at)
    };
    let road = Some(WorkKind::Road);
    for bare in [Terrain::Tundra, Terrain::Grassland, Terrain::Plains] {
        assert_eq!(job(&mut game, bare), road);
    }
    let clear = Some(WorkKind::Cultivate);
    assert_eq!(job(&mut game, Terrain::Jungle), clear);
    assert_eq!(job(&mut game, Terrain::Marsh), clear);
    // Rubber grows only under trees here, so those stay.
    game.tile_mut(at.0, at.1).resource = Some(Resource::Rubber);
    assert_eq!(job(&mut game, Terrain::Jungle), road);
}

#[test]
fn the_better_finished_tile_wins_however_far() {
    let mut game = strip(2);
    let (near, far) = (along(&game, HOME, 1), along(&game, HOME, 2));
    game.tile_mut(near.0, near.1).terrain = Terrain::Plains;
    game.tile_mut(far.0, far.1).terrain = Terrain::Hills;
    // Water for the city, or its first irrigation would count twice.
    game.tile_mut(HOME.0, HOME.1).river = true;
    // A despot would lose the hill's third shield and tie it with the plains.
    game.players[OWNER].government = Government::MONARCHY;
    let (_, actor) = worker(&mut game, HOME);
    let city = game.cities[0].clone();
    assert_eq!(
        game.home_tile(&actor, &city, true),
        Some((far, WorkKind::Road))
    );
}

#[test]
fn two_workers_share_a_tile_and_the_third_goes_on() {
    let mut game = strip(2);
    let (first, second) = (along(&game, HOME, 1), along(&game, HOME, 2));
    let city = game.cities[0].clone();
    let (_, actor) = worker(&mut game, HOME);
    let chosen = game.home_tile(&actor, &city, false).unwrap().0;
    let other = if chosen == first { second } else { first };
    worker(&mut game, chosen);
    assert_eq!(game.home_tile(&actor, &city, false).unwrap().0, chosen);
    worker(&mut game, chosen);
    assert_eq!(game.home_tile(&actor, &city, false).unwrap().0, other);
}

#[test]
fn no_unworked_tile_once_enough_are_finished() {
    let mut game = strip(4);
    for steps in 1..=2 {
        let at = along(&game, HOME, steps);
        finish(&mut game, at);
    }
    // The fourth step is outside the city's radius.
    let at = along(&game, HOME, 3);
    game.tile_mut(at.0, at.1).terrain = Terrain::Sea;
    let spare = step(&game, HOME, 1);
    game.tile_mut(spare.0, spare.1).terrain = Terrain::Grassland;
    game.tile_mut(spare.0, spare.1).owner = Some(OWNER);
    let third = step(&game, HOME, 7);
    game.tile_mut(third.0, third.1).terrain = Terrain::Grassland;
    game.tile_mut(third.0, third.1).owner = Some(OWNER);
    finish(&mut game, third);
    game.cities[0].worked_tiles.clear();
    let city = game.cities[0].clone();
    let (_, actor) = worker(&mut game, HOME);
    // Size 1 in the capital has use for three; three are finished.
    assert!(game.home_tile(&actor, &city, true).is_some());
    let fourth = step(&game, HOME, 5);
    game.tile_mut(fourth.0, fourth.1).terrain = Terrain::Grassland;
    game.tile_mut(fourth.0, fourth.1).owner = Some(OWNER);
    finish(&mut game, fourth);
    assert_eq!(game.home_tile(&actor, &city, true), None);
    assert!(game.home_tile(&actor, &city, false).is_some());
}

#[test]
fn a_resource_inside_the_borders_is_hooked_up_first() {
    let mut game = town();
    let ivory = along(&game, HOME, 1);
    game.tile_mut(ivory.0, ivory.1).resource = Some(Resource::Ivory);
    game.tile_mut(ivory.0, ivory.1).terrain = Terrain::Plains;
    let polluted = step(&game, HOME, 1);
    game.tile_mut(polluted.0, polluted.1).pollution = true;
    game.cities[0].worked_tiles = vec![polluted];
    let (_, actor) = worker(&mut game, HOME);
    let plan = game.worker_plan(&actor).unwrap();
    assert_eq!((plan.destination, plan.activity), (ivory, WorkKind::Road));
    // Hooked up, so the pollution is next.
    game.tile_mut(ivory.0, ivory.1).road = true;
    let plan = game.worker_plan(&actor).unwrap();
    assert_eq!(plan.destination, polluted);
}

#[test]
fn finished_cities_are_linked_by_road() {
    let mut game = strip(6);
    let other = along(&game, HOME, 6);
    game.create_city(OWNER, other.0, other.1);
    for steps in [1, 2, 4, 5] {
        let at = along(&game, HOME, steps);
        finish(&mut game, at);
        game.tile_mut(at.0, at.1).owner = Some(OWNER);
    }
    let gap = along(&game, HOME, 3);
    game.tile_mut(gap.0, gap.1).owner = None;
    let (_, actor) = worker(&mut game, HOME);
    let plan = game.worker_plan(&actor).unwrap();
    assert_eq!((plan.destination, plan.activity), (gap, WorkKind::Road));
}

#[test]
fn a_worker_moves_on_to_a_city_that_needs_it() {
    let mut game = strip(9);
    let other = along(&game, HOME, 8);
    game.create_city(OWNER, other.0, other.1);
    own_land(&mut game);
    for steps in 1..=7 {
        let at = along(&game, HOME, steps);
        finish(&mut game, at);
        game.tile_mut(at.0, at.1).irrigation = false;
    }
    let (id, _) = worker(&mut game, HOME);
    let new = game.cities[1].id;
    game.run_ai_worker_phase(OWNER);
    assert_eq!(game.unit_by_id(id).unwrap().home_city, Some(new));
}

#[test]
fn an_enemy_three_tiles_off_sends_a_worker_running() {
    let mut game = town();
    game.sign_pact(HUMAN, OWNER, Pact::War);
    let near = along(&game, HOME, 3);
    let enemy = game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    assert!(game.worker_in_danger(OWNER, HOME));
    // An escort does not reassure it.
    game.spawn_unit(OWNER, UnitKind::Spearman, HOME.0, HOME.1);
    assert!(game.worker_in_danger(OWNER, HOME));
    let far = along(&game, HOME, 4);
    let enemy = game.units.iter_mut().find(|unit| unit.id == enemy).unwrap();
    (enemy.x, enemy.y) = far;
    assert!(!game.worker_in_danger(OWNER, HOME));
}

#[test]
fn a_computer_worker_caught_far_from_home_is_given_up() {
    let mut game = town();
    game.sign_pact(HUMAN, OWNER, Pact::War);
    let out = along(&game, HOME, 7);
    for tile in &mut game.tiles {
        tile.owner = None;
    }
    let (id, _) = worker(&mut game, out);
    let near = along(&game, out, 2);
    game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    game.run_ai_worker_phase(OWNER);
    assert!(game.unit_by_id(id).is_none());
}

#[test]
fn an_idle_computer_worker_is_disbanded_when_the_city_is_full() {
    let mut game = strip(0);
    game.cities[0].size = game.city_size_limit(&game.cities[0]);
    let size = game.cities[0].size;
    let (id, _) = worker(&mut game, HOME);
    game.run_ai_worker_phase(OWNER);
    assert!(game.unit_by_id(id).is_none());
    assert_eq!(game.cities[0].size, size);
}

#[test]
fn a_persons_idle_worker_fortifies_in_its_city() {
    let mut game = strip(0);
    game.cities[0].owner = HUMAN;
    let id = game.spawn_unit(HUMAN, UnitKind::Worker, HOME.0, HOME.1);
    game.units.last_mut().unwrap().automated = true;
    game.run_auto_worker(id);
    let worker = game.unit_by_id(id).unwrap();
    assert!(!worker.automated);
    assert_eq!(worker.state, UnitState::Fortifying);
}
