//! How computer nations fill and fly Helicopters (`0x44f200`, `0x45bf00`).

use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Simulation, Unit, UnitId};

/// A city to take on a landmass of more tiles counts twice.
const LARGE_LANDMASS: usize = 21;

type At = (i32, i32);

impl Simulation {
    /// Boards the fullest undamaged Helicopter in the unit's own city.
    pub(super) fn boards_helicopter(&mut self, unit: &Unit) -> bool {
        let mut best: Option<(usize, UnitId)> = None;
        for helicopter in self.tile_units_ordered(unit.x, unit.y) {
            if helicopter.kind.has_ai_strategy(Role::AirTransport)
                && helicopter.hp >= helicopter.max_hit_points()
                && self.can_board_ship(unit, helicopter)
            {
                let aboard = self.cargo_count(helicopter.id);
                if best.is_none_or(|(most, _)| aboard > most) {
                    best = Some((aboard, helicopter.id));
                }
            }
        }
        let Some((_, helicopter)) = best else {
            return false;
        };
        self.cancel_goto_order(unit.id);
        self.board_specific_ship(unit.id, helicopter)
    }

    /// The tile in range worth most to land on, of those no air defense covers.
    fn landing_zone(&self, helicopter: &Unit) -> Option<At> {
        let across = 2 * helicopter.kind.operational_range() as usize + 1;
        let mut best: Option<(i32, At)> = None;
        for (_, index) in self
            .tiles_round((helicopter.x, helicopter.y), across * across)
            .skip(1)
        {
            let at = self.map_wrap.position(index);
            let value = self.landing_value(helicopter, at);
            if value > best.map_or(0, |(most, _)| most)
                && self.air_defense_over(helicopter.owner, at) == 0
            {
                best = Some((value, at));
            }
        }
        best.map(|(_, at)| at)
    }

    /// The safe own city to fly from: within reach of a city its troops march
    /// on, with the most troops to carry. It stays in one that will do.
    fn helicopter_base(&self, helicopter: &Unit) -> Option<At> {
        let here = (helicopter.x, helicopter.y);
        let targets: Vec<(At, i32)> = self
            .marched_on(helicopter.owner)
            .into_iter()
            .filter_map(|city| {
                let land = self.landmass(city.x, city.y)?;
                let labels = self.continent_labels();
                let large = labels.iter().filter(|&&label| label == land).count() > LARGE_LANDMASS;
                Some(((city.x, city.y), if large { 2 } else { 1 }))
            })
            .collect();
        let mut best: Option<(i32, At)> = None;
        for city in self.cities_owned_by(helicopter.owner) {
            let at = (city.x, city.y);
            if at != here && !self.can_rebase_to(helicopter, at.0, at.1) {
                continue;
            }
            let Some(size) = targets
                .iter()
                .filter(|&&((x, y), _)| {
                    self.map_wrap.step_distance(at.0, at.1, x, y)
                        <= helicopter.kind.operational_range()
                })
                .map(|&(_, size)| size)
                .max()
            else {
                continue;
            };
            if !self.shelters_aircraft(city) {
                continue;
            }
            if at == here {
                return Some(here);
            }
            let based = |role| {
                self.tile_units_ordered(at.0, at.1)
                    .filter(|unit| unit.kind.has_ai_strategy(role))
                    .count() as i32
            };
            let mut worth = (1 + based(Role::Offense) + based(Role::Defense)) * size;
            if based(Role::AirTransport) == 0 {
                worth *= 2;
            }
            if best.is_none_or(|(most, _)| worth > most) {
                best = Some((worth, at));
            }
        }
        best.map(|(_, at)| at)
    }

    /// One Helicopter's turn: drop its passengers, or fly to where troops wait.
    pub(super) fn run_ai_helicopter(&mut self, helicopter: &Unit) -> &'static str {
        let id = helicopter.id;
        if helicopter.hp < helicopter.max_hit_points() {
            self.disembark_passengers(id);
            self.fortify_unit(id);
            return "heals";
        }
        if self.can_begin_paradrop(helicopter)
            && let Some((x, y)) = self.landing_zone(helicopter)
            && self.paradrop(id, x, y)
        {
            return "airdrop";
        }
        let base = self
            .helicopter_base(helicopter)
            .filter(|&base| base != (helicopter.x, helicopter.y));
        if base.is_some_and(|base| self.flies_to_base(helicopter, base)) {
            self.disembark_passengers(id);
            return "rebase";
        }
        self.disembark_passengers(id);
        self.fortify_unit(id);
        "idle_on_base"
    }
}

#[cfg(test)]
mod tests;
