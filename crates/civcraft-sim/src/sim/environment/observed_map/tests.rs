//! Regression tests for the behavior of the parent module.

use super::*;
use crate::rules::unit_capabilities::Capability;
use crate::sim::HUMAN;
use crate::sim::{Government, Resource, Terrain, UnitState, offset_native_by_map};

#[test]
fn apollo_program_reveals_the_same_ocean_to_rendering_and_routes() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.units.clear();
    let origin = (10, 24);
    let destination = offset_native_by_map(origin.0, origin.1, 8, 0);
    sim.flatten_terrain(Terrain::Grassland);
    sim.tile_mut(destination.0, destination.1).terrain = Terrain::Ocean;
    sim.create_city(HUMAN, origin.0, origin.1);
    super::test_reveals::grant(HUMAN, crate::sim::EffectKind::RevealMap);
    let unit = sim.spawn_unit(HUMAN, UnitKind::Warrior, origin.0, origin.1);
    sim.refresh_visibility();

    let tile = sim.render_tile_view(destination.0, destination.1);
    assert!(tile.seen && !tile.visible);
    assert_eq!(tile.terrain, Terrain::Ocean);
    assert_eq!(
        sim.observed_route_tile(HUMAN, destination.0, destination.1)
            .unwrap()
            .terrain,
        tile.terrain
    );
    assert!(
        sim.preview_goto(unit, destination.0, destination.1)
            .is_none()
    );
}
#[test]
fn territory_map_uses_live_owner_for_eligibility_and_the_sellers_last_snapshot_for_contents() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.units.clear();
    sim.observed_map = Default::default();
    for tile in &mut sim.tiles {
        tile.known_by.fill(false);
    }
    for index in 0..sim.tiles.len() {
        sim.set_viewer_seen(index, false);
    }
    let (x, y) = (40, 32);
    sim.tile_mut(10, 24).terrain = Terrain::Grassland;
    sim.tile_mut(x, y).terrain = Terrain::Grassland;
    sim.tile_mut(x, y).owner = None;
    sim.create_city(1, 10, 24);
    super::test_reveals::grant(1, crate::sim::EffectKind::RevealMap);
    sim.refresh_visibility();
    assert!(sim.viewer_known_tile(x, y).is_none());
    assert_eq!(
        sim.remembered_tile(1, x, y).unwrap().terrain,
        Terrain::Grassland
    );

    sim.transfer_treaty_map(1, HUMAN, TreatyMap::Territory);
    assert!(sim.viewer_known_tile(x, y).is_none());

    sim.tile_mut(x, y).owner = Some(1);
    sim.tile_mut(x, y).terrain = Terrain::Plains;
    sim.transfer_treaty_map(1, HUMAN, TreatyMap::Territory);
    assert_eq!(
        sim.viewer_known_tile(x, y).unwrap().terrain,
        Terrain::Grassland
    );
    sim.refresh_visibility();
    assert_eq!(
        sim.observed_route_tile(HUMAN, x, y).unwrap().terrain,
        Terrain::Grassland
    );
}

use crate::rules::engine_rules::RulesetData;

#[test]
fn filtered_city_rendering_and_markers_preserve_live_and_remembered_state() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::ui_review::ReviewFixture::new(&mut game).observed_map();
    for reobserved in [false, true] {
        if reobserved {
            crate::sim::ui_review::ReviewFixture::new(&mut game).reobserve_map();
        }
        let all = game.render_cities();
        let filtered = game.render_cities_where(|c| (c.x, c.y) == (20, 24));
        let expected: Vec<_> = all
            .iter()
            .filter(|c| (c.city.x, c.city.y) == (20, 24))
            .cloned()
            .collect();
        assert_eq!(
            bincode::serialize(&filtered).unwrap(),
            bincode::serialize(&expected).unwrap()
        );
        assert!(game.render_cities_where(|_| false).is_empty());
        let markers: Vec<_> = game
            .render_city_markers()
            .into_iter()
            .map(|c| (c.id, c.owner, c.x, c.y))
            .collect();
        let expected: Vec<_> = all
            .iter()
            .map(|c| (c.city.id, c.city.owner, c.city.x, c.city.y))
            .collect();
        assert_eq!(markers, expected);
    }
}

