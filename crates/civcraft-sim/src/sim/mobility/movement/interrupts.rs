//! Civ III's "Cancel Orders for Enemy/Friendly Combat Unit": our units on a
//! go-to, a patrol, a road connection or automation stop and wait for orders
//! when a foreign combat unit comes into sight near them.

use std::collections::BTreeSet;

use super::{Simulation, UnitOrder};
use crate::sim::{BARBARIANS, UnitId};

/// How near a combat unit must be, in tiles, to stop our unit.
const NEAR: i32 = 2;

impl Simulation {
    /// Stops each of our units whose orders a newly seen combat unit
    /// interrupts, as the client's Preferences ask.
    pub(in crate::sim) fn interrupt_human_orders(&mut self) {
        let ids: Vec<UnitId> = self
            .units
            .iter()
            .filter(|unit| self.is_viewer(unit.owner))
            .map(|unit| unit.id)
            .collect();
        for id in ids {
            self.interrupt_human_unit(id);
        }
    }

    /// Stops `id`'s orders if a combat unit came near since they were given,
    /// and says whether it did. The ones near when the orders began are
    /// accepted, so a unit sent past a known enemy goes on.
    pub(in crate::sim) fn interrupt_human_unit(&mut self, id: UnitId) -> bool {
        let preferences = self.human_build_preferences;
        let Some(unit) = self.unit_by_id(id) else {
            self.order_threats.remove(&id);
            return false;
        };
        let moving_order = matches!(
            unit.order,
            Some(UnitOrder::Connect { .. } | UnitOrder::Patrol { .. })
        );
        let ordered = self.is_viewer(unit.owner)
            && (self.goto_orders.has(id) || moving_order || unit.automated);
        if !ordered || !(preferences.cancel_for_enemy || preferences.cancel_for_friendly) {
            self.order_threats.remove(&id);
            return false;
        }
        let near = self.combat_units_near(id);
        let Some(known) = self.order_threats.get_mut(&id) else {
            self.order_threats.insert(id, near);
            return false;
        };
        if near.is_subset(known) {
            known.extend(near);
            return false;
        }
        self.order_threats.remove(&id);
        self.explorer_paths.remove(&id);
        self.goto_orders.cancel(id);
        if moving_order {
            self.cancel_unit_order(id);
        }
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
            unit.automated = false;
        }
        true
    }

    /// The foreign combat units we can see within `NEAR` of `id` that the
    /// Preferences say should stop it: at war (or barbarian) for enemies,
    /// any other foreign owner for friends.
    fn combat_units_near(&self, id: UnitId) -> BTreeSet<UnitId> {
        let preferences = self.human_build_preferences;
        let Some(ours) = self.unit_by_id(id) else {
            return BTreeSet::new();
        };
        self.units
            .iter()
            .filter(|other| {
                !self.is_viewer(other.owner)
                    && other.kind.stats().attack > 0
                    && self.map_distance(ours.x, ours.y, other.x, other.y) <= NEAR
                    && self.viewer_sees_at(other.x, other.y)
            })
            .filter(|other| {
                let enemy = other.owner == BARBARIANS || self.at_war(self.viewer(), other.owner);
                if enemy {
                    preferences.cancel_for_enemy
                } else {
                    preferences.cancel_for_friendly
                }
            })
            .map(|other| other.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Terrain, UnitKind};
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::HumanBuildPreferences;

    const AT: (i32, i32) = (20, 20);

    /// One of our warriors on a go-to, and the game.
    fn on_a_go_to(cancel_for_enemy: bool) -> (Simulation, UnitId) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.human_build_preferences = HumanBuildPreferences {
            cancel_for_enemy,
            ..HumanBuildPreferences::default()
        };
        let ours = game.spawn_unit(HUMAN, UnitKind::Warrior, AT.0, AT.1);
        game.goto_orders.set(ours, (AT.0 + 6, AT.1));
        game.refresh_visibility();
        (game, ours)
    }

    /// A barbarian warrior that comes next to our unit on a go-to stops it,
    /// and a new go-to past the same warrior goes ahead.
    #[test]
    fn a_combat_unit_coming_near_stops_a_go_to() {
        let (mut game, ours) = on_a_go_to(true);
        assert!(!game.interrupt_human_unit(ours), "nothing near yet");
        game.spawn_unit(BARBARIANS, UnitKind::Warrior, AT.0 + 1, AT.1);
        game.refresh_visibility();
        assert!(game.viewer_sees_at(AT.0 + 1, AT.1));
        assert!(game.interrupt_human_unit(ours));
        assert!(!game.goto_orders.has(ours));
        game.goto_orders.set(ours, (AT.0 + 6, AT.1));
        assert!(!game.interrupt_human_unit(ours));
        assert!(!game.interrupt_human_unit(ours));
        assert!(game.goto_orders.has(ours));
    }

    /// With the option off, nothing stops.
    #[test]
    fn the_preferences_can_leave_orders_alone() {
        let (mut game, ours) = on_a_go_to(false);
        game.interrupt_human_unit(ours);
        game.spawn_unit(BARBARIANS, UnitKind::Warrior, AT.0 + 1, AT.1);
        game.refresh_visibility();
        assert!(!game.interrupt_human_unit(ours));
        assert!(game.goto_orders.has(ours));
    }
}
