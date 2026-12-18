//! The reports that We Love the King Day has started or ended in a city.

use super::{
    Assets, Game, GameSound, HUMAN, Overlay, Rect, UiAction, Vec2, screen_height, screen_width,
    vec2,
};
use crate::client::presentation::captions::MapCaption;
use crate::client::script_text::{HAPPY, SAD};
use crate::client::ui::{INK, POPUP_TEXT_WIDTH, centred, popup_text, wrap};
use crate::sim::PresentationEventView;

/// The advisor's head, which stands on top of the popup's right end.
const HEAD: Vec2 = vec2(149.0, 110.0);
const MARGIN: f32 = 12.0;

pub(in crate::client) struct Report {
    pub(in crate::client) city: String,
    pub(in crate::client) at: (i32, i32),
    pub(in crate::client) ended: bool,
}

/// Our own words: Civ III has only short map messages for these.
fn report(city: &str, ended: bool) -> String {
    if ended {
        format!("Alas, the festivities in {city} are over. We Love the King Day has ended.")
    } else {
        format!(
            "Splendid news! The people of {city} adore your rule and have filled \
             the streets to celebrate We Love the King Day!"
        )
    }
}

fn mood(ended: bool) -> usize {
    if ended { SAD } else { HAPPY }
}

/// In the window's top right corner, below the room the head takes.
fn place(window_width: f32, size: Vec2) -> Rect {
    Rect::new(
        window_width - size.x - MARGIN,
        MARGIN + HEAD.y,
        size.x,
        size.y,
    )
}

impl Game {
    pub(in crate::client) fn queue_celebrations<'a>(
        &mut self,
        events: impl IntoIterator<Item = &'a PresentationEventView>,
    ) {
        let now = self
            .presentation
            .caption_clock
            .unwrap_or(self.presentation.stage_clock.time());
        for event in events {
            if let PresentationEventView::Celebration {
                x, y, city, ended, ..
            } = event
            {
                self.focus_camera_on(*x, *y);
                let sound = if *ended {
                    GameSound::PopupConsole
                } else {
                    GameSound::LoveTheKing
                };
                self.play_sound(sound);
                self.presentation.captions.push(MapCaption {
                    at: (*x, *y),
                    text: report(city, *ended),
                    born: now,
                });
            }
        }
    }

    /// Brings up the next report, with the view on its city, once nothing
    /// else holds the screen.
    pub(in crate::client) fn open_celebration(&mut self) {
        if self.screens.overlay == Overlay::None
            && self.play.selection.city.is_none()
            && !self.turn_busy()
            && !self.presentation.playback.pending()
            && let Some(&Report { at: (x, y), .. }) =
                self.presentation.ceremonies.celebrations.front()
        {
            self.screens.overlay = Overlay::Celebration;
            self.focus_camera_on(x, y);
        }
    }

    pub(in crate::client) fn celebration_keys(&mut self, enter: bool, escape: bool) {
        if enter || escape {
            self.perform_action(UiAction::CloseCelebration);
        }
    }

    pub(in crate::client) fn draw_celebration(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(news) = self.presentation.ceremonies.celebrations.front() else {
            return vec![];
        };
        let text = wrap(&report(&news.city, news.ended), 16, POPUP_TEXT_WIDTH);
        let size = vec2(POPUP_TEXT_WIDTH + 24.0, 96.0 + text.len() as f32 * 19.0);
        let panel = place(screen_width(), size);
        assets.menu.frame(panel);
        centred(
            "Domestic Advisor",
            vec2(panel.center().x, panel.y + 30.0),
            24,
            INK,
        );
        popup_text(panel, &text);
        let era = self.sim.government_view(HUMAN).map_or(0, |view| view.era);
        assets.domestic.draw_head(
            era,
            mood(news.ended),
            vec2(panel.right() - HEAD.x - MARGIN, panel.y - HEAD.y),
        );
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        assets
            .menu
            .ok_cancel(panel, UiAction::CloseCelebration, None, &mut actions);
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_report_names_its_city() {
        assert!(report("Veii", false).contains("The people of Veii adore your rule"));
        assert!(report("Veii", true).starts_with("Alas, the festivities in Veii are over."));
    }

    #[test]
    fn the_popup_sits_in_the_top_right_with_room_for_the_head() {
        let panel = place(1000.0, vec2(440.0, 120.0));
        assert_eq!((panel.right(), panel.y), (988.0, 122.0));
    }
    fn game_with(reports: &[(&str, (i32, i32), bool)]) -> Game {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        for &(city, (x, y), ended) in reports {
            game.presentation.ceremonies.celebrations.push_back(Report {
                city: city.into(),
                at: (x, y),
                ended,
            });
        }
        game
    }

    #[test]
    fn queue_celebrations_routes_to_map_captions_and_sounds() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        game.take_game_sounds();
        let events = [
            PresentationEventView::Celebration {
                x: 20,
                y: 24,
                city: "Rome".into(),
                ended: false,
                duration: 0.0,
            },
            PresentationEventView::Celebration {
                x: 40,
                y: 30,
                city: "Veii".into(),
                ended: true,
                duration: 0.0,
            },
        ];
        game.queue_celebrations(&events);
        assert!(game.presentation.ceremonies.celebrations.is_empty());
        assert_eq!(game.presentation.captions.len(), 2);
        assert_eq!(
            game.take_game_sounds(),
            [GameSound::LoveTheKing, GameSound::PopupConsole]
        );
    }

    fn view_of(game: &mut Game, (x, y): (i32, i32)) -> Vec2 {
        game.focus_camera_on(x, y);
        game.play.map_camera.position
    }

    #[test]
    fn each_report_opens_in_turn_with_the_view_on_its_city() {
        let (rome, veii) = ((20, 24), (40, 30));
        let mut game = game_with(&[("Rome", rome, false), ("Veii", veii, true)]);
        let expected = [rome, veii].map(|at| view_of(&mut game, at));
        for (index, city) in ["Rome", "Veii"].into_iter().enumerate() {
            game.open_celebration();
            assert!(game.screens.overlay == Overlay::Celebration);
            assert_eq!(
                game.presentation
                    .ceremonies
                    .celebrations
                    .front()
                    .unwrap()
                    .city,
                city
            );
            assert_eq!(game.play.map_camera.position, expected[index]);
            game.perform_action(UiAction::CloseCelebration);
            assert!(game.screens.overlay == Overlay::None);
        }
        game.open_celebration();
        assert!(
            game.screens.overlay == Overlay::None,
            "nothing left to report"
        );
    }

    #[test]
    fn a_report_waits_for_an_open_screen() {
        let mut game = game_with(&[("Rome", (20, 24), false)]);
        game.screens.overlay = Overlay::Government;
        game.open_celebration();
        assert!(game.screens.overlay == Overlay::Government);
    }

    #[test]
    fn enter_or_escape_closes_a_report_and_other_keys_do_not() {
        for (enter, escape) in [(true, false), (false, true)] {
            let mut game = game_with(&[("Rome", (20, 24), false)]);
            game.open_celebration();
            game.celebration_keys(false, false);
            assert!(game.screens.overlay == Overlay::Celebration);
            game.celebration_keys(enter, escape);
            assert!(game.screens.overlay == Overlay::None);
            assert!(game.presentation.ceremonies.celebrations.is_empty());
        }
    }

    #[test]
    fn the_advisor_is_happy_at_a_start_and_sad_at_an_end() {
        assert_eq!(mood(false), HAPPY);
        assert_eq!(mood(true), SAD);
    }
}