#[test]
fn city_appearance_disorder_matches_full_forecast_after_policy_changes() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::ui_review::ReviewFixture::new(&mut game).observed_map();
    crate::sim::ui_review::ReviewFixture::new(&mut game).reobserve_map();
    let guard = game.spawn_unit(1, UnitKind::Warrior, 20, 24);
    let city_id = game.cities[0].id;
    game.units
        .iter_mut()
        .find(|u| u.id == guard)
        .unwrap()
        .home_city = Some(city_id);
    for government in [
        Government::ANARCHY,
        Government::MONARCHY,
        Government::REPUBLIC,
        Government::DEMOCRACY,
    ] {
        for player in &mut game.players {
            player.government = government;
        }
        for rates in [[100, 0, 0], [0, 0, 100], [40, 30, 30]] {
            for player in &mut game.players {
                player.rates = rates;
            }
            for city in &game.cities {
                assert_eq!(
                    game.observed_city(city).disorder,
                    game.city_forecast(city).disorder
                );
            }
        }
    }
}

/// Mirrors Civ III behavior.
#[test]
fn fog_preserves_terrain_extras_and_native_city_appearance_until_reobserved() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::ui_review::ReviewFixture::new(&mut game).observed_map();
    assert!(crate::sim::ui_review::ReviewState(&game).observed_map_valid(false));
    let owner = game.city_at(20, 24).unwrap().owner;
    let expected_style = game.players[owner]
        .civilization_id
        .as_deref()
        .and_then(crate::rules::civilizations::by_id)
        .map_or(2, |civilization| civilization.city_art_style);
    let remembered = game
        .render_cities()
        .into_iter()
        .find(|c| c.city.x == 20 && c.city.y == 24)
        .unwrap();
    assert_eq!(
        remembered.art_style, expected_style,
        "remembered city retains its owner's Civ III style"
    );
    assert!(remembered.city.buildings.contains(&Building::CITY_WALLS));
    assert_eq!(game.render_tile(19, 23).terrain, Terrain::Forest);
    assert!(!game.viewer_sees_at(20, 24));
    let observed_random = game.random_snapshot();
    crate::sim::ui_review::ReviewFixture::new(&mut game).reobserve_map();
    assert!(crate::sim::ui_review::ReviewState(&game).observed_map_valid(true));
    let current = game
        .render_cities()
        .into_iter()
        .find(|c| c.city.x == 20 && c.city.y == 24)
        .unwrap();
    assert_eq!(current.art_style, expected_style);
    assert_eq!(
        observed_random,
        game.random_snapshot(),
        "observation consumes no random draws"
    );
}

#[test]
fn destroyed_or_captured_cities_remain_at_last_observed_state() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::ui_review::ReviewFixture::new(&mut game).observed_map();
    let id = game.cities[0].id;
    game.cities[0].owner = 2;
    game.refresh_visibility();
    assert_eq!(
        game.render_cities()
            .iter()
            .find(|c| c.city.id == id)
            .unwrap()
            .city
            .owner,
        1
    );
    game.cities.clear();
    game.refresh_visibility();
    assert!(game.render_cities().iter().any(|c| c.city.id == id));
    crate::sim::ui_review::ReviewFixture::new(&mut game).reobserve_map();
    assert!(!game.render_cities().iter().any(|c| c.city.id == id));
}

#[test]
fn territory_map_copies_the_sellers_visual_snapshot_not_live_world() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.map_snapshot_test();
    assert_eq!(game.render_tile(23, 36).terrain, Terrain::Grassland);
    assert_eq!(game.tile(23, 36).terrain, Terrain::Plains);
}

