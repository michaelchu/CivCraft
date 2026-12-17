//! Requirement, enabler and effect evaluator tests.

use super::{
    ActionEnabler, ActionId, EffectKind, EffectRecord, EffectSet, Requirement, RequirementContext,
    RequirementEvaluationError, RequirementKind, RequirementRange, RequirementValue,
    RuleSourceLocation, RulesetData, action_enabled, effect_value, requirements_met,
};
use std::path::PathBuf;

struct Context {
    present: Vec<(String, RequirementValue, RequirementRange)>,
}

impl RequirementContext for Context {
    fn is_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        if !["Tech", "Gov", "Terrain", "Building"]
            .iter()
            .any(|kind| kind.eq_ignore_ascii_case(requirement.kind.name()))
        {
            return Err(RequirementEvaluationError::Unsupported {
                kind: requirement.kind.name().to_owned(),
                name: requirement.name.clone(),
            });
        }
        Ok(self.present.iter().any(|(kind, name, range)| {
            kind.eq_ignore_ascii_case(requirement.kind.name())
                && name == &requirement.name
                && range == &requirement.range
        }))
    }
}

fn req(kind: &str, name: &str, present: bool) -> Requirement {
    Requirement {
        kind: RequirementKind::parse(kind).expect("known requirement type"),
        name: RequirementValue::String(name.to_owned()),
        resolved: None,
        range: RequirementRange::Player,
        present,
        survives: false,
        quiet: false,
        source: RuleSourceLocation {
            file: PathBuf::new(),
            section: "fixture".to_owned(),
            key: "reqs".to_owned(),
            line: 1,
        },
    }
}

#[test]
fn shared_requirement_evaluator_handles_conjunction_and_negation() {
    let context = Context {
        present: vec![(
            "Tech".to_owned(),
            RequirementValue::String("Writing".to_owned()),
            RequirementRange::Player,
        )],
    };
    assert!(
        requirements_met(
            &[req("Tech", "Writing", true), req("Gov", "Anarchy", false)],
            &context
        )
        .unwrap()
    );
    assert_eq!(
        requirements_met(&[req("Tech", "Writing", false)], &context),
        Ok(false)
    );
}

#[test]
fn recognized_but_unimplemented_requirement_does_not_become_absent() {
    let context = Context { present: vec![] };
    assert!(matches!(
        requirements_met(&[req("Activity", "Road", true)], &context),
        Err(RequirementEvaluationError::Unsupported { .. })
    ));
}

#[test]
fn indexed_campaign_actions_preserve_linear_lookup_results() {
    let rules = RulesetData::campaign_default();
    let context = Context { present: vec![] };
    for &action in ActionId::ALL {
        assert_eq!(
            rules.action_enabled(action, &context, &context),
            action_enabled(&rules.action_enablers, action, &context, &context)
        );
    }
}

#[test]
fn action_enablers_are_alternatives_with_actor_and_target_conjunctions() {
    let enablers = vec![
        ActionEnabler {
            rule_name: "requires_iron".to_owned(),
            action: ActionId::FoundCity,
            actor_requirements: vec![req("Tech", "Iron Working", true)],
            target_requirements: vec![],
        },
        ActionEnabler {
            rule_name: "requires_writing".to_owned(),
            action: ActionId::FoundCity,
            actor_requirements: vec![req("Tech", "Writing", true)],
            target_requirements: vec![req("Terrain", "Ocean", false)],
        },
    ];
    let mut indexed = RulesetData::campaign_default().clone();
    indexed.action_enablers = enablers.clone();
    indexed.build_lookup_indexes();
    let actor = Context {
        present: vec![(
            "Tech".to_owned(),
            RequirementValue::String("Writing".to_owned()),
            RequirementRange::Player,
        )],
    };
    let target = Context { present: vec![] };
    for action in [ActionId::FoundCity, ActionId::BuildRoad] {
        assert_eq!(
            indexed.action_enabled(action, &actor, &target),
            action_enabled(&enablers, action, &actor, &target)
        );
    }
    assert_eq!(
        action_enabled(&enablers, ActionId::FoundCity, &actor, &target),
        Ok(true)
    );
    assert_eq!(
        action_enabled(&enablers, ActionId::BuildRoad, &actor, &target),
        Ok(false)
    );
    // Action names resolve case-insensitively, and an unknown name has no
    // identifier at all, so it cannot reach the evaluator.
    assert_eq!(ActionId::parse("found city"), Some(ActionId::FoundCity));
    assert_eq!(ActionId::parse("Not an action"), None);
}

