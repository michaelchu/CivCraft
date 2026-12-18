//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::UnitId;
use crate::sim::{Government, HUMAN, Pact, Terrain, offset_native_by_map};

#[test]
fn defensive_buildings_need_reachable_threats() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(game.native_defensive_effects_test(), (true, true, true));
}

#[test]
fn city_defense_fixture_uses_selected_ruleset_treasury_support_allowance() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[1].known = vec![Tech::BRONZE_WORKING];
    game.players[1].government = Government::DESPOTISM;
    game.players[1].rates = [40, 60, 0];
    game.create_city(1, 10, 24);
    game.cities[0].buildings.push(Building::BARRACKS);
    let city = game.cities[0].id;
    for _ in 0..20 {
        game.spawn_unit(1, UnitKind::Warrior, 10, 24);
        game.units.last_mut().unwrap().home_city = Some(city);
    }
    // Despotism supports four units free in a town.
    assert_eq!(game.national_unit_gold(1), 16);
}

#[test]
fn capital_status_alone_does_not_predict_an_attack() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.create_city(HUMAN, 22, 40);
    game.sign_pact(1, HUMAN, Pact::War);
    assert_eq!(
        game.defensive_building_effect_want(&game.cities[0], Building::CITY_WALLS),
        0.0
    );
}

#[test]
fn city_defense_fixture_uses_imported_unit_classes() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.native_city_defense_advisor_test(),
        (true, true, true, true)
    );
}

#[test]
fn quiet_empty_city_has_no_defense_bid_but_entertainer_can_request_police() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].government = Government::DESPOTISM;
    game.players[1].known = vec![Tech::BRONZE_WORKING];
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(1, 10, 24);
    assert!(game.alarm_rush_price(&game.cities[0]).is_none());
    game.cities[0].size = 3;
    game.cities[0].specialists[2] = 1;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 100.0 / 3.0);
    assert_eq!(game.alarm_rush_price(&game.cities[0]), None);
    // Civ III martial law quells one citizen per unit under every
    // government that has it; only the unit cap (BIQ GOVT
    // `militaryPoliceLimit`) differs.
    game.players[1].government = Government::COMMUNISM;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 100.0 / 3.0);
    game.players[1].government = Government::REPUBLIC;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
    // Civilians and zero-strength artillery do not use police slots.
    for kind in [UnitKind::Worker, UnitKind::Catapult] {
        game.spawn_unit(1, kind, 10, 24);
    }
    game.players[1].government = Government::DESPOTISM;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 100.0 / 3.0);
    game.cities[0].foreign_citizens = vec![(HUMAN, 1)];
    game.cities[0].resisters = vec![(HUMAN, 1)];
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
    game.cities[0].resisters.clear();
    game.cities[0].foreign_citizens.clear();
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    }
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
    game.players[1].government = Government::COMMUNISM;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 100.0 / 3.0);
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    }
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
}

#[test]
fn defense_building_uses_native_provider_order_with_civilians_present() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.native_city_defense_advisor_test(),
        (true, true, true, true)
    );
    game.units.clear();
    game.cities[0].size = 1;
    game.cities[0].specialists = [0; 3];
    game.players[1].known.push(Tech::MASONRY);
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    for _ in 0..11 {
        game.spawn_unit(1, UnitKind::Worker, 10, 24);
    }
    let threat = offset_native_by_map(10, 24, 1, 0);
    game.sign_pact(1, HUMAN, Pact::War);
    game.spawn_unit(HUMAN, UnitKind::Warrior, threat.0, threat.1);
    let city = &game.cities[0];
    assert_eq!(
        game.defense_building_provider(city, None),
        Some(Building::CITY_WALLS)
    );
    let assessment = game.advisor_guard_city_assessment(city);
    assert!(assessment.urgency > 0);
    assert!(assessment.defense > 0);
    let saved = game
        .defense_building_danger_reduced(city)
        .into_iter()
        .find(|(building, _)| *building == Building::CITY_WALLS)
        .unwrap()
        .1;
    assert!(saved > 0);
    assert_eq!(game.alarm_rush_price(city), None);
    // Walls count in towns only, so they no longer answer the Warrior.
    game.cities[0].size = 7;
    let city = &game.cities[0];
    assert!(game.defense_building_danger_reduced(city).is_empty());
}