#[test]
fn improvements_and_occupancy_are_frozen_outside_sight() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::ui_review::ReviewFixture::new(&mut game).observed_map();
    crate::sim::ui_review::ReviewFixture::new(&mut game).reobserve_map();
    let guard = game.spawn_unit(1, UnitKind::Warrior, 20, 24);
    game.refresh_visibility();
    if let Some(unit) = game.units.iter_mut().find(|u| u.owner == HUMAN) {
        unit.x = 4;
        unit.y = 24;
    }
    game.refresh_visibility();
    game.units.retain(|u| u.id != guard);
    let tile = game.tile_mut(20, 24);
    tile.pollution = true;
    tile.fallout = true;
    tile.hut = true;
    tile.irrigation = false;
    tile.mine = true;
    tile.resource = Some(Resource::Oasis);
    game.refresh_visibility();
    let tile = game.render_tile(20, 24);
    assert!(!tile.pollution && !tile.fallout && !tile.hut && !tile.mine);
    assert!(tile.irrigation);
    assert!(tile.resource.is_none());
    crate::sim::ui_review::ReviewFixture::new(&mut game).reobserve_map();
    assert!(game.render_tile(20, 24).pollution);
}

#[test]
fn an_older_trade_map_does_not_replace_a_newer_observation() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.observed_map = Default::default();
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    for index in 0..game.tiles.len() {
        game.set_viewer_seen(index, false);
    }
    game.tile_mut(23, 36).terrain = Terrain::Sea;
    game.spawn_unit(1, UnitKind::Galley, 23, 36);
    game.refresh_visibility();
    game.units.clear();
    game.tile_mut(23, 36).terrain = Terrain::Grassland;
    game.spawn_unit(HUMAN, UnitKind::Explorer, 23, 36);
    game.refresh_visibility();
    game.units.clear();
    game.refresh_visibility();
    game.transfer_treaty_map(1, HUMAN, TreatyMap::World);
    assert_eq!(game.render_tile(23, 36).terrain, Terrain::Grassland);
}

#[test]
fn newer_trade_maps_update_existing_visual_and_movement_knowledge_together() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.observed_map = Default::default();
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    for index in 0..game.tiles.len() {
        game.set_viewer_seen(index, false);
    }
    let (x, y) = (23, 36);
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Grassland;
    tile.road = false;
    tile.railroad = false;
    tile.owner = None;
    // Both receivers already know an older, unroaded land tile.
    game.spawn_unit(HUMAN, UnitKind::Explorer, x, y);
    game.spawn_unit(2, UnitKind::Explorer, x, y);
    game.refresh_visibility();
    game.units.clear();
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Hills;
    tile.road = true;
    tile.railroad = true;
    tile.owner = Some(1);
    game.spawn_unit(1, UnitKind::Explorer, x, y);
    game.refresh_visibility();
    game.units.clear();
    // The world changes again after the seller leaves. Neither recipient
    // may receive this unobserved ocean or lose the recorded roads.
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Sea;
    tile.road = false;
    tile.railroad = false;
    tile.owner = None;
    game.refresh_visibility();
    assert!(game.viewer_has_seen_at(x, y) && !game.viewer_sees_at(x, y));
    assert!(!game.observed_route_tile(HUMAN, x, y).unwrap().road);
    let random = game.random_snapshot();
    game.transfer_treaty_map(1, HUMAN, TreatyMap::World);
    game.transfer_treaty_map(1, 2, TreatyMap::World);
    let rendered = game.render_tile(x, y);
    assert_eq!(rendered.terrain, Terrain::Hills);
    assert!(rendered.road && rendered.railroad);
    assert_eq!(game.displayed_tile_owner(x, y), Some(1));
    let route = game.observed_route_tile(HUMAN, x, y).unwrap();
    assert_eq!(route.terrain, Terrain::Hills);
    assert!(route.road && route.railroad && !route.is_water());
    let ai = game.known_tile_for(2, x, y).unwrap();
    assert_eq!(ai.terrain, Terrain::Hills);
    assert!(ai.road && ai.railroad && !ai.terrain.is_water());
    assert_eq!(ai.owner, Some(1));
    assert_eq!(random, game.random_snapshot());
}

