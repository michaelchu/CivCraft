//! A leader's moving face, for any screen that shows one. Each Civ III clip runs from a pleased
//! face to an angry one, so a mood is a place along it.

use super::asset_error::AssetResult;
use super::flc::{Flic, decode_flic};
use super::media::MediaResolver;
use super::new_game_art::RACES;
use super::{FilterMode, Image, Texture2D, Vec2, WHITE, draw_texture};
use crate::sim::Attitude;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

/// How long a leader takes to go all the way from pleased to furious.
const SWING_SECONDS: f32 = 3.0;

/// Civ III's files for a leader in an age (ancient, medieval, industrial or
/// modern), best first. Only the forward clip is read; played backwards it is
/// the other.
fn clip_names(civilization: &str, era: usize) -> Vec<String> {
    let base = |prefix: &str| {
        let letter = ["a", "b", "c", "d"][era.min(3)];
        vec![
            format!("Art/Flics/{prefix}_{letter}01.flc"),
            format!("Art/Flics/{prefix}_01.flc"),
        ]
    };
    let age = ["ancient", "mid", "indust", "mod"][era.min(3)];
    let world = |leader: &str| vec![format!("Art/Flics/x_{leader} diplo {age} fwrd.flc")];
    let conquests = |leader: &str| vec![format!("Art/Flics/X2_{leader}_{age}_fwrd.flc")];
    match civilization {
        "america" => base("Ab"),
        "aztecs" => base("MN"),
        "babylon" => base("HA"),
        "china" => base("MO"),
        "egypt" => base("CL"),
        "england" => base("LZ"),
        "france" => base("JO"),
        "germany" => base("BS"),
        "greece" => base("Al"),
        "india" => base("GH"),
        "iroquois" => base("HI"),
        "japan" => base("TO"),
        "persia" => base("XE"),
        "rome" => base("CE"),
        "russia" => base("Ca"),
        "zululand" => base("ZU"),
        "arabia" => world("abu bakr"),
        "carthage" => world("Hannibal"),
        "celts" => world("brennus"),
        "korea" => world("Wang Kon"),
        "mongols" => world("temujin"),
        "ottomans" => world("osman"),
        "scandinavia" => world("ragnar"),
        "spain" => world("isabell"),
        "byzantines" => conquests("Theodora"),
        "hittites" => conquests("Mursilis"),
        "inca" => conquests("Pachacuti"),
        "maya" => conquests("Smoke-Jaguar"),
        "netherlands" => conquests("William"),
        "portugal" => conquests("Henry"),
        "sumeria" => conquests("Gilgamesh"),
        _ => vec![],
    }
}

/// Where along the clip an attitude shows: 0 pleased, 1 furious.
fn mood_position(attitude: Attitude) -> f32 {
    match attitude {
        Attitude::Gracious => 0.0,
        Attitude::Polite => 0.25,
        Attitude::Cautious => 0.5,
        Attitude::Annoyed => 0.75,
        Attitude::Furious => 1.0,
    }
}

/// How far, as a share of the clip, a resting face drifts either side of its
/// mood, and the two slow rhythms that drift follows.
const IDLE_SPAN: f32 = 0.04;
const IDLE_PERIODS: [(f32, f32); 2] = [(1.9, 0.6), (3.1, 0.4)];

/// Where to show a leader whose mood sits at `position`, at `seconds` on the
/// clock. Civ III's clip is a sweep from pleased to angry, so a face that
/// only ever holds one frame is frozen; easing a few frames either way keeps it
/// alive without changing the mood it shows. The rhythms do not share a period,
/// so the movement does not visibly repeat.
fn idle_position(position: f32, seconds: f64) -> f32 {
    let centre = position.clamp(IDLE_SPAN, 1.0 - IDLE_SPAN);
    let drift: f32 = IDLE_PERIODS
        .iter()
        .map(|&(period, weight)| {
            weight * (std::f64::consts::TAU * seconds / f64::from(period)).sin() as f32
        })
        .sum();
    centre + IDLE_SPAN * drift
}

fn approach(from: f32, to: f32, seconds: f32) -> f32 {
    let step = seconds / SWING_SECONDS;
    from + (to - from).clamp(-step, step)
}

