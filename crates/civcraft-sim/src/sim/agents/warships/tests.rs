//! Where warships go, what they fight and what they bombard.

use super::*;
use crate::sim::{CityId, HUMAN, Pact, UnitKind};

const START: (i32, i32) = (20, 24);

/// Shallow water everywhere, known to all, and war.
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

fn away(game: &Simulation, tiles: i32) -> (i32, i32) {
    let direction = if tiles < 0 { 6 } else { 2 };
    (0..tiles.abs()).fold(START, |(x, y), _| {
        game.map_wrap.eight_way_neighbor(x, y, direction).unwrap()
    })
}

/// A city on an island of its own.
fn city(game: &mut Simulation, owner: usize, at: (i32, i32)) -> CityId {
    game.tile_mut(at.0, at.1).terrain = Terrain::Grassland;
    game.create_city(owner, at.0, at.1);
    // Its borders are not what these tests are about.
    for tile in &mut game.tiles {
        tile.owner = None;
    }
    game.cities.last().unwrap().id
}

fn put(game: &mut Simulation, owner: usize, kind: UnitKind, at: (i32, i32)) -> UnitId {
    game.spawn_unit(owner, kind, at.0, at.1)
}

fn unit(game: &Simulation, id: UnitId) -> Unit {
    game.unit_by_id(id).unwrap().clone()
}

fn at(game: &Simulation, id: UnitId) -> (i32, i32) {
    (unit(game, id).x, unit(game, id).y)
}

fn hurt(game: &mut Simulation, id: UnitId, damage: i32) {
    let full = unit(game, id).max_hit_points();
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    unit.hp = full - damage;
}

fn run(game: &mut Simulation, id: UnitId) -> &'static str {
    game.refresh_visibility();
    game.run_ai_warship(id, &mut FleetTurn::default())
}

/// What the ship would do first.
fn order(game: &Simulation, id: UnitId) -> &'static str {
    let mut game = game.clone();
    game.refresh_visibility();
    let ship = unit(&game, id);
    game.warship_order(&ship, &mut FleetTurn::default())
}

/// The nation besieges the enemy city: a target, and troops beside it.
fn besiege(game: &mut Simulation, city: CityId) {
    let (x, y) = {
        let city = game.city_by_id(city).unwrap();
        (city.x, city.y)
    };
    let beside = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
    game.tile_mut(beside.0, beside.1).terrain = Terrain::Grassland;
    put(game, 1, UnitKind::Swordsman, beside);
    game.ai.memory.land_targets.insert((1, city));
}

/// Land everywhere but two seas of 7 by 12 tiles and what is opened between.
fn two_seas(open: &[(i32, i32)]) -> Simulation {
    let mut game = sea();
    for index in 0..game.tiles.len() {
        let (x, y) = game.map_wrap.position(index);
        let in_sea = (4..11).contains(&x) && (18..30).contains(&y)
            || (20..27).contains(&x) && (18..30).contains(&y);
        game.tiles[index].terrain = if in_sea || open.contains(&(x, y)) {
            Terrain::Coast
        } else {
            Terrain::Grassland
        };
    }
    game
}

fn straits(game: &Simulation) -> Vec<(i32, i32)> {
    game.ai
        .planning
        .straits(&game.tiles, game.map_wrap)
        .iter()
        .enumerate()
        .filter(|&(_, &strait)| strait)
        .map(|(index, _)| game.map_wrap.position(index))
        .collect()
}

/// A channel one tile wide from one sea to the other: along the edges of
/// tiles ten south-east, then ten north-east.
fn channel() -> Vec<(i32, i32)> {
    (0..=20)
        .map(|step: i32| ((20 + step) / 2, 34 - (step - 10).abs()))
        .collect()
}

#[test]
fn a_strait_parts_a_sea_in_two() {
    let channel = channel();
    let game = two_seas(&channel);
    let found = straits(&game);
    // The channel, but not its bend, whose closed sides meet in a corner, and
    // none of the shores.
    assert!(found.contains(&channel[7]) && found.contains(&channel[13]));
    assert!(!found.contains(&channel[10]));
    assert!(found.iter().all(|at| channel.contains(at)), "{found:?}");
    // Closed at one end it leads nowhere.
    assert_eq!(straits(&two_seas(&channel[..12])), []);
    // Found again only when the land changes.
    let memo = game.ai.planning.straits(&game.tiles, game.map_wrap);
    let again = game.ai.planning.straits(&game.tiles, game.map_wrap);
    assert!(Arc::ptr_eq(&memo, &again));
}

