//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::UnitId;
use crate::sim::{Government, HUMAN, Pact, Terrain, offset_native_by_map};

#[test]
fn native_defense_effects_and_static_research_match_independent_numeric_cases() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.native_defensive_effects_test(),
        (true, true, true, true)
    );
}

#[test]
fn defense_effect_capital_and_ocean_city_preserve_native_integer_divisions() {
    let mut context = DefenseEffectContext {
        capital: false,
        ocean_city: false,
        coastal: false,
        continent_threat: false,
        ocean_threat: false,
        invasions: false,
    };
    assert_eq!(
        Simulation::native_defense_effect_value(&context, 100, true, false),
        3.0
    );
    context.capital = true;
    assert_eq!(
        Simulation::native_defense_effect_value(&context, 100, false, false),
        11.0
    );
    context.capital = false;
    context.ocean_city = true;
    assert_eq!(
        Simulation::native_defense_effect_value(&context, 100, false, true),
        7.0
    );
    context.ocean_threat = true;
    assert_eq!(
        Simulation::native_defense_effect_value(&context, 100, false, true),
        19.0
    );
}

#[test]
fn static_defender_research_is_gated_by_real_production_need_and_keeps_police_value() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.native_defensive_effects_test(),
        (true, true, true, true)
    );
    game.units.clear();
    assert_eq!(
        game.production_defender_tech_want(&game.cities[0], Tech::BRONZE_WORKING),
        0.0
    );
    game.cities[0].size = 3;
    game.cities[0].specialists[2] = 1;
    let police = game.production_defender_tech_want(&game.cities[0], Tech::BRONZE_WORKING);
    assert!(police > 0.0);
    assert_eq!(
        UnitKind::Spearman.required_tech(),
        Some(Tech::BRONZE_WORKING)
    );
    game.players[1].known.push(Tech::BRONZE_WORKING);
    assert_eq!(
        UnitKind::Spearman.required_tech(),
        Some(Tech::BRONZE_WORKING)
    );
}

/// Mirrors the civ2civ3 ruleset behavior.
#[test]
fn city_defense_fixture_uses_selected_ruleset_treasury_support_allowance() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[1].known = vec![Tech::BRONZE_WORKING];
    game.players[1].government = Government::DESPOTISM;
    game.players[1].rates = [40, 60, 0];
    game.create_city(1, 10, 24);
    game.cities[0].buildings.push(Building::BARRACKS);
    let city = game.cities[0].clone();
    for _ in 0..20 {
        game.spawn_unit(1, UnitKind::Warrior, 10, 24);
        game.units.last_mut().unwrap().home_city = Some(city.id);
    }
    // Warriors have one shield upkeep and ShieldToGold. C2C3 Despotism
    // converts that to one gold and grants two free units per city.
    assert_eq!(game.city_gold_upkeep(&city).paid.len(), 16);
}

