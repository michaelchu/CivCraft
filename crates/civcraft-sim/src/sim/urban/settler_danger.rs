//! What a computer nation's Settler does in danger (`0x44b760`, `0x468120`).

use super::settlement::SettlerRoutes;
use crate::sim::disband_choice::is_combat_unit;
use crate::sim::pathfinding::reconstruct_path_to_root;
use crate::sim::{BARBARIANS, Simulation, Unit};
use std::collections::HashSet;

/// Danger is looked for within four tiles, and is close within three.
pub(in crate::sim) const DANGER: usize = 81;
pub(in crate::sim) const CLOSE_DANGER: usize = 49;

/// Which barbarians a Settler fears.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::sim) enum Barbarians {
    None,
    /// All but a camp with one unit or none.
    NotQuietCamps,
    All,
}

impl Simulation {
    /// Whether another nation's unit that can fight is among the `count`
    /// nearest tiles of the landmass, at war or at peace, seen or not.
    pub(in crate::sim) fn settler_in_danger(
        &self,
        settler: &Unit,
        count: usize,
        barbarians: Barbarians,
    ) -> bool {
        self.fighters_near(settler, count, |unit| {
            unit.owner != BARBARIANS
                || match barbarians {
                    Barbarians::None => false,
                    Barbarians::NotQuietCamps => !self.is_quiet_camp((unit.x, unit.y)),
                    Barbarians::All => true,
                }
        })
    }

    /// What frightens a lone Leader or gun, or a damaged ship: barbarians and nations
    /// at war within three tiles (`0x4623b4`, `0x457519`).
    pub(in crate::sim) fn enemies_close_by(&self, unit: &Unit) -> bool {
        self.fighters_near(unit, CLOSE_DANGER, |other| {
            other.owner == BARBARIANS || self.diplomatic_at_war(unit.owner, other.owner)
        })
    }

    /// Whether another nation's unit that can fight, and that `feared` picks,
    /// is among the `count` nearest tiles of the landmass or sea.
    fn fighters_near(&self, of: &Unit, count: usize, feared: impl Fn(&Unit) -> bool) -> bool {
        let (body, labels) = if of.kind.is_naval() {
            (self.ship_sea(of), self.ocean_labels())
        } else {
            (self.landmass(of.x, of.y), self.continent_labels())
        };
        let Some(body) = body else {
            return false;
        };
        let near: HashSet<usize> = self
            .tiles_round((of.x, of.y), count)
            .map(|(_, index)| index)
            .filter(|&index| labels[index] == body)
            .collect();
        self.units.iter().any(|unit| {
            unit.owner != of.owner
                && is_combat_unit(unit.kind)
                && near.contains(&self.map_wrap.index(unit.x, unit.y))
                && feared(unit)
        })
    }

    fn is_quiet_camp(&self, at: (i32, i32)) -> bool {
        self.camps.iter().any(|camp| camp.at == at)
            && self
                .units
                .iter()
                .filter(|unit| (unit.x, unit.y) == at)
                .count()
                <= 1
    }

    /// A city of the nation with a land unit that can defend it.
    pub(in crate::sim) fn is_guarded_city(&self, owner: usize, at: (i32, i32)) -> bool {
        self.city_at(at.0, at.1)
            .is_some_and(|city| city.owner == owner)
            && self.units.iter().any(|unit| {
                (unit.x, unit.y) == at
                    && unit.kind.conquests_rule().defense > 0
                    && !unit.kind.is_naval()
                    && !unit.kind.is_aircraft()
            })
    }

    /// Tiles a fleeing Settler would rather not cross: those next to another
    /// nation's fighting unit, unless one of its own can defend the tile.
    pub(in crate::sim) fn tiles_next_to_danger(&self, owner: usize) -> Vec<bool> {
        let mut risky = vec![false; self.tiles.len()];
        for unit in &self.units {
            if unit.owner != owner
                && is_combat_unit(unit.kind)
                && self.landmass(unit.x, unit.y).is_some()
            {
                for (x, y) in self.map_wrap.eight_way_neighbors(unit.x, unit.y) {
                    risky[self.map_wrap.index(x, y)] = true;
                }
            }
        }
        for unit in self.units_owned_by(owner) {
            if unit.kind.conquests_rule().defense > 0 {
                risky[self.map_wrap.index(unit.x, unit.y)] = false;
            }
        }
        risky
    }

    /// A Settler with no site whose order leads to a city of its nation flees
    /// until an escort joins it or the danger is gone.
    pub(super) fn is_fleeing(&self, founder: &Unit) -> bool {
        !self.ai.memory.settlement_targets.contains_key(&founder.id)
            && self
                .goto_orders
                .get(founder.id)
                .and_then(|(x, y)| self.city_at(x, y))
                .is_some_and(|city| city.owner == founder.owner)
    }

    /// Runs for a city, choosing again at each step (`0x468120`).
    pub(in crate::sim) fn flee_to_city(&mut self, founder: &Unit) {
        let mut unit = founder.clone();
        while unit.moves_left > 0 && !self.is_guarded_city(unit.owner, (unit.x, unit.y)) {
            let Some((city, step)) = self.next_flight_step(&unit) else {
                break;
            };
            self.set_goto_order(unit.id, city);
            let before = (unit.x, unit.y);
            self.follow_grid_path(unit.id, [step]);
            match self.unit_by_id(unit.id) {
                Some(now) if (now.x, now.y) != before => unit = now.clone(),
                _ => break,
            }
        }
    }

    /// The city a Settler flees to, and its first step there: a guarded one
    /// this turn, the nearest guarded one past no enemy, or by any way; and
    /// only from open ground one without a guard.
    fn next_flight_step(&self, unit: &Unit) -> Option<((i32, i32), (i32, i32))> {
        let here = self.map_wrap.index(unit.x, unit.y);
        let blocked = self.settler_blocked_tiles(unit.owner);
        let wary: Vec<bool> = self
            .tiles_next_to_danger(unit.owner)
            .iter()
            .zip(&blocked)
            .map(|(risky, blocked)| *risky || *blocked)
            .collect();
        let direct = self.settler_routes_past(unit, &blocked);
        let wary = self.settler_routes_past(unit, &wary);
        let cities: Vec<(usize, bool)> = self
            .cities_owned_by(unit.owner)
            .map(|city| {
                (
                    self.map_wrap.index(city.x, city.y),
                    self.is_guarded_city(unit.owner, (city.x, city.y)),
                )
            })
            .filter(|&(index, _)| index != here)
            .collect();
        let nearest = |routes: &SettlerRoutes, guarded: bool, most: i32| {
            let city = cities
                .iter()
                .filter(|&&(index, is_guarded)| {
                    (is_guarded || !guarded)
                        && routes.costs[index] != i32::MAX
                        && routes.costs[index] <= most
                })
                .min_by_key(|&&(index, _)| routes.costs[index])?
                .0;
            let (_, path) = reconstruct_path_to_root(&routes.previous, city)?;
            Some((self.map_wrap.position(city), *path.first()?))
        };
        let in_city = self.city_at(unit.x, unit.y).is_some();
        nearest(&direct, true, unit.moves_left)
            .or_else(|| nearest(&wary, true, i32::MAX))
            .or_else(|| nearest(&direct, true, i32::MAX))
            .or_else(|| {
                if in_city {
                    return None;
                }
                nearest(&wary, false, i32::MAX).or_else(|| nearest(&direct, false, i32::MAX))
            })
    }
}
