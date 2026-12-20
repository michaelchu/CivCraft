//! City defense forecasts use the same attack and interception rules as combat.
use super::{Building, City, Simulation};
use crate::sim::Unit;

impl Simulation {
    /// Incoming pressure and the portion removed by adding one improvement.
    pub(super) fn defense_savings(
        &self,
        city: &City,
        building: Building,
        enemy: &Unit,
        turns: i32,
        guns: &mut Option<Vec<i32>>,
    ) -> (i64, i64) {
        let current = self.advisor_city_defend_bonus(city, enemy.kind);
        let before = self.city_attack_pressure(city, enemy, current, guns);
        let after = if building == Building::SAM_BATTERY {
            let mut protected = city.clone();
            protected.buildings.push(building);
            self.city_attack_pressure(&protected, enemy, current, guns)
        } else {
            let bonus =
                self.defend_bonus_against(city.owner, enemy.kind, city.x, city.y, Some(building));
            self.city_attack_pressure(city, enemy, bonus, guns)
        };
        let delay = i64::from(turns.max(1));
        let weighted = |value: i32| (i64::from(value) + delay - 1) / delay;
        let pressure = weighted(before);
        (pressure, (pressure - weighted(after)).max(0))
    }

    /// Isolate one improvement from build eligibility and competing orders.
    pub(in crate::sim) fn defensive_building_effect_want(
        &self,
        city: &City,
        building: Building,
    ) -> f64 {
        if city.has_building(building) {
            return 0.0;
        }
        let mut guns = None;
        let (mut pressure, mut saved) = (0, 0);
        for (enemy, _, turns) in self.city_threat_arrivals(city) {
            let (incoming, reduction) =
                self.defense_savings(city, building, enemy, turns, &mut guns);
            pressure += incoming;
            saved += reduction;
        }
        100.0 * saved as f64 / pressure.max(1) as f64
    }
}