#[test]
fn warships_hold_straits_one_to_a_tile() {
    let channel = channel();
    let mut game = two_seas(&channel);
    let first = put(&mut game, 1, UnitKind::Frigate, (10, 24));
    assert_eq!(run(&mut game, first), "holds_strait");
    let held = straits(&game);
    assert!(held.contains(&at(&game, first)));
    // The next takes another tile, also one past the first.
    let second = put(&mut game, 1, UnitKind::Frigate, (10, 24));
    assert_eq!(run(&mut game, second), "holds_strait");
    assert!(held.contains(&at(&game, second)));
    assert_ne!(at(&game, second), at(&game, first));
    // Not in the waters of a nation at peace.
    game.sign_pact(1, 2, Pact::Peace);
    for tile in &mut game.tiles {
        tile.owner = Some(2);
    }
    assert_ne!(order(&game, first), "holds_strait");
}

#[test]
fn warships_attack_what_is_near_if_the_odds_are_good() {
    let mut game = sea();
    let home = away(&game, -8);
    city(&mut game, 1, home);
    let hunter = put(&mut game, 1, UnitKind::Destroyer, START);
    // Two tiles off, and weak.
    let near = away(&game, 2);
    let mut weak = game.clone();
    let prey = put(&mut weak, HUMAN, UnitKind::Frigate, near);
    assert_eq!(order(&weak, hunter), "attack");
    run(&mut weak, hunter);
    assert!(weak.unit_by_id(prey).is_none());
    // The odds must reach a quarter.
    let mut strong = game.clone();
    put(&mut strong, HUMAN, UnitKind::Battleship, near);
    hurt(&mut strong, hunter, 2);
    let ship = unit(&strong, hunter);
    strong.refresh_visibility();
    assert!(strong.chance_at(&ship, near.0, near.1) < ODDS);
    assert_ne!(order(&strong, hunter), "attack");
    // Past this turn only beside own land: a Destroyer has eight moves, a
    // Submarine four.
    let slow = put(&mut game, 1, UnitKind::Ironclad, START);
    let far = away(&game, 6);
    put(&mut game, HUMAN, UnitKind::Galley, far);
    game.refresh_visibility();
    let ship = unit(&game, slow);
    let sea = game.ship_sea(&ship).unwrap();
    assert!(!game.clone().attacks_at_sea(&ship, sea));
    game.tile_mut(far.0, far.1).owner = Some(1);
    assert!(game.attacks_at_sea(&ship, sea));
    assert_eq!(game.goto_orders.get(slow), Some(far));
}

#[test]
fn a_warship_with_nothing_near_hunts_the_whole_sea() {
    let mut game = sea();
    // It cannot bombard, which would come first.
    let hunter = put(&mut game, 1, UnitKind::Submarine, START);
    let far = away(&game, 12);
    put(&mut game, HUMAN, UnitKind::Galley, far);
    // Seen by another ship of its nation.
    let watch = away(&game, 13);
    put(&mut game, 1, UnitKind::Curragh, watch);
    assert_eq!(order(&game, hunter), "attack");
    run(&mut game, hunter);
    assert_eq!(game.goto_orders.get(hunter), Some(far));
    // Barbarians only within four turns.
    game.units.retain(|unit| unit.owner != HUMAN);
    game.cancel_goto_order(hunter);
    put(&mut game, BARBARIANS, UnitKind::Galley, far);
    game.refresh_visibility();
    for unit in &mut game.units {
        unit.moves_left = 24;
    }
    let mut ship = unit(&game, hunter);
    let sea = game.ship_sea(&ship).unwrap();
    assert!(game.clone().hunts_at_sea(&ship, sea));
    (ship.x, ship.y) = away(&game, -6);
    assert!(!game.hunts_at_sea(&ship, sea));
}

