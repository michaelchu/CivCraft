//! The picture shown when one of our cities completes a Great or Small Wonder.
//!
//! Civ III's `Art/Wonder Splash/wonderBackground.pcx` frames the wonder's
//! 320 by 320 picture, which `PediaIcons.txt` names under
//! `#WON_SPLASH_BLDG_<wonder>`; the words are `#WONDERSPLASH` in `script.txt`.
//! A building with no such entry (the Palace) has no splash.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::research_art::icon_key;
use super::ui::{DARK_INK, KEYS, centred, pcx_texture, wrap};
use super::{
    Assets, CityId, Game, Overlay, Rect, Texture2D, UiAction, Vec2, draw_text, get_time,
    screen_height, screen_width, vec2,
};
use macroquad::prelude::{Color, DrawTextureParams, WHITE, draw_texture_ex};

/// The frame's place in `wonderBackground.pcx`, which is a whole 1024 by 768
/// screen with the frame in its middle.
const FRAME: Rect = Rect::new(259.0, 42.0, 504.0, 622.0);
/// Where the frame's parts sit, measured from its corner.
const PICTURE: Rect = Rect::new(92.0, 67.0, 320.0, 320.0);
const NAME_BASELINE: f32 = 422.0;
const TEXT: Rect = Rect::new(45.0, 488.0, 338.0, 65.0);
const EYE: Rect = Rect::new(391.0, 499.0, 66.0, 48.0);
const CLOSE: Rect = Rect::new(395.0, 563.0, 66.0, 41.0);
const FADE_STEP: f64 = 0.08;
const FADE_STEPS: f64 = 10.0;

thread_local! {
    static OPENED_AT: Cell<Option<(CityId, &'static str, f64)>> = const { Cell::new(None) };
}
const NAME_SIZE: f32 = 26.0;
const TEXT_SIZE: f32 = 16.0;
const LINE: f32 = 19.0;
/// Room kept between the frame and the window's edge.
const MARGIN: f32 = 8.0;

pub(in crate::client) struct WonderArt {
    background: Texture2D,
    /// `Art/interface/wondersEye.pcx`: at rest, pointed at and pressed.
    eye: Texture2D,
    /// `#WONDERSPLASH`.
    words: String,
    /// Each wonder's picture, keyed as [`icon_key`] keys catalog names.
    pictures: HashMap<String, PathBuf>,
}

/// The pictures `PediaIcons.txt` lists, keyed by [`icon_key`].
fn splash_paths<'a>(
    sections: impl IntoIterator<Item = (&'a String, &'a Vec<String>)>,
) -> HashMap<String, String> {
    sections
        .into_iter()
        .filter_map(|(tag, lines)| {
            let name = tag.strip_prefix("#WON_SPLASH_BLDG_")?;
            Some((icon_key(name), lines.first()?.replace('\\', "/")))
        })
        .collect()
}

impl WonderArt {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let background = pcx_texture(
            &media.resolve("Art/Wonder Splash/wonderBackground.pcx")?,
            &KEYS,
        )?;
        let eye = pcx_texture(&media.resolve("Art/interface/wondersEye.pcx")?, &KEYS)?;
        let script = super::script_text::read(media, "script.txt")?;
        let sections = super::script_text::pedia_sections(media)?;
        let mut pictures = HashMap::new();
        for (key, path) in splash_paths(sections.iter()) {
            if let Some(found) = media.lookup(&path)? {
                pictures.insert(key, found.path);
            }
        }
        Ok(Self {
            background,
            eye,
            words: super::script_text::popup(&script, "WONDERSPLASH").words,
            pictures,
        })
    }

    /// Whether Civ III has a splash for the building of this catalog name.
    pub(in crate::client) fn has_splash(&self, wonder: &str) -> bool {
        self.pictures.contains_key(&icon_key(wonder))
    }

    fn picture(&self, wonder: &str) -> Option<Texture2D> {
        let path = self.pictures.get(&icon_key(wonder))?;
        pcx_texture(path, &[]).ok()
    }
}

/// A wonder one of our cities completed, waiting to be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) struct Completion {
    pub(in crate::client) city: CityId,
    pub(in crate::client) city_name: String,
    pub(in crate::client) wonder: &'static str,
}

fn words(line: &str, ruler: &str, wonder: &str, city: &str) -> String {
    line.replace("$RULER_TITLE0", ruler)
        .replace("$LINK0", wonder)
        .replace("$CITY1", city)
}

/// How much the frame shrinks to fit the window; it is never enlarged.
fn frame_scale(window: Vec2) -> f32 {
    let room = window - vec2(MARGIN * 2.0, MARGIN * 2.0);
    (room.x / FRAME.w).min(room.y / FRAME.h).clamp(0.1, 1.0)
}

