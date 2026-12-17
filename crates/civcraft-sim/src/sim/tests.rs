//! Unit tests spanning simulation subsystems; local rules are tested beside their modules.

mod gameplay;
pub(in crate::sim) mod source_scan;

#[test]
fn railroad_research_upgrades_centers_and_enables_worker_tracks() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let worker = game
        .units
        .iter()
        .find(|u| u.owner == HUMAN && u.kind == UnitKind::Worker)
        .unwrap()
        .clone();
    let (x, y) = (worker.x, worker.y);
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.tile_mut(nx, ny).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).river = false;
    game.tile_mut(nx, ny).river_edges = 0;
    game.create_city(HUMAN, nx, ny);
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Hills;
    tile.road = true;
    tile.river = false;
    tile.river_edges = 0;
    tile.mine = true;
    let initial = tile.yields();
    assert!(!game.apply(Command::Work(worker.unit_id(), WorkKind::Railroad)));
    game.discover(HUMAN, Tech::STEAM_POWER);
    assert!(game.tile(nx, ny).railroad);
    assert!(!game.apply(Command::Work(worker.unit_id(), WorkKind::Railroad)));
    for (cx, good) in [(16, Resource::Iron), (22, Resource::Coal)] {
        game.tile_mut(cx, 20).terrain = Terrain::Hills;
        game.tile_mut(cx, 20).resource = Some(good);
        game.create_city(HUMAN, cx, 20);
    }
    assert!(game.apply(Command::Work(worker.unit_id(), WorkKind::Railroad)));
    for _ in 0..11 {
        game.update_activities_and_restore();
        assert!(!game.tile(x, y).railroad);
    }
    game.update_activities_and_restore();
    assert!(game.tile(x, y).railroad);
    assert_eq!(
        game.tile(x, y).yields(),
        (initial.0, initial.1 + initial.1 / 2, initial.2)
    );
    assert_eq!(game.movement_cost_for(&worker, nx, ny), Some(0));
}

use super::*;
use crate::world::topology::{MAP_LINEAR_SCALE, MAP_TARGET_TILES, wrapped_map_vector};

/// Mirrors Civ III behavior.
#[test]
fn native_map_roster_controls_active_players_and_score_standings() {
    for (size, expected) in [
        (crate::mapgen::MapSize::Tiny, 4),
        (crate::mapgen::MapSize::Huge, 16),
    ] {
        let map = crate::mapgen::generate_for_map_size(42, size);
        let game = Simulation::new(map);
        assert_eq!(game.civilization_count, expected);
        assert_eq!(game.score_standings().len(), expected);
        for owner in 0..expected {
            assert!(game.player_alive(owner));
            assert_eq!(
                game.players[owner].known,
                crate::rules::civilizations::by_id(
                    game.players[owner].civilization_id.as_deref().unwrap()
                )
                .unwrap()
                .starting_techs
                .to_vec()
            );
        }
        for owner in expected..MAX_CIVILIZATIONS {
            assert!(!game.player_alive(owner));
        }
    }
}

