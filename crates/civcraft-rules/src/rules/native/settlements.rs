//! Settlement AI, Great Leader, village and barbarian rules.

use super::{OnceLock, units};

pub struct SettlementCatalog {
    pub barbarians: NativeBarbarianUnits,
    pub ai: NativeSettlementAi,
    pub great_leader: NativeGreatLeaderRules,
    pub villages: NativeVillageRules,
}

pub struct NativeBarbarianUnits {
    pub basic_unit: String,
    pub advanced_unit: String,
    pub sea_unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeSettlementAi {
    pub wonder_city_min_cities: i32,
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
                wonder_city_min_cities: 3,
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
        };
        for id in [
            &catalog.barbarians.basic_unit,
            &catalog.barbarians.advanced_unit,
            &catalog.barbarians.sea_unit,
        ] {
            assert!(
                units().units.iter().any(|unit| unit.id == *id),
                "native settlement policy references unknown unit {id:?}"
            );
        }
        catalog
    })
}

/// Conquests RULE settlement tiers and BLDG defense. Only the strongest
/// building counts. The Great Wall provides the same coverage as Walls.
pub fn settlement_defense(size: i32, walls: bool, civil_defense: bool) -> i32 {
    let population = match size {
        ..=6 => 0,
        7..=12 => 50,
        _ => 100,
    };
    population
        + if civil_defense || (size <= 6 && walls) {
            50
        } else {
            0
        }
}