#[test]
fn defensive_building_want_counts_only_additional_protection() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].buildings.clear();
    game.cities[0].size = 3;
    game.create_city(HUMAN, 22, 40);
    game.sign_pact(1, HUMAN, Pact::War);
    let near = offset_native_by_map(10, 24, -1, 0);
    game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    let value = |game: &Simulation, building| {
        game.defensive_building_effect_want(&game.cities[0], building)
    };
    // A regular Warrior contributes 300. Walls reduce it to 300 × 100 / 150 = 200.
    let walls = 100.0 / 3.0;
    assert_eq!(value(&game, Building::CITY_WALLS), walls);
    // Walls lose their bonus when the town grows into a City.
    game.cities[0].size = 7;
    assert_eq!(value(&game, Building::CITY_WALLS), 0.0);
    // The Great Wall already acts as Walls in every city on its continent
    // (`great_wall`, which Walls switch off), so Walls add nothing there.
    game.cities[0].size = 3;
    game.create_city(1, 10, 30);
    game.cities[2].buildings.push(Building::GREAT_WALL);
    assert_eq!(value(&game, Building::CITY_WALLS), 0.0);
    assert_eq!(value(&game, Building::CIVIL_DEFENSE), 0.0);
    game.cities[2].buildings.clear();
    assert_eq!(value(&game, Building::CITY_WALLS), walls);

    // Coastal Defense gives the units in the city nothing.
    let coast = offset_native_by_map(10, 24, 1, 0);
    game.tile_mut(coast.0, coast.1).terrain = Terrain::Sea;
    assert_eq!(value(&game, Building::COASTAL_DEFENSE), 0.0);
    assert_eq!(value(&game, Building::SAM_BATTERY), 0.0);
}

/// Civil Defense protects every settlement size against land and sea attacks.
#[test]
fn civil_defense_want_follows_combat_at_every_city_size() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].buildings.clear();
    game.create_city(HUMAN, 22, 40);
    game.sign_pact(1, HUMAN, Pact::War);
    let value = |game: &Simulation, building| {
        game.defensive_building_effect_want(&game.cities[0], building)
    };
    let near = offset_native_by_map(10, 24, 1, 0);
    game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    for size in [3, 7, 13] {
        game.cities[0].size = size;
        let civil = value(&game, Building::CIVIL_DEFENSE);
        assert!(civil > 0.0);
        assert_eq!(
            value(&game, Building::CITY_WALLS),
            if size <= 6 { civil } else { 0.0 }
        );
    }
}

#[test]
fn defense_building_provider_offers_civil_defense_where_it_helps_most() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.players[1].known = Tech::all().collect();
    game.cities[0].buildings = vec![Building::BARRACKS];
    game.cities[0].size = 3;
    // The SAM Battery needs connected Aluminum.
    let source = offset_native_by_map(10, 24, -1, 0);
    game.tile_mut(source.0, source.1).terrain = Terrain::Hills;
    game.tile_mut(source.0, source.1).resource = Some(crate::sim::Resource::Aluminum);
    game.tile_mut(source.0, source.1).road = true;
    let iron = offset_native_by_map(10, 24, 0, 1);
    game.tile_mut(iron.0, iron.1).terrain = Terrain::Hills;
    game.tile_mut(iron.0, iron.1).resource = Some(crate::sim::Resource::Iron);
    game.tile_mut(iron.0, iron.1).road = true;
    let saltpeter = offset_native_by_map(10, 24, 0, -1);
    game.tile_mut(saltpeter.0, saltpeter.1).terrain = Terrain::Hills;
    game.tile_mut(saltpeter.0, saltpeter.1).resource = Some(crate::sim::Resource::Saltpeter);
    game.tile_mut(saltpeter.0, saltpeter.1).road = true;
    assert_eq!(
        game.building_blocker(&game.cities[0], Building::SAM_BATTERY),
        None
    );
    let provider =
        |game: &Simulation, kind| game.defense_building_provider(&game.cities[0], Some(kind));
    // A town: Walls come first against land units and ships, and the SAM helps
    // against aircraft.
    for kind in [UnitKind::Warrior, UnitKind::Ironclad] {
        assert_eq!(provider(&game, kind), Some(Building::CITY_WALLS));
    }
    for kind in [UnitKind::Bomber, UnitKind::Helicopter] {
        assert_eq!(provider(&game, kind), Some(Building::SAM_BATTERY));
    }
    // With Walls standing Civil Defense adds nothing to a town, but it does
    // past size 6, where the Walls stop counting.
    game.cities[0].buildings.push(Building::CITY_WALLS);
    assert_eq!(provider(&game, UnitKind::Warrior), None);
    game.cities[0].size = 7;
    for kind in [UnitKind::Warrior, UnitKind::Ironclad] {
        assert_eq!(provider(&game, kind), Some(Building::CIVIL_DEFENSE));
    }
    let (x, y) = (game.cities[0].x, game.cities[0].y);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, Some(Building::CIVIL_DEFENSE))
            - game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );
    // Without Barracks (Civilopedia BLDG_Civil_Defense) it is not offered.
    game.cities[0].buildings = vec![Building::CITY_WALLS];
    assert_eq!(provider(&game, UnitKind::Warrior), None);
}

