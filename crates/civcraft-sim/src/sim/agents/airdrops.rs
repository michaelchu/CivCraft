//! Where a computer nation's paratroopers land (`0x452f41`, `0x44d840`).

use crate::sim::{Base, Simulation, Unit};

/// What the target city is worth one step away.
const TOWARD_TARGET: i32 = 1024;
const RAILROAD: i32 = 16;
const ROAD: i32 = 8;
const IRRIGATION: i32 = 8;
const MINE: i32 = 64;
const BASE: i32 = 32;
const COLONY: i32 = 64;
const STRATEGIC: i32 = 512;
const LUXURY: i32 = 256;

impl Simulation {
    /// Drops on the best tile in range. It does not ask whether the nation
    /// has explored the tile, nor whether it is water.
    pub(super) fn drops_behind_lines(&mut self, unit: &Unit) -> bool {
        if crate::sim::action_rules::unit_paratroopers_range(unit.kind).is_none()
            || !self.can_begin_paradrop(unit)
        {
            return false;
        }
        let across = 2 * unit.kind.operational_range() as usize + 1;
        let mut best: Option<(i32, (i32, i32))> = None;
        for (_, index) in self.tiles_round((unit.x, unit.y), across * across).skip(1) {
            let at = self.map_wrap.position(index);
            let value = self.landing_value(unit, at);
            if value > best.map_or(0, |(value, _)| value) {
                best = Some((value, at));
            }
        }
        best.is_some_and(|(_, (x, y))| self.paradrop(unit.id, x, y))
    }

    /// The nearer the city its side marches on the better, and the more there
    /// is to wreck.
    pub(super) fn landing_value(&self, unit: &Unit, (x, y): (i32, i32)) -> i32 {
        if self.occupier(x, y).is_some_and(|owner| owner != unit.owner) {
            return 0;
        }
        let mut value = 0;
        let target = self
            .landmass(x, y)
            .and_then(|land| self.land_target(unit.owner, land));
        if let Some(city) = target {
            value += TOWARD_TARGET / self.civ3_distance(city.x, city.y, x, y).max(1);
            value += self
                .map_wrap
                .eight_way_neighbors(x, y)
                .filter(|&(x, y)| !self.any_unit_at(x, y, Self::bears_arms))
                .count() as i32;
        }
        let tile = self.tile(x, y);
        let mut works = 1;
        for (there, worth) in [
            (tile.railroad, RAILROAD),
            (tile.road, ROAD),
            (tile.irrigation, IRRIGATION),
            (tile.mine, MINE),
            (
                matches!(tile.base, Some(Base::Airfield | Base::RadarTower)),
                BASE,
            ),
            (self.has_colony_at(x, y), COLONY),
        ] {
            if there {
                works += worth;
            }
        }
        // 0x44dac0 doubles the improvements subtotal once, before resources.
        if self.in_city_work_area((x, y)) {
            works *= 2;
        }
        let resource = tile
            .resource
            .filter(|&resource| self.resource_visible_to(unit.owner, resource));
        if resource.is_some_and(|resource| resource.is_strategic())
            && self.any_unit_at(x, y, |other| other.owner == unit.owner)
        {
            // On an empty tile the program asks what "no nation" knows.
            works += STRATEGIC;
        } else if resource.is_some_and(|resource| resource.is_luxury()) {
            works += LUXURY;
        }
        if !tile
            .owner
            .is_some_and(|owner| self.treats_as_enemy(unit.owner, owner))
        {
            works /= 8;
        }
        value + works
    }
}

#[cfg(test)]
mod tests;
