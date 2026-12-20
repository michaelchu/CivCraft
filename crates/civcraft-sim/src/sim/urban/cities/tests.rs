//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::HUMAN;
use crate::sim::{CityId, UnitId};
use crate::sim::{Command, PLAYER_COUNT, Pact, Production, Terrain, guards, offset_native_by_map};

#[test]
fn lost_worker_assignment_is_replaced_using_production_yields() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.create_city(HUMAN, 20, 24);
    let id = game.cities.last().unwrap().id;
    let positions: Vec<_> = game
        .map_city_radius(game.city_by_id(id).unwrap())
        .filter(|&(dx, dy, _, _)| (dx, dy) != (0, 0))
        .map(|(_, _, x, y)| (x, y))
        .collect();
    for &(x, y) in &positions {
        game.tile_mut(x, y).owner = None;
    }
    let (coast, forest) = (positions[0], positions[1]);
    for ((x, y), terrain) in [(coast, Terrain::Coast), (forest, Terrain::Forest)] {
        let tile = game.tile_mut(x, y);
        tile.terrain = terrain;
        tile.owner = Some(HUMAN);
        tile.resource = None;
        tile.river = false;
    }
    let city = game.cities.last_mut().unwrap();
    city.size = 1;
    city.specialists = [0; 3];
    city.worked_tiles.clear();
    game.reconcile_city_workers();
    // Conquests Coast (1/0/2) and Forest (1/2/0) tie on food; the worker
    // takes the Forest's shields over the Coast's commerce.
    assert_eq!(game.city_by_id(id).unwrap().worked_tiles, [forest]);
}

#[test]
fn bombardment_can_reduce_a_city_to_one_citizen() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 20, 24);
    game.cities[0].size = 3;
    assert!(game.reduce_city_population_from_bombard(game.cities[0].id, HUMAN));
    assert_eq!(game.cities[0].size, 2);

    game.cities[0].size = 1;
    assert!(!game.reduce_city_population_from_bombard(game.cities[0].id, HUMAN));
    assert_eq!(
        game.cities[0].size, 1,
        "Bombard cannot destroy a size-one city"
    );
}

#[test]
fn conquest_destroys_a_size_one_city_and_still_takes_its_gold() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.create_city(1, 20, 24);
    game.cities[1].size = 1;
    game.players[1].gold = 500;
    game.players[HUMAN].gold = 50;
    let city_id = game.cities[1].id;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, 20, 24);

    game.capture_city_if_needed(attacker, 20, 24);

    assert!(game.city_index_by_id(city_id).is_none());
    // Half of one city's share of 500 gold.
    assert_eq!(game.players[1].gold, 375);
    assert_eq!(game.players[HUMAN].gold, 175);
}

#[test]
fn conquest_transfers_the_city_its_gold_and_its_lasting_buildings() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.create_city(1, 20, 24);
    game.create_city(1, 30, 24);
    let city_id = game.cities[1].id;
    let old_owner_cities = game
        .player_cities_ordered(1)
        .filter(|city| city.id != city_id)
        .map(|city| city.id)
        .collect::<Vec<_>>();
    game.cities[0]
        .buildings
        .retain(|&building| building != Building::PALACE);
    game.cities[1].size = 4;
    game.cities[1].food = 7;
    game.cities[1].shields = 30;
    game.cities[1].buildings.extend([
        Building::PALACE,
        Building::TEMPLE,
        Building::GREAT_LIBRARY,
        Building::LIBRARY,
        Building::CITY_WALLS,
    ]);
    game.players[1].gold = 200;
    game.players[HUMAN].gold = 0;
    for player in &mut game.players {
        player.known.clear();
        player.future_techs = 0;
    }
    game.set_random_seed(42);
    let mut expected_random = game.clone();
    // A third of 200 gold, halved for a town.
    let loot = 33;
    let city_walls_razed = expected_random.rand_below(4) == 0;
    // Library and Temple produce culture, so they are lost without a roll;
    // only City Walls takes the one in four chance.
    assert!(Building::LIBRARY.data().culture_per_turn > 0);
    assert!(Building::TEMPLE.data().culture_per_turn > 0);
    let saved_palace_city = old_owner_cities[expected_random.rand_below(2) as usize];
    expected_random.rand_below(4); // The citizen lost.
    for _ in 0..3 {
        expected_random.rand_below(100); // Each citizen may resist.
    }
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, 20, 24);

    game.capture_city_if_needed(attacker, 20, 24);

    let captured_index = game.city_index_by_id(city_id).unwrap();
    let captured = &game.cities[captured_index];
    assert_eq!(captured.owner, HUMAN);
    assert_eq!(captured.size, 3);
    assert_eq!(captured.food, 0, "a captured city loses its stored food");
    assert_eq!(captured.shields, 0, "a captured city loses its shields");
    assert_eq!(game.players[HUMAN].gold, loot);
    assert_eq!(game.players[1].gold, 200 - loot);
    assert_eq!(game.players[HUMAN].gold + game.players[1].gold, 200);
    assert!(captured.has_building(Building::PALACE));
    assert!(captured.has_building(Building::GREAT_LIBRARY));
    assert_eq!(
        captured.has_building(Building::CITY_WALLS),
        !city_walls_razed
    );
    assert!(!captured.has_building(Building::LIBRARY));
    assert!(!captured.has_building(Building::TEMPLE));
    assert!(
        game.city_by_id(saved_palace_city)
            .unwrap()
            .has_building(Building::PALACE)
    );
    assert_eq!(game.random_snapshot(), expected_random.random_snapshot());
}

#[test]
fn conquest_grants_no_technology() {
    // Civ III: capturing a city gives no advance (owner decision 2026-12-11).
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 20, 24);
    game.cities[0].size = 3;
    for player in &mut game.players {
        player.known.clear();
        player.future_techs = 0;
    }
    let tech = Tech::all()
        .find(|&tech| {
            tech.is_researchable_advance()
                && tech
                    .catalog_prerequisites()
                    .is_some_and(|prerequisites| prerequisites.is_empty())
        })
        .expect("the tree has a root technology");
    game.players[1].known.push(tech);
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, 20, 24);

    game.capture_city_if_needed(attacker, 20, 24);

    assert!(!game.has_tech(HUMAN, tech));
    assert!(game.has_tech(1, tech));
}

#[test]
fn conquest_from_a_volcano_uses_the_same_footing_as_mountains() {
    let (mut game, _, attacker, (x, y)) = conquest_fixture();
    let (sx, sy) = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
    let unit = game.units.iter_mut().find(|u| u.id == attacker).unwrap();
    (unit.x, unit.y) = (sx, sy);
    let unit = unit.clone();
    game.tile_mut(sx, sy).terrain = Terrain::Mountains;
    let expected = game.can_take_city(&unit, &game.cities[0]);
    assert!(expected);
    game.tile_mut(sx, sy).terrain = Terrain::Volcano;
    assert_eq!(game.can_take_city(&unit, &game.cities[0]), expected);
}

fn conquest_fixture() -> (Simulation, CityId, UnitId, (i32, i32)) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let center = (20, 24);
    for (x, y, _) in game.map_wrap.tiles_within_steps(center.0, center.1, 2) {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.base = None;
        tile.road = false;
        tile.railroad = false;
        tile.river = false;
    }
    game.create_city(1, center.0, center.1);
    game.cities[0].size = 3;
    game.sign_pact(HUMAN, 1, Pact::War);
    let city_id = game.cities[0].id;
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, center.0, center.1);
    (game, city_id, attacker, center)
}

