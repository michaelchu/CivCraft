//! The historical ranking that closes a game: a strongman's hammer blow sends
//! the lights up the tower to the title history gives our leader.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, exit_box, sprite};
use super::media::MediaResolver;
use super::research_tree::SCREEN_SIZE;
use super::script_text;
use super::*;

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
    let lit = (1 + (rising / LIGHT) as usize).min(rank);
    let after = rising - rank as f64 * LIGHT;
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

pub(super) struct RankingArt {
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
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let read = |name: &str| -> AssetResult<(std::path::PathBuf, Vec<u8>)> {
            let path = media.resolve(&format!("Art/{name}"))?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            Ok((path, bytes))
        };
        let texture = |image: &Image| {
            let texture = Texture2D::from_image(image);
            texture.set_filter(FilterMode::Nearest);
            texture
        };
        let art = |name: &str| -> AssetResult<Texture2D> {
            let (path, bytes) = read(&format!("{name}.pcx"))?;
            let image = super::tileset::decode_pcx(&bytes, &[254, 255])
                .map_err(|error| AssetError::decode(&path, error))?;
            Ok(texture(&image))
        };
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
            exit: art("exitBox-backgroundStates")?,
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

const INK: Color = Color::new(0.1, 0.08, 0.05, 1.0);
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
    pub(super) fn draw_ranking_screen(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.ranking;
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let screen = Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y);
        let elapsed = get_time() - self.ranking_opened;
        let (pose, frame, lit) = climb(elapsed, self.sim.historical_title(HUMAN));
        sprite(&art.background, screen, origin);
        for light in art.lights.iter().take(lit) {
            sprite(light, screen, origin + vec2(LIGHTS_RIGHT, 0.0));
        }
        // Civ III's heading line leaves the globe a gap between its two words.
        let heading = art.label(597, "HISTORICAL RANKING");
        for (word, middle) in heading.split_whitespace().zip([383.0, 657.0]) {
            centred(word, origin + vec2(middle, 53.0), 28, INK);
        }
        let remember = art.label(598, "History will remember you as:");
        centred(remember, origin + vec2(179.0, 160.0), 16, INK);
        let leader = self.sim.ruler_name(HUMAN);
        for rung in 1..=TITLES {
            let y = 220.0 + (TITLES - rung) as f32 * 33.9;
            if rung == lit {
                sprite(
                    &art.banner,
                    Rect::new(0.0, 36.0, 294.0, 36.0),
                    (origin + vec2(32.0, y - 23.0)).floor(),
                );
            }
            let title = art.label(598 + rung, NAMES[rung - 1]);
            centred(
                &format!("{leader} {title}"),
                origin + vec2(179.0, y),
                15,
                INK,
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
    fn the_warrior_takes_the_result_as_it_deserves() {
        assert_eq!(climb(100.0, 4).0, Pose::Death);
        assert_eq!(climb(100.0, 5).0, Pose::Scratch);
        assert_eq!(climb(100.0, 9).0, Pose::Scratch);
        assert_eq!(climb(100.0, 10).0, Pose::Victory);
    }
}
