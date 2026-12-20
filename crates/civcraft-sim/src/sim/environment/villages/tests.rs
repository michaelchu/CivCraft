//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::HUMAN;
use crate::sim::UnitId;
use crate::sim::{Command, offset_native_by_map};

fn set_non_expansionist(game: &mut Simulation, owner: usize) {
    let civ_id = crate::rules::native::civilizations()
        .civilizations
        .iter()
        .find(|civ| !civ.has_trait(CivTrait::Expansionist))
        .expect("catalog has a non-Expansionist civilization")
        .id
        .clone();
    game.players[owner].civilization_id = Some(civ_id);
}

fn set_expansionist(game: &mut Simulation, owner: usize) {
    let civ_id = crate::rules::native::civilizations()
        .civilizations
        .iter()
        .find(|civ| civ.has_trait(CivTrait::Expansionist))
        .expect("catalog has an Expansionist civilization")
        .id
        .clone();
    game.players[owner].civilization_id = Some(civ_id);
}

fn setup_all_eligible_hut(game: &mut Simulation, hut_x: i32, hut_y: i32) {
    set_non_expansionist(game, HUMAN);
    game.tile_mut(hut_x, hut_y).resource = None;
    // Give HUMAN 1 city far from the hut (to the west, away from the +5 east map-reveal check)
    // and 1 military unit (for Barbarians).
    let (city_x, city_y) = offset_native_by_map(hut_x, hut_y, -6, 0);
    game.tile_mut(city_x, city_y).terrain = Terrain::Plains;
    game.create_city(HUMAN, city_x, city_y);
    game.spawn_unit(HUMAN, UnitKind::Warrior, city_x, city_y);
    // Give another active civ enough cities that HUMAN has fewer than total_cities / active_players.
    let active_players = (0..game.civilization_count)
        .filter(|&player| game.player_alive(player))
        .count()
        .max(1);
    for idx in 0..(active_players * 3) {
        let (ax, ay) = (5 + idx as i32, 35);
        game.tile_mut(ax, ay).terrain = Terrain::Plains;
        game.create_city(1, ax, ay);
    }
}

fn approach(roll: i32) -> (Simulation, UnitId, (i32, i32)) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.game_rules.difficulty = Difficulty::Regent;
    let explorer = game
        .units
        .iter()
        .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
        .unwrap();
    let id = explorer.id;
    game.units
        .iter_mut()
        .find(|unit| unit.id == id)
        .unwrap()
        .kind = UnitKind::Warrior;
    game.units.retain(|u| u.id == id || u.owner != HUMAN);
    let (x, y) = (10, 20);
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    (unit.x, unit.y) = (x, y);
    let (nx, ny) = offset_native_by_map(x, y, 0, -1);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Plains;
    game.tile_mut(nx, ny).hut = true;
    setup_all_eligible_hut(&mut game, nx, ny);
    if roll == 11 {
        // A mercenary needs at least one copy per living nation in aggregate.
        for _ in 0..game.civilization_count {
            game.spawn_unit(1, UnitKind::Warrior, 5, 35);
            game.spawn_unit(1, UnitKind::Horseman, 5, 35);
        }
    }
    game.refresh_visibility();
    let seed = (1..)
        .find(|&seed| {
            game.set_random_seed(seed);
            game.rand_below(20) == roll
        })
        .unwrap();
    game.set_random_seed(seed);
    (game, id, (nx, ny))
}

#[test]
fn villages_resolve_once_and_name_the_tribe() {
    for (roll, tag) in [
        (1, "GOODY_TECH"),
        (5, "GOODY_MONEY"),
        (7, "GOODY_SETTLERS"),
        (9, "GOODY_MAPS"),
        (11, "GOODY_MERCENARIES"),
        (13, "GOODY_BARBARIANS"),
    ] {
        let (mut game, id, (x, y)) = approach(roll);
        for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
            game.tile_mut(nx, ny).terrain = Terrain::Plains;
        }
        game.enable_visual_events();
        let last = game.notifications.last().map_or(0, |notice| notice.id);
        let known = game.players[HUMAN].known.len();
        let researching = game.players[HUMAN].researching;
        assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
        assert_eq!(game.script_tags_since(last), [tag], "roll {roll}");
        let line = game.notifications.last().unwrap().script.clone().unwrap();
        let (name, tribe) = &line.values[0];
        assert_eq!(name, "$BARBARIAN0");
        assert!(
            crate::rules::native::civilizations()
                .barbarian_tribes
                .contains(tribe)
        );
        assert!(game.take_visual_events().iter().any(|event| matches!(event, VisualEvent::EnterHut { unit, gold } if unit.id==id && *gold==(roll==5))));
        match roll {
            1 => {
                assert_eq!(game.players[HUMAN].known.len(), known + 1);
                assert_eq!(game.players[HUMAN].researching, researching);
            }
            7 => {
                let unit = game.units.last().unwrap();
                assert_eq!((unit.kind, unit.veteran), (UnitKind::Settler, 1));
                assert!(game.city_at(x, y).is_none());
            }
            11 => {
                let unit = game.units.last().unwrap();
                assert_eq!((unit.owner, unit.veteran, unit.hp), (HUMAN, 0, 2));
            }
            13 => {
                let raiders: Vec<_> = game
                    .units
                    .iter()
                    .filter(|u| u.owner == BARBARIANS)
                    .collect();
                assert!((1..=3).contains(&raiders.len()));
                assert!(raiders.iter().all(|u| (u.veteran, u.hp) == (0, 2)
                    && u.kind == UnitKind::Warrior
                    && game.map_distance(u.x, u.y, x, y) == 1));
                assert!(game.camps.is_empty());
            }
            _ => {}
        }
        assert!(!game.tile(x, y).hut);
        let events = game.events.clone();
        game.enter_village(id, x, y);
        assert_eq!(game.events, events);
    }
}