#[test]
fn shared_effect_evaluator_sums_active_values() {
    let effects = EffectSet::from(vec![
        EffectRecord {
            rule_name: "plain".to_owned(),
            kind: EffectKind::OutputBonus,
            value: 5,
            requirements: vec![req("Tech", "Writing", true)],
        },
        EffectRecord {
            rule_name: "unconditional".to_owned(),
            kind: EffectKind::OutputBonus,
            value: 10,
            requirements: vec![],
        },
        EffectRecord {
            rule_name: "inactive".to_owned(),
            kind: EffectKind::OutputBonus,
            value: 100,
            requirements: vec![req("Tech", "Mobile Warfare", true)],
        },
    ]);
    let context = Context {
        present: vec![(
            "Tech".to_owned(),
            RequirementValue::String("Writing".to_owned()),
            RequirementRange::Player,
        )],
    };
    assert_eq!(
        EffectKind::parse("output_bonus"),
        Some(EffectKind::OutputBonus)
    );
    assert_eq!(EffectKind::parse("Unrelated"), None);
    assert_eq!(
        effect_value(&effects, EffectKind::OutputBonus, &context),
        Ok(15)
    );
    assert_eq!(effect_value(&effects, EffectKind::Airlift, &context), Ok(0));
}

#[test]
fn campaign_enablers_name_known_actions() {
    let enablers = &RulesetData::campaign_default().action_enablers;
    assert_eq!(enablers.len(), 51);
    for &action in ActionId::ALL {
        assert!(
            enablers.iter().any(|row| row.action == action),
            "missing enabler for {action}"
        );
    }
    for enabler in enablers {
        assert_eq!(
            ActionId::parse(enabler.action.name()),
            Some(enabler.action),
            "enabler {}",
            enabler.rule_name
        );
    }
}

#[test]
fn retired_freeciv_actions_and_effects_are_unavailable() {
    for action in [
        "Help Wonder",
        "Spy Attack",
        "Bribe Unit",
        "Steal Tech",
        "Establish Trade Route",
        "Civil War",
    ] {
        assert_eq!(ActionId::parse(action), None, "{action}");
    }
    for effect in [
        "Spy_Resistant",
        "Unit_Bribe_Cost_Pct",
        "Max_Trade_Routes",
        "Rapture_Grow",
        "Happiness_To_Gold",
        "Force_Content",
        "Output_Per_Tile",
        "Max_Rates",
        "No_Anarchy",
        "Any_Government",
        "Attack_Bonus",
        "City_Radius_Sq",
        "City_Vision_Radius_Sq",
        "Have_Embassies",
        "Reveal_Cities",
        "Culture_Pct",
        "Performance",
        "National_Performance",
        "National_History",
        "HP_Regen",
        "Output_Bonus_2",
        "Unit_Shield_Value_Pct",
        "Turn_Years",
        "Civil_War_Chance",
    ] {
        assert_eq!(EffectKind::parse(effect), None, "{effect}");
    }
}

#[test]
fn campaign_effects_are_loaded_in_table_order() {
    let effects = &RulesetData::campaign_default().effects;
    assert_eq!(effects.len(), 94);
    for &kind in EffectKind::ALL {
        assert!(
            effects.of_kind(kind).next().is_some(),
            "missing campaign effect for {kind}"
        );
        let from_table = effects
            .iter()
            .filter(|row| row.kind == kind)
            .map(|row| &row.rule_name);
        assert!(
            effects
                .of_kind(kind)
                .map(|row| &row.rule_name)
                .eq(from_table),
            "{kind}"
        );
    }
}

fn biq_records(json: &str) -> Vec<serde_json::Value> {
    serde_json::from_str(json).unwrap()
}