#[test]
fn after_an_attack_a_ship_goes_home_unless_it_has_a_station() {
    let mut game = sea();
    let home = away(&game, -3);
    city(&mut game, 1, home);
    let target = city(&mut game, HUMAN, away(&sea(), 4));
    let ship = put(&mut game, 1, UnitKind::Battleship, away(&sea(), 2));
    let fought = |game: &mut Simulation| {
        let ship = game.units.iter_mut().find(|unit| unit.id == ship).unwrap();
        ship.attacked = true;
    };
    fought(&mut game);
    assert_eq!(order(&game, ship), "retreats");
    let mut sieged = game.clone();
    besiege(&mut sieged, target);
    // Two tiles from the city, a Battleship's range.
    assert_eq!(order(&sieged, ship), "holds_station");
    run(&mut game, ship);
    assert_eq!(at(&game, ship), home);
}

#[test]
fn damaged_ships_heal_in_port() {
    let mut game = sea();
    let (near, far) = (away(&game, -4), away(&game, 9));
    city(&mut game, 1, near);
    city(&mut game, 1, far);
    let ship = put(&mut game, 1, UnitKind::Frigate, START);
    hurt(&mut game, ship, 1);
    assert_eq!(run(&mut game, ship), "heals");
    assert_eq!(at(&game, ship), near);
    // It stays until it is whole, whatever sails by.
    let prey = game.map_wrap.eight_way_neighbor(near.0, near.1, 6).unwrap();
    put(&mut game, HUMAN, UnitKind::Galley, prey);
    let frigate = game.units.iter_mut().find(|unit| unit.id == ship).unwrap();
    frigate.moves_left = 6;
    assert_eq!(order(&game, ship), "heals");
}

/// The shields on the tile times the bombardment over the defense.
#[test]
fn bombardment_is_worth_the_shields_it_can_hurt() {
    let mut game = sea();
    let ship = put(&mut game, 1, UnitKind::Destroyer, START);
    let near = away(&game, 1);
    let worth = |game: &Simulation, at| {
        let mut game = game.clone();
        game.refresh_visibility();
        let marched_on = game.marched_on(1);
        game.bombard_worth(&unit(&game, ship), at, &marched_on)
    };
    assert_eq!(worth(&game, near), 0.0);
    let rule = UnitKind::Destroyer.conquests_rule();
    let lethal = if rule.has_lethal_sea_bombard() { 10 } else { 1 };
    let reckon = |cost: i32, defense: i32| {
        (f64::from(cost * lethal) * f64::from(rule.bombard_strength) / f64::from(defense)).trunc()
    };
    // A Frigate, 60 shields and defense 2; a Galley can carry: twice its 30.
    let mut frigate = game.clone();
    put(&mut frigate, HUMAN, UnitKind::Frigate, near);
    assert_eq!(worth(&frigate, near), reckon(60, 2));
    let mut galley = game.clone();
    put(&mut galley, HUMAN, UnitKind::Galley, near);
    assert_eq!(worth(&galley, near), reckon(2 * 30, 1));
    frigate.sign_pact(1, HUMAN, Pact::Peace);
    assert_eq!(worth(&frigate, near), 0.0);
    // On land only where the nation has a fight.
    let mut ashore = game.clone();
    ashore.tile_mut(near.0, near.1).terrain = Terrain::Grassland;
    put(&mut ashore, HUMAN, UnitKind::Pikeman, near);
    assert_eq!(worth(&ashore, near), 0.0);
    // A city nobody is in is worth nothing, any other ten at least.
    let target = city(&mut game, HUMAN, near);
    assert_eq!(worth(&game, near), 0.0);
    put(&mut game, HUMAN, UnitKind::Infantry, near);
    let garrison = f64::from(UnitKind::Infantry.conquests_rule().cost)
        * f64::from(rule.bombard_strength)
        / f64::from(UnitKind::Infantry.conquests_rule().defense);
    assert_eq!(worth(&game, near), garrison.trunc().max(10.0));
    let at = game.city_index_by_id(target).unwrap();
    game.cities[at].buildings.push(Building::COASTAL_DEFENSE);
    assert!(worth(&game, near) > 1_000_000.0);
}

