//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::{Command, HUMAN, Pact, Terrain, UnitKind};

#[test]
fn rulers_are_addressed_by_their_governments_titles_in_their_gender() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].government = Government::MONARCHY;
    game.players[HUMAN].civilization_id = Some("rome".into());
    assert_eq!(
        game.ruler_titles(HUMAN),
        ["Sire", "Your Grace", "Excellency", "Lord"]
    );
    // Cleopatra (conquests.biq RACE leaderGender 1).
    game.players[HUMAN].civilization_id = Some("egypt".into());
    assert_eq!(
        game.ruler_titles(HUMAN),
        ["Madame", "Your Grace", "Excellency", "Lady"]
    );
}

#[test]
fn default_government_uses_selected_ruleset_unit_upkeep() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    // nations.ruleset31; nation.c:init_government_of_nation; includes
    // nonplayable Barbarian/Pirate nations without an explicit override.
    assert!(
        game.players
            .iter()
            .all(|player| player.government == Government::DESPOTISM)
    );
    game.units.clear();
    game.cities.clear();
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(1, 12, 24);
    for _ in 0..3 {
        let id = game.spawn_unit(1, UnitKind::Warrior, 12, 24);
        let home = game.cities[0].id;
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.home_city = Some(home);
        unit.home_order = id.get();
    }
    let support = game.city_unit_upkeep(&game.cities[0]);
    assert_eq!(support.shields, 0);
    assert_eq!(support.food, 0);
    assert_eq!(support.gold, 0); // Native Despotism supports four units per town.
}

/// Barbarian camps have no capital, so Civ III takes nothing from them.
#[test]
fn barbarian_cities_lose_nothing_to_corruption() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(BARBARIANS, 12, 24);
    assert!(!game.cities[0].has_building(Building::PALACE));
    assert_eq!(
        game.city_output_after_waste(&game.cities[0], 100, 100, Government::DESPOTISM),
        (100, 100)
    );
}

#[test]
fn selected_ruleset_governments_have_no_fundamentalism_tithe_effect() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.players[1].government = Government::DEMOCRACY;
    game.players[1].known = vec![Tech::MYSTICISM];
    game.players[1].rates = [0, 100, 0];
    game.flatten_terrain(Terrain::Grassland);
    game.create_city(1, 12, 24);
    let baseline = game.cities[0].clone();
    let mut temple = baseline.clone();
    temple.buildings.push(Building::TEMPLE);
    assert_eq!(
        game.city_forecast(&temple).gross_gold - game.city_forecast(&baseline).gross_gold,
        0
    );
}

#[test]
fn cached_government_scores_follow_reference_cadence_but_unlocks_apply_immediately() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_government_cache_test();
}

#[test]
fn settlement_reads_last_assessment_until_government_advisor_refreshes() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let owner = 1;
    game.turn = 12;
    let mut scores = vec![0.0; Government::count()];
    scores[Government::DEMOCRACY.index()] = 1.0;
    game.ai.memory.government_cache.insert(
        owner,
        GovernmentAdvisorCache {
            evaluated_turn: 7,
            next_evaluation: 12,
            scores,
        },
    );

    game.trace.enable_profiling();
    game.trace
        .begin_turn_profile(game.turn, game.cities.len(), game.units.len());
    assert_eq!(game.ai_goal_government(owner), Government::DEMOCRACY);
    game.trace.finish_turn_profile();
    let profiles = game.trace.drain_profiles();
    assert!(
        !profiles[0]
            .operations
            .contains_key("government.goal_preview_evaluations")
    );
    assert_eq!(game.ai.memory.government_cache[&owner].evaluated_turn, 7);
    game.refresh_government_advisor(owner);
    assert_eq!(game.ai.memory.government_cache[&owner].evaluated_turn, 12);
}

