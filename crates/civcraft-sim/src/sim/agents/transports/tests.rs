//! Where transports go and whom they land.

use super::*;
use crate::sim::{HUMAN, Pact, Terrain, UnitKind};

const START: (i32, i32) = (20, 24);

/// Shallow water everywhere, and war.
fn sea() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Coast);
    // The voyage distances assume ships without the Seafaring bonus.
    game.use_output_neutral_civilization(1);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
        tile.known_by.fill(true);
        tile.owner = None;
    }
    game.sign_pact(1, HUMAN, Pact::War);
    game
}

fn island(game: &mut Simulation, at: (i32, i32), steps: i32) {
    for (x, y, _) in game.map_wrap.tiles_within_steps(at.0, at.1, steps) {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
    }
}

/// `tiles` west of the start, or east of it.
fn away(game: &Simulation, tiles: i32) -> (i32, i32) {
    let direction = if tiles < 0 { 6 } else { 2 };
    (0..tiles.abs()).fold(START, |(x, y), _| {
        game.map_wrap.eight_way_neighbor(x, y, direction).unwrap()
    })
}

fn city(game: &mut Simulation, owner: usize, at: (i32, i32)) -> CityId {
    game.create_city(owner, at.0, at.1);
    game.cities.last().unwrap().id
}

fn put(game: &mut Simulation, owner: usize, kind: UnitKind, at: (i32, i32)) -> UnitId {
    game.spawn_unit(owner, kind, at.0, at.1)
}

fn aboard(game: &mut Simulation, ship: UnitId, kind: UnitKind) -> UnitId {
    let at = at(game, ship);
    let id = put(game, 1, kind, at);
    assert!(game.board_specific_ship(id, ship));
    id
}

fn unit(game: &Simulation, id: UnitId) -> &Unit {
    game.unit_by_id(id).unwrap()
}

fn at(game: &Simulation, id: UnitId) -> (i32, i32) {
    (unit(game, id).x, unit(game, id).y)
}

fn refill(game: &mut Simulation) {
    let rates: Vec<i32> = game
        .units
        .iter()
        .map(|unit| game.unit_move_rate(unit))
        .collect();
    for (unit, rate) in game.units.iter_mut().zip(rates) {
        unit.moves_left = rate;
    }
}

fn run(game: &mut Simulation, ship: UnitId) -> &'static str {
    game.run_ai_transport(ship, &mut None, &mut FleetTurn::default())
}

/// The weakest city's landing beach, its landmass's cost and the city.
fn landing(game: &Simulation, ship: UnitId) -> Option<(Beach, CityId)> {
    let ship = unit(game, ship);
    let routes = SeaRoutes::new(game, ship);
    game.best_war_landing(
        ship,
        game.ship_sea(ship).unwrap(),
        &game.cargo_of(ship.id),
        &routes,
        &game.weakest_enemy_cities(1),
    )
}

/// The worked example of LAT-30: 27 of movement to a large landmass, 15 to a
/// small one that counts double, and 27 again to another large one.
#[test]
fn it_lands_on_the_cheapest_landmass_and_small_ones_count_double() {
    let mut game = sea();
    let port = START;
    game.tile_mut(port.0, port.1).terrain = Terrain::Grassland;
    city(&mut game, 1, port);
    // A Marine aboard lands in the city itself, ten, six and ten tiles away.
    let [far, other] = [-10, 10].map(|tiles| away(&game, tiles));
    let small = (START.0, START.1 - 12);
    let (west, beyond) = (away(&game, -12), away(&game, 12));
    island(&mut game, west, 2);
    island(&mut game, beyond, 2);
    game.tile_mut(small.0, small.1).terrain = Terrain::Grassland;
    let cities = [far, small, other].map(|at| city(&mut game, HUMAN, at));
    let ship = put(&mut game, 1, UnitKind::Galleon, port);
    aboard(&mut game, ship, UnitKind::Marine);
    let routes = SeaRoutes::new(&game, unit(&game, ship));
    let sea = game.ship_sea(unit(&game, ship));
    let costs = [far, small, other].map(|at| {
        game.approach(unit(&game, ship), sea, at, &routes)
            .unwrap()
            .0
    });
    // Our moves are sixths, the original's thirds.
    assert_eq!(costs, [27, 15, 27].map(|cost| 2 * cost));
    let first = if game.landmass(far.0, far.1) < game.landmass(other.0, other.1) {
        0
    } else {
        2
    };
    let (beach, target) = landing(&game, ship).unwrap();
    assert_eq!((beach.cost, target), (2 * 27, cities[first]));
    assert_eq!(game.turns_for(unit(&game, ship), beach.cost), 3);
    // Only the small one left: twice its cost.
    for city in [cities[0], cities[2]] {
        game.cities.retain(|other| other.id != city);
    }
    let (beach, target) = landing(&game, ship).unwrap();
    assert_eq!((beach.cost, target), (2 * 30, cities[1]));
}