#[test]
fn a_besieged_harbor_is_blockaded_one_ship_to_a_tile() {
    let mut game = sea();
    let target = city(&mut game, HUMAN, away(&sea(), 5));
    let at_city = game.city_index_by_id(target).unwrap();
    let ship = put(&mut game, 1, UnitKind::Curragh, away(&sea(), 2));
    game.cities[at_city].buildings.push(Building::HARBOR);
    assert_ne!(order(&game, ship), "blockade");
    besiege(&mut game, target);
    assert_eq!(order(&game, ship), "blockade");
    run(&mut game, ship);
    let place = at(&game, ship);
    let (x, y) = away(&game, 5);
    assert_eq!(game.map_wrap.step_distance(place.0, place.1, x, y), 1);
    // There it stays, and the next takes another tile.
    let next = put(&mut game, 1, UnitKind::Curragh, away(&sea(), 2));
    run(&mut game, next);
    assert_ne!(at(&game, next), place);
    for unit in &mut game.units {
        unit.moves_left = 6;
    }
    assert_eq!(order(&game, ship), "blockade");
    // Submarines and Harborless cities do not count, nor a defended port.
    let submarine = put(&mut game, 1, UnitKind::Submarine, away(&sea(), 2));
    assert_ne!(order(&game, submarine), "blockade");
    let guard = game.map_wrap.eight_way_neighbor(x, y, 0).unwrap();
    put(&mut game, HUMAN, UnitKind::Battleship, guard);
    game.refresh_visibility();
    let sea = game.ship_sea(&unit(&game, ship)).unwrap();
    assert!(game.blockade_tiles(&unit(&game, ship), sea).is_empty());
}

#[test]
fn bombarding_ships_take_stations_two_to_a_tile() {
    let mut game = sea();
    let target = city(&mut game, HUMAN, away(&sea(), 6));
    besiege(&mut game, target);
    let ships: Vec<UnitId> = (0..3)
        .map(|_| put(&mut game, 1, UnitKind::Frigate, START))
        .collect();
    for &ship in &ships {
        assert_eq!(run(&mut game, ship), "bombard_station");
    }
    let places: Vec<_> = ships.iter().map(|&ship| at(&game, ship)).collect();
    assert_eq!(places[0], places[1]);
    assert_ne!(places[2], places[0]);
}

#[test]
fn warships_seek_a_shore_they_can_bombard() {
    let mut game = sea();
    let far = away(&game, 7);
    city(&mut game, HUMAN, far);
    put(&mut game, HUMAN, UnitKind::Spearman, far);
    let ship = put(&mut game, 1, UnitKind::Frigate, START);
    // Another ship sees what is in the city.
    let watch = away(&game, 8);
    put(&mut game, 1, UnitKind::Curragh, watch);
    assert_eq!(order(&game, ship), "bombard_approach");
    for _ in 0..2 {
        run(&mut game, ship);
        for unit in &mut game.units {
            unit.moves_left = 5 * crate::sim::campaign_move_fragments();
            unit.attacked = false;
        }
    }
    let place = at(&game, ship);
    assert_eq!(
        game.map_wrap.step_distance(place.0, place.1, far.0, far.1),
        1
    );
    assert_eq!(order(&game, ship), "bombard");
}

#[test]
fn two_warships_explore_a_sea_at_peace_and_one_in_war() {
    let mut game = sea();
    let enemy = city(&mut game, HUMAN, (4, 24));
    game.make_diplomatic_contact(1, HUMAN);
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    assert!(game.city_by_id(enemy).is_some());
    let explorers = |mut game: Simulation| {
        let ships: Vec<UnitId> = (0..3)
            .map(|_| put(&mut game, 1, UnitKind::Curragh, START))
            .collect();
        game.refresh_visibility();
        let mut fleet = FleetTurn::default();
        ships
            .into_iter()
            .filter(|&ship| game.run_ai_warship(ship, &mut fleet) == "fallback_explore")
            .count()
    };
    assert_eq!(explorers(game.clone()), 1);
    game.sign_pact(1, HUMAN, Pact::Peace);
    assert_eq!(explorers(game), 2);
}

#[test]
fn an_idle_transport_fights_for_a_nation_without_warships() {
    let mut game = sea();
    let galley = put(&mut game, 1, UnitKind::Galley, START);
    assert!(game.stands_in_as_warship(&unit(&game, galley)));
    put(&mut game, 1, UnitKind::Curragh, START);
    assert!(!game.stands_in_as_warship(&unit(&game, galley)));
}

