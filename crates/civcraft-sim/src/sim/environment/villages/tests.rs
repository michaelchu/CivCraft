//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::HUMAN;
use crate::sim::UnitId;
use crate::sim::{Command, MOVE_FRAGMENTS, Terrain, offset_native_by_map};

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
    // Explorer is not a starting unit; turn a guaranteed founder into an
    // explicit scenario Explorer so these tests keep probing hut exploration.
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
        .kind = UnitKind::Explorer;
    game.units.retain(|u| u.id == id || u.owner != HUMAN);
    let (x, y) = (10, 20);
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    (unit.x, unit.y) = (x, y);
    let (nx, ny) = offset_native_by_map(x, y, 0, -1);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Plains;
    game.tile_mut(nx, ny).hut = true;
    setup_all_eligible_hut(&mut game, nx, ny);
    game.refresh_visibility();
    let seed = (1..)
        .find(|&seed| {
            game.set_random_seed(seed);
            game.rand_below(14) == roll
        })
        .unwrap();
    game.set_random_seed(seed);
    (game, id, (nx, ny))
}

#[test]
fn entering_a_village_resolves_every_reference_roll_once() {
    for roll in 0..14 {
        let (mut game, id, (x, y)) = approach(roll);
        game.enable_visual_events();
        let before = game.units.len();
        let known = game.players[HUMAN].known.len();
        game.players[HUMAN].research = 7;
        assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
        assert!(!game.tile(x, y).hut);
        assert!(
            game.take_visual_events()
                .iter()
                .any(|event| matches!(event, VisualEvent::EnterHut { unit, .. } if unit.id == id)),
            "roll {roll} should emit EnterHut visual event"
        );
        match roll {
            0 => assert_eq!(game.players[HUMAN].gold, 75),
            1..=3 => assert_eq!(game.players[HUMAN].gold, 100),
            4 => assert_eq!(game.players[HUMAN].gold, 150),
            5..=7 => {
                assert_eq!(game.players[HUMAN].known.len(), known + 1);
                assert_eq!(game.players[HUMAN].research, 7);
            }
            8..=9 => {
                assert_eq!(game.units.len(), before + 1);
                assert_eq!(game.units.last().unwrap().kind, UnitKind::Archer);
            }
            // No onset turn for villages (owner decision 2026-12-11): raiders
            // come out even on turn one.
            10 => assert!(game.units.iter().any(|unit| unit.owner == BARBARIANS)),
            11 => {
                assert!(game.cities.iter().any(|city| (city.x, city.y) == (x, y)));
                assert!(game.units.iter().any(|unit| unit.id == id));
            }
            _ => {
                let (nx, ny) = offset_native_by_map(x, y, 5, 0);
                assert!(
                    game.viewer_has_seen_at(nx, ny)
                        && game.tile(nx, ny).known_by[HUMAN]
                        && !game.viewer_sees_at(nx, ny)
                );
                let rendered = game.render_tile_view(nx, ny);
                assert!(rendered.seen && !rendered.visible);
                assert_eq!(
                    game.observed_route_tile(HUMAN, nx, ny).unwrap().terrain,
                    rendered.terrain
                );
            }
        }
        let events = game.events.clone();
        game.enter_village(id, x, y);
        assert_eq!(game.events, events);
    }
}