/// The face a screen is showing: whose it is and the mood it has reached.
/// `Who` is however the screen tells its leaders apart.
#[derive(Clone, Debug, Default)]
pub(in crate::client) struct LeaderFace<Who: Copy> {
    shown: Cell<Option<(Who, f32)>>,
}

impl<Who: Copy + PartialEq> LeaderFace<Who> {
    /// Moves the face on by `elapsed` seconds and returns where along the clip
    /// to draw it. A leader arrives with a neutral face and shows their mood
    /// from there. `now` is the clock the idle drift follows.
    pub(in crate::client) fn advance(
        &self,
        who: Who,
        attitude: Attitude,
        elapsed: f32,
        now: f64,
    ) -> f32 {
        let from = match self.shown.get() {
            Some((shown, position)) if shown == who => position,
            _ => mood_position(Attitude::Cautious),
        };
        // The stored position is the mood itself; the face drawn eases around it.
        let position = approach(from, mood_position(attitude), elapsed);
        self.shown.set(Some((who, position)));
        idle_position(position, now)
    }
}

struct Shown {
    key: (&'static str, usize),
    /// None when the file will not decode, so it is not tried every frame.
    clip: Option<Flic>,
    frame: usize,
    texture: Option<Texture2D>,
    rgba_scratch: Vec<u8>,
}

/// The installed clips, decoding the one on screen.
pub(in crate::client) struct LeaderClips {
    paths: HashMap<&'static str, [Option<PathBuf>; 4]>,
    shown: RefCell<Option<Shown>>,
}

impl LeaderClips {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let mut paths = HashMap::new();
        for (id, _) in RACES {
            let mut era_paths: [Option<PathBuf>; 4] = Default::default();
            let mut any = false;
            for (era, slot) in era_paths.iter_mut().enumerate() {
                if let Some(found) = media.lookup_variants(&clip_names(id, era))? {
                    *slot = Some(found.path);
                    any = true;
                }
            }
            if any {
                paths.insert(id, era_paths);
            }
        }
        Ok(Self {
            paths,
            shown: RefCell::new(None),
        })
    }

