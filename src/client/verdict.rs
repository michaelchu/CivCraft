//! Civ III's closing picture: our leader among the others, glad or beaten.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{exit_box, sprite, wrap};
use super::media::MediaResolver;
use super::new_game_art::RACES;
use super::research_tree::SCREEN_SIZE;
use super::script_text;
use super::*;
use crate::sim::VictoryKind;
use std::collections::HashMap;

const SMALL: Vec2 = Vec2::new(120.0, 150.0);
const LARGE: Vec2 = Vec2::new(200.0, 240.0);
/// Civ III's `#LABELS` lines with which rivals mock a beaten player.
const TAUNTS: std::ops::RangeInclusive<usize> = 623..=638;
/// The lines meant for a player who gave up.
const RETIRING: [usize; 4] = [633, 639, 640, 642];
const INK: Color = Color::new(0.1, 0.08, 0.05, 1.0);
const BUBBLE_LINE: f32 = 16.0;

fn backdrop(won: bool, kind: VictoryKind) -> &'static str {
    use VictoryKind::*;
    match kind {
        _ if !won => "defeat",
        Conquest => "conquer_victory",
        Domination => "domination_victory",
        Culture => "culture_victory",
        Diplomatic => "diplomatic_victory",
        Space => "space_victory",
        Score | Retired | Elimination => "histograph_victory",
    }
}

/// The `PediaIcons.txt` portrait our leader wears.
fn leader_mood(won: bool, kind: VictoryKind) -> &'static str {
    match kind {
        _ if !won => "LHURT",
        VictoryKind::Culture | VictoryKind::Diplomatic => "LKISS",
        _ => "HAPPY",
    }
}

fn rival_mood(won: bool, kind: VictoryKind, eliminated: bool) -> &'static str {
    match kind {
        _ if eliminated => "HURTN",
        _ if !won => "SHAPP",
        VictoryKind::Conquest => "HURTN",
        VictoryKind::Culture => "ILOVE",
        VictoryKind::Diplomatic => "SKISS",
        _ => "ANGRY",
    }
}

/// Where up to seven rivals sit: two rows under a winner, or a ring about a
/// loser.
fn rival_slots(won: bool, count: usize) -> Vec<Vec2> {
    let count = count.min(7);
    let at = |spots: &[(f32, f32)]| spots.iter().map(|&(x, y)| vec2(x, y)).collect();
    if !won {
        let mut ring: Vec<Vec2> = at(&[
            (450.0, 57.0),
            (222.0, 141.0),
            (678.0, 141.0),
            (128.0, 355.0),
            (765.0, 355.0),
            (222.0, 562.0),
            (678.0, 562.0),
        ]);
        ring.truncate(count);
        return ring;
    }
    if count == 7 {
        return at(&[
            (281.0, 367.0),
            (449.0, 367.0),
            (614.0, 367.0),
            (218.0, 541.0),
            (371.0, 541.0),
            (528.0, 541.0),
            (681.0, 541.0),
        ]);
    }
    let top = if count <= 3 { count } else { count / 2 };
    [(top, 367.0), (count - top, 541.0)]
        .into_iter()
        .flat_map(|(row, y)| {
            let left = (SCREEN_SIZE.x - SMALL.x) * 0.5 - row.saturating_sub(1) as f32 * 80.0;
            (0..row).map(move |place| vec2(left + place as f32 * 160.0, y))
        })
        .collect()
}

/// Which line a rival says; `seed` keeps it the same while the picture is up.
fn taunt_line(kind: VictoryKind, seed: usize, owner: usize) -> usize {
    let lines: Vec<usize> = if kind == VictoryKind::Retired {
        RETIRING.to_vec()
    } else {
        TAUNTS.filter(|line| !RETIRING.contains(line)).collect()
    };
    lines[(seed + owner * 7) % lines.len()]
}

pub(super) struct VerdictArt {
    backdrops: HashMap<&'static str, Texture2D>,
    /// Portraits by mood and civilization id.
    portraits: HashMap<(&'static str, &'static str), Texture2D>,
    /// The speech bubble's top, a middle strip and its tailed bottom.
    bubble: [Texture2D; 3],
    exit: Texture2D,
    labels: Vec<String>,
}