#[test]
fn government_cache_interval_uses_city_count_with_five_and_twenty_turn_bounds() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.turn = 0;
    game.flatten_terrain(Terrain::Grassland);
    for index in 0..21 {
        game.create_city(1, 2 + (index % 6) * 5, 4 + (index / 6) * 12);
    }
    game.refresh_government_advisor(1);
    assert_eq!(game.ai.memory.government_cache[&1].next_evaluation, 20);
    game.cities.truncate(6);
    game.turn = 19;
    game.refresh_government_advisor(1);
    assert_eq!(game.ai.memory.government_cache[&1].next_evaluation, 20);
    game.turn = 20;
    game.refresh_government_advisor(1);
    assert_eq!(game.ai.memory.government_cache[&1].next_evaluation, 26);
    game.cities.truncate(5);
    game.turn = 26;
    game.refresh_government_advisor(1);
    assert_eq!(game.ai.memory.government_cache[&1].next_evaluation, 31);
}

/// Mirrors the civ2civ3 ruleset behavior.
#[test]
fn government_player_bonus_uses_ruleset_fanatics_and_partisans_effects() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known.clear();
    assert_eq!(game.government_player_bonus(1, Government::COMMUNISM), 0);
    assert_eq!(game.government_player_bonus(1, Government::DEMOCRACY), 0);
    game.players[1]
        .known
        .extend([Tech::COMMUNISM, Tech::GUNPOWDER]);
    game.players[HUMAN].known.push(Tech::NATIONALISM);
    assert_eq!(game.government_player_bonus(1, Government::COMMUNISM), 3);
    assert_eq!(game.government_player_bonus(1, Government::DEMOCRACY), 3);
    assert_eq!(
        game.government_player_bonus(BARBARIANS, Government::COMMUNISM),
        0
    );
}

#[test]
fn government_source_effects_include_negative_requirements_and_veteran_class_counts() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.players[1].government = Government::COMMUNISM;
    let city = game.cities[0].clone();
    let base = game.advisor_city_output_exact(&city, None);
    // Source: Veteran_Build(3) minus excluded free-military effects(3+4).
    assert_eq!(game.government_advisor_city_value(&city) - base, -4.0);
    game.spawn_unit(1, UnitKind::Warrior, 10, 24);
    assert_eq!(
        game.government_advisor_city_value(&city) - game.advisor_city_output_exact(&city, None),
        -3.0
    );
}

#[test]
fn revolution_respects_unlocks_anarchy_and_rate_caps() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].government = Government::DESPOTISM;
    assert!(!game.apply(Command::Government(Government::MONARCHY)));
    game.players[HUMAN].known.push(Tech::MONARCHY);
    assert!(game.apply(Command::Government(Government::MONARCHY)));
    let finish = game.players[HUMAN].revolution_turn.unwrap();
    assert!((2..=9).contains(&(finish - game.turn)));
    assert_eq!(
        game.players[HUMAN].government,
        Government::during_revolution()
    );
    assert!(!game.apply(Command::SetRates([30, 70, 0])));
    game.turn = finish;
    game.finish_revolutions();
    assert_eq!(game.players[HUMAN].government, Government::MONARCHY);
    assert!(!game.apply(Command::Government(Government::MONARCHY)));
}

#[test]
fn an_ai_government_change_is_committed_when_the_anarchy_ends() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[1].known.push(Tech::MONARCHY);
    game.players[1].rates = [20, 80, 0];

    assert!(game.change_government(1, Government::MONARCHY));
    assert_eq!(game.players[1].government, Government::during_revolution());
    assert_eq!(
        game.players[1].revolution_target,
        Some(Government::MONARCHY)
    );
    let finish = game.players[1].revolution_turn.unwrap();
    assert!(finish > game.turn);

    game.turn = finish;
    game.finish_revolutions();
    assert_eq!(game.players[1].government, Government::MONARCHY);
    // Default Freeciv AI has no H_RATES handicap, and no government caps a
    // rate, so its rates carry over unchanged.
    assert_eq!(game.players[1].rates, [20, 80, 0]);
}