#[test]
fn newly_founded_city_claims_a_square_and_culture_grows_it_to_the_work_radius() {
    for wrap in [MapWrap::X] {
        let mut game = Simulation::new(crate::mapgen::generate_with_wrap(42, wrap));
        game.cities.clear();
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Grassland;
            tile.known_by = [true; PLAYER_SLOTS].into();
            tile.owner = None;
            tile.border_city = None;
        }
        let (cx, cy) = (10, 24);
        game.create_city(HUMAN, cx, cy);

        // A new city owns only its 3×3 square, so it can work just the eight
        // adjacent tiles until culture earns the 21-tile fat X.
        let distances = game.map_wrap.step_distances_from(cx, cy);
        let owned = |game: &Simulation| {
            game.tiles
                .iter()
                .filter(|tile| tile.owner == Some(HUMAN))
                .count()
        };
        assert_eq!(owned(&game), 9, "wrap {wrap:?}");
        let map_wrap = game.map_wrap;
        let rank_tiles = |rank: i32| {
            distances
                .iter()
                .enumerate()
                .filter(move |(_, d)| **d == rank)
                .map(|(index, _)| map_wrap.position(index))
                .collect::<Vec<_>>()
        };
        for (x, y) in rank_tiles(1) {
            assert_eq!(game.tile(x, y).owner, Some(HUMAN), "wrap {wrap:?}");
            assert!(game.tile_can_support_worker(&game.cities[0], x, y));
        }
        for (x, y) in rank_tiles(2) {
            assert_eq!(game.tile(x, y).owner, None, "wrap {wrap:?}");
            assert!(!game.tile_can_support_worker(&game.cities[0], x, y));
        }

        game.cities[0].history = 10;
        game.rebuild_city_ownership();
        assert_eq!(owned(&game), 21, "wrap {wrap:?}");
        let second_ring_workable = rank_tiles(2)
            .into_iter()
            .filter(|&(x, y)| game.tile_can_support_worker(&game.cities[0], x, y))
            .count();
        assert_eq!(second_ring_workable, 12, "wrap {wrap:?}");
        let (x, y) = rank_tiles(3)[0];
        assert!(!game.tile_can_support_worker(&game.cities[0], x, y));
    }
}

#[test]
fn native_and_map_coordinates_round_trip() {
    for native_y in 0..MAP_H {
        for native_x in 0..MAP_W {
            let (map_x, map_y) = native_to_map(native_x, native_y);
            assert_eq!(map_to_native(map_x, map_y), (native_x, native_y));
        }
    }
}

/// Mirrors Freeciv and Civ III behavior.
#[test]
fn new_game_advances_reference_post_mapgen_rng_and_keeps_native_assignments() {
    let map = crate::test_support::seeded_map();
    let starts = map.starts.clone();
    let civilization_count = map.civilization_count;
    let mut expected_random = map.game_random.clone();

    // srv_main.c::shuffle_players() calls array_shuffle() for all 512 slots.
    for bound in (2..=PLAYER_SLOTS).rev() {
        expected_random.draw(bound as u32);
    }
    // techtools.c::init_tech selects an initial research target for each
    // player without a goal by reservoir-sampling its currently available
    // advances. Only players assigned to starts are active. fc_rand() does
    // not draw for a bound of one. Freeciv does this before init_new_game().
    let game = Simulation::new(map);
    let nation = |owner: usize| {
        let id = game.players[owner].civilization_id.as_deref().unwrap();
        crate::rules::civilizations::by_id(id).unwrap()
    };
    for owner in 0..civilization_count {
        let known = nation(owner).starting_techs;
        let mut available_count = 0;
        for tech in Tech::all().filter(|tech| tech.is_researchable_advance()) {
            // Fresh campaign players start in the Ancient era. Mirror
            // tech_available()'s era gate as well as its known/prerequisite
            // checks so the expected reservoir-sampling draws stay aligned.
            if tech.era() > crate::rules::TechEra::Ancient || known.contains(&tech) {
                continue;
            }
            let prerequisites = tech.catalog_prerequisites().unwrap_or(&[]);
            if prerequisites
                .iter()
                .all(|required| known.contains(required))
            {
                available_count += 1;
                if available_count > 1 {
                    expected_random.draw(available_count as u32);
                }
            }
        }
    }
    // gamehand.c::init_new_game() generates a 32-character identifier from
    // the 64-character base64url alphabet.
    for _ in 0..32 {
        expected_random.draw(64);
    }

    assert_eq!(game.random.native.as_ref(), Some(&expected_random));
    assert_eq!(starts.len(), game.civilization_count);
    assert_eq!(nation(HUMAN).id, "rome");
    let mut assigned_starts = Vec::with_capacity(game.civilization_count);
    for owner in 0..starts.len() {
        let mut places: Vec<_> = game.units_owned_by(owner).map(|u| (u.x, u.y)).collect();
        places.dedup();
        assert_eq!(places.len(), 1, "player {owner} starts on one tile");
        assigned_starts.push(places[0]);
    }
    let mut original_start_set = starts;
    original_start_set.sort_unstable();
    assigned_starts.sort_unstable();
    assert_eq!(assigned_starts, original_start_set);
}

