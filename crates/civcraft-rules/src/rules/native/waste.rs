//! Civ III Conquests corruption (commerce) and waste (shields).
//!
//! The formula is the original program's, in its own integer order: optimal
//! cities at `0x573ab0` and one city's loss at `0x4b8140` (ECO-01 to ECO-09,
//! ECO-19, ECO-20 and ECO-43 in docs/CIV3_RULES_AUDIT.md). Its numbers come
//! from `conquests.biq`: the GOVT corruption class
//! ([`super::NativeGovernment::corruption`]), the WSIZ optimal city counts and
//! the DIFF percentage of optimal cities. See AGENTS.md, "Corruption and
//! waste". Do not tune these without asking the owner.
//!
//! Every division drops the remainder.

use super::CorruptionClass;
use crate::rules::game_rules::{CIV3_DEFAULT_DIFFICULTY, Difficulty};

/// A nation's optimal number of cities, before the buildings of the city whose
/// loss is being worked out.
#[derive(Clone, Copy, Debug)]
pub struct OptimalCities {
    /// WSIZ `optimalNumberOfCities` for the map size.
    pub base: i32,
    pub class: CorruptionClass,
    /// The nation's Forbidden Palace, and its Secret Police HQ while the
    /// government supports one.
    pub small_wonders: i32,
    pub commercial: bool,
    /// Computer players get a bonus for the game's difficulty, but always the
    /// percentage of the RULE default one.
    pub computer: bool,
    /// The game's difficulty.
    pub difficulty: Difficulty,
}

impl OptimalCities {
    pub const fn count(self) -> i32 {
        let base = self.base;
        let per_wonder = match self.class {
            CorruptionClass::Communal => 3 * base * self.small_wonders,
            _ => 3 * base * self.small_wonders / 8,
        };
        let commercial = if self.commercial { base / 4 } else { 0 };
        let class = match self.class {
            CorruptionClass::Minimal | CorruptionClass::Nuisance => base / 8,
            CorruptionClass::Problematic => base / 16,
            CorruptionClass::Rampant | CorruptionClass::Catastrophic => 0,
            CorruptionClass::Communal => 2 * base,
        };
        let (computer, percent) = if self.computer {
            let bonus = match self.difficulty {
                Difficulty::Chieftain | Difficulty::Warlord | Difficulty::Regent => 0,
                Difficulty::Monarch => base / 8,
                Difficulty::Emperor => base / 4,
                Difficulty::Demigod | Difficulty::Deity | Difficulty::Sid => base / 2,
            };
            (bonus, CIV3_DEFAULT_DIFFICULTY.optimal_city_percent())
        } else {
            (0, self.difficulty.optimal_city_percent())
        };
        let count = (base + per_wonder + commercial + class + computer) * percent / 100;
        if count < 1 { 1 } else { count }
    }
}

/// What decides how much of an output one city loses.
#[derive(Clone, Copy, Debug)]
pub struct CityWaste {
    pub class: CorruptionClass,
    /// WSIZ `optimalNumberOfCities` for the map size.
    pub base_optimal: i32,
    /// [`OptimalCities::count`] for the nation.
    pub optimal: i32,
    /// A quarter of the map's width plus height, counting both columns of the
    /// staggered grid in the width.
    pub reference_distance: i32,
    /// Distance to the capital or the nearest of the nation's
    /// [`OptimalCities::small_wonders`].
    pub distance: i32,
    /// Roads, Harbors or Airports join the city to the capital.
    pub linked: bool,
    /// The nation's cities closer to the capital, the capital included.
    pub closer_cities: i32,
    /// All the nation's cities.
    pub cities: i32,
    /// BLDG `reducesCorruption` buildings here (Courthouse, Police Station).
    pub reducers: i32,
    pub capital: bool,
    /// Holds one of the nation's [`OptimalCities::small_wonders`].
    pub small_wonder: bool,
    /// Celebrates We Love the King Day; counts for shields only.
    pub celebrating: bool,
}

/// The share of an output a city loses, worked out once for all amounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputLoss {
    /// A nation without a capital loses nothing.
    Nothing,
    /// Catastrophic corruption takes it all, in the capital too.
    Everything,
    Share {
        optimal: i64,
        rank: i64,
        distance: i64,
        reference_distance: i64,
        /// The most that can be lost, in tenths of the output.
        cap_tenths: i64,
    },
}

