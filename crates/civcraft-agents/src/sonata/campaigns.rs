//! Land campaigns (design E2, E4–E6, E18): choosing a rival city to take,
//! mustering a force, marching, sieging, assaulting and withdrawing.
//!
//! This module is the meeting point between the war decision (E13, in
//! `diplomacy`) and the campaign layer: [`opportunity`] is what E13 reads.

use super::memory::Memory;
use civcraft_sim::agent_api::SeatView;

/// E13's `opportunity_r` against rival `rival` (its seat):
/// `(best target score against r (E5) / WAR_MIN_SCORE) · min(M_r / WAR_RATIO, 2)`,
/// 0 when no city of r is a worthwhile target.
// Read by the E13 war decision once it lands (wave 3).
#[allow(dead_code)]
pub(crate) fn opportunity(_view: &SeatView<'_>, _memory: &Memory, _rival: usize) -> f64 {
    0.0
}
