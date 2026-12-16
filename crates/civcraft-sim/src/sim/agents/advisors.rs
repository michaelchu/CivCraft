//! AI advisor scoring used to choose city improvements, research, defense, and spending.

use crate::sim::CityId;
mod advisor_buildings;
mod advisor_defenders;
mod advisor_gold;
mod advisor_pop_rush;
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
use crate::sim::{
    BARBARIANS, Building, City, POWER_FACTOR, Production, Simulation, Tech, UnitKind,
};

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
    #[allow(dead_code)] // Direct parity helper used by unit tests and focused tests.
    fn wonder_build_choice(&mut self, city: &City) -> Option<AiBuildChoice> {
        let wonder_city = self.ai_wonder_city(city.owner);
        self.wonder_build_choice_with_wonder_city(city, wonder_city)
    }

    fn wonder_build_choice_with_wonder_city(
        &mut self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice> {
        if wonder_city != Some(city.id) {
            return None;
        }
        let candidates: Vec<_> = Building::all()
            .filter(|building| {
                matches!(
                    building.data().genus,
                    Genus::GreatWonder | Genus::SmallWonder
                ) && self.building_blocker(city, *building).is_none()
                    && !(building.data().genus == Genus::SmallWonder
                        && self.cities.iter().any(|other| {
                            other.owner == city.owner && other.has_building(*building)
                        }))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let city_index = self
            .cities
            .iter()
            .position(|candidate| candidate.id == city.id)
            .unwrap();
        let owned_indices: Vec<usize> = self
            .cities
            .iter()
            .enumerate()
            .filter(|(_, owned)| owned.owner == city.owner)
            .map(|(idx, _)| idx)
            .collect();
        let baseline_outputs: Vec<f64> = owned_indices
            .iter()
            .map(|&idx| self.advisor_city_output_exact(&self.cities[idx], None))
            .collect();
        let baseline_move_rates: Vec<(usize, i32)> = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, unit)| unit.owner == city.owner)
            .map(|(idx, unit)| (idx, self.unit_move_rate(unit)))
            .collect();
        candidates
            .into_iter()
            .filter_map(|building| {
                // Freeciv applies Builder to building_advisor_choose's
                // improvement choice, not to the separate wonder helper.
                let want = self.projected_wonder_want_in_place(
                    city_index,
                    city,
                    building,
                    &owned_indices,
                    &baseline_outputs,
                    &baseline_move_rates,
                );
                (want > 0.0).then_some(AiBuildChoice {
                    production: Production::Building(building),
                    want: want.min(DOMESTIC_WANT_MAX),
                })
            })
            .max_by(|a, b| a.want.total_cmp(&b.want))
    }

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

    #[allow(dead_code)] // Direct parity helper used by focused tests.
    fn domestic_build_choice(&self, city: &City) -> Option<AiBuildChoice> {
        self.domestic_build_choice_with_wonder_city(city, self.ai_wonder_city(city.owner))
    }

    fn domestic_build_choice_with_wonder_city(
        &self,
        city: &City,
        wonder_city: Option<CityId>,
    ) -> Option<AiBuildChoice> {
        let wonder_city = wonder_city == Some(city.id);
        let forecast = self.city_forecast(city);
        let base_output = self.advisor_city_output_from_forecast(city, &forecast);
        Building::all()
            .filter(|building| {
                building.data().genus == Genus::Improvement
                    && self.building_blocker(city, *building).is_none()
            })
            .filter_map(|building| {
                let want = (self.domestic_improvement_want_with_forecast(
                    city,
                    building,
                    &forecast,
                    base_output,
                ) as f32
                    / if wonder_city { 5.0 } else { 1.0 }
                    * crate::sim::ai_traits::builder_building_want_factor())
                    as f64;
                (want > 0.0).then_some(AiBuildChoice {
                    production: Production::Building(building),
                    want: want.min(DOMESTIC_WANT_MAX),
                })
            })
            .max_by(|a, b| a.want.total_cmp(&b.want))
    }

    pub(in crate::sim) fn space_production_want(&self, city: &City, building: Building) -> f64 {
        self.space_production_want_with_wonder_city(city, building, self.ai_wonder_city(city.owner))
    }

    fn space_production_want_with_wonder_city(
        &self,
        city: &City,
        building: Building,
        wonder_city: Option<CityId>,
    ) -> f64 {
        if !self.victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace) {
            return 0.0;
        }
        // advdata.c chooses the first player on tied manufacturing/tech scores.
        let leader = |score: &dyn Fn(usize) -> i32| {
            (0..self.players.len())
                .fold(None, |best: Option<(usize, i32)>, owner| {
                    let value = score(owner);
                    if best.is_none_or(|(_, old)| value > old) {
                        Some((owner, value))
                    } else {
                        best
                    }
                })
                .map(|(owner, _)| owner)
        };
        let manufacturing = leader(&|owner| {
            self.cities
                .iter()
                .filter(|candidate| candidate.owner == owner)
                .map(|candidate| self.city_forecast(candidate).shield_surplus())
                .sum()
        });
        let technology = leader(&|owner| {
            Tech::all()
                .filter(|&tech| self.has_tech(owner, tech))
                .count() as i32
                + self.players[owner].future_techs * 5 / 2
        });
        let competitive = manufacturing == Some(city.owner) || technology == Some(city.owner);
        if building == Building::APOLLO_PROGRAM {
            // daieffects.c EFT_ENABLE_SPACE; unlike parts Apollo gets base 10.
            return if competitive { 160.0 } else { 10.0 };
        }
        let race_started = self
            .space_race
            .ships()
            .iter()
            .enumerate()
            .any(|(owner, ship)| owner != BARBARIANS && self.player_alive(owner) && ship.started());
        if !competitive && !race_started {
            return 0.0;
        }
        let base = if wonder_city == Some(city.id) {
            120.0
        } else {
            210.0
        };
        let started = self.space_race.ship(city.owner).started();
        // daieffects.c lowers space priority in the wonder city, and
        // daicity.c then divides every non-wonder building want by five.
        let want = base * if started { 3.0 } else { 1.0 };
        want / if base == 120.0 { 5.0 } else { 1.0 }
    }

    pub(in crate::sim) fn offensive_production(&self, city: &City) -> Option<UnitKind> {
        self.offensive_build_choice(city)
            .map(|choice| match choice.production {
                Production::Unit(kind) => kind,
                Production::Building(_) => unreachable!(),
            })
    }

    fn offensive_build_choice(&self, city: &City) -> Option<AiBuildChoice> {
        self.offensive_advice(city).0
    }
}

#[cfg(test)]
mod tests;