#[test]
fn a_new_government_keeps_the_rates_because_none_caps_them() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].government = Government::during_revolution();
    game.players[HUMAN].revolution_target = Some(Government::DESPOTISM);
    game.players[HUMAN].revolution_turn = Some(game.turn);
    game.players[HUMAN].rates = [20, 80, 0];

    game.finish_revolutions();

    assert_eq!(game.players[HUMAN].government, Government::DESPOTISM);
    assert_eq!(game.players[HUMAN].rates, [20, 80, 0]);
}

/// The rate cap follows control (Freeciv `is_human`), the announcement
/// follows the viewer: an AI-controlled viewer seat still hears of it.
#[test]
fn an_ai_controlled_viewer_still_hears_of_its_new_government() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.enable_all_civilizations_as_ai();
    game.players[HUMAN].government = Government::during_revolution();
    game.players[HUMAN].revolution_target = Some(Government::DESPOTISM);
    game.players[HUMAN].revolution_turn = Some(game.turn);
    game.players[HUMAN].rates = [20, 80, 0];

    game.finish_revolutions();

    assert_eq!(game.players[HUMAN].government, Government::DESPOTISM);
    assert_eq!(game.players[HUMAN].rates, [20, 80, 0]);
    assert!(
        game.events()
            .iter()
            .any(|event| event == "Despotism is now your government.")
    );
}

#[test]
fn a_rate_cap_would_preserve_luxury_then_maximize_science() {
    // No ruleset government caps a rate now, but the adjustment still serves
    // a ruleset that sets one.
    assert_eq!(
        super::rates_after_government_change([20, 80, 0], 60),
        [60, 40, 0]
    );
    assert_eq!(
        super::rates_after_government_change([0, 80, 20], 60),
        [60, 20, 20]
    );
    assert_eq!(
        super::rates_after_government_change([30, 60, 10], 60),
        [30, 60, 10]
    );
}

#[test]
fn eliminated_players_do_not_finish_or_count_government_revolutions() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.retain(|city| city.owner != 1);
    game.units.retain(|unit| unit.owner != 1);
    game.players[1].government = Government::during_revolution();
    game.players[1].revolution_target = Some(Government::MONARCHY);
    game.players[1].revolution_turn = Some(game.turn);
    let adoptions = game.government_adoptions[Government::MONARCHY.index()];

    game.finish_revolutions();

    assert_eq!(game.players[1].government, Government::during_revolution());
    assert_eq!(
        game.players[1].revolution_target,
        Some(Government::MONARCHY)
    );
    assert_eq!(
        game.government_adoptions[Government::MONARCHY.index()],
        adoptions
    );
}

#[test]
fn religious_civilization_has_flat_two_turn_anarchy() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[HUMAN].civilization_id = Some("india".to_owned());
    game.players[HUMAN].known.push(Tech::MONARCHY);
    for i in 0..12 {
        game.create_city(HUMAN, 4 + i * 2, 10);
    }

    assert!(game.apply(Command::Revolution));
    let finish = game.players[HUMAN].revolution_turn.unwrap();
    assert_eq!(finish - game.turn, 2);
}

#[test]
fn anarchy_scales_by_optimal_cities_and_caps_each_roll() {
    // Standard, Regent, no bonuses: optimal = 20 * 90 / 100 = 18.
    for (cities, base) in [(4, 2), (5, 2), (6, 3), (12, 4), (18, 5), (40, 5)] {
        let duration = AnarchyDuration::rolled(cities, 18, None);
        assert_eq!(duration.turns(0), base);
        assert_eq!(duration.turns(4), base + 4);
        assert_eq!(duration.mean(), base + 2);
    }
    assert_eq!(AnarchyDuration::rolled(0, 18, Some(3)).mean(), 3);
    assert_eq!(AnarchyDuration::rolled(12, 18, Some(1)).mean(), 0);
}

