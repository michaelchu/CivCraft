//! Applies finished worker jobs to a tile.

use crate::rules::engine_rules::extra_by_any_name;
use crate::sim::{Base, PillageTarget, Tile, WorkKind};

pub(super) fn build_extra_for_work(kind: WorkKind) -> Option<&'static str> {
    match kind {
        WorkKind::Road => Some("Road"),
        WorkKind::Railroad => Some("Railroad"),
        WorkKind::Irrigation => Some("Irrigation"),
        WorkKind::Farmland => Some("Farmland"),
        WorkKind::Mine => Some("Mine"),
        WorkKind::OilWell => Some("Oil Well"),
        WorkKind::OilPlatform => Some("Oil Platform"),
        WorkKind::BuildBase(Base::Fort) => Some("Fort"),
        WorkKind::BuildBase(Base::Fortress) => Some("Fortress"),
        WorkKind::BuildBase(Base::Airstrip) => Some("Airstrip"),
        WorkKind::BuildBase(Base::Airbase) => Some("Airbase"),
        WorkKind::Cultivate
        | WorkKind::Plant
        | WorkKind::Colony
        | WorkKind::Pillage(_)
        | WorkKind::Clean(_) => None,
    }
}

/// Apply a selected C2C3 extra as `tile_extra_apply()` does: remove the
/// extras listed as conflicts, then add the requested extra. The campaign
/// tile model treats the unrepresented Buoy extra as absent.
pub(crate) fn apply_work_extra(tile: &mut Tile, kind: WorkKind) -> bool {
    let Some(extra_name) = build_extra_for_work(kind) else {
        return false;
    };
    let Some(extra) = extra_by_any_name(extra_name) else {
        return false;
    };
    for conflict in extra.conflicts {
        if !clear_conflicting_tile_extra(tile, conflict) {
            return false;
        }
    }
    set_work_tile_extra(tile, kind)
}

fn clear_conflicting_tile_extra(tile: &mut Tile, name: &str) -> bool {
    match name.to_ascii_lowercase().as_str() {
        "irrigation" => tile.irrigation = false,
        "farmland" => tile.farmland = false,
        "mine" => tile.mine = false,
        "oil well" => tile.oil_well = false,
        "oil platform" => tile.oil_platform = false,
        "road" => tile.road = false,
        "railroad" => tile.railroad = false,
        "fort" => {
            if tile.base == Some(Base::Fort) {
                tile.base = None;
            }
        }
        "fortress" => {
            if tile.base == Some(Base::Fortress) {
                tile.base = None;
            }
        }
        "airstrip" => {
            if tile.base == Some(Base::Airstrip) {
                tile.base = None;
            }
        }
        "airbase" => {
            if tile.base == Some(Base::Airbase) {
                tile.base = None;
            }
        }
        // CivCraft has no Buoy tile state or creation action. It cannot be
        // present in this runtime, so applying Oil Platform needs no removal.
        "buoy" => {}
        _ => return false,
    }
    true
}

fn set_work_tile_extra(tile: &mut Tile, kind: WorkKind) -> bool {
    match kind {
        WorkKind::Road => tile.road = true,
        WorkKind::Railroad => tile.railroad = true,
        WorkKind::Irrigation => tile.irrigation = true,
        WorkKind::Farmland => tile.farmland = true,
        WorkKind::Mine => tile.mine = true,
        WorkKind::OilWell => tile.oil_well = true,
        WorkKind::OilPlatform => tile.oil_platform = true,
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

/// Follows Freeciv's pillage target selection.
pub(super) fn pillage_extra(target: PillageTarget) -> &'static str {
    target.name()
}