impl Game {
    /// Queues a splash for each wonder our cities completed since last asked.
    pub(in crate::client) fn queue_wonder_splashes(&mut self) {
        for built in self.sim.take_built_wonders() {
            let city = built.city;
            let Some(city_name) = self.sim.city_name_view(city) else {
                continue;
            };
            self.presentation
                .ceremonies
                .wonder_splashes
                .push_back(Completion {
                    city,
                    city_name,
                    wonder: built.wonder,
                });
        }
    }

    /// Drops the queued wonders Civ III has no picture for.
    pub(in crate::client) fn drop_wonders_without_splash(
        &mut self,
        has_splash: impl Fn(&str) -> bool,
    ) {
        self.presentation
            .ceremonies
            .wonder_splashes
            .retain(|completion| has_splash(completion.wonder));
    }

    /// Brings the next splash up once nothing else holds the screen.
    pub(in crate::client) fn open_wonder_splash(&mut self) {
        if self.screens.overlay == Overlay::None
            && self.play.selection.city.is_none()
            && !self.turn_busy()
            && !self.presentation.playback.pending()
            && let Some(city_id) = self
                .presentation
                .ceremonies
                .wonder_splashes
                .front()
                .map(|shown| shown.city)
        {
            if let Some(city) = self.sim.city_manager_view(city_id) {
                self.focus_camera_on(city.x, city.y);
            }
            OPENED_AT.with(|cell| cell.set(None));
            self.screens.overlay = Overlay::WonderSplash;
            self.roll_ruler_title();
        }
    }

    /// Closes the splash; the eye also opens the city that built the wonder.
    pub(in crate::client) fn close_wonder_splash(&mut self, zoom: bool) {
        let shown = self.presentation.ceremonies.wonder_splashes.pop_front();
        OPENED_AT.with(|cell| cell.set(None));
        self.screens.overlay.close(Overlay::WonderSplash);
        if zoom
            && let Some(shown) = shown
            && self.sim.city_name_view(shown.city).is_some()
        {
            self.show_city_info(shown.city);
        }
    }

    pub(in crate::client) fn wonder_splash_keys(&mut self, enter: bool, escape: bool) {
        if enter || escape {
            self.perform_action(UiAction::CloseWonderSplash);
        }
    }

