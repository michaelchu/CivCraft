//! The air war as the seat knows it: where its aircraft may rebase, which of
//! them fly air superiority, and the air raids it has suffered.
//!
//! Bases are read from the seat's own cities and carriers and the tiles it
//! knows, never from the real map, so a hidden unit on an airfield does not
//! change the answer (the Rebase command may still be refused there, as it
//! would be for a person). Raids are what the seat was told: a bombing run
//! on its city, unit or land, or an interception its fighters fought.

use super::SeatView;
use crate::sim::{CityId, UnitId, UnitOrder};

impl SeatView<'_> {
    /// Where the seat's fixed-wing `aircraft` could rebase now, as the seat
    /// knows the map: its own cities, airfields it knows outside the
    /// borders of a nation it is at war with, and its own carriers with
    /// room, within the rebase range (six times the operational range)
    /// and without a foreign unit it sees. Empty for another nation's unit,
    /// a unit that is not a fixed-wing aircraft, one with no mission left,
    /// or one not on a base.
    pub fn air_bases(&self, aircraft: UnitId) -> Vec<(i32, i32)> {
        let _profile = self.profile();
        let sim = self.sim;
        let Some(unit) = self.own_unit(aircraft) else {
            return Vec::new();
        };
        if !sim.can_begin_rebase(unit) {
            return Vec::new();
        }
        let seat = self.seat;
        let range = unit.kind.rebase_range();
        let foreign_seen = |x: i32, y: i32| {
            sim.units.iter().any(|other| {
                other.owner != seat
                    && (other.x, other.y) == (x, y)
                    && sim.unit_visible_to_seat(seat, other)
            })
        };
        let at_war_with_owner = |owner: Option<usize>| {
            owner.is_some_and(|owner| owner != seat && sim.at_war(seat, owner))
        };
        let cities = sim
            .cities
            .iter()
            .filter(|city| city.owner == seat)
            .map(|city| (city.x, city.y));
        let airfields = sim
            .map_wrap
            .tiles_within_steps(unit.x, unit.y, range)
            .into_iter()
            .map(|(x, y, _)| (x, y))
            .filter(|&(x, y)| {
                self.known_tile(x, y).is_some_and(|tile| {
                    crate::sim::Simulation::base_refuels_kind(tile.base, unit.kind)
                        && !at_war_with_owner(tile.owner)
                })
            });
        let carriers = sim
            .units
            .iter()
            .filter(|ship| {
                sim.carrier_refuels(ship, seat, unit.kind)
                    && (unit.transport == Some(ship.id)
                        || sim.cargo_count(ship.id) < sim.unit_transport_capacity(ship))
            })
            .map(|ship| (ship.x, ship.y));
        let mut bases: Vec<(i32, i32)> = cities
            .chain(airfields)
            .chain(carriers)
            .filter(|&(x, y)| (x, y) != (unit.x, unit.y))
            .filter(|&(x, y)| sim.map_wrap.step_distance(unit.x, unit.y, x, y) <= range)
            .filter(|&(x, y)| !foreign_seen(x, y))
            .collect();
        bases.sort_unstable_by_key(|&(x, y)| sim.map_wrap.index(x, y));
        bases.dedup();
        bases
    }

    /// The chance one anti-air unit of strength `air_defense` shoots the
    /// seat's `aircraft` down on a bombing run. 0 for an unknown aircraft.
    pub fn anti_air_chance(&self, aircraft: UnitId, air_defense: i32) -> f64 {
        let _profile = self.profile();
        let Some(plane) = self.own_unit(aircraft).filter(|_| air_defense > 0) else {
            return 0.0;
        };
        let (hits, of) = crate::sim::mobility::aviation::anti_air_odds(air_defense, plane);
        f64::from(hits) / f64::from(of)
    }

    /// Whether the seat's own `aircraft` is flying air superiority (its
    /// standing order, kept from turn to turn while it stays on its base).
    pub fn on_air_superiority(&self, aircraft: UnitId) -> bool {
        self.own_unit(aircraft)
            .is_some_and(|unit| matches!(unit.order, Some(UnitOrder::AirSuperiority { .. })))
    }

    /// The last turn each nation's aircraft raided the seat (bombed its
    /// city, its units or its land) or met its fighters, by nation.
    pub fn air_raids(&self) -> Vec<(usize, u32)> {
        let _profile = self.profile();
        let sim = self.sim;
        (0..sim.players.len())
            .filter(|&rival| rival != self.seat)
            .filter_map(|rival| {
                let turn = sim.observed_air_raid_turn(self.seat, rival)?;
                Some((rival, u32::try_from(turn).ok()?))
            })
            .collect()
    }

    /// The last turn the seat's own `city` was bombed from the air; `None`
    /// for a city never bombed or another nation's city.
    pub fn city_bombed_turn(&self, city: CityId) -> Option<u32> {
        let sim = self.sim;
        sim.city_by_id(city)
            .filter(|city| city.owner == self.seat)?;
        u32::try_from(sim.city_bombed_turn(city)?).ok()
    }
}

#[cfg(test)]
mod tests;