impl VerdictArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let texture = |path: &std::path::Path, keys: &[u8]| -> AssetResult<Texture2D> {
            let bytes =
                std::fs::read(path).map_err(|error| AssetError::io("read asset", path, error))?;
            let image = super::tileset::decode_pcx(&bytes, keys)
                .map_err(|error| AssetError::decode(path, error))?;
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            Ok(texture)
        };
        let art = |name: &str, keys: &[u8]| -> AssetResult<Texture2D> {
            texture(&media.resolve(&format!("Art/{name}.pcx"))?, keys)
        };
        let mut backdrops = HashMap::new();
        for name in [
            "defeat",
            "conquer_victory",
            "domination_victory",
            "culture_victory",
            "diplomatic_victory",
            "space_victory",
            "histograph_victory",
        ] {
            backdrops.insert(name, art(&format!("VictoryScreen/{name}"), &[])?);
        }
        let index = script_text::read(media, "PediaIcons.txt")?;
        let lines: Vec<&str> = index.lines().map(str::trim).collect();
        let mut portraits = HashMap::new();
        for mood in [
            "LHURT", "HAPPY", "LKISS", "SHAPP", "HURTN", "ANGRY", "ILOVE", "SKISS",
        ] {
            for (id, race) in RACES {
                let key = format!("#{mood}_RACE_{race}");
                if let Some(at) = lines
                    .iter()
                    .position(|line| line.eq_ignore_ascii_case(&key))
                    && let Some(path) = lines.get(at + 1)
                    && let Some(found) = media.lookup(&path.replace('\\', "/"))?
                {
                    portraits.insert((mood, id), texture(&found.path, &[])?);
                }
            }
        }
        let piece = |name: &str| art(&format!("VictoryScreen/textbubble_{name}"), &[254, 255]);
        Ok(Self {
            backdrops,
            portraits,
            bubble: [piece("top")?, piece("mid")?, piece("bot")?],
            exit: art("exitBox-backgroundStates", &[254, 255])?,
            labels: script_text::labels(&script_text::read(media, "labels.txt")?, "LABELS"),
        })
    }

    fn portrait(&self, mood: &str, civilization: Option<&str>) -> Option<&Texture2D> {
        let civilization = civilization?;
        self.portraits
            .iter()
            .find(|((kind, id), _)| *kind == mood && *id == civilization)
            .map(|(_, texture)| texture)
    }

    /// A bubble whose tail points down at `tip`.
    fn say(&self, words: &str, tip: Vec2, origin: Vec2) {
        let lines = wrap(words, 14, 180.0);
        let [top, middle, bottom] = &self.bubble;
        let body = (lines.len() as f32 - 1.0).max(0.0) * BUBBLE_LINE;
        let height = top.height() + body + bottom.height();
        let left = (tip.x - 122.0).clamp(0.0, SCREEN_SIZE.x - top.width());
        let at = (origin + vec2(left, (tip.y - height).max(0.0))).floor();
        draw_texture(top, at.x, at.y, WHITE);
        draw_texture_ex(
            middle,
            at.x,
            at.y + top.height(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(middle.width(), body)),
                ..Default::default()
            },
        );
        draw_texture(bottom, at.x, at.y + top.height() + body, WHITE);
        for (row, line) in lines.iter().enumerate() {
            let baseline = at.y + top.height() + 6.0 + row as f32 * BUBBLE_LINE;
            draw_text(line, at.x + 11.0, baseline, 14.0, INK);
        }
    }
}

