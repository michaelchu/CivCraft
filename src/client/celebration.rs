//! The reports that We Love the King Day has started or ended in a city.

use super::{Assets, Game, HUMAN, Rect, UiAction, Vec2, screen_height, screen_width, vec2};
use crate::client::script_text::{HAPPY, SAD};
use crate::client::ui::{INK, POPUP_TEXT_WIDTH, centred, popup_text, wrap};

/// The advisor's head, which stands on top of the popup's right end.
const HEAD: Vec2 = vec2(149.0, 110.0);
const MARGIN: f32 = 12.0;

pub(super) struct Report {
    pub(super) city: String,
    pub(super) at: (i32, i32),
    pub(super) ended: bool,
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
    pub(super) fn draw_celebration(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(news) = self.celebrations.front() else {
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
            if news.ended { SAD } else { HAPPY },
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
}