impl CityWaste {
    pub fn loss(self) -> OutputLoss {
        if self.class == CorruptionClass::Catastrophic {
            return OutputLoss::Everything;
        }
        let base = self.base_optimal;
        let reducers = self.reducers + if self.capital { 10 } else { 0 };
        let celebration = i32::from(self.celebrating);
        let optimal = self.optimal + base * reducers / 4 + celebration * (base / 4);
        // A small wonder's extra weight does not raise the optimal number.
        let reducers = reducers + if self.small_wonder { 7 } else { 0 };

        let reference = self.reference_distance.max(2);
        let mut distance = match self.class {
            CorruptionClass::Minimal => 3 * self.distance / 4,
            CorruptionClass::Nuisance | CorruptionClass::Problematic => self.distance,
            CorruptionClass::Rampant | CorruptionClass::Catastrophic => 3 * self.distance / 2,
            CorruptionClass::Communal => reference / 4,
        };
        if !self.linked {
            distance = 5 * distance / 4;
        }
        distance = distance.clamp(2, reference);
        for _ in 0..reducers + celebration {
            distance = (distance + 1) / 2;
        }

        let rank = match self.class {
            CorruptionClass::Communal => self.cities / 2,
            _ => self.closer_cities,
        };
        let rank = if rank < optimal {
            rank
        } else {
            2 * rank - optimal
        };
        OutputLoss::Share {
            optimal: optimal.into(),
            rank: rank.into(),
            distance: distance.into(),
            reference_distance: reference.into(),
            cap_tenths: (9 - reducers).max(0).into(),
        }
    }
}