fn biq_building(name: &str) -> serde_json::Value {
    biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_building_records.json"
    ))
    .into_iter()
    .find(|record| record["name"] == name)
    .unwrap_or_else(|| panic!("no BIQ BLDG record {name}"))
}

fn campaign_effect(rule_name: &str) -> EffectRecord {
    RulesetData::campaign_default()
        .effects
        .iter()
        .find(|effect| effect.rule_name == rule_name)
        .unwrap_or_else(|| panic!("no effect {rule_name}"))
        .clone()
}

fn min_size(effect: &EffectRecord) -> i64 {
    effect
        .requirements
        .iter()
        .find(|requirement| requirement.kind == RequirementKind::MinSize)
        .map(|requirement| match &requirement.name {
            RequirementValue::String(value) => value.parse().unwrap(),
            RequirementValue::Integer(value) => *value,
            RequirementValue::Bool(_) => panic!("boolean MinSize"),
        })
        .expect("MinSize requirement")
}

/// Building culture lives only in the native building data (BIQ BLDG
/// `culture`); the Freeciv `History` rows disagreed with it and had no reader.
#[test]
fn building_culture_is_not_duplicated_as_history_effects() {
    assert_eq!(EffectKind::parse("History"), None);
}

/// City defense follows conquests.biq: RULE town/city/metropolis bonuses and
/// size levels and BLDG Walls `defenceBonus`.
#[test]
fn defense_effects_match_the_conquests_biq() {
    let rule = &biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_rule_records.json"
    ))[0];
    let int = |value: &serde_json::Value| value.as_i64().unwrap();
    assert_eq!(int(&rule["town_defence_bonus"]), 0);
    let city = campaign_effect("city_defense_city");
    let metropolis = campaign_effect("city_defense_metropolis");
    assert_eq!(city.value, int(&rule["city_defence_bonus"]));
    assert_eq!(
        city.value + metropolis.value,
        int(&rule["metropolis_defence_bonus"])
    );
    assert_eq!(min_size(&city), int(&rule["max_city1_size"]) + 1);
    assert_eq!(min_size(&metropolis), int(&rule["max_city2_size"]) + 1);

    let walls = biq_building("Walls");
    let city_walls = campaign_effect("city_walls_0");
    assert_eq!(city_walls.value, int(&walls["defence_bonus"]));
    // Civilopedia BLDG_Walls: they defend a Town only.
    for effect in [&city_walls, &campaign_effect("great_wall")] {
        assert_eq!(min_size(effect), int(&rule["max_city1_size"]) + 1);
        assert!(effect.requirements.iter().any(|requirement| {
            requirement.kind == RequirementKind::MinSize && !requirement.present
        }));
    }

    // A Coastal Fortress only answers naval bombardment.
    assert!(
        RulesetData::campaign_default()
            .effects
            .of_kind(EffectKind::DefendBonus)
            .all(|effect| !effect
                .requirements
                .iter()
                .any(|requirement| requirement.matches_name("Coastal Defense")))
    );

    // conquests.biq BLDG "SAM Missile Battery" has no defence_bonus: the
    // battery's only effect is its anti-air shot (AGENTS.md aircraft
    // exception), so no DefendBonus row names it.
    let sam = biq_building("SAM Missile Battery");
    assert!(
        sam.get("defence_bonus")
            .is_none_or(|bonus| bonus.as_i64() == Some(0))
    );
    assert!(
        RulesetData::campaign_default()
            .effects
            .of_kind(EffectKind::DefendBonus)
            .all(
                |effect| !effect.requirements.iter().any(|requirement| matches!(
                    &requirement.name,
                    super::RequirementValue::String(name) if name == "SAM Battery"
                ))
            )
    );
}

/// The River extra's defender bonus is conquests.biq RULE
/// `riverDefensiveBonus` (25). Combat and the PF danger estimate both read
/// this one value.
#[test]
fn river_defense_bonus_matches_the_conquests_biq() {
    let rule = &biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_rule_records.json"
    ))[0];
    let river = super::extra_by_name("River").expect("River extra");
    assert_eq!(
        i64::from(river.defense_bonus),
        rule["river_defensive_bonus"].as_i64().unwrap()
    );
}

