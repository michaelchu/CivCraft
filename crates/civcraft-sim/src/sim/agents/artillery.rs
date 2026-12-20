//! How a computer nation's artillery (`0x457310`) and Cruise Missiles
//! (`0x4588f0`) fight.

use super::warships::tiles_within;
use crate::sim::normal_paths::{GotoTask, NormalPaths};
use crate::sim::{Simulation, Unit, UnitId};

impl Simulation {
    /// Moves one gun for as long as that changes anything: one with a move left
    /// after it has fired may still go on.
    pub(super) fn run_ai_artillery(&mut self, id: UnitId) -> &'static str {
        let mut label = "idle";
        while let Some(gun) = self
            .unit_by_id(id)
            .filter(|gun| gun.moves_left > 0)
            .cloned()
        {
            label = self.artillery_order(&gun);
            if self
                .unit_by_id(id)
                .is_none_or(|now| (now.x, now.y, now.moves_left) == (gun.x, gun.y, gun.moves_left))
            {
                break;
            }
            self.call_escorts(id);
        }
        label
    }

    /// Fires at what is worth most, or stays.
    fn fires_or_rests(&mut self, gun: &Unit, otherwise: &'static str) -> &'static str {
        if self
            .best_bombardment(gun)
            .is_some_and(|at| self.bombards(gun, at))
        {
            return "bombard";
        }
        self.fortify_unit(gun.id);
        otherwise
    }

    fn artillery_order(&mut self, gun: &Unit) -> &'static str {
        if self.keeps_artillery_in_city(gun) {
            self.clear_ai_guard(gun.id);
            self.cancel_goto_order(gun.id);
            return self.fires_or_rests(gun, "city_defender");
        }
        // Without an escort that is ready it runs from danger before it fires.
        let escorted = self.travels_with_escort(gun);
        if self
            .unit_by_id(gun.id)
            .is_none_or(|now| (now.x, now.y) != (gun.x, gun.y))
        {
            return "flees";
        }
        if !escorted {
            return self.fires_or_rests(gun, "awaits_escort");
        }
        if self
            .best_bombardment(gun)
            .is_some_and(|at| self.bombards(gun, at))
        {
            return "bombard";
        }
        let target = self
            .landmass(gun.x, gun.y)
            .and_then(|land| self.land_target(gun.owner, land))
            .map(|city| (city.x, city.y));
        if let Some(city) = target {
            let range = gun.kind.bombard_range();
            if self.map_wrap.step_distance(gun.x, gun.y, city.0, city.1) <= range {
                self.fortify_unit(gun.id);
                return "bombard_station";
            }
            if self.comes_in_range(gun, city, range) {
                return "bombard_approach";
            }
        }
        self.retreats(gun);
        "retreats"
    }

    /// Goes to the cheapest tile of its landmass from which it can fire at the
    /// city.
    fn comes_in_range(&mut self, gun: &Unit, city: (i32, i32), range: i32) -> bool {
        let land = self.landmass(gun.x, gun.y);
        let tiles: Vec<(i32, i32)> = self
            .tiles_round(city, tiles_within(range))
            .skip(1)
            .map(|(_, index)| self.map_wrap.position(index))
            .filter(|&(x, y)| {
                self.landmass(x, y) == land
                    && self
                        .occupier(x, y)
                        .is_none_or(|occupier| occupier == gun.owner)
            })
            .collect();
        let routes = NormalPaths::goto_map(self, gun, GotoTask::None);
        self.goes_to_nearest(gun, routes, &tiles, i32::MAX / 4)
    }

    /// A Cruise Missile goes for the dearest defender in range, if that is
    /// worth more than the missile, or stays.
    pub(super) fn run_ai_cruise_missile(&mut self, missile: &Unit) -> &'static str {
        let mut best: Option<(i32, (i32, i32))> = None;
        if self.can_begin_bombard(missile) {
            let range = tiles_within(missile.kind.bombard_range());
            for (_, index) in self.tiles_round((missile.x, missile.y), range).skip(1) {
                let (x, y) = self.map_wrap.position(index);
                let worth = self.missile_worth(missile, (x, y));
                if worth > best.map_or(0, |(most, _)| most) && self.can_bombard_tile(missile, x, y)
                {
                    best = Some((worth, (x, y)));
                }
            }
        }
        if best.is_some_and(|(_, at)| self.bombards(missile, at)) {
            return "bombard";
        }
        self.fortify_unit(missile.id);
        "idle"
    }

    /// What a missile would destroy on the tile, in shields, a seasoned
    /// fighter counting for more. Nothing if that is no more than the missile
    /// is (`0x44ed30`).
    fn missile_worth(&self, missile: &Unit, (x, y): (i32, i32)) -> i32 {
        let Some(target) = self.bombard_unit_target(missile, x, y, None) else {
            return 0;
        };
        let rule = target.kind.conquests_rule();
        let mut worth = rule.cost;
        if rule.attack > 0 || rule.defense > 0 {
            worth = match target.veteran as i32 {
                0 => worth / 2,
                1 => worth,
                2 => worth * 2,
                _ => worth * 4,
            };
        }
        if worth > missile.kind.conquests_rule().cost {
            worth
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests;
