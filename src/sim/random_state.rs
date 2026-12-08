//! The campaign's two random streams.

use crate::random::GameRng;

/// The simulation's random state. `legacy` is the xorshift stream behind the
/// pre-port rolls; `native` is the Freeciv-compatible generator, absent in
/// fixtures that want deterministic outcomes without a seeded stream.
#[derive(Clone, Default)]
pub(super) struct RandomState {
    pub(super) legacy: u64,
    pub(super) native: Option<GameRng>,
}
