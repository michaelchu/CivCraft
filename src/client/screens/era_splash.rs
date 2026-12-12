//! The splash shown when the player's civilization enters a new era.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::ui::{INK, choice_rows, choices_height, choosing, popup_panel, wrap};
use super::{
    Assets, Game, HUMAN, Overlay, Rect, Texture2D, UiAction, Vec2, draw_text, screen_height,
    screen_width, vec2,
};
use crate::rules::TechEra;
use macroquad::prelude::{DrawTextureParams, WHITE, draw_texture_ex, get_time};

pub(in crate::client) const ERA_FANFARE: &str = "Sounds/Era Change.wav";

/// The choices, in Civ III's order.
const BIG_PICTURE: usize = 0;
const PLAY: usize = 1;

const PICTURE: Vec2 = vec2(640.0, 480.0);
const MARGIN: f32 = 14.0;
const LINE: f32 = 19.0;
/// How long the old era's town stands before it turns into the new one, and
/// how long that takes. Our own timing.
const HOLD: f64 = 0.5;
const FADE: f64 = 2.0;

pub(in crate::client) struct EraArt {
    pictures: [Texture2D; 4],
    /// `TECH_NEW_ERA1` and `TECH_NEW_ERA2`.
    lines: [String; 2],
}

impl EraArt {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let picture = |name: &str| -> AssetResult<Texture2D> {
            let path = media.resolve(&format!("Art/EraSplash/{name}.pcx"))?;
            Ok(super::ui::upload(&super::ui::pcx_image(&path, &[])?))
        };
        let script = super::script_text::read(media, "script.txt")?;
        let line = |tag| super::script_text::popup(&script, tag).words;
        Ok(Self {
            pictures: [
                picture("ancient")?,
                picture("medival")?,
                picture("indust")?,
                picture("modern")?,
            ],
            lines: [line("TECH_NEW_ERA1"), line("TECH_NEW_ERA2")],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::client) struct Splash {
    pub(in crate::client) from: TechEra,
    pub(in crate::client) to: TechEra,
    pub(in crate::client) picked: usize,
    /// When it came on screen.
    pub(in crate::client) opened_at: f64,
}

/// The historians' words for the first and third advance, the wise men's for
/// the second.
fn line_index(to: TechEra) -> usize {
    usize::from(to == TechEra::Industrial)
}

fn words(line: &str, ruler: &str) -> String {
    line.replace("$TITLE0", "Sir")
        .replace("$RULER_TITLE0", ruler)
        .replace("$WISEMEN1", "wise men")
}

/// How much of the new era's picture shows, from 0 to 1.
fn fade(elapsed: f64) -> f32 {
    ((elapsed - HOLD) / FADE).clamp(0.0, 1.0) as f32
}

/// The picture's size: its own, or smaller in a window without the room.
fn picture_size(window: Vec2, below: f32) -> Vec2 {
    let room = window - vec2(MARGIN * 2.0, MARGIN * 2.0 + below);
    let scale = (room.x / PICTURE.x).min(room.y / PICTURE.y).clamp(0.1, 1.0);
    (PICTURE * scale).floor()
}

impl Game {
    pub(in crate::client) fn human_era(&self) -> TechEra {
        self.sim
            .music_cue_view(HUMAN)
            .map_or(TechEra::Ancient, |view| view.era)
    }

    /// Notes an advance, and brings its splash up once nothing else holds the
    /// screen.
    pub(in crate::client) fn open_era_splash(&mut self, now: f64) {
        if self.screens.overlay != Overlay::None
            || self.play.selection.city.is_some()
            || self.turn_busy()
            || self.presentation.playback.pending()
        {
            return;
        }
        let era = self.human_era();
        if era <= self.presentation.ceremonies.seen_era {
            return;
        }
        self.presentation.ceremonies.era_splash = Some(Splash {
            from: self.presentation.ceremonies.seen_era,
            to: era,
            picked: PLAY,
            opened_at: now,
        });
        self.presentation.ceremonies.seen_era = era;
        self.screens.overlay = Overlay::EraSplash;
        self.presentation.ceremonies.era_sound_due = true;
        self.roll_ruler_title();
    }

    pub(in crate::client) fn pick_era_choice(&mut self, choice: usize) {
        if let Some(splash) = &mut self.presentation.ceremonies.era_splash {
            splash.picked = choice;
        }
    }

    pub(in crate::client) fn close_era_splash(&mut self, accept: bool) {
        let picked = self
            .presentation
            .ceremonies
            .era_splash
            .take()
            .map(|splash| splash.picked);
        self.screens.overlay.close(Overlay::EraSplash);
        if accept && picked == Some(BIG_PICTURE) {
            self.perform_action(UiAction::OpenResearch);
        }
    }

    pub(in crate::client) fn era_splash_keys(&mut self, enter: bool, escape: bool) {
        if escape {
            self.perform_action(UiAction::CloseEraSplash);
        } else if enter {
            self.perform_action(UiAction::AcceptEraSplash);
        }
    }

    pub(in crate::client) fn draw_era_splash(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(splash) = self.presentation.ceremonies.era_splash else {
            return vec![];
        };
        let line = words(
            &assets.era().lines[line_index(splash.to)],
            &self.ruler_title(),
        );
        let labels = [
            assets.standings().label(177, "What's the big picture?"),
            assets.standings().label(176, "Great, let's play the game."),
        ];
        let window = vec2(screen_width(), screen_height());
        let rows = choices_height(labels.len()) + 40.0;
        // Room for two lines of words, which a narrow window needs.
        let picture = picture_size(window, 12.0 + 2.0 * LINE + rows);
        let text = wrap(&line, 16, picture.x);
        let below = 12.0 + text.len() as f32 * LINE;
        let size = picture + vec2(MARGIN * 2.0, MARGIN + below + rows);
        let (panel, mut actions) = popup_panel(&assets.menu, size);
        let at = vec2(panel.x + MARGIN, panel.y + MARGIN);
        let shown = fade(get_time() - splash.opened_at);
        for (era, alpha) in [(splash.from, 1.0), (splash.to, shown)] {
            draw_texture_ex(
                &assets.era().pictures[era.index()],
                at.x,
                at.y,
                macroquad::color::Color { a: alpha, ..WHITE },
                DrawTextureParams {
                    dest_size: Some(picture),
                    ..Default::default()
                },
            );
        }
        for (index, words) in text.iter().enumerate() {
            let y = at.y + picture.y + 24.0 + index as f32 * LINE;
            draw_text(words, at.x, y, 16.0, INK);
        }
        choice_rows(
            &assets.menu,
            panel,
            MARGIN + picture.y + below + 4.0,
            &labels,
            Some(splash.picked),
            |index| {
                choosing(
                    index,
                    UiAction::PickEraChoice(index),
                    UiAction::AcceptEraSplash,
                )
            },
            &mut actions,
        );
        assets.menu.ok_cancel(
            panel,
            UiAction::AcceptEraSplash,
            Some(UiAction::CloseEraSplash),
            &mut actions,
        );
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        game
    }

    /// A game whose player knows the way to the modern era.
    fn modern_game() -> Game {
        let mut game = game();
        game.sim.review_fixture().modern_era();
        game
    }

    /// The same, with the advance not yet shown.
    fn advanced_to_modern() -> Game {
        let mut game = modern_game();
        game.presentation.ceremonies.seen_era = TechEra::Ancient;
        game
    }

    #[test]
    fn a_game_opened_in_a_late_era_shows_nothing() {
        let sim = modern_game().sim.fork_for_review();
        let mut game = Game::from_client_simulation(sim);
        game.perform_action(UiAction::DismissIntro);
        game.open_era_splash(0.0);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(game.presentation.ceremonies.seen_era, TechEra::Modern);
    }

    #[test]
    fn an_advance_opens_one_splash_with_play_picked() {
        let mut game = advanced_to_modern();
        game.open_era_splash(3.0);
        assert_eq!(game.screens.overlay, Overlay::EraSplash);
        let splash = game.presentation.ceremonies.era_splash.unwrap();
        assert_eq!(
            (splash.from, splash.to, splash.picked),
            (TechEra::Ancient, TechEra::Modern, PLAY)
        );
        game.perform_action(UiAction::AcceptEraSplash);
        assert_eq!(game.screens.overlay, Overlay::None);
        game.open_era_splash(4.0);
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn no_advance_no_splash() {
        let mut game = game();
        game.open_era_splash(0.0);
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn the_splash_waits_for_an_open_screen() {
        let mut game = advanced_to_modern();
        game.screens.overlay = Overlay::Government;
        game.open_era_splash(0.0);
        assert_eq!(game.screens.overlay, Overlay::Government);
        game.screens.overlay = Overlay::None;
        game.open_era_splash(1.0);
        assert_eq!(game.screens.overlay, Overlay::EraSplash);
    }

    #[test]
    fn the_big_picture_opens_research_only_when_accepted() {
        for (enter, expected) in [(true, Overlay::Research), (false, Overlay::None)] {
            let mut game = advanced_to_modern();
            game.open_era_splash(0.0);
            game.perform_action(UiAction::PickEraChoice(BIG_PICTURE));
            game.era_splash_keys(enter, !enter);
            assert_eq!(game.screens.overlay, expected);
        }
    }

    #[test]
    fn the_new_town_fades_in_after_a_pause() {
        assert_eq!(fade(0.0), 0.0);
        assert_eq!(fade(HOLD + FADE / 2.0), 0.5);
        assert_eq!(fade(60.0), 1.0);
    }

    #[test]
    fn the_picture_shrinks_to_fit_a_small_window() {
        assert_eq!(picture_size(vec2(1280.0, 800.0), 150.0), PICTURE);
        let small = picture_size(vec2(800.0, 500.0), 150.0);
        assert!(small.y <= 500.0 - 150.0 - MARGIN * 2.0);
        assert!(small.x < PICTURE.x);
    }

    #[test]
    fn the_lines_name_the_ruler_and_the_wise_men() {
        assert_eq!(
            words("$TITLE0, our $WISEMEN1, $RULER_TITLE0!", "Caesar"),
            "Sir, our wise men, Caesar!"
        );
        assert_eq!(
            [TechEra::MiddleAges, TechEra::Industrial, TechEra::Modern].map(line_index),
            [0, 1, 0]
        );
    }

    #[cfg(feature = "desktop-audio")]
    #[test]
    fn the_installed_fanfare_resolves_and_decodes_when_source_is_configured() {
        let Some(root) = std::env::var_os("CIVCRAFT_SOURCE_DIR") else {
            return;
        };
        let media = MediaResolver::installation(std::path::Path::new(&root));
        let path = media.lookup(ERA_FANFARE).unwrap().unwrap().path;
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            !super::super::audio_codecs::decode_to_wav(&path, &bytes)
                .unwrap()
                .is_empty()
        );
    }
}