/// Conquests' Great Wall gains Walls in every city on its continent (BLDG
/// `gainOnContinent`); it is not Freeciv's empire-wide +50% bonus.
#[test]
fn great_wall_acts_as_walls_on_its_continent() {
    let wonder = biq_building("The Great Wall");
    assert_eq!(wonder["gain_on_continent"], "Walls");
    let walls = campaign_effect("city_walls_0");
    let great_wall = campaign_effect("great_wall");
    assert_eq!(great_wall.kind, EffectKind::DefendBonus);
    assert_eq!(great_wall.value, walls.value);
    let wonder_requirement = great_wall
        .requirements
        .iter()
        .find(|requirement| requirement.matches_name("Great Wall"))
        .unwrap();
    assert_eq!(wonder_requirement.range, RequirementRange::Continent);
    assert!(wonder_requirement.present);
    // A town with real City Walls is not counted twice.
    assert!(great_wall.requirements.iter().any(|requirement| {
        requirement.kind == RequirementKind::Building
            && requirement.matches_name("City Walls")
            && !requirement.present
    }));
    assert_eq!(
        RulesetData::campaign_default()
            .effects
            .of_kind(EffectKind::DefendBonus)
            .filter(|effect| effect
                .requirements
                .iter()
                .any(|requirement| requirement.matches_name("Great Wall")))
            .count(),
        1
    );
}

/// R2: every bombard-defence value is the conquests.biq field it names
/// (AGENTS.md "Bombardment as in Civ III").
#[test]
fn bombard_defense_matches_the_conquests_biq() {
    let rule = &biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_rule_records.json"
    ))[0];
    let int = |value: &serde_json::Value| i32::try_from(value.as_i64().unwrap()).unwrap();
    let rules = super::BombardDefense::CAMPAIGN;
    assert_eq!(rules.building, int(&rule["building_defensive_bonus"]));
    assert_eq!(rules.citizen, int(&rule["citizen_defensive_bonus"]));
    let walls = biq_building("Walls");
    assert_eq!(rules.walls, int(&walls["bombard_defence"]));
    assert_eq!(int(&walls["naval_bombard_defence"]), 0);
    let coastal = biq_building("Coastal Fortress");
    assert_eq!(
        rules.coastal_fortress_naval,
        int(&coastal["naval_bombard_defence"])
    );
    assert_eq!(int(&coastal["bombard_defence"]), 0);
}

/// Martial law's unit limit is conquests.biq GOVT `militaryPoliceLimit`
/// (Feudalism 3, not the civ2civ3 2), read from the native government table.
#[test]
fn martial_law_limit_matches_the_conquests_biq() {
    let effects = &RulesetData::campaign_default().effects;
    for record in biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_government_records.json"
    )) {
        let name = record["name"].as_str().unwrap();
        let limit: i64 = effects
            .of_kind(EffectKind::MartialLawMax)
            .filter(|effect| {
                effect.requirements.iter().any(|requirement| {
                    requirement.kind == RequirementKind::Gov
                        && requirement.name == RequirementValue::String(name.into())
                })
            })
            .map(|effect| effect.value)
            .sum();
        assert_eq!(
            limit,
            record["military_police_limit"].as_i64().unwrap(),
            "{name}"
        );
    }
}

/// Conquests corruption and waste come from the GOVT corruption class and the
/// `native::waste` formula; the Freeciv OutputWaste rows had no
/// reader and are gone.
#[test]
fn corruption_and_waste_are_not_effect_rows() {
    for name in [
        "Output_Waste",
        "Output_Waste_By_Distance",
        "Output_Waste_Pct",
    ] {
        assert_eq!(EffectKind::parse(name), None, "{name}");
    }
}

