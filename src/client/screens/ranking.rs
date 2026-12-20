//! The historical ranking that closes a game: a strongman's hammer blow sends
//! the lights up the tower to the title history gives our leader.

use super::asset_error::{AssetError, AssetResult};
use super::media::MediaResolver;
use super::script_text;
use super::{Assets, Game, HUMAN, Rect, Texture2D, UiAction, Vec2, get_time, vec2};
use crate::client::ui::{DARK_INK, SCREEN_SIZE, centred, exit_box, screen_origin, sprite};

const TITLES: usize = 14;
/// Every one of the warrior's animations has this many frames.
const FRAMES: usize = 21;
const FRAME: f64 = 0.066;
const SWING: f64 = FRAMES as f64 * FRAME;
const LIGHT: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    Smash,
    Victory,
    Scratch,
    Death,
}

/// What shows `elapsed` seconds in, climbing to the title `rank` of 14: the
/// warrior's pose and frame, and how many lights are lit.
fn climb(elapsed: f64, rank: usize) -> (Pose, usize, usize) {
    let frame = |since: f64| ((since / FRAME) as usize).min(FRAMES - 1);
    if elapsed < SWING {
        return (Pose::Smash, frame(elapsed), 0);
    }
    let rising = elapsed - SWING;
    let peak = (TITLES - 1).max(rank);
    let step = (rising / LIGHT) as usize;
    let up_steps = peak;
    let down_steps = peak.saturating_sub(rank);
    let total_steps = up_steps + down_steps;
    let lit = if step < up_steps {
        step + 1
    } else if step < total_steps {
        peak - (step - up_steps + 1)
    } else {
        rank
    };
    let after = rising - total_steps as f64 * LIGHT;
    if after < 0.0 {
        return (Pose::Smash, FRAMES - 1, lit);
    }
    let pose = match rank {
        10.. => Pose::Victory,
        5.. => Pose::Scratch,
        _ => Pose::Death,
    };
    (pose, frame(after), lit)
}

struct Animation {
    texture: Texture2D,
    size: Vec2,
    /// Where the frame sits on the canvas all four share.
    offset: Vec2,
    columns: usize,
}

pub(in crate::client) struct RankingArt {
    background: Texture2D,
    banner: Texture2D,
    exit: Texture2D,
    /// The lit rungs, bottom first.
    lights: Vec<Texture2D>,
    warrior: [Animation; 4],
    /// Civ III's `#LABELS`.
    labels: Vec<String>,
}

impl RankingArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let read = |name: &str| -> AssetResult<(std::path::PathBuf, Vec<u8>)> {
            let path = media.resolve(&format!("Art/{name}"))?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            Ok((path, bytes))
        };
        let texture = crate::client::ui::upload;
        let art = |name: &str| crate::client::ui::art(media, name);
        let animation = |name: &str| -> AssetResult<Animation> {
            let (path, bytes) = read(&format!("RankView/warrior_{name}.flc"))?;
            let decode = |error| AssetError::decode(&path, error);
            let flic = super::flc::decode_flic(&bytes).map_err(decode)?;
            let image = flic.team_color_atlas(&flic.palette).map_err(decode)?;
            Ok(Animation {
                texture: texture(&image),
                size: vec2(flic.width as f32, flic.height as f32),
                offset: vec2(flic.offset_left as f32, flic.offset_top as f32),
                columns: (4096 / flic.width.max(1)).clamp(1, FRAMES),
            })
        };
        Ok(Self {
            background: art("RankView/ranking_background")?,
            banner: art("RankView/banner")?,
            exit: chrome.exit.clone(),
            lights: (1..=TITLES)
                .map(|rung| art(&format!("RankView/bulb{rung:02}")))
                .collect::<AssetResult<_>>()?,
            warrior: [
                animation("smash")?,
                animation("victory")?,
                animation("scratch")?,
                animation("death")?,
            ],
            labels: script_text::labels(&script_text::read(media, "labels.txt")?, "LABELS"),
        })
    }

    /// A line as Civ III words it, or `ours` if its file lacks it.
    fn label<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.labels.get(index).map_or(ours, String::as_str)
    }
}