#[test]
fn city_and_deserted_are_separate_expansionist_results() {
    for (roll, tag) in [(0, "GOODY_CITY"), (19, "GOODY_NOTHING")] {
        let (mut game, id, (x, y)) = approach(roll);
        set_expansionist(&mut game, HUMAN);
        game.game_rules.difficulty = Difficulty::Chieftain;
        game.enter_village(id, x, y);
        assert_eq!(
            game.notifications
                .last()
                .unwrap()
                .script
                .as_ref()
                .unwrap()
                .tag,
            tag
        );
        assert_eq!(game.city_at(x, y).is_some(), roll == 0);
    }
}

#[test]
fn gold_rises_on_turn_fifty() {
    for (turn, amount) in [(49, 25), (50, 50)] {
        let (mut game, id, (x, y)) = approach(5);
        game.turn = turn;
        let before = game.players[HUMAN].gold;
        game.enter_village(id, x, y);
        assert_eq!(game.players[HUMAN].gold - before, amount);
    }
}

#[test]
fn village_map_omits_outer_corners_and_samples_coast_and_home_continent() {
    let offsets = village_map_offsets();
    assert_eq!(offsets.len(), 76);
    assert_eq!(
        offsets
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        76
    );
    assert_eq!(&offsets[..3], &[(0, -1), (1, -1), (1, 0)]);
    assert!(!offsets.contains(&(4, 4)));
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let (x, y) = (12, 24);
    game.clear_live_sight();
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    let mut expected = vec![];
    let mut probe = game.clone();
    for (dx, dy) in offsets {
        let (nx, ny) = game.map_wrap.offset(x, y, dx, dy).unwrap();
        let terrain = match (dx, dy) {
            (2, 1) => Terrain::Coast,
            (2, 2) => Terrain::Ocean,
            _ => Terrain::Plains,
        };
        game.tile_mut(nx, ny).terrain = terrain;
        expected.push((nx, ny, terrain != Terrain::Ocean && probe.rand_below(4) > 0));
    }
    game.reveal_village_map(HUMAN, x, y);
    for (nx, ny, seen) in expected {
        assert_eq!(game.viewer_has_seen_at(nx, ny), seen, "{nx},{ny}");
    }
}

#[test]
fn hostile_draw_with_no_free_land_rerolls_without_ambush_or_boat() {
    let (mut game, id, (x, y)) = approach(13);
    for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
        game.tile_mut(nx, ny).terrain = Terrain::Coast;
    }
    game.enter_village(id, x, y);
    assert!(game.unit_by_id(id).is_some());
    assert!(game.units.iter().all(|u| u.owner != BARBARIANS));
    assert!(!game.tile(x, y).hut);
}

#[test]
fn expansionist_civilizations_cannot_pop_hostile_barbarians() {
    let (mut game, _id, (x, y)) = approach(10);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Barbarians
    ));
    set_expansionist(&mut game, HUMAN);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Barbarians
    ));
}

#[test]
fn technologies_can_only_be_popped_in_the_ancient_era() {
    let (mut game, _id, (x, y)) = approach(5);
    assert_eq!(game.research_era(HUMAN), TechEra::Ancient);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Technology
    ));
    for tech in Tech::all() {
        if tech.era() == TechEra::Ancient
            && tech.is_required_for_era()
            && !game.players[HUMAN].known.contains(&tech)
        {
            game.players[HUMAN].known.push(tech);
        }
    }
    assert_ne!(game.research_era(HUMAN), TechEra::Ancient);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Technology
    ));
}