#[test]
fn defense_baseline_counts_untrusted_armistice_and_trusted_ceasefire_cities() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(
        game.native_defensive_effects_test(),
        (true, true, true, true)
    );
    game.units.clear();
    let other = offset_native_by_map(10, 24, 4, 0);
    game.create_city(HUMAN, other.0, other.1);
    game.sign_pact(1, HUMAN, Pact::Peace);
    assert_eq!(game.pact(1, HUMAN), Pact::Peace);
    assert!(game.advisor_player_dangerous(1, HUMAN));
    assert_eq!(
        game.defensive_building_effect_want(&game.cities[0], Building::CITY_WALLS),
        41.0
    );
    game.diplomacy_test_friendship();
    // The reusable friendship setup also creates a disliked alternate
    // rival. Isolate this baseline comparison to the treaty partner.
    game.units.retain(|unit| unit.owner != 2);
    game.cities.retain(|city| city.owner != 2);
    assert!(!game.advisor_player_dangerous(1, HUMAN));
    assert_eq!(
        game.defensive_building_effect_want(&game.cities[0], Building::CITY_WALLS),
        1.0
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
fn city_defense_percent_matches_literal_native_feedback_and_urgency() {
    let assessment = |danger, defense, urgency| GuardCityAssessment {
        danger,
        defense,
        urgency,
        grave: 0,
        defense_igwall: defense,
    };
    assert_eq!(
        Simulation::native_city_defense_danger(assessment(10, 400, 3), 1),
        25
    );
    assert_eq!(
        Simulation::native_city_defense_danger(assessment(30, 400, 3), 1),
        203
    );
    assert_eq!(
        Simulation::native_city_defense_danger(assessment(30, 400, 0), 1),
        100
    );
    assert_eq!(
        Simulation::native_city_defense_danger(assessment(30, 0, 11), 0),
        211
    );
    assert_eq!(
        Simulation::native_city_defense_danger(assessment(30, 400, 3), 0),
        0
    );
    assert_eq!(
        Simulation::native_city_defense_danger(assessment(0, 0, 0), 1),
        0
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
    assert!(game.native_city_defense_choice(&game.cities[0]).0.is_none());
    game.cities[0].size = 3;
    game.cities[0].specialists[2] = 1;
    let (choice, martial) = game.native_city_defense_choice(&game.cities[0]);
    assert_eq!(martial, 35.0);
    assert_eq!(choice.unwrap().want, 35.0);
    // Civ III martial law quells one citizen per unit under every
    // government that has it; only the unit cap (BIQ GOVT
    // `militaryPoliceLimit`) differs.
    game.players[1].government = Government::COMMUNISM;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 35.0);
    game.players[1].government = Government::REPUBLIC;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
    // Native unit_list_size counts civilians too for the maximum check:
    // Despotism's limit is 2 and Communism's 4.
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Worker, 10, 24);
    }
    game.players[1].government = Government::DESPOTISM;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
    game.players[1].government = Government::COMMUNISM;
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 35.0);
    for _ in 0..2 {
        game.spawn_unit(1, UnitKind::Worker, 10, 24);
    }
    assert_eq!(game.city_martial_law_want(&game.cities[0]), 0.0);
}

#[test]
fn defense_building_uses_native_provider_order_and_counts_all_tile_units() {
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
    let choice = game.native_city_defense_choice(city).0.unwrap();
    assert_eq!(
        choice.production,
        Production::Building(Building::CITY_WALLS)
    );
    assert!(choice.want > 0.0);
    // Past size 6 Walls add nothing (Civilopedia BLDG_Walls; effect_table
    // `city_walls_0`), so the military advisor no longer offers them
    // against the same Warrior, although the NULL-type provider would.
    game.cities[0].size = 7;
    let city = &game.cities[0];
    assert_eq!(
        game.defense_building_provider(city, None),
        Some(Building::CITY_WALLS)
    );
    assert!(game.defense_building_danger_reduced(city).is_empty());
    assert_ne!(
        game.native_city_defense_choice(city)
            .0
            .map(|choice| choice.production),
        Some(Production::Building(Building::CITY_WALLS))
    );
}

#[test]
fn defensive_building_want_follows_the_effect_rows_that_apply_to_the_city() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].buildings.clear();
    game.cities[0].size = 3;
    // A hostile city on the continent: daieffects.c's continent threat.
    game.create_city(HUMAN, 22, 40);
    game.sign_pact(1, HUMAN, Pact::War);
    let value = |game: &Simulation, building| {
        game.defensive_building_effect_want(&game.cities[0], building)
    };
    let context = game.defense_effect_context(&game.cities[0]);
    assert!(context.continent_threat);
    // conquests.biq BLDG "Walls" defence_bonus 50, against land units only.
    let walls = Simulation::native_defense_effect_value(&context, 50, true, false);
    assert_eq!(walls, 41.0);
    assert_eq!(value(&game, Building::CITY_WALLS), f64::from(walls));
    // A Town becoming a City loses the Walls bonus (Civilopedia BLDG_Walls).
    game.cities[0].size = 7;
    assert_eq!(value(&game, Building::CITY_WALLS), 0.0);
    // The Great Wall already acts as Walls in every town on its continent
    // (`great_wall`, which Walls switch off), so Walls add nothing there.
    game.cities[0].size = 3;
    game.create_city(1, 10, 30);
    game.cities[2].buildings.push(Building::GREAT_WALL);
    assert_eq!(value(&game, Building::CITY_WALLS), 0.0);
    game.cities[2].buildings.clear();
    assert_eq!(value(&game, Building::CITY_WALLS), f64::from(walls));

    // An inland city can never use Coastal Defense.
    assert_eq!(value(&game, Building::COASTAL_DEFENSE), 0.0);
    let coast = offset_native_by_map(10, 24, 1, 0);
    game.tile_mut(coast.0, coast.1).terrain = Terrain::Sea;
    let context = game.defense_effect_context(&game.cities[0]);
    // Two +50 rows, Sea and Trireme (conquests.biq BLDG "Coastal Fortress"
    // naval_defence_bonus 50): ships only, never the +100 of civ2civ3.
    let coastal = Simulation::native_defense_effect_value(&context, 50, false, true);
    assert_eq!(
        value(&game, Building::COASTAL_DEFENSE),
        f64::from(2.0 * coastal)
    );
    // The SAM Battery has no DefendBonus row; its anti-air shot (fires at
    // half of all fixed-wing runs) is valued as one +100 Air row, a class
    // that moves over land and sea alike. Helicopters are not fired upon.
    assert_eq!(Simulation::sam_battery_defend_equivalent(), 100);
    let sam = Simulation::native_defense_effect_value(&context, 100, true, true);
    assert!(sam > 0.0);
    assert_eq!(value(&game, Building::SAM_BATTERY), f64::from(sam));
}