/// The lit rungs are drawn this far left of the tower on their sheets.
const LIGHTS_RIGHT: f32 = 100.0;
/// The warrior's shared canvas, placed so the hammer meets the lever.
const WARRIOR: Vec2 = Vec2::new(590.0, 450.0);
const NAMES: [&str; TITLES] = [
    "the Worthless",
    "the Pathetic",
    "the Foolish",
    "the Meek",
    "the Cruel",
    "the Terrible",
    "the Fair",
    "the Strong",
    "the Clever",
    "the Conqueror",
    "the Lion-Hearted",
    "the Great",
    "the Wise",
    "the Magnificent",
];

impl Game {
    pub(in crate::client) fn draw_ranking_screen(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = assets.ranking();
        let origin = screen_origin();
        let screen = Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y);
        let elapsed = get_time() - self.presentation.ceremonies.ranking_opened;
        let (pose, frame, lit) = climb(elapsed, self.sim.historical_title(HUMAN));
        sprite(&art.background, screen, origin);
        for light in art.lights.iter().take(lit) {
            sprite(light, screen, origin + vec2(LIGHTS_RIGHT, 0.0));
        }
        let heading = art.label(597, "HISTORICAL RANKING");
        centred(heading, origin + vec2(512.0, 36.0), 28, DARK_INK);
        let remember = art.label(598, "History will remember you as:");
        centred(remember, origin + vec2(179.0, 160.0), 16, DARK_INK);
        let leader = self.sim.ruler_name(HUMAN);
        for rung in 1..=TITLES {
            let y = 220.0 + (TITLES - rung) as f32 * 33.9;
            if rung == lit {
                sprite(
                    &art.banner,
                    Rect::new(0.0, 36.0, 292.0, 34.0),
                    (origin + vec2(32.0, y - 23.0)).floor(),
                );
            }
            let title = art.label(598 + rung, NAMES[rung - 1]);
            centred(
                &format!("{leader} {title}"),
                origin + vec2(179.0, y),
                15,
                DARK_INK,
            );
        }
        let warrior = &art.warrior[pose as usize];
        let cell = vec2(
            (frame % warrior.columns) as f32,
            (frame / warrior.columns) as f32,
        );
        sprite(
            &warrior.texture,
            Rect::new(
                cell.x * warrior.size.x,
                cell.y * warrior.size.y,
                warrior.size.x,
                warrior.size.y,
            ),
            (origin + WARRIOR + warrior.offset).floor(),
        );
        let mut actions = Vec::new();
        exit_box(&art.exit, origin, UiAction::CloseRanking, &mut actions);
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lights_climb_after_the_blow_and_stop_at_the_title() {
        assert_eq!(climb(0.0, 3), (Pose::Smash, 0, 0));
        assert_eq!(climb(SWING - 0.01, 3), (Pose::Smash, FRAMES - 1, 0));
        assert_eq!(climb(SWING + 0.01, 3).2, 1);
        let (pose, frame, lit) = climb(100.0, 3);
        assert_eq!((pose, frame, lit), (Pose::Death, FRAMES - 1, 3));
    }

    #[test]
    fn the_lights_overshoot_then_bounce_back_to_the_title() {
        assert_eq!(climb(SWING + 12.0 * LIGHT + 0.01, 3).2, 13);
        assert_eq!(climb(SWING + 13.0 * LIGHT + 0.01, 3).2, 12);
        assert_eq!(climb(SWING + 22.0 * LIGHT + 0.01, 3).2, 3);
    }

    #[test]
    fn the_warrior_takes_the_result_as_it_deserves() {
        assert_eq!(climb(100.0, 4).0, Pose::Death);
        assert_eq!(climb(100.0, 5).0, Pose::Scratch);
        assert_eq!(climb(100.0, 9).0, Pose::Scratch);
        assert_eq!(climb(100.0, 10).0, Pose::Victory);
    }
}
