//! The campaign's two random streams.

use crate::random::GameRng;

/// The simulation's random state. `legacy` is the xorshift stream behind the
/// pre-port rolls; `native` is the Freeciv-compatible generator, absent in
/// fixtures that want deterministic outcomes without a seeded stream.
#[derive(Clone, Default)]
pub(in crate::sim) struct RandomState {
    pub(in crate::sim) legacy: u64,
    pub(in crate::sim) native: Option<GameRng>,
}

/// Follows Freeciv's game identifier generation.
const GAME_IDENTIFIER_DRAWS: usize = 32;
/// Follows Freeciv's game identifier alphabet size.
const BASE64URL_CHARACTERS: u32 = 64;

/// Advances the gameplay stream through `shuffle_players()` after mapgen.
pub(in crate::sim) fn apply_player_shuffle_randomness(rng: &mut crate::random::GameRng) {
    consume_shuffle_draws(rng, crate::sim::PLAYER_SLOTS);
}

/// Advances the stream through `init_new_game()`'s game identifier. The seats
/// already have their starts (see `rules::seating`).
pub(in crate::sim) fn apply_game_identifier_randomness(rng: &mut crate::random::GameRng) {
    // MAX_LEN_GAME_IDENTIFIER is 33, so randomize_base64url_string() draws
    // once for each of the 32 non-terminator characters from a 64-char set.
    for _ in 0..GAME_IDENTIFIER_DRAWS {
        rng.draw(BASE64URL_CHARACTERS);
    }
}

/// Matches utility/shared.c::array_shuffle(): n - 1 calls with bounds n..2.
fn consume_shuffle_draws(rng: &mut crate::random::GameRng, item_count: usize) {
    for bound in (2..=item_count).rev() {
        rng.draw(bound as u32);
    }
}