#[test]
fn anarchy_uses_two_draws_and_forecasting_consumes_neither() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[HUMAN].civilization_id = Some("rome".into());
    let mut reference = game.clone();
    for _ in 0..20 {
        assert_eq!(game.expected_anarchy_turns(HUMAN), 4);
        let expected = 2 + reference.rand_below(3) + reference.rand_below(3);
        assert_eq!(game.anarchy_length(HUMAN), expected);
    }
}

#[test]
fn sid_computer_adopts_immediately_unless_religious() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 20);
    game.game_rules.difficulty = crate::rules::game_rules::Difficulty::Sid;
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[1].civilization_id = Some("rome".into());
    game.players[1].known.push(Tech::MONARCHY);
    assert_eq!(game.expected_anarchy_turns(1), 0);
    assert!(game.change_government(1, Government::MONARCHY));
    assert_eq!(game.players[1].government, Government::MONARCHY);
    game.players[1].civilization_id = Some("india".into());
    assert_eq!(game.expected_anarchy_turns(1), 2);
}

#[test]
fn ai_civilization_goes_through_religious_and_non_religious_anarchy() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(1, 10, 20);
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[1].civilization_id = Some("india".to_owned());
    game.players[1].government = Government::DESPOTISM;
    game.players[1].known.push(Tech::MONARCHY);

    game.choose_ai_government(1);
    assert_eq!(game.players[1].government, Government::during_revolution());
    assert_eq!(game.players[1].revolution_turn.unwrap() - game.turn, 2);

    game.create_city(2, 20, 20);
    game.players[2].control = crate::sim::ControlMode::Ai;
    game.players[2].civilization_id = Some("rome".to_owned());
    game.players[2].government = Government::DESPOTISM;
    game.players[2].known.push(Tech::MONARCHY);

    game.choose_ai_government(2);
    assert_eq!(game.players[2].government, Government::during_revolution());
    let ai2_turns = game.players[2].revolution_turn.unwrap() - game.turn;
    assert!((2..=9).contains(&ai2_turns));
}

#[test]
fn revolution_recomputes_trade_output_without_changing_saved_rates() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].rates = [60, 40, 0];
    game.players[HUMAN].known.push(Tech::MONARCHY);
    assert!(game.change_government(HUMAN, Government::MONARCHY));
    assert_eq!(
        game.players[HUMAN].government,
        Government::during_revolution()
    );
    let city = game.cities[0].clone();

    let actual = game.city_trade(&city, 10);
    let expected = game.split_city_trade(&city, 10, [0, 0, 100]);

    assert_eq!(actual, expected);
    assert_eq!(game.players[HUMAN].rates, [60, 40, 0]);
    assert_eq!(actual[0], 0, "Anarchy produces no science from trade");
    assert_eq!(actual[1], 0, "Anarchy produces no gold from trade");
    assert_eq!(
        actual[2], 5,
        "C2C3's -50% Anarchy luxury output bonus applies after trade allocation"
    );
}

#[test]
fn republic_revolution_threshold_triggers_on_the_third_disorder_turn() {
    let (mut game, city_id) = republic_disorder_scenario();
    for consecutive_turn in 1..=2 {
        game.update_city_disorder_revolution(city_id);
        assert_eq!(game.cities[0].anarchy, consecutive_turn);
        assert_eq!(game.players[HUMAN].government, Government::REPUBLIC);
        assert_eq!(game.players[HUMAN].revolution_turn, None);
    }

    game.update_city_disorder_revolution(city_id);

    assert_eq!(game.cities[0].anarchy, 3);
    assert_eq!(
        game.players[HUMAN].government,
        Government::during_revolution()
    );
    assert_eq!(game.players[HUMAN].revolution_target, None);
    assert!(game.players[HUMAN].revolution_turn.unwrap() > game.turn);
}

