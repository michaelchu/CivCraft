//! Checks for the native lifetime and accumulation of AI research feedback.
#[cfg(test)]
use super::Simulation;

#[test]
fn unset_goal_roundtrips_without_becoming_an_invention_or_current_target() {
    let game = Simulation::new(crate::test_support::seeded_map());
    game.native_unset_goal_save_test();
}