#[test]
fn villages_offer_nomads_when_city_is_adjacent_and_exclude_barbarians() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let explorer = game
        .units
        .iter()
        .find(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Settler)
        .unwrap()
        .id;
    game.units
        .iter_mut()
        .find(|unit| unit.id == explorer)
        .unwrap()
        .kind = UnitKind::Explorer;
    let (x, y) = (10, 20);
    let unit = game
        .units
        .iter_mut()
        .find(|unit| unit.id == explorer)
        .unwrap();
    (unit.x, unit.y) = (x, y);
    let (nx, ny) = offset_native_by_map(x, y, 0, -1);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.tile_mut(nx, ny).terrain = Terrain::Plains;
    game.tile_mut(nx, ny).hut = true;
    setup_all_eligible_hut(&mut game, nx, ny);
    let (cx, cy) = offset_native_by_map(nx, ny, 0, 1);
    game.create_city(HUMAN, cx, cy);
    // City within 1 tile excludes Barbarians from the eligible pool.
    assert!(!game.village_reward_eligible(HUMAN, nx, ny, &NativeVillageReward::Barbarians));
    // Settlement is eligible (player has 2 cities, AI has 16) and spawns a Settler
    // because can_found_at(nx, ny) is false next to the adjacent city.
    assert!(game.village_reward_eligible(HUMAN, nx, ny, &NativeVillageReward::Settlement));
    let before_cities = game.cities.len();
    let before_units = game.units.len();
    // Roll 10 in the 13-weight pool (Barbarians removed) selects Settlement.
    let seed = (1..)
        .find(|&seed| {
            game.set_random_seed(seed);
            game.rand_below(13) == 10
        })
        .unwrap();
    game.set_random_seed(seed);
    assert!(game.apply(Command::move_by_offset(&game, explorer, 0, -1)));
    assert_eq!(game.cities.len(), before_cities);
    assert_eq!(game.units.len(), before_units + 1);
    assert_eq!(game.units.last().unwrap().kind, UnitKind::Settler);
}

#[test]
fn late_hostile_village_spawns_land_raiders() {
    let (mut game, id, (x, y)) = approach(10);
    game.turn = BARBARIAN_ONSET;
    for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
        game.tile_mut(nx, ny).terrain = Terrain::Plains;
    }
    assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
    let raiders = game.units.iter().filter(|unit| unit.owner == BARBARIANS);
    assert!(
        raiders
            .clone()
            .all(|unit| game.map_distance(x, y, unit.x, unit.y) == 1)
    );
    assert!((3..=6).contains(&raiders.count()));
    assert!(game.units.iter().any(|unit| unit.id == id));
}

/// Owner decision 2026-12-11: village barbarians have no onset turn.
#[test]
fn hostile_village_spawns_raiders_before_the_uprising_onset() {
    let (mut game, id, (x, y)) = approach(10);
    game.turn = 1;
    for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
        game.tile_mut(nx, ny).terrain = Terrain::Plains;
    }
    assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
    assert!(game.units.iter().any(|unit| unit.owner == BARBARIANS));
}

#[test]
fn advanced_raiders_require_three_civilizations_with_the_technology() {
    for civilizations in [2, 3] {
        let (mut game, id, (x, y)) = approach(10);
        game.turn = BARBARIAN_ONSET;
        for player in &mut game.players[..civilizations] {
            player.known.push(Tech::METALLURGY);
        }
        for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
            game.tile_mut(nx, ny).terrain = Terrain::Plains;
        }
        assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
        let expected = if civilizations == 3 {
            UnitKind::Cannon
        } else {
            UnitKind::Horseman
        };
        let raiders: Vec<_> = game
            .units
            .iter()
            .filter(|unit| unit.owner == BARBARIANS)
            .collect();
        assert!((3..=6).contains(&raiders.len()));
        assert!(raiders.iter().all(|unit| unit.kind == expected));
    }
}