#[test]
fn republic_content_turn_resets_disorder_revolution_counter() {
    let (mut game, city_id) = republic_disorder_scenario();
    for _ in 0..2 {
        game.update_city_disorder_revolution(city_id);
    }
    assert_eq!(game.cities[0].anarchy, 2);

    // Three Elvis specialists (1 luxury each) provide enough luxury to make
    // one of the two remaining working citizens happy, producing a non-disorder
    // city turn.
    game.cities[0].specialists = [0, 0, 3];
    assert!(!game.city_forecast(&game.cities[0]).disorder);
    game.update_city_disorder_revolution(city_id);

    assert_eq!(game.cities[0].anarchy, 0);
    assert_eq!(game.players[HUMAN].government, Government::REPUBLIC);
    assert_eq!(game.players[HUMAN].revolution_turn, None);
}

fn republic_disorder_scenario() -> (Simulation, CityId) {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.create_city(HUMAN, 12, 24);
    game.cities[0].size = 5;
    game.cities[0].specialists = [0; 3];
    game.players[HUMAN].government = Government::REPUBLIC;
    game.players[HUMAN].known.push(Tech::THE_REPUBLIC);
    game.players[HUMAN].rates = [0, 100, 0];
    assert!(game.city_forecast(&game.cities[0]).disorder);
    let city_id = game.cities[0].id;
    (game, city_id)
}

#[test]
fn mobilization_requires_nationalism_and_peace_treaty_returns_to_normalcy() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    assert!(!game.apply(crate::sim::Command::Mobilize));
    assert!(!game.players[HUMAN].mobilized);

    game.players[HUMAN].known.push(Tech::NATIONALISM);
    assert!(game.apply(crate::sim::Command::Mobilize));
    assert!(game.players[HUMAN].mobilized);
    assert!(!game.apply(crate::sim::Command::Mobilize));

    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert!(!game.players[HUMAN].mobilized);
}

#[test]
fn retained_government_base_values_match_the_effects_used_by_gameplay() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let kinds = [
        EffectKind::MaxRates,
        EffectKind::EmpireSizeBase,
        EffectKind::CivilWarChance,
    ];
    for government in Government::targets()
        .iter()
        .copied()
        .chain([Government::ANARCHY])
    {
        game.players[HUMAN].government = government;
        let context = SimulationRequirementContext::for_player_at(&game, HUMAN, None);
        assert_eq!(
            kinds.map(|kind| context.effect(kind)),
            [
                government.max_rate(),
                government.empire_size(),
                government.civil_war_chance()
            ]
            .map(i64::from),
            "{government:?}"
        );
    }
    assert_eq!(Government::FASCISM.max_rate(), 100);
    assert_eq!(Government::FASCISM.empire_size(), 20);
    assert_eq!(Government::FASCISM.civil_war_chance(), 60);
    assert_eq!(Government::FEUDALISM.max_rate(), 100);
    assert_eq!(Government::FEUDALISM.empire_size(), 14);
    assert_eq!(Government::FEUDALISM.civil_war_chance(), 20);
    // Civ III has no government rate caps: every government may fund a rate in full.
    for government in Government::targets()
        .iter()
        .copied()
        .chain([Government::ANARCHY])
    {
        assert_eq!(government.max_rate(), 100, "{government:?}");
    }
    assert_eq!(Government::COMMUNISM.max_rate(), 100);
    assert_eq!(Government::REPUBLIC.max_rate(), 100);
    assert_eq!(Government::DEMOCRACY.max_rate(), 100);
}