/// Civil Defense: one +50 DefendBonus row (`civil_defense`; conquests.biq
/// BLDG "Civil Defense" defence_bonus 50; Civilopedia BLDG_Civil_Defense,
/// "any size settlement") with no unit-class or size requirement, so
/// daieffects.c counts it for land- and sea-capable attackers in a city of
/// any size, where Walls are worth nothing past size 6.
#[test]
fn civil_defense_want_follows_its_untyped_row_at_every_city_size() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].buildings.clear();
    game.create_city(HUMAN, 22, 40);
    game.sign_pact(1, HUMAN, Pact::War);
    let value = |game: &Simulation, building| {
        game.defensive_building_effect_want(&game.cities[0], building)
    };
    let rows: Vec<_> = crate::rules::engine_rules::RulesetData::campaign_default()
        .effects
        .of_kind(crate::sim::EffectKind::DefendBonus)
        .filter(|effect| effect.rule_name == "civil_defense")
        .map(|effect| (effect.value, effect.requirements.len()))
        .collect();
    assert_eq!(rows, [(50, 1)], "one +50 row naming only the building");
    for size in [3, 7, 13] {
        game.cities[0].size = size;
        let context = game.defense_effect_context(&game.cities[0]);
        assert!(context.continent_threat);
        let civil = Simulation::native_defense_effect_value(&context, 50, true, true);
        assert!(civil > 0.0);
        assert_eq!(value(&game, Building::CIVIL_DEFENSE), f64::from(civil));
        let walls = value(&game, Building::CITY_WALLS);
        if size >= 7 {
            assert_eq!(walls, 0.0);
        } else {
            // Same amount, but Walls reach only land attackers.
            assert_eq!(
                walls,
                f64::from(Simulation::native_defense_effect_value(
                    &context, 50, true, false
                ))
            );
        }
    }
    // A coastal city facing an ocean threat also counts the sea reach.
    let coast = offset_native_by_map(10, 24, 1, 0);
    game.tile_mut(coast.0, coast.1).terrain = Terrain::Sea;
    let context = game.defense_effect_context(&game.cities[0]);
    assert_eq!(
        value(&game, Building::CIVIL_DEFENSE),
        f64::from(Simulation::native_defense_effect_value(
            &context, 50, true, true
        ))
    );
}

