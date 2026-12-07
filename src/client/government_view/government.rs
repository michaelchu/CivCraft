//! The revolution question. Civ III has no government screen: the Domestic
//! Advisor's government box, or Shift+G, asks whether to revolt.

use super::super::city_list::wrap;
use super::super::*;

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);

/// Which of the Domestic Advisor's lines in `script.txt` applies.
fn revolution_tag(in_anarchy: bool, can_change: bool) -> &'static str {
    match (in_anarchy, can_change) {
        (true, _) => "ALREADYREVOLTING",
        (false, false) => "REVOLUTIONNOTAVAILABLE",
        (false, true) => "CONFIRMREVOLUTION",
    }
}

/// A script line up to its first `^`, which starts a further paragraph.
fn spoken(words: &str) -> &str {
    words.split('^').next().unwrap_or_default().trim()
}

impl Game {
    pub(in crate::client) fn draw_government(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(view) = self.sim.government_view(HUMAN) else {
            return vec![];
        };
        let choices: Vec<_> = view
            .options
            .iter()
            .filter(|option| option.enabled)
            .collect();
        let tag = revolution_tag(view.rates_locked, !choices.is_empty());
        let words = assets.domestic.line(tag);
        // $GOVERNMENT0 and the like do not appear in these three lines.
        let lines = wrap(spoken(words), 16, 250.0);
        let rows = choices.len() + 1;
        let height = 130.0 + rows as f32 * 32.0;
        let panel = Rect::new(
            ((screen_width() - 440.0) / 2.0).floor(),
            ((screen_height() - height) / 2.0).floor(),
            440.0,
            height,
        );
        draw_rectangle(
            panel.x,
            panel.y,
            panel.w,
            panel.h,
            Color::from_rgba(250, 238, 204, 255),
        );
        draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 2.0, INK);
        draw_text(
            "DOMESTIC ADVISOR",
            panel.x + 16.0,
            panel.y + 26.0,
            18.0,
            INK,
        );
        for (index, line) in lines.iter().enumerate() {
            let y = panel.y + 56.0 + index as f32 * 19.0;
            draw_text(line, panel.x + 16.0, y, 16.0, INK);
        }
        assets
            .domestic
            .draw_head(view.era, panel.point() + vec2(panel.w - 157.0, 8.0));
        let mut actions = Vec::new();
        let names = choices.iter().map(|option| {
            let action = UiAction::ChangeGovernment(option.government);
            (format!("Revolt: {}", option.name), action)
        });
        let leave = if choices.is_empty() { "OK" } else { "No" };
        for (index, (label, action)) in names
            .chain([(leave.to_owned(), UiAction::ToggleGovernment)])
            .enumerate()
        {
            let y = panel.y + 122.0 + index as f32 * 32.0;
            let button = Rect::new(panel.x + 16.0, y, panel.w - 32.0, 28.0);
            draw_ui_button(button, &label, true, false);
            actions.push((button, action));
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_advisor_answers_for_the_state_of_the_government() {
        assert_eq!(revolution_tag(true, false), "ALREADYREVOLTING");
        assert_eq!(revolution_tag(false, false), "REVOLUTIONNOTAVAILABLE");
        assert_eq!(revolution_tag(false, true), "CONFIRMREVOLUTION");
    }

    #[test]
    fn asides_after_a_caret_are_left_out() {
        assert_eq!(spoken("We are revolting! ^ ^An aside"), "We are revolting!");
    }
}
