//! Requirement evaluator tests.

use super::{
    ActionId, Requirement, RequirementContext, RequirementEvaluationError, RequirementKind,
    RequirementRange, RequirementValue, RuleSourceLocation, requirements_met,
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
fn direct_order_identifiers_round_trip() {
    for &action in ActionId::ALL {
        assert_eq!(ActionId::parse(action.name()), Some(action));
    }
}

#[test]
fn retired_freeciv_actions_are_unavailable() {
    for action in [
        "Explode Nuclear",
        "Nuke City",
        "Nuke Units",
        "Paradrop Unit Enter",
        "Paradrop Unit Enter Conquer",
        "Unit Move",
        "Gain Veterancy",
        "Help Wonder",
        "Spy Attack",
        "Bribe Unit",
        "Steal Tech",
        "Establish Trade Route",
        "Civil War",
    ] {
        assert_eq!(ActionId::parse(action), None, "{action}");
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

/// City defense follows conquests.biq: RULE town/city/metropolis bonuses and
/// size levels and BLDG Walls `defenceBonus`.
#[test]
fn defense_effects_match_the_conquests_biq() {
    let rule = &biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_rule_records.json"
    ))[0];
    let int = |value: &serde_json::Value| value.as_i64().unwrap();
    assert_eq!(int(&rule["town_defence_bonus"]), 0);
    use crate::rules::native::settlement_defense;
    let town = int(&rule["max_city1_size"]) as i32;
    let city = int(&rule["max_city2_size"]) as i32;
    let walls = int(&biq_building("Walls")["defence_bonus"]);
    let civil = int(&biq_building("Civil Defense")["defence_bonus"]);
    for (size, bonus) in [
        (town, 0),
        (town + 1, int(&rule["city_defence_bonus"])),
        (city, int(&rule["city_defence_bonus"])),
        (city + 1, int(&rule["metropolis_defence_bonus"])),
    ] {
        assert_eq!(i64::from(settlement_defense(size, false, false)), bonus);
        assert_eq!(
            i64::from(settlement_defense(size, true, false)),
            bonus + if size <= town { walls } else { 0 }
        );
        assert_eq!(
            i64::from(settlement_defense(size, true, true)),
            bonus + civil
        );
    }
    assert!(
        biq_building("SAM Missile Battery")
            .get("defence_bonus")
            .is_none_or(|v| v.as_i64() == Some(0))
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
    for record in biq_records(include_str!(
        "../../../../../tests/fixtures/civ3_government_records.json"
    )) {
        let name = record["name"].as_str().unwrap();
        let limit = i64::from(
            crate::rules::native::governments()
                .get(name)
                .unwrap()
                .military_police_limit,
        );
        assert_eq!(
            limit,
            record["military_police_limit"].as_i64().unwrap(),
            "{name}"
        );
    }
}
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
fn conquests_building_contributions() {
    use super::published_building_effects as bonus;
    use crate::rules::Building as B;
    for (name, b) in [
        ("Marketplace", B::MARKETPLACE),
        ("Bank", B::BANK),
        ("Stock Exchange", B::STOCK_EXCHANGE),
        ("Palace", B::PALACE),
        ("Forbidden Palace", B::FORBIDDEN_PALACE),
    ] {
        let taxed = biq_building(name)["flags"]
            .to_string()
            .contains("increasedTaxes");
        assert_eq!(bonus(b).gold_bonus_pct, 50 * i32::from(taxed), "{name}");
        assert_eq!(bonus(b).luxury_bonus_pct, 0);
    }
    for (name, b) in [
        ("Newton's University", B::ISAAC_NEWTONS_COLLEGE),
        ("Copernicus' Observatory", B::COPERNICUS_OBSERVATORY),
    ] {
        assert!(
            biq_building(name)["flags"]
                .to_string()
                .contains("doublesResearchOutput")
        );
        assert_eq!(bonus(b).science_bonus_pct, 100);
    }
    assert_eq!(bonus(B::LIBRARY).science_bonus_pct, 50);
    assert_eq!(bonus(B::IRON_WORKS).shield_bonus_pct, 100);
    assert_eq!(bonus(B::TEMPLE).make_content, 1);
}