#[test]
fn conquest_reduces_population_without_spawning_partisans() {
    let mut game = Simulation::flat_world(Terrain::Grassland);

    let center = (20, 24);
    game.create_city(1, center.0, center.1);
    let city_id = game.cities[0].id;
    game.cities[0].size = 5;
    game.cities[0]
        .buildings
        .retain(|&building| building != Building::PALACE);
    // Start with three former residents and two citizens of nation 2.
    game.cities[0].foreign_citizens = vec![(2, 2)];
    assert_eq!(game.cities[0].domestic_citizens(), 3);
    assert_eq!(game.cities[0].foreign_citizens, [(2, 2)]);

    for player in &mut game.players {
        player.known.clear();
        player.future_techs = 0;
    }
    game.players[1].government = Government::COMMUNISM;
    game.players[1]
        .known
        .extend([Tech::COMMUNISM, Tech::GUNPOWDER]);
    // Only the conqueror knows Nationalism.
    game.players[HUMAN]
        .known
        .extend([Tech::COMMUNISM, Tech::GUNPOWDER, Tech::NATIONALISM]);
    game.players[1].gold = 0;
    game.players[HUMAN].gold = 0;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, center.0, center.1);

    let (seed, captured) = (1..=256)
        .find_map(|seed| {
            let mut candidate = game.clone();
            candidate.set_random_seed(seed);
            candidate.capture_city_if_needed(attacker, center.0, center.1);
            let city = candidate.city_by_id(city_id)?;
            (city.size == 4 && city.foreign_citizens == [(1, 3), (2, 1)])
                .then_some((seed, candidate))
        })
        .expect("a deterministic seed transfers the city and reduces population");

    let captured_city = captured.city_by_id(city_id).unwrap();
    assert_eq!(captured_city.owner, HUMAN, "the city has transferred first");
    assert_eq!(captured_city.size, 4, "conquest removes one population");
    assert_eq!(captured_city.foreign_citizens, [(1, 3), (2, 1)]);
    assert!(
        !captured
            .units
            .iter()
            .any(|unit| unit.owner == 1 && unit.kind == UnitKind::Guerilla)
    );
    let unexpected_event = format!("The loss of {} has inspired partisans.", captured_city.name);
    assert!(
        !captured
            .events
            .iter()
            .any(|event| event == &unexpected_event)
    );
    assert!(seed > 0);
}

#[test]
fn native_leaders_do_not_inherit_foreign_unique_or_king_flags() {
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "Unique"),
        Some(false)
    );
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "GameLoss"),
        Some(false)
    );
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let first = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 24);
    let second = game.spawn_unit(HUMAN, UnitKind::Leader, 12, 24);
    assert!(game.unit_by_id(first).is_some());
    assert!(game.unit_by_id(second).is_some());
}

#[test]
fn conquest_resettles_visitors_including_allies() {
    for allied in [false, true] {
        let (mut game, _, attacker, center) = conquest_fixture();
        game.create_city(1, 2, 2);
        game.create_city(2, 6, 2);
        if allied {
            game.sign_pact(HUMAN, 2, Pact::Peace);
            game.ally_for_test(HUMAN, 2);
        }
        let id = game.spawn_unit(2, UnitKind::Warrior, center.0, center.1);

        game.capture_city_if_needed(attacker, center.0, center.1);

        let unit = game.unit_by_id(id).unwrap();
        assert_eq!(unit.owner, 2);
        assert_ne!((unit.x, unit.y), center, "allied={allied}");
    }
}

#[test]
fn conquest_leaves_unrelated_stacks_and_their_cargo_in_place() {
    let (mut game, _, attacker, center) = conquest_fixture();
    game.create_city(1, 2, 2);
    game.create_city(2, 10, 24);
    let ship = game.spawn_unit(HUMAN, UnitKind::Transport, 10, 24);
    let passenger = game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    let index = game.unit_index_by_id(passenger).unwrap();
    game.set_transport(index, Some(ship));
    let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 18, 24);
    let guard = game.spawn_unit(1, UnitKind::Warrior, 18, 24);
    game.capture_city_if_needed(attacker, center.0, center.1);
    for (id, x) in [(ship, 10), (passenger, 10), (worker, 18), (guard, 18)] {
        let u = game.unit_by_id(id).unwrap();
        assert_eq!((u.x, u.y), (x, 24));
    }
    assert_eq!(game.unit_by_id(passenger).unwrap().transport, Some(ship));
}

#[test]
fn city_handover_detaches_foreign_cargo_and_keeps_field_units() {
    let (mut game, id, _, (x, y)) = conquest_fixture();
    let ship = game.spawn_unit(1, UnitKind::Transport, x, y);
    let passenger = game.spawn_unit(2, UnitKind::Warrior, x, y);
    let index = game.unit_index_by_id(passenger).unwrap();
    game.set_transport(index, Some(ship));
    let field = game.spawn_unit(1, UnitKind::Warrior, 12, 24);
    let index = game.unit_index_by_id(field).unwrap();
    game.units[index].home_city = Some(id);
    game.transfer_traded_city(0, HUMAN);
    assert!(
        game.unit_by_id(ship).is_none(),
        "seller has no remaining capital"
    );
    let u = game.unit_by_id(passenger).unwrap();
    assert_eq!(u.transport, None);
    assert_ne!((u.x, u.y), (x, y));
    let u = game.unit_by_id(field).unwrap();
    assert_eq!((u.owner, u.home_city), (1, None));
}

#[test]
fn stranded_visiting_ship_releases_its_passenger_before_resettlement() {
    let (mut game, city, _, center) = conquest_fixture();
    game.flatten_terrain(Terrain::Grassland);
    let ship = game.spawn_unit(2, UnitKind::Transport, center.0, center.1);
    let passenger = game.spawn_unit(2, UnitKind::Warrior, center.0, center.1);
    game.set_transport(game.unit_index_by_id(passenger).unwrap(), Some(ship));
    game.transfer_conquered_city_units(city, 1, HUMAN, center);
    assert!(game.unit_by_id(ship).is_none());
    let saved = game.unit_by_id(passenger).unwrap();
    assert_eq!(saved.transport, None);
    assert_ne!((saved.x, saved.y), center);
}

#[test]
fn visitor_can_leave_a_blocked_radius_without_a_random_draw() {
    let (mut game, city, _, (x, y)) = conquest_fixture();
    let id = game.spawn_unit(2, UnitKind::Worker, x, y);
    for (a, b, d) in game.map_wrap.tiles_within_steps(x, y, 2) {
        if d != 0 {
            game.tile_mut(a, b).terrain = Terrain::Ocean;
        }
    }
    let before = game.random_snapshot();
    game.transfer_conquered_city_units(city, 1, HUMAN, (x, y));
    let visitor = game.unit_by_id(id).unwrap();
    assert!(game.map_distance(x, y, visitor.x, visitor.y) > 2);
    assert_eq!(visitor.owner, 2);
    assert_eq!(game.random_snapshot(), before);
}

#[test]
fn negotiated_garrison_returns_to_seller_but_involuntary_loss_destroys_it() {
    for reason in [
        lifecycle::TransferReason::Trade,
        lifecycle::TransferReason::Conversion,
        lifecycle::TransferReason::Propaganda,
        lifecycle::TransferReason::Conquest,
    ] {
        let (mut game, _, _, center) = conquest_fixture();
        game.create_city(1, 10, 24);
        let city = game.cities[1].id;
        let guard = game.spawn_unit(1, UnitKind::Warrior, 10, 24);
        game.transfer_city_garrison(city, 1, HUMAN, (10, 24), reason);
        let actual = game.unit_by_id(guard).map(|u| (u.owner, (u.x, u.y)));
        assert_eq!(
            actual,
            matches!(reason, lifecycle::TransferReason::Trade).then_some((1, center))
        );
    }
}

#[test]
fn inland_capital_returns_ship_to_largest_unoccupied_neighboring_sea() {
    let (mut game, _, _, home) = conquest_fixture();
    game.flatten_terrain(Terrain::Grassland);
    let center = (10, 24);
    let at = |dir| game.map_wrap.eight_way_neighbor(10, 24, dir).unwrap();
    let (ne, sw) = (at(1), at(5));
    game.tile_mut(ne.0, ne.1).terrain = Terrain::Coast;
    game.tile_mut(sw.0, sw.1).terrain = Terrain::Coast;
    assert_eq!(game.sold_city_ship_destination(center, home, 1), Some(ne));
    let next = game.map_wrap.eight_way_neighbor(sw.0, sw.1, 5).unwrap();
    game.tile_mut(next.0, next.1).terrain = Terrain::Sea;
    assert_eq!(game.sold_city_ship_destination(center, home, 1), Some(sw));
    game.spawn_unit(2, UnitKind::Transport, sw.0, sw.1);
    assert_eq!(game.sold_city_ship_destination(center, home, 1), Some(ne));
}