/// dai_find_source_building keeps the greatest-value Defend_Bonus source,
/// a tie staying with the earlier row (`city_walls_0`, `civil_defense`,
/// `coastal_defense`). Civil Defense's row names no class, so it answers
/// any attacker Walls or Coastal Defense do not already answer first, and
/// the SAM Battery's shot (+100) outranks it against fixed-wing aircraft.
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
    // A town: Walls come first against land, Civil Defense against ships
    // (no coast, so no Coastal Defense), helicopters and missiles; the SAM
    // against bombers.
    assert_eq!(
        provider(&game, UnitKind::Warrior),
        Some(Building::CITY_WALLS)
    );
    assert_eq!(
        provider(&game, UnitKind::Ironclad),
        Some(Building::CIVIL_DEFENSE)
    );
    assert_eq!(
        provider(&game, UnitKind::Helicopter),
        Some(Building::CIVIL_DEFENSE)
    );
    assert_eq!(
        provider(&game, UnitKind::Bomber),
        Some(Building::SAM_BATTERY)
    );
    // Past size 6 Walls add nothing; Civil Defense still adds +50.
    game.cities[0].size = 7;
    assert_eq!(
        provider(&game, UnitKind::Warrior),
        Some(Building::CIVIL_DEFENSE)
    );
    let (x, y) = (game.cities[0].x, game.cities[0].y);
    assert_eq!(
        game.defend_bonus_against(1, UnitKind::Warrior, x, y, Some(Building::CIVIL_DEFENSE))
            - game.defend_bonus_against(1, UnitKind::Warrior, x, y, None),
        50
    );
    // A coastal city: Coastal Defense ties Civil Defense at +50 against
    // ships, and the earlier row wins the tie.
    let coast = offset_native_by_map(10, 24, 1, 0);
    game.tile_mut(coast.0, coast.1).terrain = Terrain::Sea;
    assert_eq!(
        game.building_blocker(&game.cities[0], Building::COASTAL_DEFENSE),
        None
    );
    assert_eq!(
        provider(&game, UnitKind::Ironclad),
        Some(Building::CIVIL_DEFENSE)
    );
    // Once built, Civil Defense leaves ships to Coastal Defense.
    game.cities[0].buildings.push(Building::CIVIL_DEFENSE);
    assert_eq!(
        provider(&game, UnitKind::Ironclad),
        Some(Building::COASTAL_DEFENSE)
    );
    assert_eq!(provider(&game, UnitKind::Warrior), None);
    // Without Barracks (Civilopedia BLDG_Civil_Defense) it is not offered.
    game.cities[0].buildings.clear();
    assert_eq!(provider(&game, UnitKind::Warrior), None);
}

#[test]
fn danger_path_offers_civil_defense_in_a_city_past_wall_size() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.cities[0].size = 7;
    game.cities[0].specialists = [0; 3];
    // Electronics alone: with every advance the city could field defenders
    // a Warrior cannot hurt, and assess_danger would see no vulnerability.
    game.players[1]
        .known
        .extend([Tech::MASONRY, Tech::ELECTRONICS]);
    game.cities[0].buildings = vec![Building::BARRACKS];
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
    let choice = game.native_city_defense_choice(&city).0.unwrap();
    assert_eq!(
        choice.production,
        Production::Building(Building::CIVIL_DEFENSE)
    );
    assert!(choice.want > 0.0);
    // In a town the same Warrior's danger goes to the earlier Walls row.
    game.cities[0].size = 3;
    let city = game.cities[0].clone();
    let reduced = game.defense_building_danger_reduced(&city);
    assert_eq!(reduced.len(), 1, "{reduced:?}");
    assert_eq!(reduced[0].0, Building::CITY_WALLS);
}

#[test]
fn defense_building_provider_reads_the_effect_table_for_the_attacker() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 24);
    game.players[1].known.push(Tech::MASONRY);
    game.cities[0].size = 3;
    let city = game.cities[0].clone();
    assert_eq!(
        game.defense_building_provider(&city, Some(UnitKind::Warrior)),
        Some(Building::CITY_WALLS)
    );
    // An inland city cannot build Coastal Defense, and Walls do nothing
    // against ships, so nothing answers a naval attacker.
    assert_eq!(
        game.defense_building_provider(&city, Some(UnitKind::Ironclad)),
        None
    );
    // effect_table `city_walls_0`: Walls give no DefendBonus past size 6,
    // where the city-size bonus takes over.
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
    // effect_table `civil_defense` has no unit requirement, so Freeciv's
    // city_got_defense_effect(pcity, NULL) counts it although the private
    // base list this replaced (Fortress or Airbase) did not.
    game.cities[0].buildings.push(Building::CIVIL_DEFENSE);
    assert!(game.advisor_city_has_defense_effect(&game.cities[0]));
}