#[test]
fn observed_map_round_trips_and_rejects_corrupt_owners() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::ui_review::ReviewFixture::new(&mut game).observed_map();
    let path =
        std::env::temp_dir().join(format!("civcraft-observed-map-{}.save", std::process::id()));
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign(&path).unwrap();
    assert!(crate::sim::ui_review::ReviewState(&loaded).observed_map_valid(false));
    assert_eq!(loaded.random_snapshot(), game.random_snapshot());
    loaded
        .observed_map
        .tiles
        .insert((usize::MAX, 0), (0, loaded.tiles[0].clone()));
    assert!(!loaded.valid_render_memory());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn unit_sight_comes_from_native_radar_flags() {
    let ruleset = RulesetData::campaign_default();
    for kind in UnitKind::all() {
        let radar = kind.conquests_rule().has_capability(Capability::Radar);
        assert_eq!(
            ruleset_unit_vision_radius_sq(ruleset, kind),
            if radar { 8 } else { 2 }
        );
    }
    assert_eq!(
        ruleset_unit_vision_radius_sq(ruleset, UnitKind::Explorer),
        2
    );
    assert_eq!(ruleset_unit_vision_radius_sq(ruleset, UnitKind::Leader), 2);
}

#[test]
fn native_submarines_are_hidden_but_stealth_aircraft_use_main_sight() {
    let game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.unit_vision_layer_for(UnitKind::StealthFighter),
        UnitVisionLayer::Main
    );
    assert_eq!(
        game.unit_vision_layer_for(UnitKind::StealthBomber),
        UnitVisionLayer::Main
    );
    assert_eq!(
        game.unit_vision_layer_for(UnitKind::Submarine),
        UnitVisionLayer::Subsurface
    );
    assert_eq!(
        game.unit_vision_layer_for(UnitKind::Fighter),
        UnitVisionLayer::Main
    );
    assert_eq!(
        game.unit_vision_layer_for(UnitKind::Guerilla),
        UnitVisionLayer::Main
    );
}

#[test]
fn submarines_are_invisible_except_to_detectors_and_collision() {
    for hidden_kind in [UnitKind::Submarine, UnitKind::NuclearSubmarine] {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Ocean;
            tile.base = None;
            tile.owner = None;
            tile.border_city = None;
            tile.known_by.fill(false);
        }
        game.set_viewer_view_everywhere(false, false);
        for index in 0..game.tiles.len() {
            game.set_viewer_stealth_visible(index, false);
        }

        // Non-detecting units (even adjacent) and cities cannot spot a Submarine.
        game.spawn_unit(HUMAN, UnitKind::Battleship, 11, 20);
        game.spawn_unit(HUMAN, UnitKind::RadarArtillery, 10, 20);
        let target_id = game.spawn_unit(1, hidden_kind, 12, 20);
        game.refresh_visibility();
        assert!(
            game.viewer_sees_at(12, 20),
            "{hidden_kind:?} tile is in main sight"
        );
        assert!(
            !game.unit_visible_to_viewer(game.unit_by_id(target_id).unwrap()),
            "{hidden_kind:?} remains invisible to non-detecting units even at distance 1"
        );
        assert!(
            !game.unit_is_visible_from_sources(HUMAN, game.unit_by_id(target_id).unwrap()),
            "{hidden_kind:?} remains invisible via direct source check"
        );

        // Collision (same tile) reveals the submarine.
        let collider_id = game.spawn_unit(HUMAN, UnitKind::Transport, 12, 20);
        game.refresh_visibility();
        assert!(
            game.unit_visible_to_viewer(game.unit_by_id(target_id).unwrap()),
            "{hidden_kind:?} is revealed on collision"
        );
        game.units.retain(|u| u.id != collider_id);

        // Detectors: Destroyer, AEGIS Cruiser, Submarine, and Air units reveal it.
        for detector in [
            UnitKind::Destroyer,
            UnitKind::AegisCruiser,
            UnitKind::Submarine,
            UnitKind::Fighter,
        ] {
            let det_id = game.spawn_unit(HUMAN, detector, 11, 20);
            game.refresh_visibility();
            assert!(
                game.unit_visible_to_viewer(game.unit_by_id(target_id).unwrap()),
                "{detector:?} must detect {hidden_kind:?}"
            );
            assert!(
                game.unit_is_visible_from_sources(HUMAN, game.unit_by_id(target_id).unwrap()),
                "{detector:?} must detect {hidden_kind:?} via source check"
            );
            game.units.retain(|u| u.id != det_id);
        }
    }
}