#[test]
fn ship_and_cargo_return_to_sellers_capital_only_above_twenty_water_tiles() {
    let (mut game, _, _, home) = conquest_fixture();
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(1, 10, 24);
    let water: Vec<_> = game
        .map_wrap
        .tiles_within_steps(home.0, home.1, 3)
        .into_iter()
        .filter(|&(_, _, d)| d > 0)
        .map(|(x, y, _)| (x, y))
        .take(21)
        .collect();
    for &(x, y) in &water[..20] {
        game.tile_mut(x, y).terrain = Terrain::Coast;
    }
    assert_eq!(game.sold_city_ship_destination((10, 24), home, 1), None);
    game.tile_mut(water[20].0, water[20].1).terrain = Terrain::Coast;
    let ship = game.spawn_unit(1, UnitKind::Transport, 10, 24);
    let passenger = game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    game.set_transport(game.unit_index_by_id(passenger).unwrap(), Some(ship));
    game.transfer_traded_city(1, HUMAN);
    for id in [ship, passenger] {
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.owner, (unit.x, unit.y)), (1, home));
    }
    assert_eq!(game.unit_by_id(passenger).unwrap().transport, None);
}

#[test]
fn conquest_rehomes_stationed_units_and_preserves_field_armies() {
    let (mut game, city_id, attacker, center) = conquest_fixture();
    let old_owner_city = (10, 24);
    game.create_city(1, old_owner_city.0, old_owner_city.1);
    let home_city_id = game
        .cities
        .iter()
        .find(|city| (city.x, city.y) == old_owner_city)
        .unwrap()
        .id;
    let at_old_city = game.spawn_unit(1, UnitKind::Warrior, old_owner_city.0, old_owner_city.1);
    let outside = game.spawn_unit(1, UnitKind::Warrior, 14, 24);
    for id in [at_old_city, outside] {
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.home_city = Some(city_id);
    }

    game.capture_city_if_needed(attacker, center.0, center.1);

    let rehomed = game
        .unit_by_id(at_old_city)
        .expect("unit in old city survives");
    assert_eq!(rehomed.owner, 1);
    assert_eq!(rehomed.home_city, Some(home_city_id));
    let field = game.unit_by_id(outside).unwrap();
    assert_eq!(
        (field.owner, field.home_city, field.x, field.y),
        (1, None, 14, 24)
    );
}

#[test]
fn six_civilizations_found_capitals_then_use_unique_names_after_capture_and_loss() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    for owner in 0..PLAYER_COUNT {
        let civ = crate::rules::civilizations::by_id(
            game.players[owner].civilization_id.as_deref().unwrap(),
        )
        .unwrap();
        assert_eq!(game.players[owner].name, civ.name);
        assert_eq!(game.players[owner].leader_name(), civ.leader);
        game.create_city(owner, 10 + owner as i32 * 4, 20);
        let city = game.cities.last().unwrap();
        assert_eq!(city.name, civ.cities[0]);
        assert!(city.has_building(Building::PALACE));
    }
    // Capturing Rome does not let its former owner found another Rome.
    game.cities[0].owner = 1;
    game.create_city(HUMAN, 10, 30);
    assert_eq!(game.cities.last().unwrap().name, "Veii");
    game.create_city(HUMAN, 14, 30);
    assert_eq!(game.cities.last().unwrap().name, "Antium");
    game.cities.retain(|city| city.name != "Veii");
    let rng = game.random_snapshot();
    assert_eq!(game.city_name(HUMAN), "Veii");
    // Naming consumes no random draws (founding itself has game effects).
    assert_eq!(game.random_snapshot(), rng);
}

#[test]
fn lifecycle_cm_replaces_existing_workers_when_population_weights_change() {
    let game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(game.city_worker_lifecycle_test(), (true, true, true));
}

#[test]
fn city_events_preserve_other_manual_workers_and_normal_build_completion_does_not_arrange() {
    let mut game = Simulation::flat_world(Terrain::Plains);
    game.create_city(HUMAN, 12, 24);
    let manual = offset_native_by_map(12, 24, 1, 0);
    game.tile_mut(manual.0, manual.1).terrain = Terrain::Mountains;
    game.cities[0].worked_tiles = vec![manual];
    game.cities[0].specialists = [0; 3];
    game.create_city(HUMAN, 30, 40);
    assert_eq!(game.cities[0].worked_tiles, vec![manual]);
    game.cities[1].size = 2;
    game.cities[1].specialists = [0, 0, 1];
    game.reduce_city_population(1);
    assert_eq!(game.cities[0].worked_tiles, vec![manual]);
    game.players[HUMAN].known.push(Tech::POTTERY);
    game.cities[0].production = Production::Building(Building::GRANARY);
    game.cities[0].shields = 100;
    game.cities[0].food = 0;
    game.process_cities();
    assert!(game.cities[0].has_building(Building::GRANARY));
    assert_eq!(game.cities[0].size, 1);
    assert_eq!(game.cities[0].worked_tiles, vec![manual]);
}

#[test]
fn population_loss_uses_one_draw_for_both_nationality_and_job() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 0, 24);
    let city = &mut game.cities[0];
    city.size = 5;
    city.foreign_citizens = vec![(1, 3)];
    city.citizen_ages.clear();
    city.specialists = [1, 1, 1];
    city.worked_tiles = vec![(game.map_wrap.width() - 1, 23), (1, 25)];
    let mut covered = [false; 5];
    for seed in 1..=100 {
        let mut trial = game.clone();
        trial.set_random_seed(seed);
        let mut expected = trial.clone();
        let slot = expected.rand_below(5) as usize;
        covered[slot] = true;
        let lost = trial.apply_population_loss(0, 1);
        assert_eq!(trial.random_snapshot(), expected.random_snapshot());
        assert_eq!(lost, if slot < 2 { HUMAN } else { 1 });
        let city = &trial.cities[0];
        assert_eq!(city.size, 4);
        assert_eq!(city.worked_tiles.len(), if slot < 2 { 1 } else { 2 });
        assert_eq!(city.total_specialists(), if slot < 2 { 3 } else { 2 });
        if slot < 2 {
            assert_eq!(city.worked_tiles[0], game.cities[0].worked_tiles[1 - slot]);
        }
        trial.apply_population_loss(0, 3);
        let survivor = &trial.cities[0];
        assert_eq!(
            survivor.worked_tiles.len() as i32 + survivor.total_specialists(),
            1
        );
    }
    assert!(covered.into_iter().all(|v| v));
}

#[test]
fn founding_consumes_the_unit_and_releases_its_guard_and_task_state() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    let founder = game.spawn_unit(HUMAN, UnitKind::Settler, 10, 24);
    let guard = game.spawn_unit(HUMAN, UnitKind::Spearman, 10, 24);
    assert!(game.assign_ai_guard(guard, guards::GuardTarget::Unit(founder)));
    game.goto_orders.set(founder, (10, 24));
    game.ai.memory.worker_tasks.insert(founder);
    assert!(game.apply(Command::FoundCity(founder)));
    assert!(!game.goto_orders.has(founder));
    assert!(!game.ai.memory.worker_tasks.contains(&founder));
    assert!(!game.ai.memory.guard_requests.contains(&founder));
    assert!(!game.ai.memory.guard_targets.contains_key(&guard));
    assert!(game.validate_ai_guards());
}

