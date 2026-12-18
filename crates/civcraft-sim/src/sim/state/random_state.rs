//! The campaign's two random streams.

use crate::random::GameRng;

/// The simulation's random state. `legacy` is the xorshift stream behind the
/// pre-port rolls; `native` is the saved campaign stream, absent in
/// fixtures that want deterministic outcomes without a seeded stream.
#[derive(Clone, Default)]
pub(in crate::sim) struct RandomState {
    pub(in crate::sim) legacy: u64,
    pub(in crate::sim) native: Option<GameRng>,
}