    pub(in crate::client) fn draw_wonder_splash(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(shown) = self.presentation.ceremonies.wonder_splashes.front() else {
            return vec![];
        };
        let art = assets.wonders();
        let window = vec2(screen_width(), screen_height());
        let scale = frame_scale(window);
        let corner = ((window - vec2(FRAME.w, FRAME.h) * scale) / 2.0).floor();
        let place = |part: Rect| {
            Rect::new(
                corner.x + part.x * scale,
                corner.y + part.y * scale,
                part.w * scale,
                part.h * scale,
            )
        };
        let draw = |texture: &Texture2D, source: Option<Rect>, at: Rect, tint: Color| {
            draw_texture_ex(
                texture,
                at.x,
                at.y,
                tint,
                DrawTextureParams {
                    source,
                    dest_size: Some(at.size()),
                    ..Default::default()
                },
            );
        };
        let now = get_time();
        let elapsed = OPENED_AT.with(|cell| match cell.get() {
            Some((city, wonder, opened)) if city == shown.city && wonder == shown.wonder => {
                (now - opened).max(0.0)
            }
            _ => {
                cell.set(Some((shown.city, shown.wonder, now)));
                0.0
            }
        });
        let fade = ((elapsed / FADE_STEP).floor() / FADE_STEPS).clamp(0.0, 1.0) as f32;
        let frame = place(Rect::new(0.0, 0.0, FRAME.w, FRAME.h));
        draw(&art.background, Some(FRAME), frame, WHITE);
        if let Some(picture) = art.picture(shown.wonder) {
            draw(
                &picture,
                None,
                place(PICTURE),
                Color::new(1.0, 1.0, 1.0, fade),
            );
        }
        centred(
            shown.wonder,
            vec2(frame.center().x, corner.y + NAME_BASELINE * scale),
            (NAME_SIZE * scale).round() as u16,
            Color::new(DARK_INK.r, DARK_INK.g, DARK_INK.b, DARK_INK.a * fade),
        );
        let text = place(TEXT);
        let size = (TEXT_SIZE * scale).round() as u16;
        let line = words(
            &art.words,
            &self.ruler_title(),
            shown.wonder,
            &shown.city_name,
        );
        for (row, words) in wrap(&line, size, text.w).iter().enumerate() {
            let y = text.y + (24.0 + row as f32 * LINE) * scale;
            draw_text(words, text.x, y, f32::from(size), DARK_INK);
        }
        let screen = Rect::new(0.0, 0.0, window.x, window.y);
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        let eye = place(EYE);
        let state = super::ui::button_state(eye);
        draw(
            &art.eye,
            Some(Rect::new(0.0, 48.0 * state as f32, EYE.w, EYE.h)),
            eye,
            WHITE,
        );
        actions.push((eye, UiAction::ZoomToWonderCity));
        let close = place(CLOSE);
        assets.menu.close_box(close, scale);
        actions.push((close, UiAction::CloseWonderSplash));
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::super::HUMAN;
    use super::*;

    fn game() -> Game {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        game.play.selection.city = None;
        game
    }

    fn completion(wonder: &'static str) -> Completion {
        Completion {
            city: CityId::new(1),
            city_name: "Rome".into(),
            wonder,
        }
    }

    #[test]
    fn pedia_icons_name_the_splash_of_each_wonder() {
        let sections: HashMap<String, Vec<String>> = [
            (
                "#WON_SPLASH_BLDG_HANGING_GARDENS",
                "art\\wonder splash\\hanging gardens.pcx",
            ),
            ("#WON_SPLASH_BLDG_EPIC", "art\\wonder splash\\Epic.pcx"),
            ("#ICON_BLDG_PALACE", "art\\civilopedia\\icons\\palace.pcx"),
        ]
        .map(|(tag, path)| (tag.to_owned(), vec![path.to_owned()]))
        .into();
        let paths = splash_paths(&sections);
        assert_eq!(
            paths.get(&icon_key("Hanging Gardens")).map(String::as_str),
            Some("art/wonder splash/hanging gardens.pcx")
        );
        // A Small Wonder filed under another name.
        assert_eq!(
            paths.get(&icon_key("Heroic Epic")).map(String::as_str),
            Some("art/wonder splash/Epic.pcx")
        );
        assert!(!paths.contains_key(&icon_key("Palace")));
    }

    #[test]
    fn the_line_names_the_ruler_wonder_and_city() {
        assert_eq!(
            words(
                "$RULER_TITLE0, we have completed $LINK0 in $CITY1.",
                "Caesar",
                "Pyramids",
                "Rome"
            ),
            "Caesar, we have completed Pyramids in Rome."
        );
    }

    #[test]
    fn the_frame_shrinks_only_for_a_small_window() {
        assert_eq!(frame_scale(vec2(1280.0, 800.0)), 1.0);
        let small = frame_scale(vec2(800.0, 500.0));
        assert!(FRAME.h * small <= 500.0 - MARGIN * 2.0);
    }

    #[test]
    fn splashes_open_one_at_a_time_once_the_screen_is_clear() {
        let mut game = game();
        let queue = &mut game.presentation.ceremonies.wonder_splashes;
        queue.extend([completion("Pyramids"), completion("Heroic Epic")]);
        game.screens.overlay = Overlay::Government;
        game.open_wonder_splash();
        assert_eq!(game.screens.overlay, Overlay::Government);
        game.screens.overlay = Overlay::None;
        game.open_wonder_splash();
        assert_eq!(game.screens.overlay, Overlay::WonderSplash);
        game.wonder_splash_keys(true, false);
        assert_eq!(game.screens.overlay, Overlay::None);
        game.open_wonder_splash();
        assert_eq!(game.screens.overlay, Overlay::WonderSplash);
        game.perform_action(UiAction::CloseWonderSplash);
        game.open_wonder_splash();
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn a_wonder_without_a_picture_is_not_shown() {
        let mut game = game();
        let queue = &mut game.presentation.ceremonies.wonder_splashes;
        queue.extend([completion("Palace"), completion("Pyramids")]);
        game.drop_wonders_without_splash(|wonder| wonder != "Palace");
        assert_eq!(
            Vec::from(game.presentation.ceremonies.wonder_splashes.clone()),
            [completion("Pyramids")]
        );
    }

    #[test]
    fn the_eye_opens_the_city_that_built_it() {
        let mut game = game();
        game.sim.review_fixture().sprite_gaps();
        let city = game.sim.domestic_view(HUMAN).cities[0].id;
        game.presentation
            .ceremonies
            .wonder_splashes
            .push_back(Completion {
                city,
                ..completion("Pyramids")
            });
        game.open_wonder_splash();
        game.perform_action(UiAction::ZoomToWonderCity);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(game.play.selection.city, Some(city));
    }

    #[test]
    fn every_wonder_but_the_palace_has_an_installed_splash_when_source_is_configured() {
        use crate::rules::{Building, Genus};
        let Some(root) = std::env::var_os("CIVCRAFT_SOURCE_DIR") else {
            return;
        };
        let media = MediaResolver::installation(std::path::Path::new(&root));
        let sections = super::super::script_text::pedia_sections(&media).unwrap();
        let paths = splash_paths(sections.iter());
        for building in Building::all() {
            let data = building.data();
            if !matches!(data.genus, Genus::GreatWonder | Genus::SmallWonder) {
                continue;
            }
            let path = paths.get(&icon_key(data.name));
            if building == Building::PALACE {
                assert_eq!(path, None);
                continue;
            }
            let path = path.unwrap_or_else(|| panic!("no splash for {}", data.name));
            assert!(media.lookup(path).unwrap().is_some(), "{path} is missing");
        }
    }
}
