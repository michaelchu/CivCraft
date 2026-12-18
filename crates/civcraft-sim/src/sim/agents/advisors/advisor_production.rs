//! Advisor scoring of city production choices.

use super::{Building, City, Production, Simulation, UnitKind};

impl Simulation {
    pub(in crate::sim) fn city_martial_law_want(&self, city: &City) -> f64 {
        let limit = self.players[city.owner].government.military_police_limit();
        if city.resisting() > 0
            || limit == 0
            || city.has_building(Building::SHAKESPEARES_THEATER)
            || self.city_police(city.id).len() >= limit as usize
        {
            return 0.0;
        }
        let (_, unhappy, _) = self.city_feelings(city, self.city_forecast(city).luxury);
        // One new officer can calm one citizen or release one entertainer.
        // Value that potential gain as a share of the population.
        if unhappy > 0 || city.entertainers() > 0 {
            100.0 / f64::from(city.size.max(1))
        } else {
            0.0
        }
    }

    pub(super) fn defense_ready_next_turn(&self, city: &City, production: Production) -> bool {
        if !self.can_change_production(city, production) {
            return false;
        }
        let mut proposed = city.clone();
        proposed.production = production;
        proposed.build_progress()
            + self
                .city_forecast(&proposed)
                .build_rate(&proposed, production)
            >= self.production_cost(city.owner, production)
            || self
                .rush_cost(&proposed)
                .is_some_and(|price| price <= self.players[city.owner].gold)
            || self.pop_rush_cost(&proposed).is_some()
    }

    /// Ties favor Walls. SAM Battery value comes from its anti-air shot.
    const DEFENSE_BUILDINGS: [Building; 4] = [
        Building::CITY_WALLS,
        Building::CIVIL_DEFENSE,
        Building::COASTAL_DEFENSE,
        Building::SAM_BATTERY,
    ];

    pub(super) fn defense_building_provider(
        &self,
        city: &City,
        attacker: Option<UnitKind>,
    ) -> Option<Building> {
        // Without a known attacker, keep the original first buildable choice.
        // Otherwise compare the gain over the city's current protection.
        let Some(kind) = attacker else {
            return Self::DEFENSE_BUILDINGS
                .into_iter()
                .find(|&building| self.building_blocker(city, building).is_none());
        };
        // Bombing and helicopter drops (LAT-41) face interception. Ground
        // defense percentages do not affect either mission.
        if kind.is_fixed_wing_aircraft() {
            return self
                .building_blocker(city, Building::SAM_BATTERY)
                .is_none()
                .then_some(Building::SAM_BATTERY);
        }
        let current = self.defend_bonus_against(city.owner, kind, city.x, city.y, None);
        let mut best: Option<(Building, i32)> = None;
        for building in Self::DEFENSE_BUILDINGS {
            if self.building_blocker(city, building).is_some() {
                continue;
            }
            let value = self.defend_bonus_against(city.owner, kind, city.x, city.y, Some(building))
                - current;
            if value > best.map_or(0, |(_, greatest)| greatest) {
                best = Some((building, value));
            }
        }
        best.map(|(building, _)| building)
    }

    /// Compare pressure with and without each candidate defense.
    pub(in crate::sim) fn defense_building_danger_reduced(
        &self,
        city: &City,
    ) -> Vec<(Building, i64)> {
        let mut reduced: Vec<(Building, i64)> = Vec::new();
        let mut guns = None;
        let mut providers = vec![None; UnitKind::count()];
        for (enemy, _, turns) in self.city_threat_arrivals(city) {
            let Some(building) = *providers[enemy.kind.index()]
                .get_or_insert_with(|| self.defense_building_provider(city, Some(enemy.kind)))
            else {
                continue;
            };
            let (_, amount) = self.defense_savings(city, building, enemy, turns, &mut guns);
            match reduced.iter_mut().find(|(known, _)| *known == building) {
                Some((_, total)) => *total += amount,
                None => reduced.push((building, amount)),
            }
        }
        reduced.retain(|&(_, amount)| amount > 0);
        reduced
    }
}