#[test]
fn danger_path_offers_civil_defense_beside_standing_walls() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].size = 7;
    game.cities[0].specialists = [0; 3];
    // Electronics alone: with every advance the city could field defenders
    // a Warrior cannot hurt, and assess_danger would see no vulnerability.
    game.players[1]
        .known
        .extend([Tech::MASONRY, Tech::ELECTRONICS]);
    // Walls count for nothing at this size, so only Civil Defense helps.
    game.cities[0].buildings = vec![Building::BARRACKS, Building::CITY_WALLS];
    game.spawn_unit(1, UnitKind::Spearman, 10, 24);
    for _ in 0..11 {
        game.spawn_unit(1, UnitKind::Worker, 10, 24);
    }
    let threat = offset_native_by_map(10, 24, 1, 0);
    game.sign_pact(1, HUMAN, Pact::War);
    game.spawn_unit(HUMAN, UnitKind::Warrior, threat.0, threat.1);
    let city = game.cities[0].clone();
    let reduced = game.defense_building_danger_reduced(&city);
    assert_eq!(reduced.len(), 1, "{reduced:?}");
    assert_eq!(reduced[0].0, Building::CIVIL_DEFENSE);
    assert!(reduced[0].1 > 0);
    assert!(game.defensive_building_effect_want(&city, Building::CIVIL_DEFENSE) > 0.0);
}

#[test]
fn defense_building_provider_checks_the_attacker() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.players[1].known.push(Tech::MASONRY);
    game.cities[0].size = 3;
    let city = game.cities[0].clone();
    assert_eq!(
        game.defense_building_provider(&city, Some(UnitKind::Warrior)),
        Some(Building::CITY_WALLS)
    );
    // Walls answer a ship as they do a land unit.
    assert_eq!(
        game.defense_building_provider(&city, Some(UnitKind::Ironclad)),
        Some(Building::CITY_WALLS)
    );
    // Walls count up to size 6 only.
    game.cities[0].size = 7;
    let city = game.cities[0].clone();
    assert_eq!(
        game.defense_building_provider(&city, Some(UnitKind::Warrior)),
        None
    );
    // A NULL attacker still skips class requirements (native FIXME).
    assert_eq!(
        game.defense_building_provider(&city, None),
        Some(Building::CITY_WALLS)
    );
}

#[test]
fn defender_choice_counts_any_certain_city_defense_effect_as_walls() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].size = 3;
    assert!(!game.advisor_city_has_defense_effect(&game.cities[0]));
    // Both improvements contribute to general defense in a town.
    game.cities[0].buildings.push(Building::CIVIL_DEFENSE);
    assert!(game.advisor_city_has_defense_effect(&game.cities[0]));
    game.cities[0].buildings = vec![Building::CITY_WALLS];
    assert!(game.advisor_city_has_defense_effect(&game.cities[0]));
}

#[test]
fn big_land_city_defense_receives_terrain_defense() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.tile_mut(10, 24).river = false;
    game.tile_mut(10, 24).base = None;
    game.create_city(1, 10, 24);
    for kind in [UnitKind::Chariot, UnitKind::Catapult, UnitKind::Cannon] {
        let unit = game.make_unit(UnitId::VIRTUAL, 1, kind, 10, 24);
        assert_eq!(
            kind.unit_class(),
            crate::sim::unit_catalog::UnitClass::BigLand
        );
        game.tile_mut(10, 24).terrain = Terrain::Grassland;
        let plain = game.defense_power_against(&unit, 10, 24, UnitKind::Warrior);
        game.tile_mut(10, 24).terrain = Terrain::Hills;
        assert_eq!(
            game.defense_power_against(&unit, 10, 24, UnitKind::Warrior),
            plain + kind.stats().defense * (50 - 10),
            "Hills' 50 for Grassland's 10"
        );
    }
}

