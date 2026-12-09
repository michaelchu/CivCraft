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
    /// A kill only counts toward a Leader when the loser's strength is at least
    /// this percentage of the winner's, so weak units cannot be farmed.
    pub min_victory_strength_percent: i32,
    /// Chance per first-in-the-world technology of a Scientific Great Leader,
    /// and the higher chance for a civilization with the scientific trait.
    /// Community-documented (forum posts), not from official documentation.
    pub scientific_leader_percent: i32,
    pub scientific_leader_trait_percent: i32,
}

pub struct NativeVillageRules {
    pub barbarian_onset_turn: i32,
    pub outcomes: Vec<NativeVillageOutcome>,
    pub map_reveal_radius_squared: i32,
}

pub struct NativeVillageOutcome {
    pub weight: i32,
    pub reward: NativeVillageReward,
}

pub enum NativeVillageReward {
    Gold { amount: i32 },
    Technology,
    Reinforcements,
    Barbarians,
    Settlement,
    Map,
}

impl NativeVillageRules {
    pub fn total_weight(&self) -> i32 {
        self.outcomes.iter().map(|outcome| outcome.weight).sum()
    }

    pub fn reward_at(&self, mut roll: i32) -> &NativeVillageReward {
        for outcome in &self.outcomes {
            if roll < outcome.weight {
                return &outcome.reward;
            }
            roll -= outcome.weight;
        }
        unreachable!("village roll must be below the validated total weight")
    }

    pub(super) fn validate(&self) -> Result<(), &'static str> {
        if self.outcomes.is_empty() || self.map_reveal_radius_squared < 0 {
            return Err("village outcomes need rewards and a nonnegative reveal radius");
        }
        let mut total = 0_i32;
        for outcome in &self.outcomes {
            if outcome.weight <= 0 {
                return Err("village outcome weights must be positive");
            }
            total = total
                .checked_add(outcome.weight)
                .ok_or("village weight total overflows")?;
            if matches!(outcome.reward, NativeVillageReward::Gold { amount } if amount < 0) {
                return Err("village gold must be nonnegative");
            }
        }
        Ok(())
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
                min_victory_strength_percent: 50,
                scientific_leader_percent: 3,
                scientific_leader_trait_percent: 5,
            },
            villages: NativeVillageRules {
                barbarian_onset_turn: 60,
                map_reveal_radius_squared: 30,
                outcomes: vec![
                    NativeVillageOutcome {
                        weight: 1,
                        reward: NativeVillageReward::Gold { amount: 25 },
                    },
                    NativeVillageOutcome {
                        weight: 3,
                        reward: NativeVillageReward::Gold { amount: 50 },
                    },
                    NativeVillageOutcome {
                        weight: 1,
                        reward: NativeVillageReward::Gold { amount: 100 },
                    },
                    NativeVillageOutcome {
                        weight: 3,
                        reward: NativeVillageReward::Technology,
                    },
                    NativeVillageOutcome {
                        weight: 2,
                        reward: NativeVillageReward::Reinforcements,
                    },
                    NativeVillageOutcome {
                        weight: 1,
                        reward: NativeVillageReward::Barbarians,
                    },
                    NativeVillageOutcome {
                        weight: 1,
                        reward: NativeVillageReward::Settlement,
                    },
                    NativeVillageOutcome {
                        weight: 2,
                        reward: NativeVillageReward::Map,
                    },
                ],
            },
            citizens: NativeCitizenRules {
                partisan_unit: "guerilla".to_owned(),
                nationality: true,
                partisans_pct: 75,
            },
        };
        catalog
            .villages
            .validate()
            .expect("native village outcomes must be valid");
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