/// Mirrors the civ2civ3 ruleset behavior.
#[test]
fn vision_uses_ruleset_effects_for_units_cities_and_reveal() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.base = None;
        tile.known_by.fill(false);
    }
    for index in 0..game.tiles.len() {
        game.set_viewer_seen(index, false);
    }

    let worker = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
    assert!(!game.pf_main_sight(HUMAN, 12, 20));
    game.tile_mut(10, 20).terrain = Terrain::Mountains;
    assert!(game.pf_main_sight(HUMAN, 12, 20));
    game.tile_mut(10, 20).terrain = Terrain::Grassland;
    // No structure helps the unit in it see farther.
    game.players[HUMAN].known.push(Tech::ASTRONOMY);
    for base in [Base::Fortress, Base::Airfield] {
        game.tile_mut(10, 20).base = Some(base);
        assert!(!game.pf_main_sight(HUMAN, 12, 20));
    }
    assert!(game.units.iter().any(|unit| unit.id == worker));

    game.create_city(HUMAN, 15, 20);
    let city = game.cities.len() - 1;
    // Newly founded city has border radius 1, so borders + 1 ring reaches (17, 20)
    // but not (17, 21) or (18, 20).
    assert!(game.pf_main_sight(HUMAN, 17, 20));
    assert!(!game.pf_main_sight(HUMAN, 17, 21));
    assert!(!game.pf_main_sight(HUMAN, 18, 20));
    // Electricity no longer expands city vision.
    game.players[HUMAN].known.push(Tech::ELECTRICITY);
    assert_eq!(game.city_vision_radius_sq(HUMAN), 0);
    assert!(!game.pf_main_sight(HUMAN, 17, 21));
    assert!(!game.pf_main_sight(HUMAN, 18, 20));
    // Expanding cultural borders (10+ culture -> radius 2) expands vision to borders + 1.
    game.cities[city].history = 10;
    game.rebuild_city_ownership();
    game.refresh_visibility();
    assert!(game.pf_main_sight(HUMAN, 17, 21));
    assert!(!game.pf_main_sight(HUMAN, 18, 20));

    super::test_reveals::grant(HUMAN, crate::sim::EffectKind::RevealMap);
    assert!(game.reveals_map(HUMAN));
    game.refresh_visibility();
    assert!(game.tiles.iter().all(|tile| tile.known_by[HUMAN]));
    assert!((0..game.tiles.len()).all(|index| game.viewer_has_seen(index)));

    // Refresh only rebuilds current visibility. A former global reveal stays
    // in the player's map memory after its source wonder is lost.
    game.cities[city].buildings.clear();
    super::test_reveals::clear();
    game.refresh_visibility();
    assert!(game.tiles.iter().all(|tile| tile.known_by[HUMAN]));
    assert!((0..game.tiles.len()).all(|index| game.viewer_has_seen(index)));

    super::test_reveals::grant(HUMAN, crate::sim::EffectKind::RevealCities);
    assert!(game.reveals_cities(HUMAN));
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    for index in 0..game.tiles.len() {
        game.set_viewer_seen(index, false);
    }
    game.create_city(HUMAN, 5, 5);
    super::test_reveals::grant(HUMAN, crate::sim::EffectKind::RevealCities);
    game.create_city(1, 30, 30);
    game.refresh_visibility();
    let distant_city_tile = game.map_wrap.index(30, 30);
    assert!(game.tiles[distant_city_tile].known_by[HUMAN]);
    assert!(game.viewer_has_seen(distant_city_tile));
}