/// Every `gain_on_continent` wonder of the BIQ acts as its building through a
/// Continent-range row (owner decision 2026-12-11): the Pyramids' Granary, the
/// Temple of Artemis' Temple, Hoover Dam's Hydro Plant and the Internet's
/// Research Lab. Sun Tzu's Barracks is simulation code (`active_barracks`).
#[test]
fn continental_wonders_follow_gain_on_continent() {
    for (wonder, gives) in [
        ("The Pyramids", "Granary"),
        ("The Temple of Artemis", "Temple"),
        ("Sun Tzu's Art of War", "Barracks"),
        ("Hoover Dam", "Hydro Plant"),
        ("The Internet", "Research Lab"),
    ] {
        assert_eq!(biq_building(wonder)["gain_on_continent"], gives, "{wonder}");
    }
    let on_continent = |name: &str| {
        RulesetData::campaign_default()
            .effects
            .iter()
            .filter(|effect| {
                effect.requirements.iter().any(|requirement| {
                    requirement.matches_name(name)
                        && requirement.range == RequirementRange::Continent
                        && requirement.present
                })
            })
            .map(|effect| effect.rule_name.clone())
            .collect::<Vec<_>>()
    };
    // The Pyramids' Granary is read by `Simulation::city_has_granary`, not an effect row.
    assert!(on_continent("Pyramids").is_empty());
    assert_eq!(
        on_continent("Temple of Artemis"),
        ["temple_of_artemis", "oracle_artemis"]
    );
    assert_eq!(on_continent("Internet"), ["internet"]);
    assert_eq!(on_continent("Hoover Dam"), ["hoover_dam"]);
}

/// Wonder values taken from the Civilopedia mirror and BIQ flags, not Freeciv
/// (owner decision 2026-12-11).
#[test]
fn wonder_and_building_effects_follow_civ3() {
    let effects = &RulesetData::campaign_default().effects;
    let value = |name: &str| campaign_effect(name).value;
    // https://civfanatics.com/civ3/civilopedia/improvements: Colosseum 2 content, no tech bonus.
    assert_eq!(value("colosseum"), 2);
    for gone in [
        "colosseum_1",
        "temple_1",
        "cathedral_1",
        "courthouse_3",
        "police_station",
        "great_library",
        "great_library_1",
        "isaac_newtons_college_2",
        "internet_1",
        "internet_2",
        "magellans_expedition_veteran",
        "apollo_program",
        "united_nations_1",
        "united_nations_2",
        "shakespeares_theatre_1",
    ] {
        assert!(
            !effects.iter().any(|effect| effect.rule_name == gone),
            "{gone}"
        );
    }
    // doublesResearchOutput on Newton's University and Copernicus' Observatory.
    for (record, row) in [
        ("Newton's University", "isaac_newtons_college"),
        ("Copernicus' Observatory", "copernicus_observatory"),
    ] {
        assert!(
            biq_building(record)["flags"]
                .to_string()
                .contains("doublesResearchOutput")
        );
        assert_eq!(
            (campaign_effect(row).kind, value(row)),
            (EffectKind::OutputBonus, 100)
        );
    }
    // Hanging Gardens +1 everywhere and +3 in its city; Shakespeare's 8 in its city.
    assert_eq!(value("hanging_gardens") + value("hanging_gardens_1"), 3);
    assert_eq!(value("shakespeares_theatre"), 8);
    assert_eq!(value("js_bachs_cathedral"), 2);
}

#[test]
fn retired_extras_are_absent_but_tribal_villages_keep_their_alias() {
    for name in ["Buoy", "Maglev", "Ruins", "Peat", "Pheasant", "Resources"] {
        assert!(super::extra_by_any_name(name).is_none(), "{name}");
    }
    assert_eq!(
        super::extra_by_any_name("Minor Tribe Village").unwrap().id,
        "hut"
    );
}

#[test]
fn direct_tile_additions_only_affect_outputs_before_the_trade_split() {
    for effect in RulesetData::campaign_default()
        .effects
        .of_kind(EffectKind::OutputAddTile)
    {
        assert!(
            effect
                .requirements
                .iter()
                .any(|req| req.kind == RequirementKind::OutputType
                    && req.present
                    && req.range == RequirementRange::Local
                    && ["Food", "Shield", "Trade"]
                        .iter()
                        .any(|name| req.matches_name(name))),
            "trade split would miss a tile addition from {}",
            effect.rule_name
        );
    }
}