/// MAP-03: the generator's starts, then the nations that fit them.
#[test]
fn rivals_share_the_landmass_of_their_culture_group() {
    use crate::mapgen::{MapSize, generate_for_map_size};
    let mut linked = 0;
    for seed in 1..=10 {
        let game = Simulation::new(generate_for_map_size(seed, MapSize::Standard));
        let continents = game.advisor_continent_labels();
        let nation = |owner: usize| {
            let start = game.units_owned_by(owner).next().unwrap();
            let id = game.players[owner].civilization_id.as_deref().unwrap();
            let group = crate::rules::civilizations::by_id(id)
                .unwrap()
                .culture_group_index;
            (continents[game.map_wrap.index(start.x, start.y)], group)
        };
        for owner in 1..game.civilization_count {
            linked += usize::from((0..owner).any(|other| nation(other) == nation(owner)));
        }
    }
    // By chance about one rival in three would have such a neighbour.
    assert!(linked > 45, "{linked} of 70 rivals");
}

/// MAP-03: a nation without a place is not in the game.
#[test]
fn a_nation_without_a_place_is_left_out() {
    let mut map = crate::test_support::seeded_map();
    map.starts.truncate(3);
    map.civilization_count = 3;
    let game = Simulation::new(map);
    assert_eq!(game.civilization_count, 3);
    assert!((0..3).all(|owner| game.player_alive(owner)));
    assert!(!game.player_alive(3));
    assert_eq!(game.score_standings().len(), 3);
}

#[test]
fn civilization_ai_plans_after_begin_phase_restores_movement_points() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.known_by.fill(false);
        tile.owner = None;
        tile.border_city = None;
        tile.hut = false;
    }
    for index in 0..game.tiles.len() {
        game.set_viewer_visible(index, false);
    }
    game.spawn_unit(HUMAN, UnitKind::Warrior, 0, 0);
    let explorer = game.spawn_unit(1, UnitKind::Explorer, 10, 20);
    game.units
        .iter_mut()
        .find(|unit| unit.id == explorer)
        .unwrap()
        .moves_left = 0;

    game.end_turn();

    let explorer = game.unit_by_id(explorer).expect("AI explorer survives");
    assert_ne!((explorer.x, explorer.y), (10, 20));
}

/// Mirrors Freeciv behavior.
#[test]
fn isohex_neighbors_and_wrapping_match_reference_distance() {
    for &(start_x, start_y) in &[
        (0, 0),
        (MAP_W - 1, MAP_H - 1),
        crate::test_support::seeded_map().starts[0],
    ] {
        let mut neighbors = Vec::new();
        for (dx, dy) in ISOHEX_DIRS {
            let neighbor = offset_native_by_map(start_x, start_y, dx, dy);
            assert_eq!(
                isohex_vector_distance(
                    wrapped_map_vector(start_x, start_y, neighbor.0, neighbor.1).0,
                    wrapped_map_vector(start_x, start_y, neighbor.0, neighbor.1).1,
                ),
                1
            );
            neighbors.push(neighbor);
        }
        neighbors.sort_unstable();
        neighbors.dedup();
        assert_eq!(neighbors.len(), 6);
    }
}