#[test]
fn settlers_require_no_active_or_producing_settler_and_at_most_average_cities() {
    let (mut game, _id, (x, y)) = approach(11);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));

    // Active Settler blocks Settler.
    let settler_id = game.spawn_unit(HUMAN, UnitKind::Settler, x, y);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));
    game.units.retain(|unit| unit.id != settler_id);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));

    // Settler in production blocks Settler.
    let city_idx = game
        .cities
        .iter()
        .position(|city| city.owner == HUMAN)
        .unwrap();
    game.cities[city_idx].production = Production::Unit(UnitKind::Settler);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));
    game.cities[city_idx].production = Production::Unit(UnitKind::Warrior);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));

    let active = (0..game.civilization_count)
        .filter(|&p| game.player_alive(p))
        .count();
    game.cities.truncate(active);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));
    // Having > total_cities / active_players blocks Settler.
    game.cities.retain(|city| city.owner == HUMAN);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Settler
    ));
}

#[test]
fn any_resource_blocks_gold() {
    let (mut game, _id, (x, y)) = approach(0);
    game.tile_mut(x, y).terrain = Terrain::Plains;
    game.tile_mut(x, y).resource = None;
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Gold
    ));

    // Bonus resource (Wheat on Plains) blocks Gold.
    game.tile_mut(x, y).resource = Some(crate::sim::Resource::Wheat);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Gold
    ));

    // Luxury resource (Ivory on Plains) blocks Gold.
    game.tile_mut(x, y).resource = Some(crate::sim::Resource::Ivory);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Gold
    ));

    // Strategic resource (Horses on Plains) also blocks Gold.
    game.tile_mut(x, y).resource = Some(crate::sim::Resource::Horses);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Gold
    ));
}

#[test]
fn barbarians_require_city_military_unit_and_no_city_within_one_tile() {
    let (mut game, _id, (x, y)) = approach(10);
    assert!(game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Barbarians
    ));

    // No military unit -> ineligible.
    let saved_units = game.units.clone();
    game.units
        .retain(|unit| unit.owner != HUMAN || !unit.kind.is_military());
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Barbarians
    ));
    game.units = saved_units;

    // No city -> ineligible.
    let saved_cities = game.cities.clone();
    game.cities.retain(|city| city.owner != HUMAN);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Barbarians
    ));
    game.cities = saved_cities;

    // City within 1 tile -> ineligible.
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.create_city(1, nx, ny);
    assert!(!game.village_reward_eligible(
        HUMAN,
        x,
        y,
        UnitKind::Warrior,
        NativeVillageReward::Barbarians
    ));
}

#[test]
fn all_terrain_as_roads_entrants_cannot_trigger_hostile_villages() {
    let (game, _, (x, y)) = approach(13);
    for entrant in [UnitKind::Explorer, UnitKind::Conquistador] {
        assert!(!game.village_reward_eligible(
            HUMAN,
            x,
            y,
            entrant,
            NativeVillageReward::Barbarians
        ));
    }
}

#[test]
fn current_research_is_the_last_eligible_advance() {
    let (mut game, _, _) = approach(1);
    let current = Tech::all()
        .find(|&t| game.tech_available(HUMAN, t))
        .unwrap();
    game.players[HUMAN].researching = current;
    game.players[HUMAN].known = Tech::all()
        .filter(|&t| t != current && t.era() == TechEra::Ancient)
        .collect();
    assert_eq!(game.village_tech(HUMAN), current);
}

#[test]
fn mercenaries_follow_prto_order_and_world_counts_without_local_research() {
    let (mut game, _, (x, y)) = approach(11);
    game.players[HUMAN].civilization_id = Some(
        crate::rules::native::civilizations()
            .civilizations
            .iter()
            .find(|c| c.noun == "Romans")
            .unwrap()
            .id
            .clone(),
    );
    game.players[HUMAN].known.clear();
    assert_eq!(
        game.village_mercenary(HUMAN, x, y, 6),
        Some(UnitKind::Warrior)
    );
    assert_eq!(
        game.village_mercenary(HUMAN, x, y, 7),
        Some(UnitKind::Horseman)
    );
    assert_eq!(
        game.village_mercenary(HUMAN, x, y, 12),
        Some(UnitKind::Warrior)
    );
    game.units.retain(|u| u.kind != UnitKind::Horseman);
    for p in &mut game.players {
        p.known.clear();
    }
    assert_eq!(
        game.village_mercenary(HUMAN, x, y, 7),
        Some(UnitKind::Warrior)
    );
    // Each eligible nation contributes one even without a connected Horse.
    let romans = game.players[HUMAN].civilization_id.clone();
    for player in &mut game.players {
        player.civilization_id = romans.clone();
        player.known.push(crate::sim::Tech::HORSEBACK_RIDING);
    }
    for tile in &mut game.tiles {
        tile.resource = None;
    }
    assert_eq!(
        game.village_mercenary(HUMAN, x, y, 7),
        Some(UnitKind::Horseman)
    );
    game.tile_mut(x, y).terrain = Terrain::Sea;
    assert_eq!(game.village_mercenary(HUMAN, x, y, 7), None);
}