#[test]
fn direct_attack_forecasts_use_attack_stats_and_sam_excludes_missiles() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.diplomacy.relations.clear();
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.sign_pact(1, HUMAN, Pact::War);
    let city = game.cities[0].clone();
    let near = offset_native_by_map(10, 24, 1, 0);
    game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    let danger = game.advisor_guard_city_assessment(&city);
    assert!(danger.danger > 0 && danger.urgency > 0);
    game.units.clear();
    game.players[HUMAN].known.push(Tech::ADVANCED_FLIGHT);
    game.spawn_unit(HUMAN, UnitKind::TacticalNuke, near.0, near.1);
    assert_eq!(UnitKind::TacticalNuke.stats().attack, 0);
    assert!(
        UnitKind::TacticalNuke
            .has_ai_strategy(crate::sim::unit_catalog::UnitAiStrategy::TacticalNuke)
    );
    assert_eq!(game.advisor_guard_city_assessment(&city).danger, 0);
    game.cities[0].buildings.push(Building::SAM_BATTERY);
    assert!(UnitKind::Fighter.is_aircraft());
    assert!(UnitKind::TacticalNuke.is_missile());
    assert!(
        UnitKind::Fighter.has_ai_strategy(crate::sim::unit_catalog::UnitAiStrategy::AirDefense)
    );
    assert!(
        UnitKind::TacticalNuke
            .has_ai_strategy(crate::sim::unit_catalog::UnitAiStrategy::TacticalNuke)
    );
}

/// R1: the AI's city-defense estimate is the DefendBonus real combat applies.
/// Expected values come from conquests.biq RULE town/city/metropolis defence
/// 0/50/100 (sizes <=6, <=12, >=13), BLDG Walls `defenceBonus` 50 (towns
/// only, Civilopedia BLDG_Walls), Civil Defense 50 (Civilopedia
/// BLDG_Civil_Defense), The Great Wall `gainOnContinent` Walls, and the
/// native defense modifiers.
/// Each case also checks the estimate against the defense power combat
/// computes for a defender in the city, so the two cannot drift apart again.
#[test]
fn advisor_city_defense_estimate_matches_combat_defense() {
    use crate::sim::Base;
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (20, 20);
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Grassland;
    tile.river = false;
    tile.river_edges = 0;
    tile.base = None;
    game.create_city(1, x, y);

    struct Case {
        size: i32,
        buildings: &'static [Building],
        base: Option<Base>,
        expected: &'static [(UnitKind, i32)],
    }
    let cases = [
        // Town: RULE townDefenceBonus 0.
        Case {
            size: 3,
            buildings: &[],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 0),
                (UnitKind::Frigate, 0),
                (UnitKind::Bomber, 0),
            ],
        },
        // Walls +50 against everything (BLDG Walls defence_bonus 50).
        Case {
            size: 3,
            buildings: &[Building::CITY_WALLS],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 50),
                (UnitKind::Frigate, 50),
                (UnitKind::Bomber, 50),
            ],
        },
        // Of Walls and Civil Defense only one counts in a town.
        Case {
            size: 3,
            buildings: &[Building::CITY_WALLS, Building::CIVIL_DEFENSE],
            base: None,
            expected: &[(UnitKind::Swordsman, 50)],
        },
        // City: RULE cityDefenceBonus 50, its Walls no longer counting.
        Case {
            size: 8,
            buildings: &[Building::CITY_WALLS],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 50),
                (UnitKind::Frigate, 50),
                (UnitKind::Bomber, 50),
            ],
        },
        // Metropolis: RULE metropolisDefenceBonus 100.
        Case {
            size: 13,
            buildings: &[],
            base: None,
            expected: &[(UnitKind::Swordsman, 100), (UnitKind::Bomber, 100)],
        },
        // A Coastal Fortress is no help to the units in the city.
        Case {
            size: 3,
            buildings: &[Building::COASTAL_DEFENSE],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 0),
                (UnitKind::Frigate, 0),
                (UnitKind::Galley, 0),
            ],
        },
        // The Great Wall acts as Walls in its continent's cities, never twice.
        Case {
            size: 3,
            buildings: &[Building::GREAT_WALL],
            base: None,
            expected: &[(UnitKind::Swordsman, 50), (UnitKind::Frigate, 50)],
        },
        Case {
            size: 3,
            buildings: &[Building::GREAT_WALL, Building::CITY_WALLS],
            base: None,
            expected: &[(UnitKind::Swordsman, 50)],
        },
        // SDI stops nuclear weapons only, and a SAM Battery has only its
        // anti-air shot: neither gives a DefendBonus.
        Case {
            size: 3,
            buildings: &[Building::SAM_BATTERY, Building::SDI_DEFENSE],
            base: None,
            expected: &[
                (UnitKind::Bomber, 0),
                (UnitKind::Helicopter, 0),
                (UnitKind::CruiseMissile, 0),
                (UnitKind::Swordsman, 0),
            ],
        },
        // An Airfield defends nobody.
        Case {
            size: 3,
            buildings: &[],
            base: Some(Base::Airfield),
            expected: &[(UnitKind::Swordsman, 0), (UnitKind::Bomber, 0)],
        },
    ];

    let attackers = [
        UnitKind::Swordsman,
        UnitKind::Knight,
        UnitKind::Frigate,
        UnitKind::Galley,
        UnitKind::Bomber,
        UnitKind::Helicopter,
        UnitKind::CruiseMissile,
    ];
    for (index, case) in cases.iter().enumerate() {
        game.tile_mut(x, y).base = case.base;
        let city = game.cities.last_mut().unwrap();
        city.size = case.size;
        city.buildings.clear();
        city.buildings.extend(case.buildings.iter().copied());
        let city = game.cities.last().unwrap().clone();
        for &(attacker, expected) in case.expected {
            assert_eq!(
                game.advisor_city_defend_bonus(&city, attacker),
                expected,
                "case {index}: {attacker:?}"
            );
        }
        let defender = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Musketman, x, y);
        let undefended = game.virtual_defense_power(1, UnitKind::Musketman, x, y);
        for attacker in attackers {
            let estimate = game.advisor_city_defend_bonus(&city, attacker);
            assert_eq!(
                game.defense_power_against(&defender, x, y, attacker),
                undefended + defender.kind.stats().defense * estimate,
                "case {index}: combat and the advisor disagree against {attacker:?}"
            );
        }
    }
}

