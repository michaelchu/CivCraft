//! Catalog schema, coverage and parity tests.

#[test]
fn parse_buildings_and_units_reject_unknown_technology_ids() {
    let buildings_src =
        include_str!("../../../../../data/rulesets/civcraft/content/buildings.toml");
    let bad_buildings = buildings_src.replace("TECH_Flight", "TECH_Missing_Flight");
    let err = super::parse_buildings(&bad_buildings, super::technologies()).unwrap_err();
    assert!(err.contains("building_airport"));

    let units_src = include_str!("../../../../../data/rulesets/civcraft/content/units.toml");
    let bad_units = units_src.replace("TECH_Bronze_Working", "TECH_Missing_Bronze");
    let err =
        super::parse_units(&bad_units, super::technologies(), super::civilizations()).unwrap_err();
    assert!(err.contains("unknown technology ID"));
}

use super::*;

#[test]
fn village_weights_preserve_original_rolls_and_reject_invalid_tables() {
    let villages = &settlements().villages;
    assert_eq!(villages.total_weight(), 14);
    let labels: Vec<_> = (0..14)
        .map(|roll| match villages.reward_at(roll) {
            NativeVillageReward::Gold { amount } => format!("gold:{amount}"),
            NativeVillageReward::Technology => "technology".into(),
            NativeVillageReward::Reinforcements => "reinforcements".into(),
            NativeVillageReward::Barbarians => "barbarians".into(),
            NativeVillageReward::Settlement => "settlement".into(),
            NativeVillageReward::Map => "map".into(),
        })
        .collect();
    assert_eq!(
        labels,
        [
            "gold:25",
            "gold:50",
            "gold:50",
            "gold:50",
            "gold:100",
            "technology",
            "technology",
            "technology",
            "reinforcements",
            "reinforcements",
            "barbarians",
            "settlement",
            "map",
            "map"
        ]
    );
    for weights in [vec![], vec![0], vec![-1], vec![i32::MAX, 1]] {
        let invalid = NativeVillageRules {
            map_reveal_radius_squared: 30,
            outcomes: weights
                .into_iter()
                .map(|weight| NativeVillageOutcome {
                    weight,
                    reward: NativeVillageReward::Map,
                })
                .collect(),
        };
        assert!(invalid.validate().is_err());
    }
}

#[test]
fn native_catalogs_have_expected_schema_and_campaign_coverage() {
    assert_eq!(units().schema_version, 1);
    assert_eq!(units().source, "Civilization III: Conquests");
    assert_eq!(units().units.len(), 92);
    assert_eq!(civilizations().schema_version, 1);
    assert_eq!(civilizations().source, "Civilization III: Conquests");
    assert_eq!(civilizations().civilizations.len(), 31);
    assert_eq!(buildings().schema_version, 1);
    assert_eq!(buildings().source, "Civilization III: Conquests");
    assert_eq!(buildings().rules.len(), 83);
    assert_eq!(technologies().schema_version, 1);
    assert_eq!(technologies().source, "Civilization III: Conquests");
    assert_eq!(technologies().technologies.len(), 83);
    assert_eq!(governments().governments.len(), 8);
    assert!(
        governments()
            .governments
            .iter()
            .all(|government| { !government.government.is_empty() && !government.name.is_empty() })
    );
    assert_eq!(
        governments()
            .governments
            .iter()
            .map(|government| government.government.as_str())
            .collect::<Vec<_>>(),
        [
            "anarchy",
            "despotism",
            "monarchy",
            "communism",
            "republic",
            "democracy",
            "fascism",
            "feudalism"
        ]
    );
    assert_eq!(
        governments().get("monarchy").unwrap().technology,
        Some(crate::rules::Tech::MONARCHY)
    );
    assert_eq!(
        governments().get("republic").unwrap().technology,
        Some(crate::rules::Tech::THE_REPUBLIC)
    );
    assert_eq!(experience().schema_version, 1);
    assert_eq!(experience().levels.len(), 4);
    assert_eq!(
        experience()
            .levels
            .iter()
            .map(|level| (
                level.name.as_str(),
                level.base_hit_points,
                level.retreat_bonus_percent,
                level.promotion_chance_per_mille,
                level.default_rank,
            ))
            .collect::<Vec<_>>(),
        vec![
            ("Conscript", 2, 34, 500, false),
            ("Regular", 3, 50, 250, true),
            ("Veteran", 4, 58, 125, false),
            ("Elite", 5, 66, 0, false),
        ]
    );
}