#[test]
fn island_transport_loads_cargo_and_carries_it_to_a_landing() {
    let (mut game, id, (x, y)) = approach(10);
    game.turn = BARBARIAN_ONSET;
    // The barbarian boat can carry infantry, not mounted units. Advance the
    // major civilizations to Gunpowder so this scenario produces Musketmen.
    for player in &mut game.players {
        player.known.clear();
    }
    for player in &mut game.players[..3] {
        player.known.push(Tech::GUNPOWDER);
    }
    for (direction, (nx, ny)) in game.map_wrap.eight_way_neighbors(x, y).enumerate() {
        game.tile_mut(nx, ny).terrain = if direction == 0 {
            Terrain::Plains
        } else {
            Terrain::Sea
        };
    }
    assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
    let boat = game
        .units
        .iter()
        .find(|unit| unit.kind.transport_capacity() > 0)
        .unwrap()
        .clone();
    assert!(UnitKind::Caravel.can_carry(UnitKind::Musketman));
    let cargo: Vec<_> = game
        .units
        .iter()
        .filter(|unit| unit.transport == Some(boat.id))
        .map(|unit| unit.id)
        .collect();
    assert!(
        !cargo.is_empty() && cargo.len() <= boat.kind.transport_capacity(),
        "boat=({:?}, {}, {}, {}); units={:?}",
        boat.kind,
        boat.owner,
        boat.x,
        boat.y,
        game.units
            .iter()
            .map(|unit| (unit.kind, unit.owner, unit.x, unit.y, unit.transport))
            .collect::<Vec<_>>()
    );
    let stayed = game
        .units
        .iter()
        .any(|unit| unit.owner == BARBARIANS && (unit.x, unit.y) == (x, y));
    assert_eq!(game.units.iter().any(|unit| unit.id == id), !stayed);
    let (sea_direction, (sx, sy)) = (0..EIGHT_WAY_DIRS.len())
        .filter_map(|direction| {
            game.map_wrap
                .eight_way_neighbor(boat.x, boat.y, direction)
                .map(|point| (direction, point))
        })
        .find(|&(_, (sx, sy))| {
            game.tile(sx, sy).terrain.is_water()
                && game.units.iter().all(|unit| (unit.x, unit.y) != (sx, sy))
        })
        .expect("boat has an unoccupied adjacent water tile");
    game.tile_mut(sx, sy).terrain = Terrain::Sea;
    assert_eq!(
        game.try_move_unit(boat.id, sea_direction),
        MoveResult::Moved
    );
    for id in cargo {
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        assert_eq!((unit.x, unit.y), (sx, sy));
        unit.moves_left = MOVE_FRAGMENTS;
        let (land_direction, (lx, ly)) = (0..EIGHT_WAY_DIRS.len())
            .filter_map(|direction| {
                game.map_wrap
                    .eight_way_neighbor(sx, sy, direction)
                    .map(|point| (direction, point))
            })
            .find(|&(_, (lx, ly))| {
                game.units
                    .iter()
                    .all(|unit| unit.id == boat.id || (unit.x, unit.y) != (lx, ly))
            })
            .expect("new sea tile borders unoccupied land");
        game.tile_mut(lx, ly).terrain = Terrain::Plains;
        assert_eq!(game.try_move_unit(id, land_direction), MoveResult::Moved);
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.x, unit.y, unit.transport), (lx, ly, None));
    }
}

#[test]
fn expansionist_civilizations_cannot_pop_hostile_barbarians() {
    let (mut game, _id, (x, y)) = approach(10);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Barbarians));
    set_expansionist(&mut game, HUMAN);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Barbarians));
}

#[test]
fn technologies_can_only_be_popped_in_the_ancient_era() {
    let (mut game, _id, (x, y)) = approach(5);
    assert_eq!(game.research_era(HUMAN), TechEra::Ancient);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Technology));
    for tech in Tech::all() {
        if tech.era() == TechEra::Ancient
            && tech.is_required_for_era()
            && !game.players[HUMAN].known.contains(&tech)
        {
            game.players[HUMAN].known.push(tech);
        }
    }
    assert_ne!(game.research_era(HUMAN), TechEra::Ancient);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Technology));
}

#[test]
fn settlers_require_no_active_or_producing_settler_and_fewer_cities_than_average() {
    let (mut game, _id, (x, y)) = approach(11);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Settlement));

    // Active Settler blocks Settlement.
    let settler_id = game.spawn_unit(HUMAN, UnitKind::Settler, x, y);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Settlement));
    game.units.retain(|unit| unit.id != settler_id);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Settlement));

    // Settler in production blocks Settlement.
    let city_idx = game
        .cities
        .iter()
        .position(|city| city.owner == HUMAN)
        .unwrap();
    game.cities[city_idx].production = Production::Unit(UnitKind::Settler);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Settlement));
    game.cities[city_idx].production = Production::Unit(UnitKind::Warrior);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Settlement));

    // Having >= total_cities / active_players blocks Settlement.
    game.cities.retain(|city| city.owner == HUMAN);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Settlement));
}

#[test]
fn gold_is_ineligible_on_tiles_with_bonus_or_luxury_resources() {
    let (mut game, _id, (x, y)) = approach(0);
    game.tile_mut(x, y).terrain = Terrain::Plains;
    game.tile_mut(x, y).resource = None;
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Gold { amount: 50 }));

    // Bonus resource (Wheat on Plains) blocks Gold.
    game.tile_mut(x, y).resource = Some(crate::sim::Resource::Wheat);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Gold { amount: 50 }));

    // Luxury resource (Ivory on Plains) blocks Gold.
    game.tile_mut(x, y).resource = Some(crate::sim::Resource::Ivory);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Gold { amount: 50 }));

    // Strategic resource (Horses on Plains) still allows Gold.
    game.tile_mut(x, y).resource = Some(crate::sim::Resource::Horses);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Gold { amount: 50 }));
}