/// Forecasts use fortified combat strength without a river crossing.
#[test]
fn garrison_rating_uses_the_combat_fortified_defense() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (x, y) = (20, 20);
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Hills;
    tile.river = true;
    tile.base = None;
    game.create_city(1, x, y);
    let city = game.cities[0].clone();
    for kind in [
        UnitKind::Spearman,
        UnitKind::Musketman,
        UnitKind::Cannon,
        UnitKind::Catapult,
    ] {
        let unit = game.make_unit(UnitId::VIRTUAL, 1, kind, x, y);
        let combat = game.virtual_defense_power(1, kind, x, y);
        let fortified_power = game.fortified_defense_power_without_attacker(&unit, x, y);
        assert!(fortified_power >= combat, "{kind:?}");
        let expected = fortified_power * unit.hp;
        assert_eq!(
            game.advisor_garrison_defense_rating(&city, &unit),
            expected,
            "{kind:?}"
        );
    }
    // A fortified Spearman on Hills: 50 and 25 in one sum.
    let spearman = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Spearman, x, y);
    let expected = spearman.kind.stats().defense * 175;
    assert_eq!(
        game.fortified_defense_power_without_attacker(&spearman, x, y),
        expected
    );
}

/// R1: the advisor and the base model keep no private DefendBonus copy. A
/// reintroduced hand-written city or base bonus would fail here.
#[test]
fn defense_estimates_hold_no_private_defend_bonus_copy() {
    let advisor = include_str!("../advisor_threats.rs");
    for needle in [
        "Building::CITY_WALLS",
        "Building::COASTAL_DEFENSE",
        "Building::SAM_BATTERY",
        "Building::GREAT_WALL",
        "CITY_DEFEND_BONUS",
        "LARGE_CITY",
        "FORTIFY_DEFENSE_BONUS",
        "defense_bonus()",
    ] {
        assert!(
            !advisor.contains(needle),
            "advisor_threats.rs mentions {needle}"
        );
    }
    let bases = include_str!("../../../military/bases.rs");
    assert!(!bases.contains("fn defense_bonus("));
    let rules = include_str!("../../../unit/combat_rules.rs");
    assert!(!rules.contains("CITY_DEFEND_BONUS") && !rules.contains("FORTIFY_DEFENSE_BONUS"));
}

#[test]
fn defensive_rush_requires_the_actual_price_and_a_legal_order() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.players[1].government = Government::MONARCHY;
    game.players[1].known.push(Tech::MASONRY);
    let mut proposed = game.cities[0].clone();
    proposed.production = Production::Building(Building::CITY_WALLS);
    let price = game.rush_cost(&proposed).unwrap();
    game.players[1].gold = price - 1;
    assert!(!game.defense_ready_next_turn(&game.cities[0], proposed.production));
    game.players[1].gold = price;
    assert!(game.defense_ready_next_turn(&game.cities[0], proposed.production));
    game.cities[0].foreign_citizens = vec![(HUMAN, 1)];
    game.cities[0].resisters = vec![(HUMAN, 1)];
    assert!(!game.defense_ready_next_turn(&game.cities[0], proposed.production));
}
