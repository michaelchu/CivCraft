//! The report that one of our cities is celebrating We Love the King Day.

use super::*;
use crate::client::ui::{INK, POPUP_TEXT_WIDTH, centred, popup_text, wrap};

const OURS: &str = "'We love the $TITLE0' day celebrated.";

/// The advisor's head, which stands on top of the popup's right end.
const HEAD: Vec2 = vec2(149.0, 110.0);
const MARGIN: f32 = 12.0;

fn report(words: &str, city: &str) -> String {
    format!("{city}: {}", words.replace("$TITLE0", "King"))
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
        let Some(city) = self.celebrations.front() else {
            return vec![];
        };
        let words = assets
            .standings
            .popup("WELOVEKING")
            .filter(|popup| !popup.words.is_empty())
            .map_or(OURS, |popup| &popup.words);
        let text = wrap(&report(words, city), 16, POPUP_TEXT_WIDTH);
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
        assets
            .domestic
            .draw_head(era, vec2(panel.right() - HEAD.x - MARGIN, panel.y - HEAD.y));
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
    fn the_report_names_the_city_and_fills_in_the_title() {
        assert_eq!(
            report("Long live the $TITLE0!", "Veii"),
            "Veii: Long live the King!"
        );
    }

    #[test]
    fn the_popup_sits_in_the_top_right_with_room_for_the_head() {
        let panel = place(1000.0, vec2(440.0, 120.0));
        assert_eq!((panel.right(), panel.y), (988.0, 122.0));
    }
}