#[test]
fn generated_world_uses_reference_dimensions_and_start_positions() {
    assert_eq!(MAP_TARGET_TILES, 2_000);
    assert_eq!(MAP_LINEAR_SCALE, 6);
    assert_eq!((MAP_W, MAP_H), (36, 48));
    let first = crate::test_support::seeded_map();
    let terrain = |map: &crate::mapgen::GeneratedMap| {
        map.tiles
            .iter()
            .map(|tile| (tile.terrain, tile.river, tile.resource))
            .collect::<Vec<_>>()
    };
    let replay = crate::test_support::seeded_map();
    assert_eq!(terrain(&first), terrain(&replay));
    assert_eq!(first.starts, replay.starts);
    assert_ne!(terrain(&first), terrain(&crate::mapgen::generate(12345)));

    for seed in 0..32 {
        let map = crate::mapgen::generate(seed);
        let starts = map.starts.clone();
        let game = Simulation::new(map);
        assert_eq!(game.tiles.len(), (MAP_W * MAP_H) as usize);
        for (i, &(x, y)) in starts.iter().enumerate() {
            assert!(game.can_found_at(x, y));
            assert!(starts[..i].iter().all(|&(other_x, other_y)| {
                game.map_distance(x, y, other_x, other_y)
                    >= super::economy::ruleset::CityEconomySettings::campaign().city_min_distance
            }));
        }
    }
}

/// Mirrors Civ III behavior.
#[test]
fn wrapped_path_uses_one_legal_native_step() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.flatten_terrain(Terrain::Grassland);
    let unit_id = game.units[0].id;
    game.units[0].x = 0;
    game.units[0].y = 0;
    let (target_x, target_y) = game.map_wrap.eight_way_neighbor(0, 0, 2).unwrap();
    assert_eq!(game.path_to(unit_id, target_x, target_y), vec![(2, 0)]);
    assert_eq!(game.map_wrap.step_distance(0, 0, target_x, target_y), 1);
}

#[test]
fn healing_uses_city_minimum_and_fortified_regeneration() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (x, y) = (10, 20);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(x, y).base = None;
    let mut unit = game
        .units
        .iter()
        .find(|unit| unit.kind == UnitKind::Warrior)
        .cloned()
        .unwrap_or_else(|| {
            let mut unit = Unit::new(UnitId::new(999), HUMAN, UnitKind::Warrior, x, y);
            unit.hp = 1;
            unit
        });
    unit.set_experience_rank(3);
    unit.hp = 1;
    unit.moved = false;
    unit.state = UnitState::Idle;
    assert_eq!(unit.max_hit_points(), 5);
    // The imported Conquests rank table gives an Elite 5 HP. Civ III healing
    // restores 1 HP in the field and 2 HP in a city without Barracks;
    // fortifying does not add extra regeneration.
    assert_eq!(game.unit_hitpoint_gain_at(&unit, x, y), 1);
    game.create_city(HUMAN, x, y);
    assert_eq!(game.unit_hitpoint_gain_at(&unit, x, y), 2);
    unit.state = UnitState::Fortified;
    assert_eq!(game.unit_hitpoint_gain_at(&unit, x, y), 2);
    unit.moved = true;
    assert_eq!(game.unit_hitpoint_gain_at(&unit, x, y), 0);
}

#[test]
fn player_restore_wires_selected_aircraft_recovery_and_fuel_sites() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.base = None;
        tile.known_by.set(HUMAN, false);
    }

    let airstrip = (5, 20);
    let airbase = (8, 20);
    let airport = (11, 20);
    let ordinary_city = (14, 20);
    let carrier_tile = (17, 20);
    for position in [airstrip, airbase] {
        game.place_structure(Base::Airfield, HUMAN, position);
        game.tile_mut(position.0, position.1)
            .known_by
            .set(HUMAN, true);
    }
    game.create_city(HUMAN, airport.0, airport.1);
    let airport_city = game.city_index_at(airport.0, airport.1).unwrap();
    game.cities[airport_city].buildings.push(Building::AIRPORT);
    game.create_city(HUMAN, ordinary_city.0, ordinary_city.1);
    game.tile_mut(carrier_tile.0, carrier_tile.1).terrain = Terrain::Ocean;

    let carrier = game.spawn_unit(HUMAN, UnitKind::Carrier, carrier_tile.0, carrier_tile.1);
    let mut aircraft = Vec::new();
    for (position, moved) in [
        (airstrip, false),
        (airbase, false),
        (airport, false),
        (ordinary_city, false),
        (carrier_tile, false),
        (airstrip, true),
    ] {
        let id = game.spawn_unit(HUMAN, UnitKind::Fighter, position.0, position.1);
        {
            let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
            unit.hp = 1;
            unit.fuel = 0;
            unit.moved = moved;
            unit.moves_left = 0;
            if position == carrier_tile {
                unit.transport = Some(carrier);
            }
        }
        let unit = game.unit_by_id(id).unwrap().clone();
        let expected_hp = unit.hp + game.unit_hitpoint_gain_at(&unit, position.0, position.1);
        aircraft.push((id, expected_hp, moved));
    }

    game.restore_player_units(HUMAN);

    for (id, expected_hp, started_moved) in aircraft {
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!(
            unit.hp,
            expected_hp,
            "HP recovery at {:?}",
            (unit.x, unit.y)
        );
        assert_eq!(unit.fuel, unit.kind.fuel_capacity());
        assert!(!unit.moved, "restoration resets movement after HP recovery");
        if started_moved {
            assert_eq!(unit.hp, 1, "HP recovery uses the pre-reset moved state");
        }
    }
}

