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