    /// Draws the face at `position` along its clip; false if there is none.
    pub(in crate::client) fn draw(
        &self,
        civilization: &str,
        era: usize,
        position: f32,
        at: Vec2,
    ) -> bool {
        let age = era.min(3);
        let Some((&civ_key, era_paths)) = self.paths.get_key_value(civilization) else {
            return false;
        };
        let Some(path) = era_paths[age].as_ref() else {
            return false;
        };
        let key = (civ_key, age);
        let mut cache = self.shown.borrow_mut();
        if cache.as_ref().is_none_or(|shown| shown.key != key) {
            let clip = std::fs::read(path)
                .map_err(|error| error.to_string())
                .and_then(|bytes| decode_flic(&bytes))
                .map_err(|error| eprintln!("{}: {error}", path.display()))
                .ok();
            *cache = Some(Shown {
                key,
                clip,
                frame: 0,
                texture: None,
                rgba_scratch: Vec::new(),
            });
        }
        let shown = cache.as_mut().expect("just filled");
        let Some(clip) = &shown.clip else {
            return false;
        };
        let frames = &clip.animations[0];
        let frame = (position.clamp(0.0, 1.0) * (frames.len() - 1) as f32).round() as usize;
        if shown.texture.is_none() || shown.frame != frame {
            let palette = &clip.frame_palettes[0][frame];
            let needed = frames[frame].len() * 4;
            shown.rgba_scratch.clear();
            shown.rgba_scratch.reserve(needed);
            for &index in &frames[frame] {
                let [r, g, b] = palette[usize::from(index)];
                shown.rgba_scratch.extend_from_slice(&[r, g, b, 255]);
            }
            let image = Image {
                bytes: std::mem::take(&mut shown.rgba_scratch),
                width: clip.width as u16,
                height: clip.height as u16,
            };
            match &shown.texture {
                Some(texture) => texture.update(&image),
                None => {
                    let texture = Texture2D::from_image(&image);
                    texture.set_filter(FilterMode::Nearest);
                    shown.texture = Some(texture);
                }
            }
            shown.rgba_scratch = image.bytes;
            shown.frame = frame;
        }
        if let Some(texture) = &shown.texture {
            draw_texture(texture, at.x, at.y, WHITE);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::new_game_art::RACES;

    #[test]
    fn every_civilization_has_its_own_clips_for_each_age() {
        let names: std::collections::HashSet<_> = RACES
            .iter()
            .flat_map(|(id, _)| (0..4).map(move |era| clip_names(id, era)[0].clone()))
            .collect();
        assert_eq!(names.len(), RACES.len() * 4);
        // A base-game leader's own age has no letter.
        assert_eq!(
            clip_names("america", 2),
            ["Art/Flics/Ab_c01.flc", "Art/Flics/Ab_01.flc"]
        );
        assert_eq!(clip_names("aztecs", 0)[0], "Art/Flics/MN_a01.flc");
        assert_eq!(clip_names("china", 0)[0], "Art/Flics/MO_a01.flc");
        assert_eq!(
            clip_names("portugal", 3),
            ["Art/Flics/X2_Henry_mod_fwrd.flc"]
        );
        assert_eq!(
            clip_names("korea", 0),
            ["Art/Flics/x_Wang Kon diplo ancient fwrd.flc"]
        );
        assert!(clip_names("barbarians", 0).is_empty());
    }

    #[test]
    fn a_worse_mood_sits_further_along_the_clip() {
        let places = [
            Attitude::Gracious,
            Attitude::Polite,
            Attitude::Cautious,
            Attitude::Annoyed,
            Attitude::Furious,
        ]
        .map(mood_position);
        assert_eq!(places, [0.0, 0.25, 0.5, 0.75, 1.0]);
    }

    #[test]
    fn a_resting_face_drifts_a_little_around_its_mood_and_stays_on_the_clip() {
        for mood in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let mut lowest = f32::MAX;
            let mut highest = f32::MIN;
            for step in 0..4000 {
                let place = idle_position(mood, f64::from(step) * 0.05);
                assert!((0.0..=1.0).contains(&place), "{mood}: {place}");
                lowest = lowest.min(place);
                highest = highest.max(place);
            }
            // It really moves, and never so far that it shows another mood.
            assert!(highest - lowest > IDLE_SPAN, "{mood} barely moves");
            assert!(highest - lowest <= 2.0 * IDLE_SPAN + 1e-4, "{mood} strays");
        }
        // Mid-clip it is centred on the mood itself.
        let around: f32 = (0..4000)
            .map(|step| idle_position(0.5, f64::from(step) * 0.05))
            .sum::<f32>()
            / 4000.0;
        assert!((around - 0.5).abs() < 0.005);
    }

    #[test]
    fn a_face_moves_toward_its_mood_without_passing_it() {
        assert_eq!(approach(0.5, 1.0, SWING_SECONDS / 4.0), 0.75);
        assert_eq!(approach(0.5, 0.25, SWING_SECONDS), 0.25);
    }

    /// Well inside the idle drift, so a place this near a mood is showing it.
    fn shows(place: f32, mood: f32) -> bool {
        (place - mood).abs() <= 2.0 * IDLE_SPAN
    }

    #[test]
    fn a_leader_arrives_neutral_and_eases_to_their_mood() {
        let face = LeaderFace::default();
        assert!(shows(
            face.advance("rome", Attitude::Furious, 0.0, 0.0),
            0.5
        ));
        let halfway = face.advance("rome", Attitude::Furious, SWING_SECONDS / 4.0, 0.0);
        assert!(shows(halfway, 0.75), "{halfway}");
        let settled = face.advance("rome", Attitude::Furious, SWING_SECONDS, 0.0);
        assert!(shows(settled, 1.0), "{settled}");
    }

    #[test]
    fn another_leader_does_not_inherit_the_last_ones_face() {
        let face = LeaderFace::default();
        face.advance("rome", Attitude::Furious, SWING_SECONDS, 0.0);
        assert!(shows(
            face.advance("egypt", Attitude::Gracious, 0.0, 0.0),
            0.5
        ));
    }

    #[test]
    fn a_settled_face_keeps_moving() {
        let face = LeaderFace::default();
        let early = face.advance("rome", Attitude::Cautious, 0.0, 0.0);
        let later = face.advance("rome", Attitude::Cautious, 0.0, 0.5);
        assert_ne!(early, later);
    }
}