#[test]
fn native_civilization_ids_and_starts_are_unique_and_resolved() {
    let catalog = civilizations();
    let ids = catalog
        .civilizations
        .iter()
        .map(|civilization| civilization.id.as_str())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ids.len(), catalog.civilizations.len());
    for civilization in &catalog.civilizations {
        assert_eq!(civilization.starting_techs.len(), 2);
        assert_eq!(civilization.starting_units.len(), 2);
        assert!(
            civilization
                .starting_units
                .iter()
                .all(|stack| stack.count > 0)
        );
    }
}

#[test]
fn selected_obsolescence_policy_preserves_pre_removal_behavior() {
    let expected: Vec<String> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/building_obsolescence_policy_v1.json"
    ))
    .unwrap();
    let catalog = buildings();
    let actual: Vec<_> = catalog
        .rules
        .iter()
        .enumerate()
        .filter(|(index, rule)| {
            assert_eq!(*index, rule.legacy_runtime_index);
            rule.selected_obsolescence
        })
        .map(|(_, rule)| rule.id.as_str())
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn native_technologies_have_resolved_prerequisite_lists() {
    let catalog = technologies();
    assert!(catalog.technologies.iter().all(|technology| {
        !technology.id.is_empty()
            && !technology.name.is_empty()
            && technology.prerequisites.len() <= 4
            && technology
                .prerequisites
                .iter()
                .all(|prerequisite| !prerequisite.is_empty())
    }));
}

#[test]
fn native_units_have_art_variants() {
    assert!(units().units.iter().all(|unit| {
        !unit.id.is_empty() && !unit.art_folder.is_empty() && !unit.art_root.is_empty()
    }));
}

#[test]
fn unified_content_ruleset_loads_all_campaign_toml_files_from_directory() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/rulesets/civcraft/content");
    let loaded = ContentRuleset::load_from_directory(&dir)
        .expect("all 6 campaign content TOML files must load and validate");
    assert_eq!(loaded.units.units.len(), units().units.len());
    assert_eq!(loaded.buildings.rules.len(), buildings().rules.len());
    assert_eq!(
        loaded.technologies.technologies.len(),
        technologies().technologies.len()
    );
    assert_eq!(
        loaded.civilizations.civilizations.len(),
        civilizations().civilizations.len()
    );
    assert_eq!(loaded.experience.levels.len(), experience().levels.len());
    assert_eq!(loaded.religion.faiths.len(), religion().faiths.len());
}

#[test]
fn indexed_lookups_match_linear_scans() {
    use crate::rules::Tech;
    for index in 0..Tech::storage_len() + 4 {
        assert_eq!(
            Tech::from_index(index),
            Tech::all().find(|tech| tech.0 == index),
            "tech index {index}"
        );
    }
    let rules = &buildings().rules;
    for index in 0..rules.len() + 2 {
        let linear = rules.iter().find(|rule| rule.legacy_runtime_index == index);
        assert_eq!(
            building_rule(index).map(|rule| &rule.id),
            linear.map(|rule| &rule.id)
        );
    }
}

#[test]
fn civilization_trait_names_round_trip_and_match_the_toml_fields() {
    for civ_trait in CivTrait::ALL {
        assert_eq!(CivTrait::from_name(civ_trait.name()), Some(civ_trait));
    }
    assert_eq!(CivTrait::from_name("Scientific"), None);
    assert_eq!(CivTrait::from_name("builder"), None);
    let scientific = civilizations()
        .civilizations
        .iter()
        .filter(|civ| civ.has_trait(CivTrait::Scientific))
        .count();
    assert_eq!(
        scientific,
        civilizations()
            .civilizations
            .iter()
            .filter(|civ| civ.scientific)
            .count()
    );
}