/// Mirrors the civ2civ3 ruleset and Civ III behavior.
#[test]
fn defense_stages_and_research_costs_match_ruleset() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (x, y) = crate::test_support::seeded_map().starts[0];
    game.tile_mut(x, y).terrain = Terrain::Forest;
    game.tile_mut(x, y).river = false;
    game.tile_mut(x, y).river_edges = 0;
    let mut defender = Unit::new(UnitId::new(999), HUMAN, UnitKind::Warrior, x, y);
    defender.hp = 10;
    defender.moves_left = MOVE_FRAGMENTS;

    // Every bonus is added into one percentage: Forest 25, fortified 25.
    assert_eq!(game.defense_power(&defender, x, y), 125);
    defender.state = UnitState::Fortified;
    assert_eq!(game.defense_power(&defender, x, y), 150);

    // A Town (size <= 6) adds no city defense bonus and no automatic
    // fortification bonus. A City (size 7..=12) adds 50 to the sum.
    defender.state = UnitState::Idle;
    game.cities.push(City::new(
        CityId::new(999),
        HUMAN,
        x,
        y,
        "Test".to_owned(),
        game.turn,
    ));
    assert_eq!(game.defense_power(&defender, x, y), 125);
    game.cities.last_mut().unwrap().size = 7;
    assert_eq!(game.defense_power(&defender, x, y), 175);
    defender.state = UnitState::Fortified;
    assert_eq!(game.defense_power(&defender, x, y), 200);

    // Conquests costs: map_tech_rate * tech.cost() / 10 (Tiny = 160).
    game.players[HUMAN].known.clear();
    assert_eq!(game.target_cost(HUMAN, Tech::ALPHABET), 80);
    assert_eq!(game.target_cost(HUMAN, Tech::IRON_WORKING), 96);
}

#[test]
fn defender_selection_matches_native_rules() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let mut attacker = Unit::new(UnitId::new(1), HUMAN, UnitKind::Warrior, 0, 0);
    attacker.hp = 10;
    attacker.moves_left = MOVE_FRAGMENTS;
    let mut fragile_defender = attacker.clone();
    fragile_defender.id = UnitId::new(2);
    fragile_defender.owner = 1;
    fragile_defender.x = 1;
    fragile_defender.hp = 1;
    let mut healthy_defender = fragile_defender.clone();
    healthy_defender.id = UnitId::new(3);
    healthy_defender.hp = 10;
    game.units = vec![attacker.clone(), fragile_defender, healthy_defender];
    game.tile_mut(1, 0).terrain = Terrain::Grassland;

    assert_eq!(game.best_defender_id(&attacker, 1, 0), Some(UnitId::new(3)));
}

#[test]
fn granary_formula_uses_ruleset_initial_values_and_foodbox() {
    assert_eq!(Simulation::growth_box(0), 0);
    assert_eq!(Simulation::growth_box(1), 20);
    assert_eq!(Simulation::growth_box(6), 20);
    assert_eq!(Simulation::growth_box(7), 40);
    assert_eq!(Simulation::growth_box(8), 40);
    assert_eq!(Simulation::growth_box(13), 60);
    assert_eq!(Simulation::growth_box(20), 60);
}

