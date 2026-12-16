//! Settlement AI, Great Leader, village, barbarian and citizen rules.

use super::{OnceLock, units};

pub struct SettlementCatalog {
    pub barbarians: NativeBarbarianUnits,
    pub ai: NativeSettlementAi,
    pub great_leader: NativeGreatLeaderRules,
    pub villages: NativeVillageRules,
    pub citizens: NativeCitizenRules,
}

pub struct NativeBarbarianUnits {
    pub basic_unit: String,
    pub advanced_unit: String,
    pub sea_unit: String,
}

pub struct NativeCitizenRules {
    pub partisan_unit: String,
    pub nationality: bool,
    pub partisans_pct: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeSettlementAi {
    pub food_priority: i32,
    pub shield_priority: i32,
    pub trade_priority: i32,
    pub research_priority_percent: i32,
    pub no_research_priority: i32,
    pub growth_priority: i32,
    pub growth_potential_deemphasis: i32,
    pub preferred_land_tiles_per_city: i32,
    pub expansion_cost_priority: i32,
    pub free_expansion_cities: i32,
    pub growth_food_threshold: i32,
    pub perfection: i32,
    pub good_enough: i32,
    pub discount_period: i32,
    pub defense_emphasis: i32,
    pub naval_emphasis: i32,
    pub wonder_city_min_cities: i32,
    pub wonder_city_pop_founder_divisor: i32,
    pub wonder_city_other_founder_divisor: i32,
    pub expansionist_trait_baseline: i32,
    pub ferry_cost_divisor: i32,
    pub ferry_tech_want: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeGreatLeaderRules {
    pub cities_per_army: usize,
    pub attack_denominator: i32,
    pub attack_heroic_epic_denominator: i32,
    pub defense_denominator: i32,
    pub defense_heroic_epic_denominator: i32,
    /// Chance per first-in-the-world technology of a Scientific Great Leader,
    /// and the higher chance for a civilization with the scientific trait.
    /// Community-documented (forum posts), not from official documentation.
    pub scientific_leader_percent: i32,
    pub scientific_leader_trait_percent: i32,
}

pub struct NativeVillageRules {
    // Cumulative upper bounds. Each row divides twenty equiprobable draws.
    thresholds: [[i32; 6]; 9],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeVillageReward {
    City,
    Technology,
    Gold,
    Settler,
    Map,
    Reinforcements,
    Barbarians,
    Deserted,
}

impl NativeVillageRules {
    /// Conquests 0x567740. Ineligible results are drawn again by the caller.
    pub fn reward_at(
        &self,
        difficulty: crate::rules::game_rules::Difficulty,
        expansionist: bool,
        roll: i32,
    ) -> NativeVillageReward {
        use NativeVillageReward::*;
        assert!((0..20).contains(&roll));
        let row = difficulty as usize + usize::from(!expansionist);
        let rewards = [City, Technology, Gold, Settler, Map, Reinforcements];
        self.thresholds[row]
            .iter()
            .position(|&upper| roll < upper)
            .map(|i| rewards[i])
            .unwrap_or(if row == 0 { Deserted } else { Barbarians })
    }
}

pub fn settlements() -> &'static SettlementCatalog {
    static CATALOG: OnceLock<SettlementCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let catalog = SettlementCatalog {
            barbarians: NativeBarbarianUnits {
                basic_unit: "warrior".to_owned(),
                advanced_unit: "horseman".to_owned(),
                sea_unit: "galley".to_owned(),
            },
            ai: NativeSettlementAi {
                food_priority: 30,
                shield_priority: 17,
                trade_priority: 18,
                research_priority_percent: 120,
                no_research_priority: 1,
                growth_priority: 45,
                growth_potential_deemphasis: 4,
                preferred_land_tiles_per_city: 14,
                expansion_cost_priority: 400,
                free_expansion_cities: 3,
                growth_food_threshold: 2,
                perfection: 3,
                good_enough: 250,
                discount_period: 24,
                defense_emphasis: 20,
                naval_emphasis: 20,
                wonder_city_min_cities: 3,
                wonder_city_pop_founder_divisor: 5,
                wonder_city_other_founder_divisor: 2,
                expansionist_trait_baseline: 50,
                ferry_cost_divisor: 3,
                ferry_tech_want: 500,
            },
            great_leader: NativeGreatLeaderRules {
                cities_per_army: 4,
                attack_denominator: 16,
                attack_heroic_epic_denominator: 12,
                defense_denominator: 32,
                defense_heroic_epic_denominator: 24,
                scientific_leader_percent: 3,
                scientific_leader_trait_percent: 5,
            },
            villages: NativeVillageRules {
                // 0x7497b8–0x749890, transposed into difficulty rows.
                thresholds: [
                    [2, 9, 12, 15, 17, 19],
                    [2, 8, 11, 14, 16, 18],
                    [2, 7, 9, 11, 13, 15],
                    [1, 5, 7, 9, 11, 13],
                    [1, 4, 6, 8, 10, 12],
                    [1, 3, 4, 5, 6, 7],
                    [0, 1, 2, 3, 4, 5],
                    [0, 0, 1, 1, 2, 3],
                    [0, 0, 0, 0, 1, 2],
                ],
            },
            citizens: NativeCitizenRules {
                partisan_unit: "guerilla".to_owned(),
                nationality: true,
                partisans_pct: 75,
            },
        };
        for id in [
            &catalog.barbarians.basic_unit,
            &catalog.barbarians.advanced_unit,
            &catalog.barbarians.sea_unit,
            &catalog.citizens.partisan_unit,
        ] {
            assert!(
                units().units.iter().any(|unit| unit.id == *id),
                "native settlement policy references unknown unit {id:?}"
            );
        }
        catalog
    })
}