/// BIQ building names whose runtime rule is spelled differently.
const BIQ_BUILDING_NAMES: [(&str, &str); 28] = [
    ("Walls", "City Walls"),
    ("Manufacturing Plant", "Mfg. Plant"),
    ("Coal Plant", "Power Plant"),
    ("Mass Transit System", "Mass Transit"),
    ("SAM Missile Battery", "SAM Battery"),
    ("Coastal Fortress", "Coastal Defense"),
    ("Wealth", "Wealth"),
    ("The Pyramids", "Pyramids"),
    ("The Hanging Gardens", "Hanging Gardens"),
    ("The Colossus", "Colossus"),
    ("The Great Lighthouse", "Lighthouse"),
    ("The Great Library", "Great Library"),
    ("The Oracle", "Oracle"),
    ("The Great Wall", "Great Wall"),
    ("Sun Tzu's Art of War", "Sun Tzu's War Academy"),
    ("Magellan's Voyage", "Magellan's Expedition"),
    ("JS Bach's Cathedral", "J.S. Bach's Cathedral"),
    ("Newton's University", "Isaac Newton's College"),
    ("Smith's Trading Company", "A.Smith's Trading Co."),
    ("The United Nations", "United Nations"),
    ("The Manhattan Project", "Manhattan Project"),
    ("SETI program", "SETI Program"),
    ("The Pentagon", "Pentagon"),
    ("Strategic Missile Defense", "SDI Defense"),
    ("The Internet", "Internet"),
    ("The Mausoleum of Mausollos", "Mausoleum of Mausolos"),
    ("The Temple of Artemis", "Temple of Artemis"),
    ("The Statue of Zeus", "Statue of Zeus"),
];

/// Civ III records with no runtime rule. The catalog now covers every record.
const BIQ_BUILDINGS_WITHOUT_RULE: [&str; 0] = [];

/// Runtime rules with no Civ III record. The catalog is an exact Civ III clone.
const FREECIV_ONLY_BUILDINGS: [&str; 0] = [];

/// Culture rates that differ from the BIQ BLDG `culture` field, as
/// (BIQ name, BIQ value, catalog value). The catalog values were audited from
/// the Civilization III Complete manual (p. 147), and AGENTS.md records the
/// culture rates as an owner-authorized deviation, so they stay until the
/// owner decides otherwise. Every other building must match the BIQ.
const CULTURE_RATE_DEVIATIONS_FROM_BIQ: [(&str, i32, i32); 9] = [
    ("The Great Library", 6, 5),
    ("Sistine Chapel", 6, 4),
    ("Shakespeare's Theater", 8, 5),
    ("JS Bach's Cathedral", 6, 5),
    ("Newton's University", 6, 5),
    ("Hoover Dam", 2, 3),
    ("Cure for Cancer", 3, 5),
    ("Forbidden Palace", 2, 3),
    ("Apollo Program", 2, 3),
];

