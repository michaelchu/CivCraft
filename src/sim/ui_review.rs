//! Deterministic data for the opt-in UI screenshot gallery; never used in play.
use super::{
    Base, Building, City, Command, HUMAN, ISOHEX_DIRS, PLAYER_COUNT, Pact, Production, Resource,
    Simulation, Tech, Terrain, TerrainBase, TreatyOffer, Unit, UnitKind, UnitState, VisualEvent,
    WorkKind, offset_native_by_map,
};
mod campaign;
mod cities;
mod combat;
mod diplomacy;
mod events;
mod map;
mod terrain;
mod units;

#[cfg(test)]
#[path = "ui_review/tests.rs"]
mod tests;

/// The mutations available to the visual review harness. Screens have no
/// mutable access to the underlying campaign.
pub(crate) struct ReviewFixture<'a>(pub(in crate::sim) &'a mut Simulation);

impl<'a> ReviewFixture<'a> {
    pub(crate) fn new(sim: &'a mut Simulation) -> Self {
        Self(sim)
    }
}

/// Read-only inspection for assertions made by the visual review harness.
pub(crate) struct ReviewState<'a>(pub(in crate::sim) &'a Simulation);

impl<'a> ReviewState<'a> {
    pub(crate) fn units(self) -> &'a [Unit] {
        self.0.units()
    }

    pub(crate) fn unit_by_id(self, id: u32) -> Option<&'a Unit> {
        self.0.unit_by_id(id)
    }

    pub(crate) fn cities(self) -> &'a [City] {
        self.0.cities()
    }

    pub(crate) fn city_by_id(self, id: u32) -> Option<&'a City> {
        self.0.city_by_id(id)
    }

    pub(crate) fn cities_owned_by(self, owner: usize) -> impl Iterator<Item = &'a City> {
        self.0.cities_owned_by(owner)
    }

    pub(crate) fn human_rates(self) -> [i32; 3] {
        self.0.players()[HUMAN].rates
    }

    pub(crate) fn tile_visibility(self, x: i32, y: i32) -> (bool, bool) {
        let tile = self.0.tile(x, y);
        (tile.seen, tile.visible)
    }

    pub(crate) fn move_command(self, unit: u32, dx: i32, dy: i32) -> Command {
        Command::move_by_offset(self.0, unit, dx, dy)
    }
}
