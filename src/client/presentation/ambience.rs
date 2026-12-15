//! Birds, crickets and wolves heard now and then over a quiet map. Civ III
//! installs the recordings without saying when they play: which terrain each
//! belongs to, and how often they are heard, are our choices.

use super::super::game_sounds::GameSound;
use super::super::{Game, Overlay, map_to_native};
use crate::sim::Terrain;

/// The shortest wait between two calls, and how much longer it may be.
const WAIT_SECONDS: f64 = 15.0;
const WAIT_SPREAD: u64 = 26;

/// What may be heard over `terrain`.
fn calls(terrain: Terrain) -> &'static [GameSound] {
    use GameSound as S;
    match terrain {
        Terrain::Grassland | Terrain::GrasslandShield => &[S::Meadowlark, S::Skylark, S::Cricket],
        Terrain::Plains => &[S::Meadowlark, S::Skylark, S::Hawk],
        Terrain::Forest => &[S::Oriole, S::Woodlark, S::Wolf],
        Terrain::Jungle => &[S::Oriole, S::Cricket],
        Terrain::Marsh | Terrain::FloodPlains => &[S::Cricket, S::Meadowlark],
        Terrain::Hills => &[S::Hawk, S::Skylark, S::Wolf],
        Terrain::Mountains | Terrain::Volcano => &[S::Eagle, S::Hawk],
        Terrain::Desert => &[S::Hawk, S::Cricket],
        Terrain::Tundra => &[S::Wolf, S::Eagle],
        Terrain::Glacier | Terrain::Lake | Terrain::Coast | Terrain::Sea | Terrain::Ocean => &[],
    }
}

/// When the next call is due; unset until the map is first quiet.
#[derive(Default)]
pub(in crate::client) struct Ambience {
    due: Option<f64>,
}

impl Ambience {
    /// Whether a call is due at `now`. One that comes due while the map is
    /// not `quiet` waits until it is.
    fn advance(&mut self, now: f64, quiet: bool, roll: u64) -> bool {
        let wait = WAIT_SECONDS + (roll % WAIT_SPREAD) as f64;
        match self.due {
            None => {
                self.due = quiet.then_some(now + wait);
                false
            }
            Some(due) if quiet && now >= due => {
                self.due = Some(now + wait);
                true
            }
            Some(_) => false,
        }
    }
}

impl Game {
    pub(in crate::client) fn hear_the_map(&mut self, now: f64) {
        let quiet = self.screens.overlay == Overlay::None
            && self.play.selection.city.is_none()
            && !self.turn_busy()
            && !self.presentation.playback.pending();
        let roll = self.popup_roll();
        if !self.presentation.ambience.advance(now, quiet, roll) {
            return;
        }
        let view = self.play.map_camera.position;
        let (x, y) = map_to_native(view.x.round() as i32, view.y.round() as i32);
        let Some((x, y)) = self.sim.map_wrap().normalize(x, y) else {
            return;
        };
        let tile = self.sim.minimap_tile_view(x, y);
        if !tile.visible {
            return;
        }
        let calls = calls(tile.terrain);
        // The roll's low part chose the wait.
        if let Some(index) = (roll / WAIT_SPREAD).checked_rem(calls.len() as u64) {
            self.play_sound(calls[index as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_waits_its_time_and_for_a_quiet_map() {
        let mut ambience = Ambience::default();
        assert!(!ambience.advance(0.0, false, 0));
        assert!(!ambience.advance(100.0, true, 5), "the wait starts now");
        assert!(!ambience.advance(119.9, true, 0));
        assert!(!ambience.advance(120.0, false, 0), "a screen is open");
        assert!(ambience.advance(130.0, true, 0));
        assert!(!ambience.advance(131.0, true, 0), "the next wait");
        assert!(ambience.advance(145.0, true, 0));
    }

    #[test]
    fn every_recording_is_heard_somewhere_and_none_over_water() {
        use GameSound as S;
        for call in [
            S::Cricket,
            S::Eagle,
            S::Hawk,
            S::Meadowlark,
            S::Oriole,
            S::Skylark,
            S::Woodlark,
            S::Wolf,
        ] {
            assert!(
                Terrain::ALL.iter().any(|&land| calls(land).contains(&call)),
                "{call:?}"
            );
        }
        assert!(calls(Terrain::Ocean).is_empty());
    }
}
