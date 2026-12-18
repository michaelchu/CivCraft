//! Shared strength scale and AI unit ratings.

pub(in crate::sim) use crate::rules::engine_rules::POWER_FACTOR;

/// Compare forces in hundredths of strength times remaining hit points.
/// Keep partial strength until after arrival and defense adjustments.
/// This uses the land campaign's force measure (0x44a3b0).
pub(in crate::sim) fn unit_rating(power: i32, hp: i32) -> i32 {
    power.saturating_mul(hp.max(0))
}
