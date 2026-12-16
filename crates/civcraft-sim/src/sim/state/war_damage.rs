//! Values shared by movement, combat and city capture.
use crate::sim::UnitKind;

/// What the losses of a war add to both sides' points (`0x56f450`).
pub(in crate::sim) mod damage {
    pub(in crate::sim) const UNIT_KILLED: i32 = 2;
    /// A Cruise Missile that destroys its target counts half.
    pub(in crate::sim) const UNIT_KILLED_BY_CRUISE_MISSILE: i32 = 1;
    pub(in crate::sim) const UNIT_RETREATED: i32 = 1;
    /// Bombardment or defensive fire brought a unit down to its last point.
    pub(in crate::sim) const UNIT_CRIPPLED: i32 = 1;
    pub(in crate::sim) const UNIT_CAPTURED: i32 = 1;
    /// A building or a citizen lost to bombardment.
    pub(in crate::sim) const CITY_BOMBARDED: i32 = 1;
    pub(in crate::sim) const IMPROVEMENT_LOST: i32 = 1;
    pub(in crate::sim) const COLONY_TAKEN: i32 = 2;
    /// A Radar Tower or an Outpost.
    pub(in crate::sim) const STRUCTURE_TAKEN: i32 = 2;
    pub(in crate::sim) const NUCLEAR_STRIKE: i32 = 8;
    pub(in crate::sim) const CITY_TAKEN: i32 = 16;
    /// The citizen who dies when a city falls.
    pub(in crate::sim) const CAPTURE_DEATH: i32 = 1;
}

/// Damage bombardment or defensive fire by `weapon` does by bringing a unit
/// from `before` to `after` hit points.
pub(in crate::sim) fn fire_damage(weapon: UnitKind, before: i32, after: i32) -> i32 {
    let killed = if after <= 0 { kill_damage(weapon) } else { 0 };
    // On the way to its death a unit passes its last point too.
    if before > 1 && after <= 1 && weapon != UnitKind::CruiseMissile {
        killed + damage::UNIT_CRIPPLED
    } else {
        killed
    }
}

/// Damage a unit destroyed by `weapon` does.
pub(in crate::sim) fn kill_damage(weapon: UnitKind) -> i32 {
    if weapon == UnitKind::CruiseMissile {
        damage::UNIT_KILLED_BY_CRUISE_MISSILE
    } else {
        damage::UNIT_KILLED
    }
}