#[test]
fn conquests_govt_tile_modifiers_and_martial_law_limits_apply() {
    use crate::sim::{Terrain, UnitKind};

    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    let (cx, cy) = (10, 20);
    game.tile_mut(cx, cy).terrain = Terrain::Grassland;
    game.create_city(HUMAN, cx, cy);
    let (tx, ty) = (11, 20);
    game.tile_mut(tx, ty).terrain = Terrain::Grassland;
    game.tile_mut(tx, ty).resource = None;
    game.tile_mut(tx, ty).river = false;
    game.tile_mut(tx, ty).irrigation = true;
    game.tile_mut(tx, ty).road = true;
    // Irrigated grassland produces 3 food (base 2 + irrigation 1) and 1 trade (road 1).
    let city = game.cities[0].clone();

    let grass_tile = game.tile(tx, ty).clone();
    let ocean_tile = {
        let (ox, oy) = (12, 20);
        game.tile_mut(ox, oy).terrain = Terrain::Ocean;
        game.tile(ox, oy).clone()
    };
    let tile_yield =
        |sim: &Simulation, xy: (i32, i32), tile: &crate::sim::Tile, gov: Government| {
            sim.ruleset_city_tile_yields(&city, xy, tile, false, false, None, gov)
        };

    // Despotism & Anarchy: -1 penalty on 3+ yields even if Pyramids or Steam Power exist.
    game.players[HUMAN].government = Government::DESPOTISM;
    assert_eq!(
        tile_yield(&game, (tx, ty), &grass_tile, Government::DESPOTISM),
        (2, 0, 1)
    );
    game.players[HUMAN].known.push(Tech::STEAM_POWER);
    assert_eq!(
        tile_yield(&game, (tx, ty), &grass_tile, Government::DESPOTISM),
        (2, 0, 1)
    );
    assert_eq!(
        tile_yield(&game, (tx, ty), &grass_tile, Government::ANARCHY),
        (2, 0, 1)
    );

    // Republic & Democracy: +1 commerce on tiles already producing >= 1 commerce (land & ocean).
    for gov in [Government::REPUBLIC, Government::DEMOCRACY] {
        game.players[HUMAN].government = gov;
        assert_eq!(tile_yield(&game, (tx, ty), &grass_tile, gov), (3, 0, 2));
        let (_, _, base_ocean_trade) =
            tile_yield(&game, (12, 20), &ocean_tile, Government::MONARCHY);
        let (_, _, gov_ocean_trade) = tile_yield(&game, (12, 20), &ocean_tile, gov);
        if base_ocean_trade >= 1 {
            assert_eq!(gov_ocean_trade, base_ocean_trade + 1);
        }
    }

    // Martial Law limits are conquests.biq GOVT `militaryPoliceLimit`: Despotism 2, Monarchy 3,
    // Communism 4, Feudalism 3, Fascism 4, Republic/Democracy/Anarchy 0.
    for _ in 0..5 {
        game.spawn_unit(HUMAN, UnitKind::Warrior, cx, cy);
    }
    let martial_law_limit = |gov: Government| {
        let context = SimulationRequirementContext::for_city_at(&game, &city, Some((cx, cy)))
            .with_government(gov);
        context.effect(EffectKind::MartialLawMax)
    };
    assert_eq!(martial_law_limit(Government::ANARCHY), 0);
    assert_eq!(martial_law_limit(Government::DESPOTISM), 2);
    assert_eq!(martial_law_limit(Government::MONARCHY), 3);
    assert_eq!(martial_law_limit(Government::COMMUNISM), 4);
    assert_eq!(martial_law_limit(Government::FEUDALISM), 3);
    assert_eq!(martial_law_limit(Government::FASCISM), 4);
    assert_eq!(martial_law_limit(Government::REPUBLIC), 0);
    assert_eq!(martial_law_limit(Government::DEMOCRACY), 0);
}

#[test]
fn set_rates_accepts_any_valid_split_up_to_the_full_hundred_percent() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].government = Government::DESPOTISM;
    assert_eq!(Government::DESPOTISM.max_rate(), 100);
    assert!(game.apply(Command::SetRates([30, 60, 10])));
    assert_eq!(game.players[HUMAN].rates, [30, 60, 10]);
    // Civ III lets any government fund a rate in full.
    assert!(game.apply(Command::SetRates([0, 100, 0])));
    assert_eq!(game.players[HUMAN].rates, [0, 100, 0]);
    assert!(game.apply(Command::SetRates([100, 0, 0])));
    assert_eq!(game.players[HUMAN].rates, [100, 0, 0]);
    assert!(game.apply(Command::SetRates([30, 60, 10])));
    // Each of these must leave the rates unchanged.
    for bad in [
        [i32::MAX; 3],
        [i32::MIN; 3],
        [30, 50, 10],
        [35, 55, 10],
        [-10, 60, 50],
        [0, 110, -10],
        [0, 0, 110],
    ] {
        assert!(!game.apply(Command::SetRates(bad)), "{bad:?}");
        assert_eq!(game.players[HUMAN].rates, [30, 60, 10]);
    }
}

