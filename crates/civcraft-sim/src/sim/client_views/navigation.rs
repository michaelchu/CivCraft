//! Route and tile ownership projections.

use super::super::route_preview::GotoPreview;
use super::super::{Simulation, UnitId};

impl Simulation {
    pub fn goto_preview_view(&self, unit_id: UnitId, x: i32, y: i32) -> Option<GotoPreview> {
        self.preview_goto(unit_id.get(), x, y)
    }
}
