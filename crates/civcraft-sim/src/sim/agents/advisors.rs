//! AI advisor scoring used to choose city improvements, research, defense, and spending.

use crate::sim::CityId;
mod advisor_buildings;
mod advisor_defenders;
mod advisor_gold;
mod advisor_production;
mod advisor_research;
mod advisor_threats;
pub(in crate::sim) use advisor_threats::advisor_wall_value;
mod caches;
pub(in crate::sim) use caches::AdvisorCaches;
mod city_advice;
pub(in crate::sim) use city_advice::{CityAdvice, CityAdvisorMemo};
mod planning;
#[cfg(test)]
use advisor_buildings::DefenseEffectContext;
pub(in crate::sim) use planning::GuardDangerCache;

use crate::sim::unit_catalog::UnitFlag;
use crate::sim::{Building, City, Production, Simulation, Tech, UnitKind};

use crate::rules::{Genus, Requirement};

const FOOD_WEIGHT: i32 = 30;
const SHIELD_WEIGHT: i32 = 17;
const TRADE_WEIGHT: i32 = 18;

#[derive(Clone, Copy, Debug)]
pub struct AiBuildChoice {
    pub production: Production,
    pub want: f64,
}

pub(in crate::sim) const DOMESTIC_WANT_MAX: f64 = 750.075;
pub(in crate::sim) const MILITARY_EMERGENCY_WANT: f64 = 1000.1;

#[derive(Clone, Copy)]
pub(in crate::sim) struct GuardCityAssessment {
    pub(in crate::sim) danger: i32,
    pub(in crate::sim) urgency: i32,
    pub(in crate::sim) grave: i32,
    pub(in crate::sim) defense: i32,
    pub(in crate::sim) defense_igwall: i32,
}

impl Simulation {
    pub(in crate::sim) fn ai_wonder_city(&self, owner: usize) -> Option<CityId> {
        self.trace
            .count_operation("advisor.wonder_city_searches", 1);
        let owned: Vec<_> = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .collect();
        // CivCraft extension: the catalog has no Help Wonder unit, so Freeciv
        // would let a lone capital become the wonder city and divide its
        // founder want. Leave the first cities to expansion instead.
        let minimum =
            crate::rules::engine_rules::SettlementAiSettings::campaign().wonder_city_min_cities;
        if owned.len() < usize::try_from(minimum).unwrap_or(0) {
            return None;
        }
        // advbuilding.c keeps a productive, legal wonder already under way.
        // The cheap production test runs first so the city forecast is only
        // built for cities that are actually building a legal wonder.
        if let Some(city) = owned.iter().find(|city| {
            matches!(city.production, Production::Building(building)
                if matches!(building.data().genus, Genus::GreatWonder | Genus::SmallWonder)
                    && self.building_blocker(city, building).is_none())
                && self.city_forecast(city).build_rate(city, city.production) > 0
        }) {
            return Some(city.id);
        }
        if owned.is_empty() {
            return None;
        }
        let mut best = None;
        let mut best_value = 0;
        for &city in &owned {
            // dai_consider_wonder_city: only grave danger (a unit that can
            // take the city, or carry one that can, within a turn) bars it.
            // A bomber in range or a ship offshore does not.
            if self.city_has_grave_danger(city) {
                continue;
            }
            let mut value = self.city_forecast(city).shield_surplus() + city.engineer_output();
            if self
                .map_wrap
                .eight_way_neighbors(city.x, city.y)
                .any(|(x, y)| self.tile(x, y).terrain.is_water())
            {
                value /= 2;
            }
            if value > best_value {
                best = Some(city.id);
                best_value = value;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests;