/// Computer ships' searches never ask whose waters they are (`0x58caf3`).
#[test]
fn ships_sail_home_through_the_waters_of_a_nation_at_peace() {
    let mut game = sea();
    let home = away(&game, -6);
    city(&mut game, 1, home);
    game.sign_pact(1, HUMAN, Pact::Peace);
    for tile in &mut game.tiles {
        tile.owner = Some(HUMAN);
    }
    let ship = put(&mut game, 1, UnitKind::Frigate, START);
    let unit = unit(&game, ship);
    let port = game.map_wrap.index(home.0, home.1);
    assert!(SeaRoutes::new(&game, &unit).cost(port).is_some());
    let mut routes = SeaRoutes::new(&game, &unit);
    game.ship_retreats(&unit, &mut routes);
    assert_ne!(at(&game, ship), START);
}

#[test]
fn sea_and_ocean_exploration_safety_are_independent() {
    use crate::sim::Tech;

    let mut game = sea();
    let id = put(&mut game, 1, UnitKind::Galley, START);
    let ship = unit(&game, id);
    game.players[1].known.clear();
    assert_eq!(game.sea_exploration_mask(&ship), 1);
    game.players[1].known.push(Tech::NAVIGATION);
    assert_eq!(game.sea_exploration_mask(&ship), 5);
    game.players[1].known.push(Tech::ASTRONOMY);
    assert_eq!(game.sea_exploration_mask(&ship), 7);
    game.players[1].known.clear();
    let id = put(&mut game, 1, UnitKind::Caravel, START);
    assert_eq!(game.sea_exploration_mask(&unit(&game, id)), 3);
}

#[test]
fn port_uses_the_adjacent_seas_history_until_a_new_depth_is_safe() {
    use crate::sim::Tech;

    let mut game = sea();
    city(&mut game, 1, START);
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    let id = put(&mut game, 1, UnitKind::Galley, START);
    game.refresh_visibility();
    let ship = unit(&game, id);
    let water = away(&game, 1);
    let label = game.ocean_labels()[game.map_wrap.index(water.0, water.1)];
    assert_ne!(label, 0);
    assert_eq!(game.ship_sea(&ship), Some(label));
    game.players[1].known.clear();
    game.ai.memory.exhausted_seas.insert((1, label), 1);
    assert!(!game.explores_the_sea(&ship, label));
    game.players[1].known.push(Tech::ASTRONOMY);
    assert!(game.explores_the_sea(&ship, label));
}

#[test]
fn failed_port_searches_accumulate_the_depths_tried_at_sea() {
    use crate::sim::Tech;

    let mut game = sea();
    city(&mut game, 1, START);
    let id = put(&mut game, 1, UnitKind::Galley, START);
    game.players[1].known.clear();
    let label = game.ship_sea(&unit(&game, id)).unwrap();
    assert_ne!(label, 0);
    for (advance, mask) in [
        (None, 1),
        (Some(Tech::ASTRONOMY), 3),
        (Some(Tech::NAVIGATION), 7),
    ] {
        game.players[1].known = advance.into_iter().collect();
        game.run_auto_explorer(id);
        assert_eq!(game.ai.memory.exhausted_seas[&(1, label)], mask);
        assert!(game.ai.memory.exhausted_land.is_empty());
    }
}

#[test]
fn a_fresh_submarine_can_pursue_a_faster_visible_ship() {
    let mut game = sea();
    let sub = put(&mut game, 1, UnitKind::Submarine, START);
    let at = away(&game, 9);
    put(&mut game, HUMAN, UnitKind::Carrier, at);
    let watch = away(&game, 10);
    put(&mut game, 1, UnitKind::Curragh, watch);
    game.refresh_visibility();
    let ship = unit(&game, sub);
    assert!(ship.kind.stats().moves < UnitKind::Carrier.stats().moves);
    let sea = game.ship_sea(&ship).unwrap();
    assert!(game.hunts_at_sea(&ship, sea));
    assert_eq!(game.goto_orders.get(sub), Some(at));
}