/// Growth comes first in a city's turn, so the citizen it adds can leave with
/// the Settler finished that turn.
#[test]
fn growth_comes_before_production() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    let id = game.cities[0].id;
    let target = Production::Unit(UnitKind::Settler);
    game.cities[0].size = 2;
    game.cities[0].food = Simulation::growth_box(2) + 20;
    game.cities[0].shields = target.cost();
    assert!(game.apply(Command::Produce(id, target)));
    game.process_cities();
    assert_eq!((game.cities[0].size, game.cities[0].food), (1, 0));
    assert!(
        game.units
            .iter()
            .any(|unit| unit.kind == UnitKind::Settler && unit.home_city == Some(id))
    );
}

/// Clears every river and water from a city's neighborhood so size caps apply.
fn dry_city_site(game: &mut Simulation, x: i32, y: i32) {
    for (tx, ty) in std::iter::once((x, y)).chain(game.map_wrap.eight_way_neighbors(x, y)) {
        let tile = game.tile_mut(tx, ty);
        tile.river = false;
        tile.river_edges = 0;
        if tile.terrain.is_water() {
            tile.terrain = Terrain::Grassland;
        }
    }
}

#[test]
fn a_completed_aqueduct_allows_growth_from_the_next_turn() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    dry_city_site(&mut game, 10, 20);
    let id = game.cities[0].id;
    game.discover(HUMAN, Tech::CONSTRUCTION);
    let target = Production::Building(Building::AQUEDUCT);
    game.cities[0].size = 6;
    game.cities[0].food = Simulation::growth_box(6) + 20;
    assert!(game.apply(Command::Produce(id, target)));
    game.cities[0].shields = target.cost();
    game.process_cities();
    assert!(game.cities[0].has_building(Building::AQUEDUCT));
    assert_eq!(game.cities[0].size, 6);
    game.process_cities();
    assert_eq!(game.cities[0].size, 7);
}

/// Past 6 a city needs an Aqueduct or fresh water, and past 12 a Hospital or
/// Shakespeare's Theater as well. Nothing but the byte limits it after that.
#[test]
fn city_size_needs_water_first_and_then_a_hospital() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    let limit = |game: &mut Simulation, buildings: &[Building]| {
        game.cities[0].buildings = buildings.to_vec();
        game.city_size_limit(&game.cities[0])
    };
    const AQUEDUCT: Building = Building::AQUEDUCT;
    for hospital in [Building::HOSPITAL, Building::SHAKESPEARES_THEATER] {
        assert_eq!(limit(&mut game, &[]), 6);
        assert_eq!(limit(&mut game, &[hospital]), 6);
        assert_eq!(limit(&mut game, &[AQUEDUCT]), 12);
        assert_eq!(limit(&mut game, &[AQUEDUCT, hospital]), 255);
        let (x, y) = game.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
        game.tile_mut(x, y).river = true;
        assert_eq!(limit(&mut game, &[]), 6, "a river beside the city");
        game.tile_mut(x, y).river = false;
        // The generator stores a lake as Coast.
        game.tile_mut(x, y).terrain = Terrain::Coast;
        assert_eq!(limit(&mut game, &[]), 12, "a lake beside the city");
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(10, 20).river = true;
        assert_eq!(limit(&mut game, &[]), 12);
        assert_eq!(limit(&mut game, &[hospital]), 255);
        game.tile_mut(10, 20).river = false;
    }
}

/// The default build list asks for an Aqueduct once a town is at its size
/// cap. The old `size >= 7` trigger could never fire: a dry town stops at 6.
#[test]
fn default_production_wants_an_aqueduct_at_the_town_size_cap() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    game.create_city(HUMAN, 10, 20);
    dry_city_site(&mut game, 10, 20);
    game.discover(HUMAN, Tech::CONSTRUCTION);
    let id = game.cities[0].id;
    game.cities[0].buildings.extend([
        Building::TEMPLE,
        Building::GRANARY,
        Building::LIBRARY,
        Building::MARKETPLACE,
    ]);
    game.cities[0].size = 5;
    assert_ne!(
        game.choose_ai_production(HUMAN, id),
        Production::Building(Building::AQUEDUCT)
    );
    game.cities[0].size = game.city_size_limit(&game.cities[0]);
    assert_eq!(game.cities[0].size, 6);
    assert_eq!(
        game.choose_ai_production(HUMAN, id),
        Production::Building(Building::AQUEDUCT)
    );
}

/// `growth_box` reads the native granary table, whose Town, City and
/// Metropolis steps follow RULE `maxCity1Size` and `maxCity2Size`.
#[test]
fn growth_box_follows_the_native_granary_table() {
    let economy = &crate::rules::native::economy().city;
    for size in 1..=20 {
        assert_eq!(
            Simulation::growth_box(size),
            economy.granary_food(size),
            "size {size}"
        );
    }
    let town = economy.town_max_size;
    let city = economy.city_max_size;
    assert!(Simulation::growth_box(town) < Simulation::growth_box(town + 1));
    assert_eq!(
        Simulation::growth_box(town + 1),
        Simulation::growth_box(city)
    );
    assert!(Simulation::growth_box(city) < Simulation::growth_box(city + 1));
}

#[test]
fn ordinary_food_surplus_grows_city_and_food_deficit_shrinks_it() {
    let mut growing = Simulation::flat_world(Terrain::Mountains);
    let (x, y) = (10, 20);
    growing.tile_mut(x, y).terrain = Terrain::Grassland;
    let food_tile = offset_native_by_map(x, y, 1, 0);
    growing.tile_mut(food_tile.0, food_tile.1).terrain = Terrain::Grassland;
    growing.create_city(HUMAN, x, y);
    let id = growing.cities[0].id;
    growing.cities[0].food = Simulation::growth_box(1) - 1;
    growing.process_cities();
    let grew = growing
        .cities
        .iter()
        .any(|city| city.id == id && city.size == 2);
    assert!(grew, "ordinary food surplus should grow a city");

    let mut shrinking = Simulation::flat_world(Terrain::Desert);
    shrinking.create_city(HUMAN, x, y);
    let id = shrinking.cities[0].id;
    shrinking.cities[0].size = 2;
    shrinking.cities[0].food = 0;
    shrinking.reconcile_city_workers();
    shrinking.process_cities();
    let shrank = shrinking
        .cities
        .iter()
        .any(|city| city.id == id && city.size == 1);
    assert!(shrank, "ordinary food deficit should shrink a city");
}

#[test]
fn overlapping_cities_reserve_worked_tiles_and_release_them_on_reassignment() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.sign_pact(HUMAN, 1, Pact::War);
    game.units.clear();
    let second = offset_native_by_map(10, 20, 3, 0);
    game.create_city(HUMAN, 10, 20);
    game.create_city(HUMAN, second.0, second.1);
    let shared = offset_native_by_map(10, 20, 1, 0);
    let first = game.cities[0].id;
    let second = game.cities[1].id;
    for id in [first, second] {
        assert!(game.apply(Command::Specialist {
            city_id: id,
            index: 2,
            delta: 1,
        }));
    }
    assert!(game.apply(Command::WorkCityTile {
        city_id: first,
        x: shared.0,
        y: shared.1,
    }));
    assert!(!game.apply(Command::WorkCityTile {
        city_id: second,
        x: shared.0,
        y: shared.1,
    }));
    assert!(game.apply(Command::WorkCityTile {
        city_id: first,
        x: shared.0,
        y: shared.1,
    }));
    assert!(game.apply(Command::WorkCityTile {
        city_id: second,
        x: shared.0,
        y: shared.1,
    }));

    game.spawn_unit(1, UnitKind::Warrior, shared.0, shared.1);
    game.reconcile_city_workers();
    assert!(!game.cities[1].worked_tiles.contains(&shared));
    assert_eq!(game.cities[1].worked_tiles.len(), 1);
    assert!(!game.cities[0].worked_tiles.contains(&shared));
}

#[test]
fn coinage_constant_names_the_convert_building() {
    let data = Building::COINAGE.data();
    assert_eq!(data.name, "Wealth");
    assert_eq!(data.genus, Genus::Convert);
}