#[test]
fn government_handles_roundtrip_with_native_catalog() {
    assert_eq!(Government::all().count(), Government::count());
    for government in Government::all() {
        let rule_name = government.rule_name().unwrap();
        assert_eq!(Government::from_rule_name(rule_name), Some(government));
        assert_eq!(
            Government::from_rule_name(government.name()),
            Some(government)
        );
    }
    assert_eq!(Government::from_rule_name("unknown_gov"), None);
}

#[test]
fn a_revolution_picks_its_government_after_the_anarchy() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].government = Government::DESPOTISM;
    assert!(
        !game.apply(Command::Revolution),
        "nothing else is known yet"
    );
    game.players[HUMAN].known.push(Tech::MONARCHY);
    assert!(game.apply(Command::Revolution));
    assert_eq!(
        game.players[HUMAN].government,
        Government::during_revolution()
    );
    assert_eq!(game.players[HUMAN].revolution_target, None);
    assert!(!game.government_choice_due(HUMAN));
    assert!(!game.apply(Command::Revolution));

    game.turn = game.players[HUMAN].revolution_turn.unwrap();
    game.finish_revolutions();
    assert!(game.government_choice_due(HUMAN));
    assert_eq!(
        game.players[HUMAN].government,
        Government::during_revolution()
    );

    assert!(game.apply(Command::Government(Government::DESPOTISM)));
    assert_eq!(game.players[HUMAN].government, Government::DESPOTISM);
    assert!(!game.government_choice_due(HUMAN));
}

#[test]
fn a_computer_player_fixes_its_target_at_the_start_of_the_anarchy() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(1, 10, 20);
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[1].government = Government::DESPOTISM;
    game.players[1].known.push(Tech::MONARCHY);

    game.choose_ai_government(1);
    assert_eq!(game.players[1].government, Government::during_revolution());
    let target = game.players[1]
        .revolution_target
        .expect("target fixed at start");
    assert_ne!(target, Government::during_revolution());
    let finish = game.players[1].revolution_turn.unwrap();
    assert!(finish > game.turn);

    // Nothing re-chooses while the anarchy runs.
    game.choose_ai_government(1);
    assert_eq!(game.players[1].revolution_target, Some(target));

    game.turn = finish;
    game.finish_revolutions();
    assert_eq!(game.players[1].government, target);
}

#[test]
fn a_revolt_forced_by_disorder_leaves_the_choice_for_afterwards() {
    let (mut game, city_id) = republic_disorder_scenario();
    let owner = game.cities[0].owner;
    for _ in 0..3 {
        game.update_city_disorder_revolution(city_id);
    }
    assert_eq!(
        game.players[owner].government,
        Government::during_revolution()
    );
    assert_eq!(game.players[owner].revolution_target, None);
}

#[test]
fn fascism_resettles_each_owned_city_once_on_adoption() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for (i, size) in [1, 6, 7, 12, 13, 15].into_iter().enumerate() {
        game.create_city(if i == 5 { 1 } else { HUMAN }, 4 + 4 * i as i32, 20);
        game.cities[i].size = size;
    }
    game.players[HUMAN].government = Government::ANARCHY;
    game.players[HUMAN].revolution_target = Some(Government::FASCISM);
    game.players[HUMAN].revolution_turn = Some(game.turn);
    game.finish_revolutions();
    game.finish_revolutions();
    assert_eq!(
        game.cities.iter().map(|c| c.size).collect::<Vec<_>>(),
        [1, 5, 5, 10, 10, 15]
    );
}