#[test]
fn retired_requirement_names_are_rejected_at_parse_time() {
    for name in [
        "Achievement",
        "Counter",
        "Good",
        "Tiledef",
        "TiledefConnected",
        "Style",
        "ServerSetting",
        "FutureTechs",
        "MinCalFrag",
        "FormAge",
        "MinForeignPct",
        "PlayerFlag",
        "RoadFlag",
        "OriginalOwner",
        "Nationality",
    ] {
        assert_eq!(RequirementKind::parse(name), None, "{name}");
    }
}

#[test]
fn published_building_effects_match_campaign_effect_table() {
    use crate::rules::Building;

    let rules = RulesetData::campaign_default();

    assert_eq!(
        rules
            .published_building_effects(Building::TEMPLE, None)
            .make_content,
        1
    );
    assert_eq!(
        rules
            .published_building_effects(Building::COLOSSEUM, None)
            .make_content,
        2
    );
    assert_eq!(
        rules
            .published_building_effects(Building::CATHEDRAL, None)
            .make_content,
        3
    );

    for b in [
        Building::MARKETPLACE,
        Building::BANK,
        Building::STOCK_EXCHANGE,
    ] {
        let fx = rules.published_building_effects(b, None);
        assert_eq!(fx.gold_bonus_pct, 50, "{b:?}");
        assert_eq!(fx.luxury_bonus_pct, 50, "{b:?}");
        assert_eq!(fx.science_bonus_pct, 0, "{b:?}");
        assert_eq!(fx.shield_bonus_pct, 0, "{b:?}");
    }
    for b in [
        Building::LIBRARY,
        Building::UNIVERSITY,
        Building::RESEARCH_LAB,
    ] {
        let fx = rules.published_building_effects(b, None);
        assert_eq!(fx.science_bonus_pct, 50, "{b:?}");
        assert_eq!(fx.gold_bonus_pct, 0, "{b:?}");
    }
    for b in [
        Building::FACTORY,
        Building::MFG_PLANT,
        Building::POWER_PLANT,
        Building::HYDRO_PLANT,
        Building::SOLAR_PLANT,
    ] {
        let fx = rules.published_building_effects(b, None);
        assert_eq!(fx.shield_bonus_pct, 50, "{b:?}");
    }
    assert_eq!(
        rules
            .published_building_effects(Building::NUCLEAR_PLANT, None)
            .shield_bonus_pct,
        100
    );

    assert_eq!(
        rules
            .published_building_effects(Building::PALACE, Some("Despotism"))
            .gold_bonus_pct,
        75
    );
    assert_eq!(
        rules
            .published_building_effects(Building::PALACE, Some("Monarchy"))
            .gold_bonus_pct,
        50
    );
    assert_eq!(
        rules
            .published_building_effects(Building::PALACE, Some("Republic"))
            .gold_bonus_pct,
        0
    );
    assert_eq!(
        rules
            .published_building_effects(Building::PALACE, None)
            .gold_bonus_pct,
        0
    );
    assert_eq!(
        rules
            .published_building_effects(Building::FORBIDDEN_PALACE, Some("Despotism"))
            .gold_bonus_pct,
        75
    );
    assert_eq!(
        rules
            .published_building_effects(Building::FORBIDDEN_PALACE, Some("Monarchy"))
            .gold_bonus_pct,
        50
    );
    assert_eq!(
        rules
            .published_building_effects(Building::FORBIDDEN_PALACE, Some("Republic"))
            .gold_bonus_pct,
        0
    );
    assert_eq!(
        rules
            .published_building_effects(Building::FORBIDDEN_PALACE, None)
            .gold_bonus_pct,
        0
    );
    // City-scoped wonder effects report their own nominal bonus; continental/player wonders do not.
    assert_eq!(
        rules
            .published_building_effects(Building::ISAAC_NEWTONS_COLLEGE, None)
            .science_bonus_pct,
        100
    );
    assert_eq!(
        rules.published_building_effects(Building::HOOVER_DAM, None),
        super::PublishedBuildingEffects::default()
    );
    assert_eq!(
        rules.published_building_effects(Building::SISTINE_CHAPEL, None),
        super::PublishedBuildingEffects::default()
    );
    assert_eq!(
        rules.published_building_effects(Building::BARRACKS, None),
        super::PublishedBuildingEffects::default()
    );
    assert_eq!(
        rules.published_building_effects(Building::CITY_WALLS, None),
        super::PublishedBuildingEffects::default()
    );
}