#[test]
fn ai_city_that_cannot_build_its_item_switches_to_something_buildable() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    // A civilization ID unknown to the catalog matches no unit mask, so it can
    // build no units; with no technology few buildings are open either.
    game.players[1].name = "Atlantis".into();
    game.players[1].civilization_id = Some("atlantis".into());
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.create_city(1, 20, 24);
    let id = game.cities[0].id;
    assert!(!game.unit_available(1, UnitKind::Warrior));
    game.cities[0].production = Production::Unit(UnitKind::Warrior);
    game.cities[0].shields = 0;

    game.process_player_cities(1);

    let city = game.city_by_id(id).unwrap();
    assert!(
        game.can_produce(city, city.production),
        "AI production must be buildable, got {:?}",
        city.production
    );
    let fallback = game.choose_ai_production(1, id);
    assert!(game.can_produce(game.city_by_id(id).unwrap(), fallback));
}

#[test]
fn ai_fallback_is_coinage_when_nothing_else_is_buildable() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].name = "Atlantis".into();
    game.players[1].civilization_id = Some("atlantis".into());
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.create_city(1, 20, 24);
    let city = game.cities[0].clone();
    assert_eq!(
        game.ai_fallback_production(&city),
        Production::Building(Building::COINAGE)
    );
    assert!(game.can_produce(&city, Production::Building(Building::COINAGE)));
}

#[test]
fn leader_can_never_be_produced_or_queued() {
    for civilization in crate::rules::civilizations::all() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[1].name = civilization.name.clone();
        game.players[1].known = Tech::all().collect();
        game.create_city(1, 20, 24);
        let city = game.cities[0].clone();
        assert!(
            !game.can_produce(&city, Production::Unit(UnitKind::Leader)),
            "{} must not be able to build a Leader",
            civilization.name
        );
        let view = game.city_manager_view(city.city_id()).unwrap();
        let leader = view
            .units
            .iter()
            .find(|unit| unit.kind == UnitKind::Leader)
            .expect("the city screen lists every native unit");
        assert!(
            !leader.available,
            "{} sees a buildable Leader",
            civilization.name
        );
        assert!(
            !leader.can_queue,
            "{} can queue a Leader",
            civilization.name
        );
    }
}

#[test]
fn the_city_screen_lists_an_army_only_in_the_military_academy_city() {
    let (mut game, id) = leader_test_game();
    let army = |game: &Simulation| {
        game.city_manager_view(id)
            .unwrap()
            .units
            .into_iter()
            .find(|unit| unit.kind == UnitKind::Army)
            .unwrap()
    };
    // One city allows no Army (cap), and there is no Academy yet.
    assert!(!army(&game).available);
    for x in [4, 12, 28, 36] {
        game.create_city(HUMAN, x, 36);
    }
    assert!(!army(&game).available);
    game.cities[0].buildings.push(Building::MILITARY_ACADEMY);
    let view = army(&game);
    assert!(view.available && view.can_queue && view.can_change);
}

#[test]
fn leader_is_not_capturable() {
    assert_eq!(
        crate::sim::action_rules::unit_type_flag(UnitKind::Leader, "Capturable"),
        Some(false)
    );
}

fn leader_test_game() -> (Simulation, CityId) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[HUMAN].known = Tech::all().collect();
    game.create_city(HUMAN, 20, 24);
    let id = game.cities[0].id;
    (game, id)
}

fn spawn_leader(game: &mut Simulation, scientific: bool, x: i32, y: i32) -> UnitId {
    let id = game.spawn_unit(HUMAN, UnitKind::Leader, x, y);
    game.units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .scientific = scientific;
    id
}

#[test]
fn military_leaders_finish_improvements_and_small_wonders_but_not_great_wonders() {
    let (game, _) = leader_test_game();
    let small_wonder = Building::all()
        .find(|b| {
            b.data().genus == crate::rules::Genus::SmallWonder
                && game.can_produce(&game.cities[0], Production::Building(*b))
        })
        .expect("a producible Small Wonder exists");
    for building in [Building::TEMPLE, small_wonder] {
        let (mut game, city) = leader_test_game();
        let leader = spawn_leader(&mut game, false, 20, 24);
        game.cities[0].production = Production::Building(building);
        game.cities[0].shields = 0;
        assert!(game.complete_production(leader, city), "{building:?}");
    }
    let (mut game, city) = leader_test_game();
    let leader = spawn_leader(&mut game, false, 20, 24);
    game.cities[0].production = Production::Building(Building::PYRAMIDS);
    game.cities[0].shields = 0;
    assert!(
        !game.complete_production(leader, city),
        "a military Leader cannot rush a Great Wonder"
    );
    assert_eq!(game.cities[0].shields, 0);
    assert!(game.unit_by_id(leader).is_some());
}

#[test]
fn scientific_leaders_finish_great_wonders_and_cannot_form_armies() {
    let (mut game, city) = leader_test_game();
    let leader = spawn_leader(&mut game, true, 20, 24);
    game.cities[0].production = Production::Building(Building::PYRAMIDS);
    game.cities[0].shields = 0;
    assert!(game.complete_production(leader, city));
    assert_eq!(
        game.cities[0].shields,
        Production::Building(Building::PYRAMIDS).cost()
    );
    assert!(game.unit_by_id(leader).is_none(), "the Leader is expended");

    let (mut game, _) = leader_test_game();
    for index in 0..4 {
        game.create_city(HUMAN, 20 + 3 * (index + 1), 24);
    }
    let scientific = spawn_leader(&mut game, true, 20, 24);
    let military = spawn_leader(&mut game, false, 20, 24);
    assert!(!game.can_form_army(game.unit_by_id(scientific).unwrap()));
    assert!(game.can_form_army(game.unit_by_id(military).unwrap()));
}

#[test]
fn either_leader_finishes_a_spaceship_part() {
    for scientific in [false, true] {
        let (mut game, city) = leader_test_game();
        game.cities[0].buildings.push(Building::FACTORY);
        game.tile_mut(20, 24).resource = Some(crate::sim::Resource::Aluminum);
        game.cities[0].buildings.push(Building::APOLLO_PROGRAM);
        let (part, _) = crate::sim::spaceship::SPACE_PART_PROJECTS
            .into_iter()
            .find(|&(part, _)| game.can_produce(&game.cities[0], Production::Building(part)))
            .expect("a part this city can build");
        let leader = spawn_leader(&mut game, scientific, 20, 24);
        game.cities[0].production = Production::Building(part);
        game.cities[0].shields = 0;
        assert!(game.complete_production(leader, city));
        assert!(game.unit_by_id(leader).is_none());
    }
}

/// The audit's worked example: a size 12 city with 100 of a wonder's 400
/// shields.
#[test]
fn a_scientific_leader_fills_a_wonders_stock_and_a_military_one_is_refused() {
    let (game, _) = leader_test_game();
    let wonder = Building::all()
        .filter(|&building| game.can_produce(&game.cities[0], Production::Building(building)))
        .find(|building| {
            building.data().genus == crate::rules::Genus::GreatWonder && building.data().cost == 400
        })
        .expect("a wonder of 400 shields");
    for (scientific, stock) in [(true, 400), (false, 100)] {
        let (mut game, city) = leader_test_game();
        game.cities[0].size = 12;
        game.cities[0].production = Production::Building(wonder);
        game.cities[0].shields = 100;
        let leader = spawn_leader(&mut game, scientific, 20, 24);
        assert_eq!(game.complete_production(leader, city), scientific);
        assert_eq!((game.cities[0].size, game.cities[0].shields), (12, stock));
        assert_eq!(game.unit_by_id(leader).is_some(), !scientific);
    }
}

