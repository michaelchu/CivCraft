//! Typed, validated policy catalogs loaded from `data/rulesets/civcraft/content/`.
//!
//! Moving these definitions under `rules` keeps simulation modules free of
//! direct TOML loading and allows a single `ContentRuleset` load/validation
//! boundary across all editable campaign files.

use std::collections::BTreeMap;

#[derive(Default)]
pub struct TraitWeights {
    pub economy: i32,
    pub science: i32,
    pub military: i32,
}

pub struct StrategyCatalog {
    pub crisis_economy_bonus: i32,
    pub war_military_bonus: i32,
    pub preparation_military_bonus: i32,
    pub space_science_bonus: i32,
    pub space_max_missing_techs: usize,
    pub space_min_city_shields: i32,
    pub deficit_reserve_turns: i32,
    pub upkeep_buffer_turns: i32,
    pub traits: BTreeMap<String, TraitWeights>,
}

pub struct NegotiationPolicy {
    pub aid_surplus_percent: i32,
    pub maximum_aid: i32,
    pub map_minimum_tiles: usize,
    pub peace_income_horizon: i32,
    pub peace_visible_force_ratio: i64,
    pub peace_force_value: i64,
    pub maximum_peace_value: i64,
}

/// How the AI raises the Civ III treaty clauses with people and agents. What
/// they are worth is in `civcraft-sim/src/sim/politics/diplomacy/worth.rs`.
pub struct ClausePolicy {
    /// Turns before a computer player raises these pacts with someone again.
    pub ask_turns: i32,
}

pub struct DiplomacyCatalog {
    pub cadence_turns: i32,
    pub technologies_per_side: usize,
    pub seller_percent: i64,
    pub commercial_margin_percent: i64,
    pub liquidity_discount_percent: i64,
    pub scientific_bonus_percent: i64,
    pub trait_bonus_percent: i64,
    pub research_goal_bonus_percent: i64,
    pub military_need_bonus_percent: i64,
    pub military_minimum_power: i32,
    pub victory_technologies: Vec<String>,
    pub interests: BTreeMap<String, Vec<String>>,
    pub negotiations: NegotiationPolicy,
    pub clauses: ClausePolicy,
}

pub struct VassalageCatalog {
    pub required_technology: String,
    pub voluntary_minimum_turns: i32,
    pub independence_size_percent: i64,
    pub retained_land_percent: i64,
    pub negotiation_cooldown_turns: i32,
    pub submission_force_ratio: i64,
    pub minimum_peace_value: i64,
    pub maximum_protection_pressure_percent: i64,
}

pub fn default_strategy() -> StrategyCatalog {
    let w = |economy, science, military| TraitWeights {
        economy,
        science,
        military,
    };
    StrategyCatalog {
        crisis_economy_bonus: 60,
        war_military_bonus: 40,
        preparation_military_bonus: 20,
        space_science_bonus: 40,
        space_max_missing_techs: 9,
        space_min_city_shields: 8,
        deficit_reserve_turns: 3,
        upkeep_buffer_turns: 2,
        traits: BTreeMap::from([
            ("agricultural".to_owned(), w(15, 0, 0)),
            ("commercial".to_owned(), w(20, 0, 0)),
            ("expansionist".to_owned(), w(10, 0, 5)),
            ("industrious".to_owned(), w(20, 0, 0)),
            ("militaristic".to_owned(), w(0, 0, 25)),
            ("religious".to_owned(), w(10, 0, 0)),
            ("scientific".to_owned(), w(0, 25, 0)),
            ("seafaring".to_owned(), w(10, 5, 0)),
        ]),
    }
}

pub fn default_diplomacy() -> DiplomacyCatalog {
    let list = |names: &[&str]| names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let interests = BTreeMap::from([
        (
            "agricultural".to_owned(),
            list(&["Pottery", "Construction", "Sanitation"]),
        ),
        (
            "commercial".to_owned(),
            list(&["Currency", "Banking", "Economics", "The Corporation"]),
        ),
        (
            "expansionist".to_owned(),
            list(&["Map Making", "Navigation", "Magnetism", "Steam Power"]),
        ),
        (
            "industrious".to_owned(),
            list(&[
                "Masonry",
                "Construction",
                "Engineering",
                "Steam Power",
                "Industrialization",
                "Replaceable Parts",
            ]),
        ),
        (
            "militaristic".to_owned(),
            list(&[
                "Iron Working",
                "Feudalism",
                "Chivalry",
                "Military Tradition",
                "Nationalism",
                "Motorized Transportation",
                "Rocketry",
            ]),
        ),
        (
            "religious".to_owned(),
            list(&[
                "Ceremonial Burial",
                "Mysticism",
                "Polytheism",
                "Monarchy",
                "Theology",
            ]),
        ),
        (
            "scientific".to_owned(),
            list(&[
                "Writing",
                "Literature",
                "Education",
                "Theory of Gravity",
                "Scientific Method",
                "Computers",
            ]),
        ),
        (
            "seafaring".to_owned(),
            list(&["Map Making", "Navigation", "Magnetism", "Combustion"]),
        ),
    ]);
    DiplomacyCatalog {
        cadence_turns: 6,
        technologies_per_side: 8,
        seller_percent: 75,
        commercial_margin_percent: 10,
        liquidity_discount_percent: 10,
        scientific_bonus_percent: 10,
        trait_bonus_percent: 20,
        research_goal_bonus_percent: 35,
        military_need_bonus_percent: 25,
        military_minimum_power: 3,
        victory_technologies: list(&["Space Flight", "Satellites", "Superconductor"]),
        interests,
        negotiations: NegotiationPolicy {
            aid_surplus_percent: 25,
            maximum_aid: 200,
            map_minimum_tiles: 8,
            peace_income_horizon: 6,
            peace_visible_force_ratio: 2,
            peace_force_value: 10,
            maximum_peace_value: 500,
        },
        clauses: ClausePolicy { ask_turns: 30 },
    }
}

pub fn default_vassalage() -> VassalageCatalog {
    VassalageCatalog {
        required_technology: "Feudalism".to_owned(),
        voluntary_minimum_turns: 10,
        independence_size_percent: 50,
        retained_land_percent: 50,
        negotiation_cooldown_turns: 10,
        submission_force_ratio: 3,
        minimum_peace_value: 100,
        maximum_protection_pressure_percent: 150,
    }
}

#[cfg(test)]
mod technology_name_tests {
    use super::*;
    use crate::rules::Tech;

    /// Policy lists match `Tech::name()` exactly, so a name that is not a Civ III
    /// advance would silently never match. Every listed name must be real.
    #[test]
    fn diplomacy_policy_names_only_civ3_advances() {
        let policy = default_diplomacy();
        let names = policy
            .victory_technologies
            .iter()
            .chain(policy.interests.values().flatten());
        for name in names {
            let tech = Tech::from_name(name)
                .unwrap_or_else(|| panic!("{name:?} is not a Civ III advance"));
            assert_eq!(tech.name(), name, "use the advance's display name");
        }
    }
}
