//! Applies finished worker jobs to a tile.

use crate::sim::{Tile, WorkKind};

/// Apply completed improvements to a live tile or a planning copy.
pub(crate) fn apply_work_extra(tile: &mut Tile, kind: WorkKind) -> bool {
    match kind {
        WorkKind::Road => tile.road = true,
        WorkKind::Railroad => tile.railroad = true,
        WorkKind::Irrigation => {
            tile.mine = false;
            tile.irrigation = true;
        }
        WorkKind::Mine => {
            tile.irrigation = false;
            tile.mine = true;
        }
        WorkKind::BuildBase(base) => tile.base = Some(base),
        WorkKind::Cultivate
        | WorkKind::Plant
        | WorkKind::Colony
        | WorkKind::Pillage(_)
        | WorkKind::Clean(_) => {
            return false;
        }
    }
    true
}