#[test]
fn leader_completes_only_legal_buildings() {
    for (building, scientific) in [(Building::PYRAMIDS, true), (Building::TEMPLE, false)] {
        let (mut game, city) = leader_test_game();
        let leader = spawn_leader(&mut game, scientific, 20, 24);
        game.cities[0].production = Production::Building(building);
        game.cities[0].shields = 0;
        assert!(game.complete_production(leader, city), "{building:?}");
        assert_eq!(
            game.cities[0].shields,
            Production::Building(building).cost()
        );
        assert!(game.cities[0].bought_production);
        assert!(game.unit_by_id(leader).is_none(), "the Leader is expended");
    }

    let refused: Vec<(&str, Production)> = vec![
        ("Wealth", Production::Building(Building::COINAGE)),
        ("a unit", Production::Unit(UnitKind::Warrior)),
    ];
    for (label, production) in refused {
        let (mut game, city) = leader_test_game();
        let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
        game.cities[0].production = production;
        game.cities[0].shields = 0;
        assert!(!game.complete_production(leader, city), "{label}");
        assert_eq!(game.cities[0].shields, 0, "{label}");
        assert!(game.unit_by_id(leader).is_some(), "{label}");
    }

    let (mut game, city) = leader_test_game();
    let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
    game.cities[0].production = Production::Building(Building::TEMPLE);
    game.cities[0].buildings.push(Building::TEMPLE);
    assert!(!game.complete_production(leader, city), "already built");
    game.cities[0].buildings.clear();
    game.cities[0].shields = Production::Building(Building::TEMPLE).cost();
    assert!(!game.complete_production(leader, city), "already completed");

    let (mut game, _) = leader_test_game();
    game.create_city(1, 30, 24);
    let foreign = game.cities[1].id;
    let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 30, 24);
    game.cities[1].production = Production::Building(Building::TEMPLE);
    assert!(
        !game.complete_production(leader, foreign),
        "another civilization's city"
    );
}

#[test]
fn completed_production_cannot_go_into_a_wonder() {
    let (mut game, city) = leader_test_game();
    let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
    game.cities[0].production = Production::Building(Building::TEMPLE);
    game.cities[0].shields = 0;
    let gold = game.players[HUMAN].gold;
    assert!(game.complete_production(leader, city));
    let can_switch = |game: &Simulation, building| {
        game.can_change_production(&game.cities[0], Production::Building(building))
    };
    assert!(can_switch(&game, Building::LIBRARY));
    assert!(!can_switch(&game, Building::PYRAMIDS));
    game.process_player_cities(HUMAN);
    assert!(game.players[HUMAN].gold <= gold + 50);
}

#[test]
fn completed_item_finishes_at_turn_end() {
    let (mut game, city) = leader_test_game();
    let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
    game.cities[0].production = Production::Building(Building::TEMPLE);
    game.cities[0].shields = 0;
    assert!(game.complete_production(leader, city));
    game.process_player_cities(HUMAN);
    assert!(game.cities[0].has_building(Building::TEMPLE));
}

#[test]
fn propaganda_halves_resentment_once_and_trade_keeps_it() {
    use lifecycle::TransferReason::{Conversion, Propaganda, Trade};
    for (reason, expected) in [(Propaganda, (4, 0)), (Conversion, (4, 0)), (Trade, (9, 1))] {
        let (mut game, _) = leader_test_game();
        game.cities[0].draft_turns = 9;
        game.cities[0].whip_turns = 1;
        game.transfer_city_because(0, 1, reason);
        let city = &game.cities[0];
        assert_eq!((city.draft_turns, city.whip_turns), expected);
    }
}

#[test]
fn first_city_bonus_uses_the_best_buildable_fighters() {
    let mut game = Simulation::empty_grassland_world();
    // Use the standard Spearman line regardless of the generated civilization.
    game.use_output_neutral_civilization(1);
    game.game_rules.difficulty = crate::rules::game_rules::Difficulty::Monarch;
    game.players[1].known = vec![Tech::BRONZE_WORKING, Tech::WARRIOR_CODE];
    game.create_city(1, 20, 24);
    let count = |kind| game.units_owned_by(1).filter(|u| u.kind == kind).count();
    assert_eq!(count(UnitKind::Spearman), 2);
    assert_eq!(count(UnitKind::Archer), 1);
}

#[test]
fn leader_in_a_traded_city_is_lost_not_handed_over() {
    let (mut game, _) = leader_test_game();
    let inside = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
    game.units
        .iter_mut()
        .find(|u| u.id == inside)
        .unwrap()
        .moves_left = 3;
    game.transfer_city_because(0, 1, lifecycle::TransferReason::Trade);
    assert!(
        game.units
            .iter()
            .all(|unit| unit.kind != UnitKind::Leader || unit.owner == HUMAN),
        "a Leader never changes owner"
    );
    assert!(
        game.unit_by_id(inside).is_none(),
        "the Leader in the city is lost"
    );

    let (mut game, _) = leader_test_game();
    let outside = game.spawn_unit(HUMAN, UnitKind::Leader, 40, 24);
    game.transfer_city_because(0, 1, lifecycle::TransferReason::Trade);
    assert_eq!(
        game.unit_by_id(outside).map(|unit| unit.owner),
        Some(HUMAN),
        "a Leader outside the city is unaffected"
    );
}

/// A human's box is 20, 40 or 60 at every difficulty; a computer player's has
/// the difficulty's cost factor.
#[test]
fn the_food_box_follows_the_owner_and_the_difficulty() {
    use crate::rules::game_rules::Difficulty;
    let mut game = Simulation::new(crate::test_support::seeded_map());
    for (difficulty, boxes) in [
        (Difficulty::Chieftain, [40, 80, 120]),
        (Difficulty::Warlord, [24, 48, 72]),
        (Difficulty::Regent, [20, 40, 60]),
        (Difficulty::Monarch, [18, 36, 54]),
        (Difficulty::Emperor, [16, 32, 48]),
        (Difficulty::Demigod, [14, 28, 42]),
        (Difficulty::Deity, [12, 24, 36]),
        (Difficulty::Sid, [8, 16, 24]),
    ] {
        game.game_rules.difficulty = difficulty;
        let of = |owner| [1, 6, 7, 12, 13, 200].map(|size| game.food_box(owner, size));
        assert_eq!(of(HUMAN), [20, 20, 40, 40, 60, 60], "{difficulty:?}");
        let [town, city, metropolis] = boxes;
        assert_eq!(
            of(1),
            [town, town, city, city, metropolis, metropolis],
            "{difficulty:?}"
        );
    }
}

/// A dry city of `size` with `buildings`, after one turn's growth.
fn grown(owner: usize, size: i32, buildings: &[Building], food: i32, surplus: i32) -> City {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(owner, 10, 20);
    let city = &mut game.cities[0];
    city.size = size;
    city.food = food;
    city.buildings = buildings.to_vec();
    let rules = game.growth_rules(&game.cities[0]);
    let mut city = game.cities[0].clone();
    city.resolve_growth(surplus, rules);
    city
}

#[test]
fn growth_empties_the_box_and_a_granary_keeps_half() {
    let after = |size, buildings: &[Building], food, surplus| {
        let city = grown(HUMAN, size, buildings, food, surplus);
        (city.size, city.food)
    };
    const AQUEDUCT: Building = Building::AQUEDUCT;
    const GRANARY: Building = Building::GRANARY;
    const HOSPITAL: Building = Building::HOSPITAL;
    assert_eq!(after(6, &[AQUEDUCT], 18, 5), (7, 0));
    assert_eq!(after(6, &[AQUEDUCT, GRANARY], 18, 5), (7, 10));
    // A Granary needs no filling first.
    assert_eq!(after(2, &[GRANARY], 0, 20), (3, 10));
    assert_eq!(after(12, &[AQUEDUCT, HOSPITAL, GRANARY], 38, 2), (13, 20));
    assert_eq!(after(16, &[AQUEDUCT, HOSPITAL], 58, 4), (17, 0));
    assert_eq!(after(16, &[AQUEDUCT, HOSPITAL, GRANARY], 58, 4), (17, 30));
    // Held back, the store stays at a full box.
    assert_eq!(after(6, &[GRANARY], 18, 5), (6, 20));
    assert_eq!(after(6, &[HOSPITAL], 18, 5), (6, 20));
    assert_eq!(after(12, &[AQUEDUCT], 38, 9), (12, 40));
    // Famine takes one citizen, however large the deficit.
    assert_eq!(after(4, &[GRANARY], 12, -35), (3, 0));
}