impl OutputLoss {
    /// How much of `output` is lost with `policemen` at work.
    pub fn of(self, output: i32, policemen: i32) -> i32 {
        if output <= 0 {
            return 0;
        }
        let gross = i64::from(output);
        match self {
            Self::Nothing => 0,
            Self::Everything => output,
            Self::Share {
                optimal,
                rank,
                distance,
                reference_distance,
                cap_tenths,
            } => {
                let by_rank = (rank * gross + 1) / 2;
                let whole = reference_distance * optimal;
                let loss =
                    (reference_distance * by_rank + distance * gross * optimal + whole / 2) / whole;
                // The DIFF `corruptionPercent` scaling that follows is 100 at
                // every difficulty.
                (loss - i64::from(policemen))
                    .max(0)
                    .min(gross * cap_tenths / 10) as i32
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::game_rules::CIV3_WORLD_SIZES;
    use CorruptionClass::{Catastrophic, Communal, Minimal, Nuisance, Problematic, Rampant};

    /// A human nation at Regent with no Commercial trait or small wonder.
    fn nation(class: CorruptionClass) -> OptimalCities {
        OptimalCities {
            base: 20,
            class,
            small_wonders: 0,
            commercial: false,
            computer: false,
            difficulty: Difficulty::Regent,
        }
    }

    /// The audit's worked example: Standard map, Regent, Monarchy, linked,
    /// distance 10 with five closer cities.
    fn example() -> CityWaste {
        CityWaste {
            class: Problematic,
            base_optimal: 20,
            optimal: nation(Problematic).count(),
            reference_distance: 50,
            distance: 10,
            linked: true,
            closer_cities: 5,
            cities: 12,
            reducers: 0,
            capital: false,
            small_wonder: false,
            celebrating: false,
        }
    }

    #[test]
    fn the_worked_example_loses_seven_and_four_with_a_courthouse() {
        assert_eq!(nation(Problematic).count(), 18);
        assert_eq!(example().loss().of(20, 0), 7);
        let reduced = |reducers| CityWaste {
            reducers,
            ..example()
        };
        assert_eq!(reduced(1).loss().of(20, 0), 4);
        assert_eq!(reduced(2).loss().of(20, 0), 3);
    }

    /// WSIZ 14, 17, 20, 28 and 36, at 90% with the Problematic `base / 16`.
    #[test]
    fn optimal_cities_for_every_map_size() {
        let counts = |class| {
            CIV3_WORLD_SIZES.map(|size| {
                OptimalCities {
                    base: size.optimal_cities,
                    ..nation(class)
                }
                .count()
            })
        };
        assert_eq!(counts(Rampant), [12, 15, 18, 25, 32]);
        assert_eq!(counts(Problematic), [12, 16, 18, 26, 34]);
        assert_eq!(counts(Nuisance), [13, 17, 19, 27, 36]);
        assert_eq!(counts(Minimal), counts(Nuisance));
        assert_eq!(counts(Communal), [37, 45, 54, 75, 97]);
    }

    /// Standard map, Monarchy, every difficulty in order.
    #[test]
    fn optimal_cities_by_difficulty_for_people_and_computers() {
        let counts = |computer| {
            Difficulty::ALL.map(|difficulty| {
                OptimalCities {
                    computer,
                    difficulty,
                    ..nation(Problematic)
                }
                .count()
            })
        };
        assert_eq!(counts(false), [21, 19, 18, 17, 16, 14, 12, 10]);
        assert_eq!(counts(true), [18, 18, 18, 20, 23, 27, 27, 27]);
    }

    #[test]
    fn wonders_and_the_commercial_trait_raise_the_optimal_number() {
        let with = |class, small_wonders, commercial| {
            OptimalCities {
                small_wonders,
                commercial,
                ..nation(class)
            }
            .count()
        };
        // (20 + 7 + 1) x 90%, then + 5 for Commercial.
        assert_eq!(with(Problematic, 1, false), 25);
        assert_eq!(with(Problematic, 1, true), 29);
        // (20 + 2 x 60 + 40) x 90%.
        assert_eq!(with(Communal, 2, false), 162);
    }

    #[test]
    fn a_missing_link_lengthens_the_distance_by_a_quarter() {
        let distance = |class, linked| {
            let city = CityWaste {
                class,
                linked,
                ..example()
            };
            match city.loss() {
                OutputLoss::Share { distance, .. } => distance,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(distance(Problematic, true), 10);
        assert_eq!(distance(Problematic, false), 12);
        assert_eq!(distance(Minimal, true), 7);
        assert_eq!(distance(Rampant, true), 15);
        // A quarter of the reference, whatever the distance.
        assert_eq!(distance(Communal, true), 12);
        assert_eq!(distance(Communal, false), 15);
    }

    #[test]
    fn a_city_past_the_optimal_number_counts_twice() {
        let rank = |class, closer_cities, cities| {
            let city = CityWaste {
                class,
                closer_cities,
                cities,
                ..example()
            };
            match city.loss() {
                OutputLoss::Share { rank, .. } => rank,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(rank(Problematic, 17, 30), 17);
        assert_eq!(rank(Problematic, 18, 30), 18);
        assert_eq!(rank(Problematic, 19, 30), 20);
        // Communal uses half the city count in every city.
        assert_eq!(rank(Communal, 9, 30), 15);
        assert_eq!(rank(Communal, 2, 41), 22);
    }

    #[test]
    fn caps_policemen_and_total_losses() {
        let far = CityWaste {
            distance: 50,
            closer_cities: 60,
            ..example()
        };
        assert_eq!(far.loss().of(20, 0), 18);
        // Policemen come off the uncapped loss, so they can change nothing.
        assert_eq!(far.loss().of(20, 1), 18);
        assert_eq!(example().loss().of(20, 1), 6);
        assert_eq!(example().loss().of(20, 9), 0);
        let wonder = CityWaste {
            small_wonder: true,
            ..far
        };
        assert_eq!(wonder.loss().of(20, 0), 4, "at most 20%");
        let capital = CityWaste {
            capital: true,
            distance: 0,
            closer_cities: 0,
            ..example()
        };
        assert_eq!(capital.loss().of(1_000, 0), 0);
        let anarchy = CityWaste {
            class: Catastrophic,
            ..capital
        };
        assert_eq!(anarchy.loss().of(20, 3), 20, "in the capital too");
        assert_eq!(OutputLoss::Nothing.of(20, 0), 0);
        assert_eq!(anarchy.loss().of(-4, 0), 0);
        // The city manager's search bounds reach this far.
        assert!(far.loss().of(i32::MAX, 0) > 0);
    }

    /// We Love the King Day halves the distance once and adds a quarter of the
    /// base optimal number.
    #[test]
    fn a_celebrating_city_wastes_less() {
        let party = CityWaste {
            celebrating: true,
            ..example()
        };
        assert_eq!(
            party.loss(),
            OutputLoss::Share {
                optimal: 23,
                rank: 5,
                distance: 5,
                reference_distance: 50,
                cap_tenths: 9,
            }
        );
    }
}