#[test]
fn barbarians_require_city_military_unit_and_no_city_within_one_tile() {
    let (mut game, _id, (x, y)) = approach(10);
    assert!(game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Barbarians));

    // No military unit -> ineligible.
    let saved_units = game.units.clone();
    game.units
        .retain(|unit| unit.owner != HUMAN || !unit.kind.is_military());
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Barbarians));
    game.units = saved_units;

    // No city -> ineligible.
    let saved_cities = game.cities.clone();
    game.cities.retain(|city| city.owner != HUMAN);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Barbarians));
    game.cities = saved_cities;

    // City within 1 tile -> ineligible.
    let (nx, ny) = offset_native_by_map(x, y, 1, 0);
    game.create_city(1, nx, ny);
    assert!(!game.village_reward_eligible(HUMAN, x, y, &NativeVillageReward::Barbarians));
}

/// Every village says Civ III's GOODY_ line, naming the tribe it belongs to.
#[test]
fn a_village_names_its_tribe_in_civ_iii_words() {
    for (roll, tag) in [(0, "GOODY_MONEY"), (5, "GOODY_TECH")] {
        let (mut game, id, _) = approach(roll);
        let last = game.notifications.last().map_or(0, |notice| notice.id);
        let gold = game.players[HUMAN].gold;
        assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
        assert_eq!(game.script_tags_since(last), [tag], "roll {roll}");
        let line = game.notifications.last().unwrap().script.clone().unwrap();
        let (name, tribe) = &line.values[0];
        assert_eq!(name, "$BARBARIAN0");
        assert!(
            crate::rules::native::civilizations()
                .barbarian_tribes
                .contains(tribe),
            "{tribe}"
        );
        if roll == 0 {
            let gift = game.players[HUMAN].gold - gold;
            assert_eq!(line.values[1], ("$NUM0".into(), gift.to_string()));
        }
    }
}

#[test]
fn the_barbarians_a_village_lets_out_become_its_camp_and_are_saved() {
    let (mut game, id, (x, y)) = approach(10);
    game.turn = BARBARIAN_ONSET;
    for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
        game.tile_mut(nx, ny).terrain = Terrain::Plains;
    }
    assert!(game.apply(Command::move_by_offset(&game, id, 0, -1)));
    let raiders: Vec<UnitId> = game
        .units
        .iter()
        .filter(|unit| unit.owner == BARBARIANS)
        .map(|unit| unit.id)
        .collect();
    assert!(!raiders.is_empty());
    assert_eq!(game.camps.len(), 1);
    for id in &raiders {
        assert!(game.camps[0].units.contains(id));
    }
    assert!(
        crate::rules::native::civilizations()
            .barbarian_tribes
            .contains(&game.camps[0].tribe)
    );
    // The camp is saved with the game.
    let path = std::env::temp_dir().join("civcraft-camp-save-test");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.camps, game.camps);
}

/// An agent seat given the advance it was researching picks the next one
/// through its brain, drawing no dice beyond the village's own.
#[test]
fn an_agent_given_its_current_research_by_a_village_asks_its_brain() {
    let granted = |researching_the_gift: bool| {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[1].control = crate::sim::ControlMode::Agent(crate::sim::AgentId(1));
        game.players[1].research_goal = Tech::UNSET;
        let gift = game.clone().village_tech(1);
        game.players[1].researching = if researching_the_gift {
            gift
        } else {
            Tech::all()
                .find(|&tech| tech != gift && game.tech_available(1, tech))
                .unwrap()
        };
        assert_eq!(game.village_tech(1), gift);
        game
    };
    let gifted = granted(true);
    let cheapest = Tech::all()
        .filter(|&tech| tech.is_researchable_advance() && gifted.tech_available(1, tech))
        .min_by_key(|&tech| gifted.target_cost(1, tech))
        .unwrap();
    assert_eq!(gifted.players[1].researching, cheapest);
    assert_eq!(gifted.random_snapshot(), granted(false).random_snapshot());
}
