//! The birds, crickets and wolves of the map. As in `Civ3Conquests.exe`
//! (0x4e0840, timer set at 0x4ffabf), one of the eight calls every 30 to 60
//! seconds, whatever the terrain and whichever screen is open, with random
//! `-600..+600` pitch and pan variation (`0x4e086b..0x4e08eb`).

use super::super::game_sounds::GameSound;
use super::super::{Game, Overlay};

const WAIT_SECONDS: f64 = 30.0;
const VARIATION_RANGE: u64 = 1201;
const VARIATION_BIAS: i32 = 600;

const CALLS: [GameSound; 8] = [
    GameSound::Cricket,
    GameSound::Wolf,
    GameSound::Hawk,
    GameSound::Meadowlark,
    GameSound::Oriole,
    GameSound::Skylark,
    GameSound::Eagle,
    GameSound::Woodlark,
];

/// Random `-600..=+600` pitch and pan variation (`0x4e086b..0x4e08eb`).
pub(in crate::client) fn variation(roll: u64) -> (i32, i32) {
    let pitch = (roll % VARIATION_RANGE) as i32 - VARIATION_BIAS;
    let pan = ((roll / VARIATION_RANGE) % VARIATION_RANGE) as i32 - VARIATION_BIAS;
    (pitch, pan)
}

/// When the next call is due; unset until play begins.
#[derive(Default)]
pub(in crate::client) struct Ambience {
    due: Option<f64>,
    pub(in crate::client) last_variation: (i32, i32),
}

impl Ambience {
    /// The call due at `now`, if any. The first comes after the shortest wait.
    fn advance(&mut self, now: f64, roll: u64) -> Option<GameSound> {
        let due = *self.due.get_or_insert(now + WAIT_SECONDS);
        if now < due {
            return None;
        }
        let call = CALLS[(roll % 8) as usize];
        // The rest of the roll, in milliseconds, and pitch/pan variation.
        let rest = roll / 8;
        self.due = Some(now + WAIT_SECONDS + (rest % 30_000) as f64 / 1000.0);
        self.last_variation = variation(rest / 30_000);
        Some(call)
    }
}

impl Game {
    pub(in crate::client) fn hear_the_map(&mut self, now: f64) {
        if self.screens.overlay == Overlay::Intro {
            return;
        }
        let roll = self.popup_roll();
        if let Some(call) = self.presentation.ambience.advance(now, roll) {
            self.play_sound(call);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_animal_calls_every_thirty_to_sixty_seconds() {
        let mut ambience = Ambience::default();
        assert_eq!(ambience.advance(100.0, 0), None);
        assert_eq!(ambience.advance(129.9, 0), None);
        assert_eq!(ambience.advance(130.0, 0), Some(GameSound::Cricket));
        assert_eq!(ambience.advance(159.9, 0), None);
        let longest = 8 * 29_999 + 1;
        assert_eq!(ambience.advance(160.0, longest), Some(GameSound::Wolf));
        assert_eq!(ambience.advance(219.9, 0), None);
        assert!(ambience.advance(220.0, 0).is_some());
    }
}