#[test]
fn matched_buildings_follow_the_civ3_biq_records() {
    #[derive(serde::Deserialize)]
    struct BiqBuilding {
        name: String,
        unlock_technology: String,
        required_building: String,
        required_resources: Vec<String>,
        obsolete_by_technology: String,
        upkeep: i32,
        /// BIQ BLDG `cost`; the catalog cost is this times 10.
        source_cost: i32,
        /// BIQ BLDG `culture`.
        culture: i32,
        /// BIQ BLDG `pollution`.
        pollution: i32,
        gain_in_every_city: String,
        gain_on_continent: String,
        flags: Vec<String>,
        traits: Vec<super::CivTrait>,
    }
    let records: Vec<BiqBuilding> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/civ3_building_records.json"
    ))
    .unwrap();
    let rules = &buildings().rules;
    let tech_name = |id: &str| {
        technologies()
            .technologies
            .iter()
            .find(|tech| tech.id == id)
            .map(|tech| tech.name.clone())
            .unwrap_or_else(|| panic!("unknown technology {id}"))
    };
    let rule_name = |id: &str| {
        rules
            .iter()
            .find(|rule| rule.id == id)
            .map(|rule| rule.name.clone())
            .unwrap_or_else(|| panic!("unknown building {id}"))
    };
    let normalize = |name: &str| {
        let mapped = BIQ_BUILDING_NAMES
            .iter()
            .find(|(biq, _)| *biq == name)
            .map_or(name, |(_, runtime)| *runtime);
        mapped
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase()
    };
    let mut without_rule = Vec::new();
    let mut matched = Vec::new();
    for record in &records {
        let key = normalize(&record.name);
        match rules.iter().find(|rule| normalize(&rule.name) == key) {
            Some(rule) => {
                matched.push(rule.name.as_str());
                let present = |kind| {
                    rules_requirements(rule)
                        .filter(|(k, present, _)| *k == kind && *present)
                        .map(|(_, _, target)| target)
                        .collect::<Vec<_>>()
                };
                let of = |wanted: &str| -> Vec<String> {
                    if wanted.is_empty() {
                        vec![]
                    } else {
                        vec![wanted.to_owned()]
                    }
                };
                let name = &record.name;
                // The Pentagon's era gate is an owner-authorized replacement.
                if rule.name != "Pentagon" {
                    let unlock: Vec<_> = present(NativeRequirementKind::Tech)
                        .iter()
                        .map(|id| tech_name(id))
                        .collect();
                    assert_eq!(unlock, of(&record.unlock_technology), "{name} unlock tech");
                }
                let required: Vec<_> = present(NativeRequirementKind::Improvement)
                    .iter()
                    .map(|id| rule_name(id))
                    .map(|n| normalize(&n))
                    .collect();
                let wanted = if record.required_building.is_empty() {
                    vec![]
                } else {
                    vec![normalize(&record.required_building)]
                };
                assert_eq!(required, wanted, "{name} required building");
                let mut resources = present(NativeRequirementKind::Resource);
                let mut expected = record.required_resources.clone();
                resources.sort();
                expected.sort();
                assert_eq!(resources, expected, "{name} required resources");
                let obsolete: Vec<_> = rule
                    .obsolete
                    .iter()
                    .filter(|req| req.kind == NativeRequirementKind::Tech && req.present)
                    .map(|req| tech_name(req.target.as_deref().unwrap()))
                    .collect();
                assert_eq!(
                    obsolete,
                    of(&record.obsolete_by_technology),
                    "{name} obsolescence"
                );
                assert_eq!(rule.upkeep, record.upkeep, "{name} upkeep");
                if rule.name != "Wealth" {
                    assert_eq!(rule.cost, record.source_cost * 10, "{name} cost");
                }
                let expected_culture = match CULTURE_RATE_DEVIATIONS_FROM_BIQ
                    .iter()
                    .find(|(biq, _, _)| biq == name)
                {
                    Some(&(_, biq, catalog)) => {
                        assert_eq!(biq, record.culture, "{name}: stale deviation entry");
                        catalog
                    }
                    None => record.culture,
                };
                assert_eq!(
                    rule.culture_per_turn, expected_culture,
                    "{name} culture per turn"
                );
                assert_eq!(rule.pollution, record.pollution, "{name} pollution");
                assert_eq!(rule.traits, record.traits, "{name} traits");
                // Wonders also carry the flag, but only improvements are catalogued
                // as `trade_installation` (Smith's pays upkeep, wonders have none).
                assert_eq!(
                    rule.trade_installation,
                    record.flags.iter().any(|flag| flag == "tradeInstallation")
                        && rule.genus == crate::rules::Genus::Improvement,
                    "{name} tradeInstallation"
                );
                assert_eq!(record.gain_in_every_city, "", "{name} gainInEveryCity");
                assert_eq!(
                    rule.gain_on_continent
                        .as_deref()
                        .map(|id| normalize(&rule_name(id)))
                        .unwrap_or_default(),
                    normalize(&record.gain_on_continent),
                    "{name} gainOnContinent"
                );
            }
            None => without_rule.push(record.name.as_str()),
        }
    }
    assert_eq!(matched.len(), 83);
    for (name, _, _) in CULTURE_RATE_DEVIATIONS_FROM_BIQ {
        assert!(
            records.iter().any(|record| record.name == name),
            "culture deviation names no BIQ record: {name}"
        );
    }
    assert_eq!(without_rule, BIQ_BUILDINGS_WITHOUT_RULE);
    let freeciv_only: Vec<_> = rules
        .iter()
        .map(|rule| rule.name.as_str())
        .filter(|name| !matched.contains(name))
        .collect();
    assert_eq!(freeciv_only, FREECIV_ONLY_BUILDINGS);
}