#[test]
fn a_deity_rival_grows_on_its_smaller_box() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.game_rules.difficulty = crate::rules::game_rules::Difficulty::Deity;
    game.create_city(1, 10, 20);
    let city = &mut game.cities[0];
    city.size = 3;
    city.food = 8;
    city.buildings = vec![Building::GRANARY];
    let rules = game.growth_rules(&game.cities[0]);
    let mut city = game.cities[0].clone();
    city.resolve_growth(5, rules);
    assert_eq!((city.size, city.food), (4, 6));
}

/// Longevity, anywhere in the empire, brings a second citizen unless the first
/// one brought the city to its limit.
#[test]
fn longevity_grows_a_city_by_two() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    game.create_city(HUMAN, 30, 20);
    game.cities[1].buildings.push(Building::LONGEVITY);
    game.completed_wonders.push(Building::LONGEVITY);
    for (size, expected) in [(4, 6), (5, 6)] {
        let mut city = game.cities[0].clone();
        city.size = size;
        city.food = 19;
        let entertainers = city.entertainers();
        let rules = game.growth_rules(&city);
        assert_eq!(rules.size_after(size, 19, 1, 1), expected);
        city.resolve_growth(1, rules);
        assert_eq!((city.size, city.food), (expected, 0));
        assert_eq!(city.entertainers() - entertainers, expected - size);
    }
}

/// Pyramids act as a Granary through `city_has_granary`, so the continental
/// Granary keeps the half box too.
#[test]
fn pyramids_granary_keeps_half_the_box() {
    let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    game.create_city(HUMAN, 12, 20);
    game.cities[0].buildings.push(Building::PYRAMIDS);
    assert!(
        game.city_has_granary(&game.cities[1]),
        "Pyramids grant a Granary on their continent"
    );
    let rules = game.growth_rules(&game.cities[1]);
    let mut city = game.cities[1].clone();
    city.size = 5;
    city.food = 19;
    city.resolve_growth(1, rules);
    assert_eq!((city.size, city.food), (6, 10));
}

/// Size 7 with 30 food pays a Settler: 10 with a Granary, 0 without. A loss
/// within a size class leaves the store alone.
#[test]
fn a_smaller_size_class_keeps_at_most_half_its_box() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    let after = |game: &mut Simulation, from, to, food| {
        game.cities[0].size = to;
        game.cities[0].food = food;
        game.food_after_shrinking(&game.cities[0], from)
    };
    assert_eq!(after(&mut game, 7, 5, 30), 0);
    assert_eq!(after(&mut game, 9, 7, 30), 30);
    game.cities[0].buildings.push(Building::GRANARY);
    assert_eq!(after(&mut game, 7, 5, 30), 10);
    assert_eq!(after(&mut game, 7, 5, 4), 4);
    assert_eq!(after(&mut game, 13, 12, 50), 20);
    assert_eq!(after(&mut game, 9, 7, 30), 30);

    let id = game.cities[0].id;
    game.cities[0].size = 8;
    game.cities[0].food = 30;
    game.reduce_city_by(id, 3);
    assert_eq!((game.cities[0].size, game.cities[0].food), (5, 10));
}

#[test]
fn disorder_leaves_the_store_alone_and_resisters_do_not_eat() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    let city = &mut game.cities[0];
    city.size = 8;
    city.foreign_citizens = vec![(1, 3)];
    let mut forecast = game.city_forecast(&game.cities[0]);
    forecast.food = 14;
    for (resisters, disorder, surplus) in [(0, false, -2), (3, false, 4), (3, true, 0)] {
        game.cities[0].resisters = vec![(1, resisters)];
        forecast.disorder = disorder;
        assert_eq!(forecast.food_surplus(&game.cities[0]), surplus);
    }
}

/// A size 30 city goes through full turns, a save and load, and its screens.
#[test]
fn a_size_thirty_city_plays_saves_and_shows() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    game.create_city(1, 30, 20);
    for index in 0..2 {
        let city = &mut game.cities[index];
        city.size = 30;
        city.specialists = [0, 0, 30];
        city.food = 59;
        city.buildings
            .extend([Building::AQUEDUCT, Building::HOSPITAL]);
        let id = city.id;
        game.arrange_city_event_workers(id);
    }
    let placed = |city: &City| city.worked_tiles.len() as i32 + city.total_specialists();
    for city in &game.cities {
        assert_eq!(placed(city), 30);
        assert!(city.worked_tiles.len() <= 20);
    }
    for _ in 0..3 {
        game.end_turn();
        for city in &game.cities {
            assert!(city.size > 20, "{}", city.size);
            assert_eq!(placed(city), city.size);
        }
    }
    let id = game.cities[0].id;
    let view = game.city_manager_view(id).expect("the viewer's own city");
    assert_eq!(view.size, game.cities[0].size);
    assert_eq!((view.growth_box, view.growth_limited), (60, false));
    let path = std::env::temp_dir().join(format!("civcraft-size-30-{}", std::process::id()));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.cities[0].size, game.cities[0].size);
    assert_eq!(loaded.cities[0].worked_tiles, game.cities[0].worked_tiles);
}

#[test]
fn an_agent_city_whose_build_becomes_impossible_gets_no_classic_choice() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].known.clear();
    game.create_city(1, 20, 24);
    let id = game.cities[0].id;
    let impossible = Production::Unit(UnitKind::Swordsman);
    assert!(!game.can_produce(&game.cities[0], impossible));
    let classic = game.choose_ai_production(1, id);
    assert_ne!(classic, Production::Building(Building::COINAGE));
    game.players[1].control = crate::sim::ControlMode::Agent(crate::sim::AgentId(1));
    game.cities[0].production = impossible;
    game.cities[0].shields = 0;

    game.process_player_cities(1);

    assert_eq!(
        game.city_by_id(id).unwrap().production,
        Production::Building(Building::COINAGE),
        "the agent's brain chooses, not the classic AI"
    );
}

#[test]
fn city_commands_work_for_a_seat_off_screen() {
    use crate::sim::{AgentId, ControlMode, Government, WorklistEdit};
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].control = ControlMode::Agent(AgentId(1));
    game.create_city(1, 20, 24);
    let id = game.cities[0].id;
    assert_ne!(game.viewer(), 1);
    assert!(!game.governor_controls(id));

    game.cities[0].production = Production::Building(Building::COINAGE);
    let warrior = Production::Unit(UnitKind::Warrior);
    assert!(game.apply_for(1, Command::Produce(id, warrior)));
    assert_eq!(game.cities[0].production, warrior);

    assert!(game.apply_for(
        1,
        Command::EditWorklist {
            city_id: id,
            edit: WorklistEdit::Append(warrior),
        }
    ));
    assert_eq!(game.cities[0].worklist, vec![warrior]);

    game.players[1].government = Government::MONARCHY;
    game.players[1].gold = 1_000;
    game.cities[0].shields = 0;
    game.cities[0].founded_turn = game.turn - 1;
    assert!(game.apply_for(1, Command::RushProduction(id)));
    assert!(game.cities[0].bought_production);
    assert!(game.players[1].gold < 1_000);

    game.cities[0].buildings.push(Building::TEMPLE);
    let gold = game.players[1].gold;
    assert!(game.apply_for(1, Command::SellBuilding(id, Building::TEMPLE)));
    assert!(!game.cities[0].has_building(Building::TEMPLE));
    assert!(game.players[1].gold > gold);

    let goal = Tech::all()
        .find(|&tech| tech.is_researchable_advance() && !game.has_tech(1, tech))
        .unwrap();
    assert!(game.apply_for(1, Command::Research(goal)));
    assert_eq!(game.players[1].research_goal, goal);

    assert!(game.apply_for(1, Command::SetRates([40, 0, 60])));
    assert_eq!(game.players[1].rates, [40, 0, 60]);

    let (x, y) = game.cities[0].worked_tiles[0];
    assert!(game.apply_for(
        1,
        Command::Specialist {
            city_id: id,
            index: 0,
            delta: 1,
        }
    ));
    assert!(game.cities[0].worked_tiles.is_empty());
    assert!(game.apply_for(1, Command::WorkCityTile { city_id: id, x, y }));
    assert_eq!(game.cities[0].worked_tiles, vec![(x, y)]);

    let philosophy = Tech::from_name("Philosophy").unwrap();
    game.players[1].pending_free_advance = Some(philosophy);
    let free = game.free_advance_choices(1)[0];
    assert!(game.apply_for(1, Command::ChooseFreeAdvance(free)));
    assert!(game.has_tech(1, free));
    assert_eq!(game.players[1].pending_free_advance, None);
}

