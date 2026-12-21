//! Ships and what they carry, as the seat knows them (wave 10, amphibious
//! campaigns): which of its own ships carries which of its own units, and
//! where its ships may end a turn without the risk of being lost at sea.
//!
//! Cargo is read only for the seat's own ships: a person sees what is
//! aboard their own transports, never what a rival's carry. Safety is the
//! seat's own: its advances and its Great Lighthouse, as the game's
//! `water_unsafe_for` reads them (Conquests Civilopedia: Curraghs and
//! Galleys must end their turn on the coast before Astronomy, a Caravel
//! risks only the Ocean before Navigation or Magnetism).

use super::SeatView;
use crate::sim::{Terrain, UnitId, UnitKind};

/// Where the seat's ships of one kind may end a turn without risk of
/// sinking. Coast, Lake and cities are always safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeaSafety {
    /// Safe on Sea tiles.
    pub sea: bool,
    /// Safe on Ocean tiles.
    pub ocean: bool,
}

impl SeaSafety {
    /// Whether a ship may end its turn on water of this terrain.
    pub fn allows(self, terrain: Terrain) -> bool {
        match terrain {
            Terrain::Sea => self.sea,
            Terrain::Ocean => self.ocean,
            _ => true,
        }
    }
}

impl SeatView<'_> {
    /// The seat's own carrier that BoardOrDeboard would select here.
    /// This is a target preview only. The command still checks legality.
    /// A carrier can also be an Army, whose members cannot disembark.
    pub fn boarding_target(&self, unit: UnitId) -> Option<UnitId> {
        let passenger = self.own_unit(unit)?;
        if passenger.transport.is_some() {
            return None;
        }
        self.sim
            .boarding_target(passenger, passenger.x, passenger.y)
    }

    /// The same preview after reserving slots for earlier passengers at
    /// this stop. Each pair is an own carrier and a number of occupied
    /// slots in addition to the cargo it already holds. No orders are sent.
    pub fn boarding_target_after(
        &self,
        unit: UnitId,
        bookings: &[(UnitId, usize)],
    ) -> Option<UnitId> {
        if bookings.is_empty() {
            return self.boarding_target(unit);
        }
        let passenger = self.own_unit(unit)?;
        if passenger.transport.is_some() {
            return None;
        }
        let cost = self.sim.cargo_slots(passenger);
        self.sim
            .units
            .iter()
            .find(|ship| {
                if ship.owner != self.seat
                    || (ship.x, ship.y) != (passenger.x, passenger.y)
                    || !self.sim.can_board_ship(passenger, ship)
                {
                    return false;
                }
                let free = self
                    .sim
                    .unit_transport_capacity(ship)
                    .saturating_sub(self.sim.cargo_count(ship.id));
                bookings
                    .iter()
                    .filter(|(id, _)| *id == ship.id)
                    .fold(free, |left, (_, n)| left.saturating_sub(*n))
                    >= cost
            })
            .map(|ship| ship.id)
    }

    /// The ship carrying the seat's own `unit`; `None` when it is not
    /// aboard, or for another nation's unit.
    pub fn transport_of(&self, unit: UnitId) -> Option<UnitId> {
        self.own_unit(unit)?.transport
    }

    /// The seat's own units aboard its own `ship`, by id. Empty for another
    /// nation's ship (a person does not see what a rival's ships carry).
    pub fn cargo(&self, ship: UnitId) -> Vec<UnitId> {
        let _profile = self.profile();
        if self.own_unit(ship).is_none() {
            return Vec::new();
        }
        let mut cargo: Vec<UnitId> = self
            .sim
            .units
            .iter()
            .filter(|unit| unit.owner == self.seat && unit.transport == Some(ship))
            .map(|unit| unit.id)
            .collect();
        cargo.sort_unstable();
        cargo
    }

    /// Whether two known land tiles close a diagonal water step. As for a
    /// player's route preview, unknown terrain cannot disclose a blockage.
    pub fn sea_corner_blocked(&self, kind: UnitKind, from: (i32, i32), to: (i32, i32)) -> bool {
        let (Some(from), Some(to)) = (self.on_map(from.0, from.1), self.on_map(to.0, to.1)) else {
            return true;
        };
        if kind.index() >= UnitKind::count() {
            return true;
        }
        self.sim.corner_stops_ship(kind, from, to, |x, y| {
            self.sim
                .known_tile_for(self.seat, x, y)
                .map(|tile| tile.terrain.is_water())
        })
    }

    /// Where the seat's ships of `kind` may end a turn without risk of
    /// being lost at sea, by its own advances and wonders.
    pub fn sea_safety(&self, kind: UnitKind) -> SeaSafety {
        let sim = self.sim;
        SeaSafety {
            sea: !sim.water_unsafe_for(self.seat, kind, Terrain::Sea),
            ocean: !sim.water_unsafe_for(self.seat, kind, Terrain::Ocean),
        }
    }
}

#[cfg(test)]
mod tests;