#[test]
fn published_building_effects_rejects_unsupported_and_negated_non_building_requirements() {
    use super::{
        ActionIndex, EffectRecord, EffectSet, PublishedBuildingEffects, Requirement,
        RequirementValue, ResolvedRequirementValue, RuleSourceLocation,
    };
    use crate::rules::Building;
    use std::path::PathBuf;

    let req = |kind, name: &str, range, present, resolved| Requirement {
        kind,
        name: RequirementValue::String(name.to_owned()),
        resolved,
        range,
        present,
        survives: false,
        quiet: false,
        source: RuleSourceLocation {
            file: PathBuf::from("synthetic"),
            section: "test".into(),
            key: "reqs".into(),
            line: 1,
        },
    };
    let b_req = |b: Building, range, present| {
        req(
            RequirementKind::Building,
            b.data().name,
            range,
            present,
            Some(ResolvedRequirementValue::Building(b)),
        )
    };
    let out_req = |name: &str| {
        req(
            RequirementKind::OutputType,
            name,
            RequirementRange::Local,
            true,
            None,
        )
    };

    let synthetic = RulesetData {
        effects: EffectSet::from(vec![
            // Supported: nominal bonus with mutual-exclusion guard against another city building.
            EffectRecord {
                rule_name: "ok_mutual_excl".into(),
                kind: EffectKind::OutputBonus,
                value: 25,
                requirements: vec![
                    b_req(Building::BANK, RequirementRange::City, true),
                    b_req(Building::STOCK_EXCHANGE, RequirementRange::City, false),
                    out_req("Gold"),
                ],
            },
            // Rejected: negated Gov requirement must not silently apply.
            EffectRecord {
                rule_name: "bad_negated_gov".into(),
                kind: EffectKind::OutputBonus,
                value: 40,
                requirements: vec![
                    b_req(Building::BANK, RequirementRange::City, true),
                    req(
                        RequirementKind::Gov,
                        "Despotism",
                        RequirementRange::Player,
                        false,
                        None,
                    ),
                    out_req("Gold"),
                ],
            },
            // Rejected: negated Tech requirement (obsolescence) must not silently apply.
            EffectRecord {
                rule_name: "bad_negated_tech".into(),
                kind: EffectKind::MakeContent,
                value: 5,
                requirements: vec![
                    b_req(Building::BANK, RequirementRange::City, true),
                    req(
                        RequirementKind::Tech,
                        "Currency",
                        RequirementRange::Player,
                        false,
                        None,
                    ),
                ],
            },
            // Rejected: positive MinSize requirement (city-size conditional).
            EffectRecord {
                rule_name: "bad_min_size".into(),
                kind: EffectKind::OutputBonus,
                value: 30,
                requirements: vec![
                    b_req(Building::BANK, RequirementRange::City, true),
                    req(
                        RequirementKind::MinSize,
                        "7",
                        RequirementRange::City,
                        true,
                        None,
                    ),
                    out_req("Gold"),
                ],
            },
            // Rejected: player-range wonder augmenting another building.
            EffectRecord {
                rule_name: "bad_player_wonder".into(),
                kind: EffectKind::MakeContent,
                value: 3,
                requirements: vec![
                    b_req(Building::BANK, RequirementRange::City, true),
                    b_req(Building::ORACLE, RequirementRange::Player, true),
                ],
            },
        ]),
        action_enablers: Vec::new(),
        action_index: ActionIndex::default(),
    };

    assert_eq!(
        synthetic.published_building_effects(Building::BANK, Some("Despotism")),
        PublishedBuildingEffects {
            gold_bonus_pct: 25,
            ..PublishedBuildingEffects::default()
        }
    );
}
