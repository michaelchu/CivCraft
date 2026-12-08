//! The one report of the cities that started We Love the King Day this turn.

use super::*;
use crate::client::ui::{INK, POPUP_TEXT_WIDTH, centred, popup_text, wrap};

/// The advisor's head, which stands on top of the popup's right end.
const HEAD: Vec2 = vec2(149.0, 110.0);
const MARGIN: f32 = 12.0;

/// Our own words: Civ III has only a short map message for this.
fn report(cities: &[String]) -> String {
    let names = match cities {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => cities.concat(),
    };
    format!(
        "Splendid news! The people of {names} adore your rule and have filled \
         the streets to celebrate We Love the King Day!"
    )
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
        if self.celebrations.is_empty() {
            return vec![];
        }
        let cities: Vec<_> = self.celebrations.iter().cloned().collect();
        let text = wrap(&report(&cities), 16, POPUP_TEXT_WIDTH);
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
    fn one_report_names_every_celebrating_city() {
        let names =
            |cities: &[&str]| report(&cities.iter().map(|c| c.to_string()).collect::<Vec<_>>());
        assert!(names(&["Veii"]).contains("The people of Veii adore your rule"));
        assert!(names(&["Rome", "Veii"]).contains("of Rome and Veii adore"));
        assert!(names(&["Rome", "Veii", "Antium"]).contains("of Rome, Veii and Antium adore"));
    }

    #[test]
    fn the_popup_sits_in_the_top_right_with_room_for_the_head() {
        let panel = place(1000.0, vec2(440.0, 120.0));
        assert_eq!((panel.right(), panel.y), (988.0, 122.0));
    }
}