impl Game {
    pub(super) fn draw_verdict_screen(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.verdict;
        let mut actions = Vec::new();
        let Some(verdict) = self.sim.verdict_view() else {
            return actions;
        };
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let whole = |size: Vec2| Rect::new(0.0, 0.0, size.x, size.y);
        let (won, kind) = (verdict.won, verdict.kind);
        if let Some(backdrop) = art.backdrops.get(backdrop(won, kind)) {
            sprite(backdrop, whole(SCREEN_SIZE), origin);
        }
        let leader_at = vec2(409.0, if won { 67.0 } else { 302.0 });
        let civilization = verdict.civilization_id.as_deref();
        if let Some(portrait) = art.portrait(leader_mood(won, kind), civilization) {
            sprite(portrait, whole(LARGE), origin + leader_at);
        }
        let pointer = ui_pointer() - origin;
        let mut speaker = None;
        let slots = rival_slots(won, verdict.rivals.len());
        for (rival, at) in verdict.rivals.iter().zip(slots) {
            let mood = rival_mood(won, kind, rival.eliminated);
            if let Some(portrait) = art.portrait(mood, rival.civilization_id.as_deref()) {
                sprite(portrait, whole(SMALL), origin + at);
            }
            // One taunts unasked; pointing at another hears them instead.
            let gloats = !won && !rival.eliminated;
            let hovered = Rect::new(at.x, at.y, SMALL.x, SMALL.y).contains(pointer);
            let chosen = rival.owner == self.verdict_speaker(&verdict);
            if gloats && (hovered || (chosen && speaker.is_none())) {
                speaker = Some((rival.owner, at));
            }
        }
        if let Some((owner, at)) = speaker {
            let line = taunt_line(kind, self.world_seed() as usize % 1000, owner);
            if let Some(words) = art.labels.get(line) {
                art.say(words, at + vec2(23.0, 30.0), origin);
            }
        }
        exit_box(&art.exit, origin, UiAction::CloseVerdict, &mut actions);
        actions
    }

    /// The rival who speaks first.
    fn verdict_speaker(&self, verdict: &crate::sim::VerdictView) -> usize {
        let living: Vec<usize> = verdict
            .rivals
            .iter()
            .take(7)
            .filter(|rival| !rival.eliminated)
            .map(|rival| rival.owner)
            .collect();
        living
            .get(self.world_seed() as usize % living.len().max(1))
            .copied()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_ending_picks_its_backdrop_and_moods() {
        use VictoryKind::*;
        assert_eq!(backdrop(true, Domination), "domination_victory");
        assert_eq!(backdrop(true, Score), "histograph_victory");
        assert_eq!(backdrop(false, Space), "defeat");
        assert_eq!(leader_mood(false, Space), "LHURT");
        assert_eq!(leader_mood(true, Culture), "LKISS");
        assert_eq!(leader_mood(true, Conquest), "HAPPY");
        assert_eq!(rival_mood(false, Space, false), "SHAPP");
        assert_eq!(rival_mood(true, Culture, false), "ILOVE");
        assert_eq!(rival_mood(true, Diplomatic, false), "SKISS");
        assert_eq!(rival_mood(true, Domination, false), "ANGRY");
        assert_eq!(rival_mood(true, Culture, true), "HURTN");
        assert_eq!(rival_mood(false, Elimination, true), "HURTN");
        assert_eq!(rival_mood(true, Conquest, false), "HURTN");
    }

    #[test]
    fn seven_beaten_rivals_sit_where_civ_iii_puts_them() {
        let slots = rival_slots(true, 7);
        assert_eq!(slots[0], vec2(281.0, 367.0));
        assert_eq!(slots[6], vec2(681.0, 541.0));
        // Fewer stay centred, and no more than seven are shown.
        let two = rival_slots(true, 2);
        assert_eq!(two[0].x + two[1].x + SMALL.x, SCREEN_SIZE.x);
        assert_eq!(rival_slots(true, 12).len(), 7);
        assert_eq!(rival_slots(false, 12).len(), 7);
    }

    #[test]
    fn a_quitter_is_mocked_for_running_away() {
        assert_eq!(backdrop(false, VictoryKind::Retired), "defeat");
        for seed in 0..20 {
            assert!(RETIRING.contains(&taunt_line(VictoryKind::Retired, seed, 2)));
        }
    }

    #[test]
    fn each_rival_has_a_taunt_of_their_own() {
        let line = |seed, owner| taunt_line(VictoryKind::Score, seed, owner);
        let first = line(40, 1);
        assert!(TAUNTS.contains(&first));
        assert_ne!(first, line(40, 2));
        assert!((0..60).all(|seed| TAUNTS.contains(&line(seed, 3))));
        assert!((0..60).all(|seed| !RETIRING.contains(&line(seed, 3))));
    }
}
