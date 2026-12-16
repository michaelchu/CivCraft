//! Assign the empire's space projects once per production-advice pass.

use super::super::ai_strategy;
use super::Simulation;
use crate::sim::CityId;
use crate::sim::{Building, Production, buildings, spaceship};
use std::collections::BTreeMap;

impl Simulation {
    pub(in crate::sim) fn space_production_plan(
        &self,
        owner: usize,
    ) -> Option<BTreeMap<CityId, Building>> {
        let ship = self.space_race.ship(owner);
        if ship.complete() || !self.ai_space_commitment(owner) {
            return None;
        }
        let mut sites: Vec<_> = self
            .cities_owned_by(owner)
            .filter_map(|city| {
                let output = self.city_forecast(city);
                let shields = output.shield_surplus() + city.engineer_output();
                // An enemy at war a turn away rules a site out. A distrusted
                // neighbour at peace only makes it a poorer one: its army can
                // sit on the border indefinitely, and would otherwise stall
                // the space race for the whole peace.
                (!output.disorder && shields >= 4 && !self.city_has_wartime_grave_danger(city))
                    .then(|| {
                        let exposed = self.city_has_grave_danger(city)
                            || self.advisor_guard_city_assessment(city).urgency > 1;
                        (city, shields, exposed)
                    })
            })
            .collect();
        // After Apollo, a slower city may be the only one with the resources
        // for a particular part, even if other cities are much more productive.
        if !self.space_race.apollo_completed() && !ship.started() {
            sites.retain(|&(_, shields, _)| shields >= ai_strategy::space_min_city_shields());
        }
        // A modest guard concern is a preference for safer sites. The
        // production advisor still reserves real defense emergencies first.
        sites.sort_by_key(|&(city, shields, urgent)| (urgent, std::cmp::Reverse(shields), city.id));
        let mut plan = BTreeMap::new();
        let strategy = self.strategic_priorities(owner);
        if !self.space_race.apollo_completed()
            && !strategy.economic_crisis
            && let Some(&(city, _, _)) = sites
                .iter()
                .filter(|(city, _, _)| {
                    self.can_change_production(city, Production::Building(Building::APOLLO_PROGRAM))
                })
                .min_by_key(|&&(city, shields, urgent)| {
                    let stock = if city.production == Production::Building(Building::APOLLO_PROGRAM)
                    {
                        city.build_progress()
                    } else {
                        0
                    };
                    let missing = (Building::APOLLO_PROGRAM.data().cost - stock).max(0);
                    (urgent, (missing + shields - 1) / shields, city.id)
                })
        {
            plan.insert(city.id, Building::APOLLO_PROGRAM);
        }

        let mut remaining = std::array::from_fn::<_, 10, _>(|part| {
            spaceship::SPACE_PART_PROJECTS[part]
                .1
                .saturating_sub(ship.built[part])
        });
        let mut available = Vec::new();
        for (city, _, _) in sites {
            if plan.contains_key(&city.id) {
                continue;
            }
            if !self.space_race.apollo_completed() {
                continue;
            }
            // Keep invested shields and count this project against the part
            // limit before assigning new cities.
            if let Production::Building(building) = city.production
                && let Some((part, _)) = buildings::spaceship_part(building)
                && remaining[part] > 0
                && city.build_progress() > 0
                && self.can_change_production(city, city.production)
            {
                remaining[part] -= 1;
                plan.insert(city.id, building);
            } else {
                available.push(city);
            }
        }
        for city in available {
            let project = spaceship::SPACE_PART_PROJECTS
                .iter()
                .enumerate()
                .filter(|&(part, &(building, _))| {
                    remaining[part] > 0
                        && self.can_change_production(city, Production::Building(building))
                })
                .max_by_key(|&(part, &(building, _))| {
                    remaining[part] * building.data().cost as usize
                });
            if let Some((part, &(building, _))) = project {
                remaining[part] -= 1;
                plan.insert(city.id, building);
            }
        }
        Some(plan)
    }
}