/// ECO-50: a city tile has a road nobody built, and a railroad while its
/// owner knows Steam Power, whether the city is founded, taken or handed over.
#[test]
fn a_city_tile_has_a_road_and_with_steam_power_a_railroad() {
    let mut game = Simulation::empty_grassland_world();
    let ways = |game: &Simulation, (x, y): (i32, i32)| {
        let tile = game.tile(x, y);
        (tile.road, tile.railroad)
    };
    let (ours, theirs) = ((10, 20), (20, 20));
    game.create_city(HUMAN, ours.0, ours.1);
    let rival = game.create_city(1, theirs.0, theirs.1);
    assert_eq!(ways(&game, ours), (true, false));

    game.discover(HUMAN, Tech::STEAM_POWER);
    assert_eq!(ways(&game, ours), (true, true));
    assert_eq!(ways(&game, theirs), (true, false));
    game.create_city(HUMAN, 30, 20);
    assert_eq!(ways(&game, (30, 20)), (true, true));

    let index = game.city_index_by_id(rival).unwrap();
    game.cities[index].size = 4;
    let mut traded = game.clone();
    traded.transfer_traded_city(index, HUMAN);
    assert_eq!(ways(&traded, theirs), (true, true));

    game.sign_pact(HUMAN, 1, Pact::War);
    let taker = game.spawn_unit(HUMAN, UnitKind::Warrior, theirs.0, theirs.1);
    game.capture_city_if_needed(taker, theirs.0, theirs.1);
    assert_eq!(ways(&game, theirs), (true, true));
    // A captor without Steam Power is left with the road.
    let city = game.city_index_by_id(rival).unwrap();
    game.transfer_traded_city(city, 1);
    assert_eq!(ways(&game, theirs), (true, false));
}

/// The worked example of the audit: three cities in a line, with roads only
/// between them.
#[test]
fn trade_and_movement_pass_through_a_city() {
    let mut game = Simulation::empty_grassland_world();
    let line: Vec<_> = (0..9).map(|step| game.east_by((10, 20), step)).collect();
    for at in [line[0], line[4], line[8]] {
        game.create_city(HUMAN, at.0, at.1);
    }
    for (step, &(x, y)) in line.iter().enumerate() {
        if step % 4 != 0 {
            game.tile_mut(x, y).road = true;
        }
    }
    let wine = game
        .map_wrap
        .eight_way_neighbor(line[0].0, line[0].1, 6)
        .unwrap();
    let tile = game.tile_mut(wine.0, wine.1);
    tile.terrain = Terrain::Hills;
    tile.resource = Some(crate::sim::Resource::Wine);
    tile.owner = Some(HUMAN);
    tile.road = true;
    let far = game.city_at(line[8].0, line[8].1).unwrap().clone();
    assert!(
        game.connected_resources(&far)
            .contains(&crate::sim::Resource::Wine)
    );

    let unit = game.spawn_unit(HUMAN, UnitKind::Warrior, line[3].0, line[3].1);
    game.refresh_visibility();
    for _ in 0..2 {
        assert!(game.apply(Command::MoveByDirection(unit, 2)));
    }
    let unit = game.unit_by_id(unit).unwrap();
    assert_eq!((unit.x, unit.y), line[5]);
    assert_eq!(unit.moves_left, crate::sim::MOVE_FRAGMENTS / 3);
}

#[test]
fn founding_selects_a_legal_cheap_unit_and_respects_defenders() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    game.units.clear();
    game.players[HUMAN].civilization_id = Some(
        crate::rules::native::civilizations()
            .civilizations
            .iter()
            .find(|c| c.noun == "Sumerians")
            .unwrap()
            .id
            .clone(),
    );
    game.players[HUMAN].known = vec![Tech::BRONZE_WORKING];
    game.tile_mut(10, 20).terrain = Terrain::Plains;
    game.create_city(HUMAN, 10, 20);
    assert_eq!(
        game.cities[0].production,
        Production::Unit(UnitKind::EnkiduWarrior)
    );
    game.players[HUMAN].civilization_id = Some(
        crate::rules::native::civilizations()
            .civilizations
            .iter()
            .find(|c| c.noun == "Romans")
            .unwrap()
            .id
            .clone(),
    );
    assert_eq!(
        game.cheap_garrison_unit(&game.cities[0]),
        Some(UnitKind::Warrior)
    );
    game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    game.cities[0].food = 1;
    assert_eq!(game.cheap_garrison_unit(&game.cities[0]), None);
    game.cities[0].food = 0;
    game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    assert_eq!(game.cheap_garrison_unit(&game.cities[0]), None);
}

/// `0x5d0e39`, `0x5c2320`; Civilopedia `PRTO_Worker`.
#[test]
fn workers_and_settlers_inside_a_city_join_it_up_to_its_size_limit() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(HUMAN, 10, 20);
    let city = game.cities.last().unwrap().id;
    let size = |game: &Simulation| game.city_by_id(city).unwrap().size;
    let join = |unit_id| Command::JoinCity {
        unit_id,
        city_id: city,
    };
    let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
    let outside = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 22);
    let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    assert!(game.apply(join(worker)));
    assert_eq!(size(&game), 2);
    assert!(!game.apply(join(outside)), "beside the city");
    assert!(!game.apply(join(warrior)));

    // At size 5 without an Aqueduct a Settler adds one citizen, not two.
    let index = game.city_index_by_id(city).unwrap();
    game.cities[index]
        .buildings
        .retain(|&b| b != Building::AQUEDUCT);
    game.cities[index].size = 5;
    let settler = game.spawn_unit(HUMAN, UnitKind::Settler, 10, 20);
    let late = game.spawn_unit(HUMAN, UnitKind::Settler, 10, 20);
    let at = game.cities[index].clone();
    assert!(game.city_forecast(&at).food_surplus(&at) >= 0);
    assert!(game.apply(join(settler)));
    assert_eq!(size(&game), 6);
    assert!(!game.apply(join(late)), "full");
}

#[test]
fn a_virtual_city_does_not_invent_road_trade_on_a_bare_river() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    // Exclude Seafaring coastal commerce from the river calculation.
    game.use_output_neutral_civilization(1);
    game.create_city(1, 4, 12);
    let mut city = game.cities[0].clone();
    city.x = 10;
    city.y = 24;
    city.buildings.clear();
    game.players[1].government = Government::REPUBLIC;
    let tile = game.tile_mut(city.x, city.y);
    tile.terrain = Terrain::Plains;
    tile.resource = None;
    tile.road = false;
    tile.railroad = false;
    tile.river = true;
    assert_eq!(
        game.city_tile_yields(&city, city.x, city.y, true, None).2,
        2
    );
}

#[test]
fn propaganda_confusion_wears_off_and_stops_at_none() {
    let (mut game, _) = leader_test_game();
    game.cities[0].confused_citizens = 2;
    for expected in [1, 0, 0, 0] {
        game.process_player_cities(HUMAN);
        assert_eq!(game.cities[0].confused_citizens, expected);
        assert!(game.temporarily_unhappy(&game.cities[0]) >= 0);
    }
}