fn rules_requirements(
    rule: &NativeBuildingRule,
) -> impl Iterator<Item = (NativeRequirementKind, bool, String)> + '_ {
    rule.requirements.iter().map(|req| {
        (
            req.kind,
            req.present,
            req.target.clone().unwrap_or_default(),
        )
    })
}

/// The native government table follows the conquests.biq GOVT records
/// (tests/fixtures/civ3_government_records.json, written by
/// scripts/civ3_biq_extract.py).
#[test]
fn governments_follow_the_civ3_biq_records() {
    let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/civ3_government_records.json"
    ))
    .unwrap();
    assert_eq!(governments().governments.len(), records.len());
    for record in &records {
        let name = record["name"].as_str().unwrap();
        let int = |field: &str| record[field].as_i64().unwrap() as i32;
        let government = governments()
            .get(name)
            .unwrap_or_else(|| panic!("no native government for GOVT {name}"));
        let prerequisite = record["prerequisite_technology"].as_str().unwrap();
        let expected_tech = if prerequisite.is_empty() {
            None
        } else {
            Some(crate::rules::Tech::from_name(prerequisite).unwrap())
        };
        assert_eq!(government.technology, expected_tech, "{name} prerequisite");
        assert_eq!(
            (
                government.free_units,
                government.town_free_units,
                government.city_free_units,
                government.metropolis_free_units,
            ),
            (
                int("free_units"),
                int("free_units_per_town"),
                int("free_units_per_city"),
                int("free_units_per_metropolis"),
            ),
            "{name} free units"
        );
        assert_eq!(
            government.cost_per_excess_unit_gold,
            int("cost_per_unit"),
            "{name} unit cost"
        );
        assert_eq!(government.war_weariness, int("war_weariness"), "{name}");
        // GOVT `commerce_bonus` feeds the celebration trade bonus through the
        // `CommerceBonus` government flag (only Republic and Democracy).
        assert_eq!(
            government.flags.iter().any(|flag| flag == "CommerceBonus"),
            record["commerce_bonus"].as_bool().unwrap(),
            "{name} commerce bonus"
        );
        let titles: Vec<&str> = record["male_ruler_titles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|title| title.as_str().unwrap())
            .collect();
        assert_eq!(government.ruler_titles, titles, "{name} ruler titles");
        let female: Vec<&str> = record["female_ruler_titles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|title| title.as_str().unwrap())
            .collect();
        assert_eq!(
            government.female_ruler_titles, female,
            "{name} female ruler titles"
        );
        // Civilopedia "Worker efficiency" is workerRate x 50%.
        assert_eq!(
            government.worker_speed_percent,
            int("worker_rate") * 50,
            "{name} worker rate"
        );
    }
}

/// Each leader's gender, and the names of a nation's Great Leaders, follow
/// conquests.biq RACE `leaderGender`, `militaryLeaders` and `scientificLeaders`
/// (tests/fixtures/civ3_civilization_records.json, written by
/// scripts/civ3_biq_extract.py). Records pair by leader, as two nouns differ.
#[test]
fn leader_genders_follow_the_civ3_biq_records() {
    let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/civ3_civilization_records.json"
    ))
    .unwrap();
    assert_eq!(civilizations().civilizations.len(), records.len());
    for record in &records {
        let leader = record["leader"].as_str().unwrap();
        let civilization = civilizations()
            .civilizations
            .iter()
            .find(|civilization| civilization.leader == leader)
            .unwrap_or_else(|| panic!("no civilization led by {leader}"));
        let expected = match record["leader_gender"].as_str().unwrap() {
            "female" => LeaderGender::Female,
            _ => LeaderGender::Male,
        };
        assert_eq!(civilization.leader_gender, expected, "{leader}");
        let names = |field: &str| -> Vec<&str> {
            let names = record[field].as_array().unwrap().iter();
            names.map(|name| name.as_str().unwrap().trim()).collect()
        };
        assert_eq!(civilization.military_leaders, names("military_leaders"));
        assert_eq!(civilization.scientific_leaders, names("scientific_leaders"));
    }
}

