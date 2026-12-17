//! New campaigns use a single word. Older saves resume their full Freeciv ring.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedState", into = "SavedState")]
pub struct GameRng {
    values: Vec<u32>,
    j: u8,
    k: u8,
    x: u8,
    initialized: bool,
}

#[derive(Serialize, Deserialize)]
struct SavedState {
    values: Vec<u32>,
    j: u8,
    k: u8,
    x: u8,
    initialized: bool,
}

impl From<GameRng> for SavedState {
    fn from(state: GameRng) -> Self {
        Self {
            values: state.values,
            j: state.j,
            k: state.k,
            x: state.x,
            initialized: state.initialized,
        }
    }
}

impl TryFrom<SavedState> for GameRng {
    type Error = &'static str;
    fn try_from(state: SavedState) -> Result<Self, Self::Error> {
        let result = Self {
            values: state.values,
            j: state.j,
            k: state.k,
            x: state.x,
            initialized: state.initialized,
        };
        if result.valid() {
            Ok(result)
        } else {
            Err("invalid campaign random state")
        }
    }
}

impl Default for GameRng {
    fn default() -> Self {
        Self {
            values: vec![0; 56],
            j: 0,
            k: 0,
            x: 0,
            initialized: false,
        }
    }
}

impl GameRng {
    pub fn new(seed: u32) -> Self {
        Self {
            values: vec![seed],
            j: 0,
            k: 0,
            x: 0,
            initialized: true,
        }
    }

    #[cfg(test)]
    fn previous(seed: u32) -> Self {
        let mut state = Self::default();
        state.values[0] = seed;
        for i in 1..56 {
            state.values[i] = state.values[i - 1].wrapping_mul(3).wrapping_add(257);
        }
        state.j = 0;
        state.k = 31;
        state.x = 55;
        state.initialized = true;
        for _ in 0..10_000 {
            state.draw(u32::MAX);
        }
        state
    }

    pub fn valid(&self) -> bool {
        if self.values.len() == 1 {
            return (self.j, self.k, self.x) == (0, 0, 0);
        }
        self.values.len() == 56
            && self.j < 56
            && self.k < 56
            && self.x < 56
            && (!self.initialized || ((self.x + 1) % 56 == self.j && (self.j + 31) % 56 == self.k))
    }

    pub fn uses_legacy_ring(&self) -> bool {
        self.values.len() == 56
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    #[cfg(test)]
    pub fn uninitialize(&mut self) {
        self.initialized = false;
    }

    /// A choice with fewer than two options consumes no campaign randomness.
    pub fn draw(&mut self, size: u32) -> u32 {
        if !self.initialized || size <= 1 {
            return 0;
        }
        if self.values.len() == 1 {
            let mut stream = Civ3Rng::new(self.values[0]);
            let result = if size <= u16::MAX as u32 {
                stream.below(size as usize) as u32
            } else {
                // CivCraft extension for large weighted choices and seed draws.
                let bits = (stream.draw() << 17) | (stream.draw() << 2) | (stream.draw() >> 13);
                ((u64::from(bits) * u64::from(size)) >> 32) as u32
            };
            self.values[0] = stream.0;
            return result;
        }
        // Freeciv utility/rand.c compatibility for persisted 56-word streams.
        let divisor = u32::MAX / size;
        let maximum = size * divisor - 1;
        let mut attempts = 0;
        loop {
            let value = self.values[self.j as usize].wrapping_add(self.values[self.k as usize]);
            self.x = (self.x + 1) % 56;
            self.j = (self.j + 1) % 56;
            self.k = (self.k + 1) % 56;
            self.values[self.x as usize] = value;
            attempts += 1;
            // Native bailout happens after writing and advancing the 10001st
            // attempt, even when that last value would have been accepted.
            if attempts > 10_000 {
                return 0;
            }
            if value <= maximum {
                return value / divisor;
            }
        }
    }
}

/// The draws of Conquests' map generator (`0x6263f0`, `0x626440`).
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
        (u64::from(self.draw()) * limit as u64 / 0x8000) as usize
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
            order.swap(at, at + self.below(count - at));
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_hash(state: &GameRng) -> u32 {
        state
            .values
            .iter()
            .copied()
            .chain([
                u32::from(state.j),
                u32::from(state.k),
                u32::from(state.x),
                u32::from(state.initialized),
            ])
            .fold(2_166_136_261, |hash, word| {
                (hash ^ word).wrapping_mul(16_777_619)
            })
    }

    #[test]
    fn campaign_draws_at_combat_scale() {
        let mut rng = GameRng::new(1);
        assert_eq!(
            std::array::from_fn::<_, 5, _>(|_| rng.draw(1024)),
            [526, 179, 316, 547, 970]
        );
    }

    #[test]
    fn native_c_oracle_matches_values_and_entire_state_after_rejections() {
        let mut current_seed = None;
        let mut state = GameRng::default();
        for line in include_str!("../../../tests/fixtures/freeciv_random_vectors.tsv").lines() {
            if line.starts_with('#') {
                continue;
            }
            let fields: Vec<u32> = line.split('\t').map(|s| s.parse().unwrap()).collect();
            if current_seed != Some(fields[0]) {
                state = GameRng::previous(fields[0]);
                current_seed = Some(fields[0]);
            }
            assert_eq!(state.draw(fields[1]), fields[2], "{line}");
            assert_eq!(state_hash(&state), fields[3], "{line}");
            assert!(state.valid());
        }
    }

    #[test]
    fn small_limits_uninitialized_and_save_resume_preserve_draw_order() {
        let mut state = GameRng::default();
        assert!(!state.is_initialized());
        assert_eq!(state.draw(100), 0);
        let mut state = GameRng::new(42);
        let saved = state.clone();
        assert_eq!(state.draw(0), 0);
        assert_eq!(state.draw(1), 0);
        assert_eq!(state, saved);
        for _ in 0..120 {
            state.draw(100);
        }
        let bytes = bincode::serialize(&state).unwrap();
        let mut restored: GameRng = bincode::deserialize(&bytes).unwrap();
        for limit in [u32::MAX, 2, 2_147_483_649, 100, 7] {
            assert_eq!(state.draw(limit), restored.draw(limit));
        }
        assert_eq!(state, restored);
        state.uninitialize();
        let before = state.clone();
        assert_eq!(state.draw(99), 0);
        assert_eq!(state, before);
    }

    #[test]
    fn loading_rejects_truncated_words_invalid_indices_and_inconsistent_phase() {
        for mutation in 0..4 {
            let mut saved = SavedState::from(GameRng::new(7));
            match mutation {
                0 => {
                    saved.values.pop();
                }
                1 => saved.j = 56,
                2 => saved.k = (saved.k + 1) % 56,
                _ => saved.x = 255,
            }
            let bytes = bincode::serialize(&saved).unwrap();
            assert!(bincode::deserialize::<GameRng>(&bytes).is_err());
        }
    }

    #[test]
    fn rejected_maximum_advances_before_drawing_again() {
        let mut state = GameRng {
            values: vec![0; 56],
            j: 0,
            k: 31,
            x: 55,
            initialized: true,
        };
        // MAX is excluded for a size-MAX draw: divisor one, maximum MAX-1.
        state.values[0] = u32::MAX;
        assert_eq!(state.draw(u32::MAX), 0);
        assert_eq!((state.j, state.k, state.x), (2, 33, 1));
        assert_eq!(state.values[0], u32::MAX);
        assert!(state.valid());
    }
}
