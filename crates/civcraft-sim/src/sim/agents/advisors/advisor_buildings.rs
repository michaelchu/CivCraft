//! Advisor scoring for city buildings and wonders.

use super::{Building, City, Production, Requirement, SHIELD_WEIGHT, Simulation, Tech, UnitKind};
use crate::sim::Government;

pub(super) struct DefenseEffectContext {
    pub(super) capital: bool,
    pub(super) ocean_city: bool,
    pub(super) coastal: bool,
    pub(super) continent_threat: bool,
    pub(super) ocean_threat: bool,
    pub(super) invasions: bool,
}

impl Simulation {
    pub(super) fn building_happiness_want_with_luxury(
        &self,
        city: &City,
        building: Building,
        luxury: i32,
    ) -> f64 {
        // daieffects.c evaluates each active effect separately using the
        // candidate city's happiness, with its requirement range supplying c.
        let count = self.cities_owned_by(city.owner).count() as i32;
        let government = self.players[city.owner].government;
        let owns = |wonder| self.has_active_wonder(city.owner, wonder);
        let has = |other| city.has_building(other);
        let mut effects: Vec<(i32, i32, bool, i32)> = Vec::new();
        let mut content = |amount, cities| effects.push((amount, cities, false, 1));
        match building {
            Building::TEMPLE => {
                content(1, 1);
                if owns(Building::ORACLE) {
                    content(1, 1);
                }
            }
            Building::CATHEDRAL => {
                content(3, 1);
                if owns(Building::SISTINE_CHAPEL) {
                    content(3, 1);
                }
            }
            Building::HANGING_GARDENS | Building::CURE_FOR_CANCER => content(1, count),
            Building::SISTINE_CHAPEL if has(Building::CATHEDRAL) => content(3, count),
            // Civ III (owner decision 2026-12-11): 3 content in its own city.
            Building::MAUSOLEUM_OF_MAUSOLOS => content(3, 1),
            _ => {}
        }
        if building == Building::POLICE_STATION {
            effects.push((1, 1, true, 1));
            if government == Government::DEMOCRACY && !owns(Building::UNIVERSAL_SUFFRAGE) {
                effects.push((1, 1, true, 1));
            }
        }
        if building == Building::UNIVERSAL_SUFFRAGE {
            effects.push((1, count, true, 1));
            if building == Building::UNIVERSAL_SUFFRAGE
                && government == Government::DEMOCRACY
                && has(Building::POLICE_STATION)
            {
                effects.push((1, count, true, -1));
            }
        }
        if effects.is_empty() {
            return 0.0;
        }
        let (_, final_unhappy, _) = self.city_feelings(city, luxury);
        let max_converted = final_unhappy;
        let entertainers = city.entertainers();
        let supported = self
            .units
            .iter()
            .filter(|u| u.owner == city.owner && u.home_city == Some(city.id))
            .count() as i32;
        // CivCraft values broad happiness by the cities that can use it.
        // Count potential beneficiaries only for empire-wide effects.
        let relief = if effects
            .iter()
            .any(|&(_, cities, military, _)| cities > 1 && !military)
        {
            self.cities_owned_by(city.owner)
                .filter(|other| {
                    other.id != city.id
                        && (building != Building::SISTINE_CHAPEL
                            || other.has_building(Building::CATHEDRAL))
                })
                .map(|other| {
                    let forecast = self.city_forecast(other);
                    let (_, unhappy, _) = self.city_feelings(other, forecast.luxury);
                    unhappy + other.entertainers()
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        effects
            .into_iter()
            .map(|(amount, c, military, sign)| {
                let value = if military {
                    final_unhappy * amount * supported * 2 + c * (amount + 2).max(1)
                } else {
                    amount.min(max_converted + entertainers) * 35
                        + if c > 1 {
                            relief
                                .iter()
                                .map(|&need| need.min(amount) * 35)
                                .sum::<i32>()
                        } else {
                            0
                        }
                };
                f64::from(sign * value)
            })
            .sum()
    }

    pub(super) fn defense_effect_context(&self, city: &City) -> DefenseEffectContext {
        // advdata.c labels land AND ocean components, then records hostile
        // cities on continents and offensive sea-capable units on oceans.
        let continents = self.advisor_continent_labels();
        let oceans = self.ocean_labels();
        let city_index = self.map_wrap.index(city.x, city.y);
        let continent = continents[city_index];
        let ocean = oceans[city_index];
        let mut threatened_oceans = std::collections::BTreeSet::new();
        let continent_threat = continent > 0
            && self.cities.iter().any(|other| {
                self.advisor_player_dangerous(city.owner, other.owner)
                    && continents[self.map_wrap.index(other.x, other.y)] == continent
            });
        let mut invasions = false;
        for unit in self
            .units
            .iter()
            .filter(|unit| self.advisor_player_dangerous(city.owner, unit.owner))
        {
            // advruleset derives move domains from native terrain. Air,
            // and Missile are native on both land and ocean.
            if !unit.kind.is_naval() && !unit.kind.is_aircraft() {
                continue;
            }
            if unit.kind.can_occupy_city()
                || unit.kind.can_carry(UnitKind::Warrior)
                || unit.kind.can_carry(UnitKind::Guerilla)
            {
                invasions = true;
            }
            if unit.kind.stats().attack > 1 {
                let label = oceans[self.map_wrap.index(unit.x, unit.y)];
                if label > 0 {
                    threatened_oceans.insert(label);
                } else {
                    for (x, y) in self.map_wrap.eight_way_neighbors(unit.x, unit.y) {
                        let label = oceans[self.map_wrap.index(x, y)];
                        if label > 0 {
                            threatened_oceans.insert(label);
                        }
                    }
                }
            }
        }
        let coastal = self
            .map_wrap
            .eight_way_neighbors(city.x, city.y)
            .any(|(x, y)| oceans[self.map_wrap.index(x, y)] > 0);
        let ocean_threat = if ocean > 0 {
            threatened_oceans.contains(&ocean)
        } else {
            self.map_wrap
                .eight_way_neighbors(city.x, city.y)
                .any(|(x, y)| {
                    let label = oceans[self.map_wrap.index(x, y)];
                    label > 0 && threatened_oceans.contains(&label)
                })
        };
        DefenseEffectContext {
            capital: city.has_building(Building::PALACE)
                || city.has_building(Building::FORBIDDEN_PALACE),
            ocean_city: ocean > 0,
            coastal,
            continent_threat,
            ocean_threat,
            invasions,
        }
    }

    /// daieffects.c `dai_effect_value` for one `Defend_Bonus` row of
    /// `amount` percent, whose unit-class requirements admit land-capable
    /// (`land`) and/or sea-capable (`sea`) classes.
    pub(super) fn native_defense_effect_value(
        context: &DefenseEffectContext,
        amount: i32,
        land: bool,
        sea: bool,
    ) -> f32 {
        // Each row supplies its own amount and city range c1. Keep integer
        // divisions before each adv_want (float) addition.
        let mut value = 0.0_f32;
        if sea {
            if context.ocean_city {
                value += if context.ocean_threat {
                    amount / 6
                } else {
                    amount / 25
                } as f32;
            } else if context.ocean_threat {
                value += (amount / 6) as f32;
            }
        }
        value += (amount / 25 + i32::from(context.invasions) - 1) as f32;
        if (context.capital || land)
            && (context.continent_threat || context.capital || context.invasions && context.coastal)
        {
            value += if context.continent_threat {
                amount * 4 / 5
            } else {
                amount / (18 - i32::from(context.capital) * 6)
            } as f32;
        }
        // advruleset.c's igwall is false for every supported type: each
        // fails at least one mutually exclusive positive class-defense row.
        value
    }

    /// The SAM Battery has no DefendBonus row (AGENTS.md aircraft
    /// exception, Civ III); its one effect is the anti-air shot in
    /// `try_anti_aircraft_defense`, which Freeciv's AI has no effect type
    /// for. Value it as daieffects.c would value the Defend_Bonus that
    /// stops as many fixed-wing raids: the battery fires at (and so aborts)
    /// SAM_BATTERY_FIRE_PERCENT of runs, while a bonus of B percent leaves
    /// an attacker about 100 / (100 + B) of its odds, so the equivalent B is
    /// 100 * p / (100 - p), +100 for the 50% fire chance. That is one row,
    /// for the Air class only: the shot never touches Helicopters or
    /// missiles. Air units move over land and sea, so it reaches both.
    pub(super) fn sam_battery_defend_equivalent() -> i32 {
        use crate::sim::mobility::aviation::SAM_BATTERY_FIRE_PERCENT as FIRE;
        100 * FIRE / (100 - FIRE)
    }

    pub(in crate::sim) fn defensive_building_effect_want(
        &self,
        city: &City,
        building: Building,
    ) -> f64 {
        // Civil Defense protects settlements of every size.
        if !matches!(
            building,
            Building::CITY_WALLS
                | Building::CIVIL_DEFENSE
                | Building::COASTAL_DEFENSE
                | Building::SAM_BATTERY
        ) {
            return 0.0;
        }
        // Freeciv only weighs improvements the city can build at some point
        // (can_city_build_improvement_later); its AI never changes terrain,
        // so a missing coast or river (dai_cant_help_req) rules a building
        // out for good. Coastal Defense is worth nothing to an inland city.
        if building
            .data()
            .requirements
            .iter()
            .any(|&(requirement, present)| {
                present
                    && matches!(
                        requirement,
                        Requirement::River
                            | Requirement::FreshWater
                            | Requirement::Sea
                            | Requirement::Water
                    )
                    && !self.building_requirement_met(city, requirement, present, None)
            })
        {
            return 0.0;
        }
        let context = self.defense_effect_context(city);
        let mut value = 0.0_f32;
        if building == Building::SAM_BATTERY {
            value += Self::native_defense_effect_value(
                &context,
                Self::sam_battery_defend_equivalent(),
                true,
                true,
            );
        }
        // Compare actual combat bonuses so replacing existing protection
        // never earns credit twice.
        let gain = self.city_defense_with_building(city, Some(building))
            - self.city_defense_with_building(city, None);
        if gain > 0 {
            value += Self::native_defense_effect_value(&context, gain, true, true);
        }
        f64::from(value)
    }

    pub(in crate::sim) fn domestic_improvement_want(&self, city: &City, building: Building) -> f64 {
        let forecast = self.city_forecast(city);
        let base_output = self.advisor_city_output_from_forecast(city, &forecast);
        self.domestic_improvement_want_with_forecast(city, building, &forecast, base_output)
    }

    pub(super) fn domestic_improvement_want_with_forecast(
        &self,
        city: &City,
        building: Building,
        forecast: &crate::sim::economy::CityForecast,
        base_output: f64,
    ) -> f64 {
        let mut improved = city.clone();
        improved.buildings.push(building);
        // daicity.c: base_want measures weighted output with the building added.
        // Happiness is valued separately, rather than valuing all disorder losses.
        let mut want = self.advisor_city_output_exact(&improved, None) - base_output
            + f64::from(self.building_growth_value(
                city,
                &improved,
                forecast.food - city.food_eaten(),
            ))
            + self.building_happiness_want_with_luxury(city, building, forecast.luxury)
            + if building == Building::SAM_BATTERY
                && !self
                    .units
                    .iter()
                    .any(|u| u.owner != city.owner && u.kind.is_aircraft() && city.owner != u.owner)
            {
                0.0
            } else {
                self.defensive_building_effect_want(city, building)
            };
        // daieffects.c values veteran construction as (3*c + affected)
        // and full healing as (5*c + affected), once per class effect.
        want += f64::from(match building {
            Building::BARRACKS => {
                let land = self
                    .units_owned_by(city.owner)
                    .filter(|unit| !unit.kind.is_naval() && !unit.kind.is_aircraft())
                    .count() as i32;
                8 + 2 * land
            }
            // Sea and Trireme each have distinct veteran/healing effects.
            Building::HARBOR => {
                let naval = self
                    .units_owned_by(city.owner)
                    .filter(|unit| unit.kind.is_naval())
                    .count() as i32;
                16 + 2 * naval
            }
            // Air, Helicopter, Missile veteran; Air/Helicopter healing; airlift.
            Building::AIRPORT => {
                let mut land = 0;
                let mut aircraft = 0;
                let mut missiles = 0;
                for unit in self.units_owned_by(city.owner) {
                    land += i32::from(!unit.kind.is_naval() && !unit.kind.is_aircraft());
                    aircraft += i32::from(unit.kind.is_aircraft());
                    missiles += i32::from(matches!(
                        unit.kind,
                        UnitKind::CruiseMissile | UnitKind::TacticalNuke | UnitKind::ICBM
                    ));
                }
                19 + 2 * aircraft - missiles + 1 + land.min(13)
            }
            _ => 0,
        });
        self.adjust_building_want_with_surplus(city, building, want, forecast.shield_surplus())
    }

    fn adjust_building_want_with_surplus(
        &self,
        city: &City,
        building: Building,
        mut want: f64,
        surplus: i32,
    ) -> f64 {
        let surplus = surplus.max(0) + city.engineer_output();
        let cost = self.trait_production_cost(city.owner, Production::Building(building));
        want -= f64::from(cost / (surplus * 10 + 1));
        if city.production.class() != Production::Building(building).class() {
            want -= f64::from(city.shields * SHIELD_WEIGHT) / 15.0;
        }
        for &(requirement, present) in building.data().obsolete {
            if let (Requirement::Tech(index), true) = (requirement, present) {
                let remaining = self
                    .shared_research_path(city.owner, Tech(index))
                    .len()
                    .max(1);
                want -= want / remaining as f64;
            }
        }
        want
    }
}