#[test]
fn map_show_circle_uses_base_unit_radius_without_revealing_units() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.base = None;
        tile.known_by.fill(false);
    }
    game.set_viewer_view_everywhere(false, false);

    let center = (10, 20);
    let unit_type_radius =
        ruleset_unit_vision_radius_sq(RulesetData::campaign_default(), UnitKind::Fighter);

    let hidden_unit_tile = game
        .map_wrap
        .eight_way_neighbor(center.0, center.1, 2)
        .unwrap();
    let hidden_unit = game.spawn_unit(1, UnitKind::Warrior, hidden_unit_tile.0, hidden_unit_tile.1);
    let outside_radius = (unit_type_radius as f64).sqrt().ceil() as i32 + 1;
    let outside_base_circle = (0..outside_radius).fold(center, |position, _| {
        game.map_wrap
            .eight_way_neighbor(position.0, position.1, 2)
            .unwrap()
    });
    assert!(!game.unit_visible_to_viewer(game.unit_by_id(hidden_unit).unwrap()));

    game.show_map_circle_to_player(HUMAN, center.0, center.1, UnitKind::Fighter);

    assert!(game.viewer_has_seen_at(hidden_unit_tile.0, hidden_unit_tile.1));
    assert!(!game.viewer_sees_at(hidden_unit_tile.0, hidden_unit_tile.1));
    assert!(!game.unit_visible_to_viewer(game.unit_by_id(hidden_unit).unwrap()));
    assert!(!game.viewer_has_seen_at(outside_base_circle.0, outside_base_circle.1));
    assert!(
        !game
            .tile(outside_base_circle.0, outside_base_circle.1)
            .known_by[HUMAN]
    );
}

/// Mirrors the civ2civ3 ruleset and Civ III behavior.
#[test]
fn ruleset_hex_radius_sq_uses_native_steps_without_crossing_poles() {
    let game = Simulation::new(crate::test_support::seeded_map());
    let origin = (20, 20);
    let one_step = game
        .map_wrap
        .eight_way_neighbor(origin.0, origin.1, 2)
        .unwrap();
    let two_steps = game
        .map_wrap
        .eight_way_neighbor(one_step.0, one_step.1, 2)
        .unwrap();
    let three_steps = game
        .map_wrap
        .eight_way_neighbor(two_steps.0, two_steps.1, 2)
        .unwrap();
    assert!(game.within_vision_radius_sq(origin, one_step, 2));
    assert!(game.within_vision_radius_sq(origin, two_steps, 5));
    assert!(!game.within_vision_radius_sq(origin, three_steps, 5));

    let north = (origin.0, 0);
    let south = (origin.0, game.map_wrap.height() - 1);
    assert!(
        game.map_wrap
            .tiles_within_steps(north.0, north.1, 3)
            .iter()
            .all(|(_, y, _)| *y >= 0)
    );
    assert!(
        game.map_wrap
            .tiles_within_steps(south.0, south.1, 3)
            .iter()
            .all(|(_, y, _)| *y < game.map_wrap.height())
    );
}

fn empty_observation_game() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.observed_map = ObservedMap::default();
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
        tile.terrain = Terrain::Grassland;
    }
    game.set_viewer_view_everywhere(false, false);
    for index in 0..game.tiles.len() {
        game.set_viewer_stealth_visible(index, false);
    }
    game
}

#[test]
fn ai_targeting_has_its_apollo_observation() {
    let mut game = empty_observation_game();
    game.create_city(1, 10, 24);
    super::test_reveals::grant(1, crate::sim::EffectKind::RevealMap);
    game.refresh_visibility();
    assert!(!game.has_main_sight_at(1, 40, 32));
    assert!(game.tile(40, 32).known_by[1]);
    assert!(game.remembered_tile(1, 40, 32).is_some());
    assert_eq!(
        game.known_tile_for(1, 40, 32).unwrap().terrain,
        Terrain::Grassland
    );
    let neighbor = game.map_wrap.position(game.map_wrap.index(40, 32));
    assert!(game.safe_ocean_at(neighbor.0, neighbor.1, Some(1)));
}