/// The worked example of the ports.
#[test]
fn a_port_costs_its_way_and_less_for_the_cities_beside_it() {
    assert_eq!(port_cost(2 * 30, 8, true, true), 42);
    assert_eq!(port_cost(2 * 12, 4, true, false), 74);
    assert_eq!(port_cost(2 * 9, 1, false, false), 436);
}

#[test]
fn it_goes_for_the_weakest_city_and_only_its_nearest_shore() {
    let mut game = sea();
    let middle = away(&game, 10);
    island(&mut game, middle, 2);
    let (near, far) = (away(&game, 8), away(&game, 12));
    let strong = city(&mut game, HUMAN, near);
    let weak = city(&mut game, HUMAN, far);
    put(&mut game, HUMAN, UnitKind::Spearman, near);
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    aboard(&mut game, ship, UnitKind::Swordsman);
    let (beach, target) = landing(&game, ship).unwrap();
    assert_eq!(target, weak);
    assert_eq!(
        game.map_distance(beach.tile.0, beach.tile.1, far.0, far.1),
        1
    );
    assert_ne!(target, strong);
    // Units of another nation keep it off; its own do not.
    let first = beach.tile;
    let mut guarded = game.clone();
    put(&mut guarded, HUMAN, UnitKind::Warrior, first);
    assert_ne!(landing(&guarded, ship).unwrap().0.tile, first);
    put(&mut game, 1, UnitKind::Warrior, first);
    assert_eq!(landing(&game, ship).unwrap().0.tile, first);
}

#[test]
fn all_land_together_and_have_no_moves_left() {
    let mut game = sea();
    let middle = away(&game, 4);
    island(&mut game, middle, 2);
    city(&mut game, HUMAN, middle);
    put(&mut game, HUMAN, UnitKind::Spearman, middle);
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    let units = [UnitKind::Swordsman, UnitKind::Horseman, UnitKind::Spearman]
        .map(|kind| aboard(&mut game, ship, kind));
    assert_eq!(run(&mut game, ship), "lands");
    let beach = at(&game, units[0]);
    assert!(!game.tile(beach.0, beach.1).terrain.is_water());
    for id in units {
        assert_eq!(at(&game, id), beach);
        assert_eq!(unit(&game, id).transport, None);
        assert_eq!(unit(&game, id).moves_left, 0);
    }
    assert!(game.goto_orders.get(ship).is_none());
}

#[test]
fn units_without_moves_stay_aboard_until_the_next_turn() {
    let mut game = sea();
    let middle = away(&game, 4);
    island(&mut game, middle, 2);
    city(&mut game, HUMAN, middle);
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    let soldier = aboard(&mut game, ship, UnitKind::Swordsman);
    game.units
        .iter_mut()
        .find(|unit| unit.id == soldier)
        .unwrap()
        .moves_left = 0;
    run(&mut game, ship);
    assert_eq!(unit(&game, soldier).transport, Some(ship));
    refill(&mut game);
    run(&mut game, ship);
    assert_eq!(unit(&game, soldier).transport, None);
}

#[test]
fn settlers_land_at_the_best_site_within_a_turn_with_a_fighter_aboard() {
    let mut game = sea();
    let (near, far) = (away(&game, 4), away(&game, -14));
    island(&mut game, near, 1);
    island(&mut game, far, 2);
    for (x, y, _) in game.map_wrap.tiles_within_steps(far.0, far.1, 2) {
        game.tile_mut(x, y).river = true;
    }
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    let settler = aboard(&mut game, ship, UnitKind::Settler);
    let alone = unit(&game, ship).clone();
    let routes = SeaRoutes::new(&game, &alone);
    let sea = game.ship_sea(&alone).unwrap();
    let cargo = game.cargo_of(ship);
    assert!(
        game.best_landing_site(&alone, sea, &cargo, &routes)
            .is_none()
    );
    let escort = aboard(&mut game, ship, UnitKind::Spearman);
    run(&mut game, ship);
    let site = at(&game, settler);
    assert!(game.map_distance(site.0, site.1, near.0, near.1) <= 1);
    assert_eq!(at(&game, escort), site);
    assert_eq!(
        game.ai.memory.settlement_targets[&settler].destination,
        site
    );
}