/// Villages belong to the Barbarian Chiefdom's tribes, conquests.biq RACE 0
/// (tests/fixtures/civ3_barbarian_records.json).
#[test]
fn barbarian_tribes_follow_the_civ3_biq_record() {
    let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/civ3_barbarian_records.json"
    ))
    .unwrap();
    let tribes: Vec<&str> = records[0]["tribes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tribe| tribe.as_str().unwrap())
        .collect();
    assert_eq!(civilizations().barbarian_tribes, tribes);
    assert!(tribes.len() > 50);
}

/// A female leader takes each title's female form, and the shared male
/// title where the BIQ leaves the female one empty.
#[test]
fn a_female_leader_is_addressed_by_the_female_titles() {
    let titles = |government: &str, gender| -> Vec<&str> {
        governments()
            .get(government)
            .unwrap()
            .ruler_titles_for(gender)
            .collect()
    };
    assert_eq!(
        titles("monarchy", LeaderGender::Female),
        ["Madame", "Your Grace", "Excellency", "Lady"]
    );
    assert_eq!(
        titles("monarchy", LeaderGender::Male),
        ["Sire", "Your Grace", "Excellency", "Lord"]
    );
    assert_eq!(titles("communism", LeaderGender::Female), ["Comrade"]);
}

/// City-size levels and food consumption follow the conquests.biq RULE record.
#[test]
fn city_economy_follows_the_civ3_biq_rule_record() {
    let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/civ3_rule_records.json"
    ))
    .unwrap();
    assert_eq!(records.len(), 1);
    let rule = &records[0];
    let int = |field: &str| rule[field].as_i64().unwrap() as i32;
    let city = &economy().city;
    assert_eq!(city.town_max_size, int("max_city1_size"));
    assert_eq!(city.city_max_size, int("max_city2_size"));
    assert_eq!(city.food_cost, int("food_consumption_per_citizen"));
    // We Love the King Day needs the RULE minimum population.
    assert_eq!(city.celebrate_size_limit, int("wltkd_minimum_pop"));
    // One granary entry per Town and City size plus the Metropolis entry; the
    // food box steps up exactly when the city reaches a new size level.
    assert_eq!(
        city.granary_food_initial.len() as i32,
        city.city_max_size + 1
    );
    let level = |size: i32| (size > city.town_max_size) as i32 + (size > city.city_max_size) as i32;
    for size in 2..=city.city_max_size + 2 {
        assert_eq!(
            city.granary_food(size) > city.granary_food(size - 1),
            level(size) != level(size - 1),
            "size {size}"
        );
    }
    assert_eq!(city.granary_food(0), 0);
    assert_eq!(city.granary_food(40), city.granary_food(13));
}

#[test]
fn conquests_resource_permissions_and_bonuses() {
    use crate::world::{Resource::*, Terrain};
    // TERR possibleResources and GOOD records 18 and 16 in conquests.biq.
    assert_eq!(Fish.bonus(), (2, 0, 1));
    assert_eq!(Whales.bonus(), (1, 1, 2));
    for terrain in Terrain::ALL {
        let allowed = terrain.resource_options();
        assert_eq!(
            allowed.contains(&Fish),
            matches!(
                terrain,
                Terrain::Marsh | Terrain::Coast | Terrain::Sea | Terrain::Lake
            )
        );
        assert_eq!(allowed.contains(&Whales), terrain == Terrain::Sea);
    }
    assert!(Terrain::Grassland.resource_options().contains(&Wheat));
    assert!(!Terrain::Plains.resource_options().contains(&Iron));
    assert!(!Terrain::Plains.resource_options().contains(&Oil));
    assert_eq!(
        Terrain::Sea.yields_with_resource(Some(Whales), false),
        (2, 1, 3)
    );
}