#[test]
fn famine_destroys_size_one_city() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let settler = game
        .units
        .iter()
        .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
        .map(|unit| unit.id)
        .expect("human settler");
    assert!(game.found_city(settler));
    game.cities[0].history = 300;
    game.cities[0].food = -100;
    let history_before = game.players[HUMAN].history;
    game.process_cities();
    assert!(game.cities.iter().all(|city| city.owner != HUMAN));
    // Famine removal goes through `remove_city_because` like every other city
    // loss (AD-7), so the destroyed city's culture history stays with the
    // nation (Civ III culture model, AGENTS.md "core culture").
    // The city also records this turn's culture before it starves.
    assert!(game.players[HUMAN].history >= history_before + 300);
}

#[test]
fn irrigation_uses_ruleset_water_enablers_and_conflicts_with_mines() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let (x, y) = crate::test_support::seeded_map().starts[0];
    // Plains take both irrigation and a mine in Conquests (Hills take no
    // irrigation there).
    game.tile_mut(x, y).terrain = Terrain::Plains;
    game.tile_mut(x, y).river = false;
    let adjacent: Vec<_> = game.map_wrap.eight_way_neighbors(x, y).collect();
    for &(neighbor_x, neighbor_y) in &adjacent {
        let neighbor = game.tile_mut(neighbor_x, neighbor_y);
        neighbor.terrain = Terrain::Grassland;
        neighbor.irrigation = false;
        neighbor.river = false;
    }
    let worker_index = game
        .units
        .iter()
        .position(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Worker)
        .expect("human worker");
    game.units[worker_index].x = x;
    game.units[worker_index].y = y;
    let worker_id = game.units[worker_index].id;
    assert!(!game.work_action_available_fail_closed(worker_id, WorkKind::Irrigation, (x, y)));
    let (water_x, water_y) = adjacent[0];
    // Salt water is no source; a lake is.
    game.tile_mut(water_x, water_y).terrain = Terrain::Sea;
    assert!(!game.work_action_available_fail_closed(worker_id, WorkKind::Irrigation, (x, y)));
    game.tile_mut(water_x, water_y).terrain = Terrain::Lake;
    assert!(game.work_action_available_fail_closed(worker_id, WorkKind::Irrigation, (x, y)));
    game.units[worker_index].work_kind = Some(WorkKind::Irrigation);
    game.units[worker_index].work_left = 1;
    game.tile_mut(x, y).mine = true;
    game.update_activities_and_restore();
    assert!(game.tile(x, y).irrigation);
    assert!(!game.tile(x, y).mine);

    game.units[worker_index].work_kind = Some(WorkKind::Mine);
    game.units[worker_index].work_left = 1;
    game.update_activities_and_restore();
    assert!(game.tile(x, y).mine);
    assert!(!game.tile(x, y).irrigation);
}

#[test]
fn a_chosen_civilization_plays_the_human_seat() {
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let game = Simulation::new_chosen(
        map,
        &crate::rules::seating::RosterChoice {
            human: Some("japan"),
            rivals: vec![Some("rome")],
        },
        Default::default(),
    );
    let ids: Vec<_> = game.players[..2]
        .iter()
        .map(|player| player.civilization_id.as_deref())
        .collect();
    assert_eq!(ids, [Some("japan"), Some("rome")]);
    assert!(!game.is_classic(HUMAN));
}

fn campaign_at(difficulty: crate::rules::game_rules::Difficulty) -> Simulation {
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let rules = crate::rules::game_rules::GameRules {
        difficulty,
        ..Default::default()
    };
    Simulation::new_chosen(map, &Default::default(), rules)
}