#[test]
fn settlers_without_a_site_go_ashore_in_port() {
    let mut game = sea();
    game.tile_mut(START.0, START.1).terrain = Terrain::Grassland;
    city(&mut game, 1, START);
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    let settler = aboard(&mut game, ship, UnitKind::Settler);
    aboard(&mut game, ship, UnitKind::Spearman);
    run(&mut game, ship);
    assert_eq!(unit(&game, settler).transport, None);
    assert_eq!(game.cargo_count(ship), 0);
    assert_eq!(at(&game, ship), START);
}

#[test]
fn a_damaged_transport_heals_in_port_and_lands_only_within_a_turn() {
    let mut game = sea();
    let home = away(&game, -3);
    game.tile_mut(home.0, home.1).terrain = Terrain::Grassland;
    city(&mut game, 1, home);
    let middle = away(&game, 12);
    island(&mut game, middle, 2);
    city(&mut game, HUMAN, middle);
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    let soldier = aboard(&mut game, ship, UnitKind::Swordsman);
    game.units
        .iter_mut()
        .find(|unit| unit.id == ship)
        .unwrap()
        .hp -= 1;
    run(&mut game, ship);
    assert_eq!(at(&game, ship), home);
    refill(&mut game);
    assert_eq!(run(&mut game, ship), "heals");
    assert_eq!(unit(&game, soldier).transport, Some(ship));
    // Beside the beach it lands all the same.
    let shore = away(&game, 8);
    let hurt = game
        .units
        .iter_mut()
        .filter(|unit| [ship, soldier].contains(&unit.id));
    for unit in hurt {
        (unit.x, unit.y) = shore;
    }
    run(&mut game, ship);
    assert_eq!(unit(&game, soldier).transport, None);
}

#[test]
fn one_transport_waits_on_each_landmass_and_one_in_a_port() {
    let mut game = sea();
    let (west, east) = (away(&game, -6), away(&game, 6));
    island(&mut game, west, 2);
    island(&mut game, east, 2);
    let capital = away(&game, -4);
    let second = away(&game, -8);
    let colony = away(&game, 4);
    for at in [capital, second, colony] {
        city(&mut game, 1, at);
    }
    // Without a warship in the nation, one without a port would do its work.
    put(&mut game, 1, UnitKind::Frigate, capital);
    // One alone goes to the capital's landmass, the nearer colony or not.
    let mut alone = game.clone();
    let start = away(&game, 1);
    let ship = put(&mut alone, 1, UnitKind::Galley, start);
    run(&mut alone, ship);
    assert_eq!(alone.goto_orders.get(ship), Some(capital));
    // With one there the next goes to the colony.
    put(&mut game, 1, UnitKind::Galley, capital);
    let next = put(&mut game, 1, UnitKind::Galley, START);
    for _ in 0..3 {
        run(&mut game, next);
        refill(&mut game);
    }
    assert_eq!(at(&game, next), colony);
    // With one on both, a third takes the port without one.
    let third = put(&mut game, 1, UnitKind::Galley, START);
    for _ in 0..8 {
        refill(&mut game);
        run(&mut game, third);
    }
    assert_eq!(at(&game, third), second);
}

#[test]
fn units_with_nowhere_to_land_go_ashore_in_port() {
    let mut game = sea();
    game.sign_pact(1, HUMAN, Pact::Peace);
    game.tile_mut(START.0, START.1).terrain = Terrain::Grassland;
    city(&mut game, 1, START);
    let ship = put(&mut game, 1, UnitKind::Galleon, START);
    let soldier = aboard(&mut game, ship, UnitKind::Swordsman);
    run(&mut game, ship);
    assert_eq!(unit(&game, soldier).transport, None);
}

/// Whole turns: the attacker boards before the ship sails.
#[test]
fn attackers_board_and_the_ship_lands_them() {
    let mut game = sea();
    let home = away(&game, -2);
    island(&mut game, home, 1);
    let port = away(&game, -1);
    city(&mut game, 1, port);
    for _ in 0..2 {
        put(&mut game, 1, UnitKind::Spearman, port);
    }
    let middle = away(&game, 6);
    island(&mut game, middle, 2);
    city(&mut game, HUMAN, middle);
    put(&mut game, HUMAN, UnitKind::Spearman, middle);
    for player in &mut game.players {
        player.gold = 100;
    }
    game.make_diplomatic_contact(1, HUMAN);
    let ship = put(&mut game, 1, UnitKind::Galleon, port);
    let soldier = put(&mut game, 1, UnitKind::Swordsman, port);
    for _ in 0..3 {
        game.run_ai_player(1);
        refill(&mut game);
    }
    let shore = at(&game, soldier);
    assert_eq!(
        game.landmass(shore.0, shore.1),
        game.landmass(middle.0, middle.1),
        "ship at {:?}",
        at(&game, ship)
    );
}
