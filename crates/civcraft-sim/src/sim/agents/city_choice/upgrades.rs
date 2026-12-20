//! When a computer pays to upgrade its units: each turn before they get their
//! moves back (`0x447c80`), and in a city an enemy threatens (`0x435e8c`).

use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{CityId, Simulation, UnitId, UnitKind};

const SHIPS: [Role; 4] = [
    Role::NavalPower,
    Role::NavalTransport,
    Role::NavalCarrier,
    Role::NavalMissileTransport,
];

impl Simulation {
    /// Upgrades a nation's units wherever they can be: defenders, attackers,
    /// then ships while the treasury lasts, and the rest while it has gold to
    /// spare.
    pub(in crate::sim) fn upgrade_ai_units(&mut self, owner: usize) {
        for roles in [&[Role::Defense][..], &[Role::Offense], &SHIPS] {
            for id in self.own_units_with(owner, roles) {
                self.upgrade_if_affordable(id);
            }
        }
        let units: Vec<UnitId> = self
            .player_units_ordered(owner)
            .map(|unit| unit.id)
            .collect();
        for id in units {
            if !self.has_gold_to_spare(owner) {
                break;
            }
            self.upgrade_if_affordable(id);
        }
    }

    /// Upgrades the fighters in a threatened city, defenders first, while the
    /// treasury lasts.
    pub(super) fn upgrade_fighters(&mut self, city_id: CityId) {
        for role in [Role::Defense, Role::Offense] {
            let Some(city) = self.city_by_id(city_id) else {
                return;
            };
            let fighters: Vec<UnitId> = self
                .tile_units_ordered(city.x, city.y)
                .filter(|unit| unit.owner == city.owner && unit.kind.has_ai_strategy(role))
                .map(|unit| unit.id)
                .collect();
            for id in fighters {
                self.upgrade_if_affordable(id);
            }
        }
    }

    fn own_units_with(&self, owner: usize, roles: &[Role]) -> Vec<UnitId> {
        let serves = |kind: UnitKind| roles.iter().any(|&role| kind.has_ai_strategy(role));
        self.player_units_ordered(owner)
            .filter(|unit| serves(unit.kind))
            .map(|unit| unit.id)
            .collect()
    }

    /// One unit's upgrade (`0x4692f0`). A unit that has moved out its turn
    /// waits, as does one that is no defender and whose victory would start
    /// the nation's Golden Age.
    fn upgrade_if_affordable(&mut self, id: UnitId) {
        let Some(unit) = self.unit_by_id(id) else {
            return;
        };
        let waits = unit.moves_left <= 0
            || !unit.kind.has_ai_strategy(Role::Defense)
                && self.starts_golden_age(unit.owner, unit.kind);
        if !waits && let Some((target, price)) = self.paid_upgrade(unit) {
            self.upgrade_unit(id, target, price);
        }
    }
}