#[test]
fn difficulty_helps_the_computer_and_leaves_the_human_alone() {
    use crate::rules::game_rules::Difficulty;
    let regent = campaign_at(Difficulty::Regent);
    let sid = campaign_at(Difficulty::Sid);
    let units =
        |game: &Simulation, owner| game.units.iter().filter(|unit| unit.owner == owner).count();
    for owner in [HUMAN, 1] {
        assert_eq!(units(&sid, owner), units(&regent, owner));
    }

    let warrior = Production::Unit(UnitKind::Warrior);
    assert_eq!(sid.production_cost(HUMAN, warrior), warrior.cost());
    assert_eq!(sid.production_cost(1, warrior), warrior.cost() * 40 / 100);
    let tech = Tech::all()
        .find(|&tech| tech.is_researchable_advance() && !regent.has_tech(1, tech))
        .unwrap();
    // Research has no computer discount: the human pays more instead.
    assert_eq!(sid.target_cost(1, tech), regent.target_cost(1, tech));
    assert!(sid.target_cost(HUMAN, Tech::FUTURE) > regent.target_cost(HUMAN, Tech::FUTURE));
}

/// MAP-03: the difficulty's units come when a nation owns exactly one city.
#[test]
fn a_computer_nation_gets_its_extra_units_with_its_first_city() {
    use crate::rules::game_rules::Difficulty;
    let mut sid = campaign_at(Difficulty::Sid);
    let settle = |game: &mut Simulation, owner| {
        let settler = game
            .units_owned_by(owner)
            .find(|unit| unit.kind == UnitKind::Settler)
            .map(|unit| unit.id)
            .unwrap();
        let before = game.units_owned_by(owner).count();
        assert!(game.found_city(settler));
        game.units_owned_by(owner).count() + 1 - before
    };
    assert_eq!(settle(&mut sid, HUMAN), 0);
    assert_eq!(settle(&mut sid, 1), 12 + 6 + 2 + 4);
    let city = sid.cities_owned_by(1).next().unwrap();
    let here = |kind| {
        let here = |unit: &&Unit| unit.kind == kind && (unit.x, unit.y) == (city.x, city.y);
        sid.units_owned_by(1).filter(here).count()
    };
    assert_eq!((here(UnitKind::Settler), here(UnitKind::Worker)), (2, 5));
    // A second city brings none.
    let before = sid.units_owned_by(1).count();
    let at = (0..sid.tiles.len())
        .map(|tile| sid.map_wrap.position(tile))
        .find(|&(x, y)| sid.can_found_at(x, y))
        .unwrap();
    sid.create_city(1, at.0, at.1);
    assert_eq!(sid.units_owned_by(1).count(), before);
}

#[test]
fn the_chosen_rules_survive_a_save() {
    use crate::rules::game_rules::{Aggression, Barbarians, Difficulty, GameRules, Victories};
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let rules = GameRules {
        difficulty: Difficulty::Deity,
        barbarians: Barbarians::None,
        aggression: Aggression::Most,
        victories: Victories {
            culture: false,
            ..Default::default()
        },
        cultural_conversions: false,
    };
    let game = Simulation::new_chosen(map, &Default::default(), rules);
    let path = std::env::temp_dir().join(format!("civcraft-rules-{}.sav", std::process::id()));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(loaded.game_rules, rules);
    assert!(!loaded.victory_enabled(crate::rules::engine_rules::VictoryCondition::Culture));
}