#[test]
fn ai_targeting_does_not_mix_last_seen_and_live_improvements() {
    let mut game = empty_observation_game();
    game.tile_mut(10, 24).base = Some(Base::Fortress);
    let id = game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    game.refresh_visibility();
    game.units.retain(|unit| unit.id != id);
    game.tile_mut(10, 24).base = None;
    game.tile_mut(10, 24).mine = true;
    game.refresh_visibility();
    assert!(!game.has_main_sight_at(1, 10, 24));
    let actual = game.known_tile_for(1, 10, 24).unwrap();
    let expected = game.remembered_tile(1, 10, 24).unwrap();
    assert_eq!((actual.base, actual.mine), (expected.base, expected.mine));
}

#[test]
fn civil_war_inherits_private_observations() {
    let mut game = empty_observation_game();
    for (x, y) in [(10, 24), (20, 24), (30, 24)] {
        game.create_city(1, x, y);
    }
    let (x, y) = (40, 32);
    let scout = game.spawn_unit(1, UnitKind::Explorer, x, y);
    game.refresh_visibility();
    game.units.retain(|unit| unit.id != scout);
    game.tile_mut(x, y).terrain = Terrain::Ocean;
    game.refresh_visibility();
    assert_eq!(
        game.remembered_tile(1, x, y).unwrap().terrain,
        Terrain::Grassland
    );
    let rebel = game.players.len();
    game.split_civil_war(1);
    assert!(game.players.len() > rebel);
    assert!(game.tile(x, y).known_by[rebel]);
    assert_eq!(
        game.remembered_tile(rebel, x, y).map(|tile| tile.terrain),
        Some(Terrain::Grassland)
    );
}

#[test]
fn exhausted_units_keep_their_surrounding_tiles_visible() {
    let mut sim = Simulation::flat_world(Terrain::Grassland);
    let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
    sim.refresh_visibility();
    let before: Vec<_> = (0..sim.tiles.len())
        .map(|index| sim.viewer_sees(index))
        .collect();
    assert!(before.iter().filter(|&&visible| visible).count() > 1);
    sim.units
        .iter_mut()
        .find(|unit| unit.id == id)
        .unwrap()
        .moves_left = 0;
    sim.refresh_visibility();
    assert_eq!(
        before,
        (0..sim.tiles.len())
            .map(|index| sim.viewer_sees(index))
            .collect::<Vec<_>>()
    );
    for (index, &visible) in before.iter().enumerate() {
        if visible {
            let (x, y) = sim.map_wrap.position(index);
            assert!(sim.render_tile_view(x, y).visible);
        }
    }
}

#[test]
fn foreign_city_defenders_draw_in_sight_and_disappear_in_memory() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.units.clear();
    sim.cities.clear();
    sim.tile_mut(20, 24).terrain = Terrain::Grassland;
    sim.create_city(1, 20, 24);
    let defender = sim.spawn_unit(1, UnitKind::Warrior, 20, 24);
    let scout = sim.spawn_unit(HUMAN, UnitKind::Warrior, 19, 24);
    for state in [
        UnitState::Idle,
        UnitState::Fortifying,
        UnitState::Fortified,
        UnitState::Sentry,
    ] {
        sim.units
            .iter_mut()
            .find(|u| u.id == defender)
            .unwrap()
            .state = state;
        sim.refresh_visibility();
        assert!(sim.rendered_unit_views().iter().any(|u| u.id == defender));
    }
    let scout = sim.units.iter_mut().find(|u| u.id == scout).unwrap();
    scout.x = 4;
    scout.y = 24;
    sim.refresh_visibility();
    assert!(
        sim.rendered_city_views()
            .iter()
            .any(|c| c.x == 20 && c.y == 24)
    );
    assert!(!sim.rendered_unit_views().iter().any(|u| u.id == defender));
}

/// `seen` is `known_by[HUMAN]` (AD-8), so current sight must imply it, and
/// stealth sight is a subset of sight.
fn assert_viewer_view_invariants(sim: &Simulation, context: &str) {
    for (index, tile) in sim.tiles.iter().enumerate() {
        assert!(
            !sim.viewer_sees(index) || tile.known_by[HUMAN],
            "{context}: tile {index} is in sight but not in known_by[HUMAN]"
        );
        assert!(
            !sim.viewer_detects_stealth(index) || sim.viewer_sees(index),
            "{context}: tile {index} has stealth sight without sight"
        );
    }
}

