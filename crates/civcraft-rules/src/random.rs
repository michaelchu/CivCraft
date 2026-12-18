//! Conquests uses separate single-word streams for map and campaign draws.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedState", into = "SavedState")]
pub struct GameRng(Civ3Rng);

// Keep the 0x4E wire shape at the serialization boundary only. A one-word
// stream has no cursors. Never truncate a retired multi-word state.
#[derive(Serialize, Deserialize)]
struct SavedState {
    values: Vec<u32>,
    j: u8,
    k: u8,
    x: u8,
    initialized: bool,
}

impl From<GameRng> for SavedState {
    fn from(GameRng(Civ3Rng(word)): GameRng) -> Self {
        Self {
            values: vec![word],
            j: 0,
            k: 0,
            x: 0,
            initialized: true,
        }
    }
}

impl TryFrom<SavedState> for GameRng {
    type Error = &'static str;

    fn try_from(state: SavedState) -> Result<Self, Self::Error> {
        match (
            state.values.as_slice(),
            state.j,
            state.k,
            state.x,
            state.initialized,
        ) {
            ([word], 0, 0, 0, true) => Ok(Self::new(*word)),
            _ => Err("expected a single initialized Conquests random state"),
        }
    }
}

impl GameRng {
    pub fn new(seed: u32) -> Self {
        Self(Civ3Rng::new(seed))
    }

    /// Campaign weights can exceed the native unsigned 16-bit bound.
    /// Only those CivCraft-specific choices combine three samples.
    pub fn draw(&mut self, size: u32) -> u32 {
        if size <= u16::MAX as u32 {
            return self.0.below(size as usize) as u32;
        }
        let bits = (self.0.draw() << 17) | (self.0.draw() << 2) | (self.0.draw() >> 13);
        ((u64::from(bits) * u64::from(size)) >> 32) as u32
    }
}

/// Steam Conquests 0x6263f0 and 0x626440. Even a bound of zero or one
/// consumes a sample. The executable uses only the low 16 bits of the bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Civ3Rng(u32);

impl Civ3Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// 0 to 32,767.
    pub fn draw(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        (self.0 >> 16) & 0x7fff
    }

    pub fn below(&mut self, limit: usize) -> usize {
        (u64::from(self.draw()) * u64::from(limit as u16) / 0x8000) as usize
    }

    /// CivCraft custom maps can exceed the native bound. Scale the same
    /// single sample over the full tile count without changing draw order.
    pub fn map_index(&mut self, count: usize) -> usize {
        if count <= u16::MAX as usize {
            return self.below(count);
        }
        (u64::from(self.draw()) * count as u64 / 0x8000) as usize
    }

    /// Discards some draws.
    pub fn skip(mut self, draws: usize) -> Self {
        for _ in 0..draws {
            self.draw();
        }
        self
    }

    /// The numbers below `count` in a random order.
    pub fn shuffled(&mut self, count: usize) -> Vec<usize> {
        let mut order: Vec<_> = (0..count).collect();
        for at in 0..count {
            order.swap(at, at + self.map_index(count - at));
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_draws_at_combat_scale() {
        let mut rng = GameRng::new(1);
        assert_eq!(
            std::array::from_fn::<_, 5, _>(|_| rng.draw(1024)),
            [526, 179, 316, 547, 970]
        );
    }

    #[test]
    fn native_bounds_consume_one_sample_and_mask_the_high_bits() {
        let mut stream = Civ3Rng::new(1);
        assert_eq!(stream.below(0), 0);
        assert_eq!(stream.below(1), 0);
        assert_eq!(stream.below(65536 + 1024), 316);
        assert_eq!(stream.below(65536), 0);
        assert_eq!(stream.below(1024), 970);
    }

    #[test]
    fn custom_map_shuffle_uses_the_full_tile_range() {
        let mut rng = Civ3Rng::new(1);
        let order = rng.shuffled(512 * 512);
        assert_eq!(order[0], 16838 * 8);
        assert_eq!(rng, Civ3Rng::new(1).skip(order.len()));
    }

    #[test]
    fn save_resume_preserves_campaign_draws_including_large_weights() {
        let mut state = GameRng::new(42);
        for _ in 0..120 {
            state.draw(100);
        }
        let bytes = bincode::serialize(&state).unwrap();
        let mut restored: GameRng = bincode::deserialize(&bytes).unwrap();
        for limit in [u32::MAX, 2, 2_147_483_649, 100, 7] {
            let value = state.draw(limit);
            assert!(value < limit);
            assert_eq!(value, restored.draw(limit));
        }
        assert_eq!(state, restored);
    }

    #[test]
    fn loading_rejects_multiword_and_malformed_streams() {
        for mutation in 0..6 {
            let mut saved = SavedState::from(GameRng::new(7));
            match mutation {
                0 => saved.values.clear(),
                1 => saved.j = 1,
                2 => saved.k = 1,
                3 => saved.x = 1,
                4 => saved.initialized = false,
                _ => saved.values.resize(56, 0),
            }
            let bytes = bincode::serialize(&saved).unwrap();
            assert!(bincode::deserialize::<GameRng>(&bytes).is_err());
        }
    }
}