#[test]
fn turning_off_the_space_race_removes_its_pull_on_the_computer() {
    use crate::rules::game_rules::{GameRules, Victories};
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let rules = GameRules {
        victories: Victories {
            space_race: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut game = Simulation::new_chosen(map, &Default::default(), rules);
    game.space_race.add_part(HUMAN, 0);
    assert_eq!(game.ai_space_race_leader(), None);
    game.create_city(1, 10, 24);
    let city = game.cities.last().unwrap();
    assert!(!game.can_produce(city, Production::Building(Building::APOLLO_PROGRAM)));
}

#[cfg(feature = "desktop")]
#[test]
fn the_city_list_shows_every_citizen_and_the_treasury() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 4;
    game.cities[0].specialists = [1, 0, 0];
    let view = game.domestic_view(HUMAN);
    assert_eq!(view.cities.len(), 1);
    assert_eq!(view.cities[0].citizens.len(), 4);
    assert!(
        view.cities[0]
            .citizens
            .contains(&crate::sim::client::Citizen::Scientist)
    );
    assert_eq!(view.treasury, game.players[HUMAN].gold);
}

#[cfg(feature = "desktop")]
#[test]
fn the_city_list_keeps_specialists_and_counts_coinage() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 4;
    game.cities[0].specialists = [1, 0, 0];
    game.cities[0].confused_citizens = 4;
    let coinage = Building::all()
        .find(|building| building.data().genus == crate::rules::Genus::Convert)
        .unwrap();
    game.cities[0].production = Production::Building(coinage);
    game.cities[0].shields = 9;

    let view = game.domestic_view(HUMAN);
    let row = &view.cities[0];
    assert_eq!(row.citizens.len(), 4);
    assert!(
        row.citizens
            .contains(&crate::sim::client::Citizen::Scientist)
    );

    // Wealth pays for this turn's shields only, not for those in the box.
    game.cities[0].confused_citizens = 0;
    game.cities[0].size = 1;
    game.cities[0].specialists = [0; 3];
    let forecast = game.city_forecast(&game.cities[0]);
    assert!(forecast.shield_surplus() > 0);
    assert_eq!(
        game.domestic_view(HUMAN).city_income,
        forecast.gold + game.wealth_gold(HUMAN, forecast.shield_surplus())
    );
}

#[cfg(feature = "desktop")]
#[test]
fn the_unit_list_shows_a_rival_only_through_an_embassy() {
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let game = Simulation::new_chosen(map, &Default::default(), Default::default());
    let view = game.military_view(HUMAN);
    let owned = game.units.iter().filter(|unit| unit.owner == HUMAN).count();
    assert_eq!(view.army.total(), owned);
    assert!(view.rivals.is_empty());
}

#[cfg(feature = "desktop")]
#[test]
fn the_culture_list_splits_each_rating_into_its_sources() {
    use crate::rules::Building;
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let mut game = Simulation::new_chosen(map, &Default::default(), Default::default());
    let (x, y) = (game.units[0].x, game.units[0].y);
    game.cities.push(City::new(
        CityId::new(999),
        HUMAN,
        x,
        y,
        "Test".to_owned(),
        game.turn,
    ));
    let city = game.cities.last_mut().unwrap();
    for building in [Building::TEMPLE, Building::COLOSSUS] {
        city.buildings.push(building);
        city.record_culture_building(building, HUMAN, game.year);
    }
    let view = game.culture_view(HUMAN);
    let city = &view.cities[0];
    assert_eq!(city.sources.len(), 2);
    assert_eq!(
        city.wonders,
        i64::from(Building::COLOSSUS.data().culture_per_turn)
    );
    assert_eq!(city.per_turn, city.improvements + city.wonders);

    // Captured buildings stay listed, though they no longer give culture.
    for record in &mut game.cities.last_mut().unwrap().culture_buildings {
        record.builder = HUMAN + 1;
    }
    let view = game.culture_view(HUMAN);
    assert_eq!(view.cities[0].sources.len(), 2);
    assert_eq!(view.cities[0].improvements + view.cities[0].wonders, 0);
}

#[cfg(feature = "desktop")]
#[test]
fn the_foreign_advisor_lists_only_civilizations_you_have_met() {
    let map = crate::mapgen::generate_for_map_size(11, crate::mapgen::MapSize::Tiny);
    let game = Simulation::new_chosen(map, &Default::default(), Default::default());
    let view = game.foreign_view(HUMAN);
    let met = (1..game.players.len())
        .filter(|&other| other != BARBARIANS && game.contacted_pact(HUMAN, other).is_some())
        .count();
    assert_eq!(view.leaders.len(), met + 1);
    assert_eq!(view.leaders[0].owner, HUMAN);
    // No embassies yet, so nothing is known about anyone's units.
    assert!(view.leaders.iter().all(|leader| leader.best_unit.is_none()));
}