#[test]
fn big_land_city_defense_does_not_receive_terrain_defense() {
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
            plain,
            "BigLand omits the terrain defense modifier even when the advisor does not select it as a defender"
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
/// BLDG_Civil_Defense), Coastal Fortress `navalDefenceBonus` 50, The Great
/// Wall `gainOnContinent` Walls, and the effect table's base/SAM/SDI rows.
/// Each case also checks the estimate against the defense power combat
/// computes for a defender in the city, so the two cannot drift apart again.
#[test]
fn advisor_city_defense_estimate_matches_combat_defense() {
    use crate::sim::{Base, apply_percent_bonus};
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
        // Walls +50 against land units in a town only.
        Case {
            size: 3,
            buildings: &[Building::CITY_WALLS],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 50),
                (UnitKind::Frigate, 0),
                (UnitKind::Bomber, 0),
            ],
        },
        // Walls and Civil Defense add up in a town.
        Case {
            size: 3,
            buildings: &[Building::CITY_WALLS, Building::CIVIL_DEFENSE],
            base: None,
            expected: &[(UnitKind::Swordsman, 100)],
        },
        // City: RULE cityDefenceBonus 50; Walls no longer count.
        Case {
            size: 8,
            buildings: &[Building::CITY_WALLS],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 50),
                (UnitKind::Frigate, 50),
                (UnitKind::Bomber, 0),
            ],
        },
        // Metropolis: RULE metropolisDefenceBonus 100.
        Case {
            size: 13,
            buildings: &[],
            base: None,
            expected: &[(UnitKind::Swordsman, 100), (UnitKind::Bomber, 0)],
        },
        // Coastal Fortress +50 against ships only.
        Case {
            size: 3,
            buildings: &[Building::COASTAL_DEFENSE],
            base: None,
            expected: &[
                (UnitKind::Swordsman, 0),
                (UnitKind::Frigate, 50),
                (UnitKind::Galley, 50),
            ],
        },
        // The Great Wall acts as Walls in its continent's towns, never twice.
        Case {
            size: 3,
            buildings: &[Building::GREAT_WALL],
            base: None,
            expected: &[(UnitKind::Swordsman, 50), (UnitKind::Frigate, 0)],
        },
        Case {
            size: 3,
            buildings: &[Building::GREAT_WALL, Building::CITY_WALLS],
            base: None,
            expected: &[(UnitKind::Swordsman, 50)],
        },
        // SDI against missiles. The SAM Battery gives no DefendBonus (AGENTS.md
        // aircraft exception, Civ III); only its anti-air shot remains.
        Case {
            size: 3,
            buildings: &[Building::SAM_BATTERY, Building::SDI_DEFENSE],
            base: None,
            expected: &[
                (UnitKind::Bomber, 0),
                (UnitKind::Helicopter, 0),
                (UnitKind::CruiseMissile, 100),
                (UnitKind::Swordsman, 0),
            ],
        },
        // Effect table airbase_defense (all) and airstrip_defense (Aerial).
        Case {
            size: 3,
            buildings: &[],
            base: Some(Base::Airbase),
            expected: &[(UnitKind::Swordsman, 50), (UnitKind::Bomber, 100)],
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
                apply_percent_bonus(undefended, estimate),
                "case {index}: combat and the advisor disagree against {attacker:?}"
            );
        }
    }
}

/// R1: the garrison rating is Freeciv's `get_fortified_defense_power(NULL,
/// unit)`, the combat defense with no attacker, fortified. Terrain (TERR
/// Hills 50), river (RULE riverDefensiveBonus 25) and fortification (RULE
/// fortificationsDefenceBonus 25) come from combat's own ruleset reads.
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
        let stats = kind.stats();
        let mut expected = fortified_power * unit.hp;
        if kind.has_flag(UnitFlag::BadCityDefender) {
            expected = expected * stats.firepower.min(1) / 2;
        } else {
            expected *= stats.firepower;
        }
        assert_eq!(
            game.advisor_garrison_defense_rating(&city, &unit),
            expected / crate::sim::combat_rules::AI_POWER_DIVIDER,
            "{kind:?}"
        );
    }
    // A fortified Spearman on Hills with a river: +50% Hills, then +25%
    // river, then +25% fortified, each an integer stage as in combat.
    let spearman = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Spearman, x, y);
    let base = spearman.veteran_defense_power();
    let expected = base * 150 / 100;
    let expected = expected + expected * 25 / 100;
    let expected = expected * 125 / 100;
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