#[test]
fn human_sight_implies_known_by_through_a_campaign() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    assert_viewer_view_invariants(&sim, "new game");
    sim.create_city(HUMAN, 10, 20);
    sim.create_city(1, 20, 20);
    sim.sign_pact(HUMAN, 1, crate::sim::Pact::Peace);
    sim.refresh_visibility();
    assert_viewer_view_invariants(&sim, "setup");
    for turn in 0..8 {
        sim.simulate_turn();
        assert_viewer_view_invariants(&sim, &format!("turn {turn}"));
    }
}

#[test]
fn human_sight_implies_known_by_with_a_vassal_sharing_vision() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.create_city(HUMAN, 10, 20);
    sim.create_city(1, 30, 20);
    sim.diplomacy.vassalage.agreements.insert(
        1,
        crate::sim::diplomacy::vassalage::VassalAgreement {
            master: HUMAN,
            kind: crate::sim::diplomacy::VassalKind::Voluntary,
            started: sim.turn,
            starting_land: 0,
            independence_eligible: false,
        },
    );
    assert!(sim.diplomacy.vision_recipients(1).contains(&HUMAN));
    sim.refresh_visibility();
    assert_viewer_view_invariants(&sim, "vassal setup");
    for turn in 0..4 {
        sim.simulate_turn();
        assert_viewer_view_invariants(&sim, &format!("vassal turn {turn}"));
    }
}

#[test]
fn human_sight_implies_known_by_after_a_recon_mission() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.units.clear();
    sim.cities.clear();
    for tile in &mut sim.tiles {
        tile.terrain = Terrain::Grassland;
        tile.base = None;
        tile.hut = false;
        tile.owner = None;
        tile.known_by.set(HUMAN, false);
    }
    sim.set_viewer_view_everywhere(false, false);
    let home = (10, 20);
    let target = (15, 20);
    sim.create_city(HUMAN, home.0, home.1);
    let fighter = sim.spawn_unit(HUMAN, UnitKind::Fighter, home.0, home.1);
    sim.refresh_visibility();
    assert_viewer_view_invariants(&sim, "before recon");
    assert!(sim.apply(crate::sim::Command::Recon(fighter, target.0, target.1)));
    assert!(sim.viewer_sees_at(target.0, target.1));
    assert_viewer_view_invariants(&sim, "after recon");
    sim.refresh_visibility();
    assert_viewer_view_invariants(&sim, "recon refresh");
}

#[test]
fn a_radar_tower_and_a_colony_see_for_their_owner() {
    let mut game = empty_observation_game();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Mountains;
    }
    let (tower, colony) = ((10, 20), (20, 20));
    game.place_structure(Base::RadarTower, HUMAN, tower);
    game.colonies.push(crate::sim::urban::colonies::Colony {
        x: colony.0,
        y: colony.1,
        owner: HUMAN,
    });
    game.refresh_visibility();
    for (at, steps) in [(tower, 2), (colony, 1)] {
        for (x, y, distance) in game.map_wrap.tiles_within_steps(at.0, at.1, 3) {
            assert_eq!(game.viewer_sees_at(x, y), distance <= steps);
            assert_eq!(game.has_main_sight_at(HUMAN, x, y), distance <= steps);
        }
    }
}

/// `0x56e1c7`; Civilopedia `TECH_Satellites`.
#[test]
fn satellites_reveals_the_whole_map() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let known = |sim: &Simulation| sim.tiles.iter().all(|tile| tile.known_by[HUMAN]);
    let tech = crate::sim::Tech::SATELLITES;
    sim.refresh_visibility();
    assert!(!known(&sim));
    sim.players[HUMAN].known.push(tech);
    sim.refresh_visibility();
    assert!(known(&sim));
    assert!(!sim.tiles.iter().all(|tile| tile.known_by[1]));
}
