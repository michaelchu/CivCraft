//! The revolution popups. Civ III has no government screen: the Domestic
//! Advisor's government box, or Shift+G, asks whether to revolt. When the
//! anarchy ends the "Government Types" popup takes the choice.

use super::super::city_list::{centred, wrap};
use super::super::*;

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const WIDTH: f32 = 360.0;
const ROW: f32 = 34.0;

/// Which popup of `script.txt` answers the government box.
fn revolution_tag(choice_due: bool, in_anarchy: bool, can_revolt: bool) -> &'static str {
    match (choice_due, in_anarchy, can_revolt) {
        (true, _, _) => "CHANGE_GOVERNMENT",
        (false, true, _) => "ALREADYREVOLTING",
        (false, false, false) => "REVOLUTIONNOTAVAILABLE",
        (false, false, true) => "CONFIRMREVOLUTION",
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
        let tag = revolution_tag(view.choice_due, view.rates_locked, view.can_revolt);
        let picked = (view.choice_due && !choices.is_empty())
            .then(|| self.government_choice.min(choices.len() - 1));
        let Some(popup) = assets.domestic.popup(tag) else {
            return vec![];
        };
        let asking = tag == "CONFIRMREVOLUTION";
        // The advisor speaks the question and the refusals.
        let advisor = picked.is_none();
        let text_width = if advisor { WIDTH - 170.0 } else { WIDTH - 24.0 };
        let lines = wrap(spoken(&popup.words), 16, text_width);
        let rows: Vec<&str> = match picked {
            Some(_) => choices.iter().map(|option| option.name).collect(),
            None if asking => popup.items.iter().map(String::as_str).collect(),
            None => Vec::new(),
        };
        let top = if advisor { 126.0 } else { 78.0 };
        let height = top + rows.len() as f32 * ROW + 40.0;
        let panel = Rect::new(
            ((screen_width() - WIDTH) / 2.0).floor(),
            ((screen_height() - height) / 2.0).floor(),
            WIDTH,
            height,
        );
        let art = &assets.menu;
        art.frame(panel);
        let title = if advisor {
            "Domestic Advisor"
        } else {
            &popup.caption
        };
        let title_x = if advisor {
            panel.x + (WIDTH - 150.0) * 0.5
        } else {
            panel.center().x
        };
        centred(title, vec2(title_x, panel.y + 30.0), 24, INK);
        for (index, line) in lines.iter().enumerate() {
            let y = panel.y + 56.0 + index as f32 * 19.0;
            draw_text(line, panel.x + 12.0, y, 16.0, INK);
        }
        if advisor {
            assets
                .domestic
                .draw_head(view.era, panel.point() + vec2(WIDTH - 156.0, 6.0));
        }
        // Swallow clicks on the map behind the popup.
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        for (index, label) in rows.iter().enumerate() {
            let row = Rect::new(
                panel.x + 8.0,
                panel.y + top + index as f32 * ROW,
                WIDTH - 16.0,
                28.0,
            );
            let selected = picked == Some(index);
            art.orb(
                vec2(row.x + 16.0, row.center().y),
                row.contains(ui_pointer()),
            );
            draw_text(label, row.x + 34.0, row.y + 19.0, 18.0, INK);
            if selected {
                dotted(Rect::new(row.x + 30.0, row.y, row.w - 30.0, row.h));
            }
            let action = if picked.is_some() {
                UiAction::GovernmentChoice(index)
            } else if index == 0 {
                UiAction::Revolt
            } else {
                UiAction::ToggleGovernment
            };
            actions.push((row, action));
        }
        let accept = match picked {
            Some(index) => UiAction::ChangeGovernment(choices[index].government),
            None if asking => UiAction::Revolt,
            None => UiAction::ToggleGovernment,
        };
        // A government has to be chosen, so that popup has no X.
        let cancel = asking.then_some(UiAction::ToggleGovernment);
        art.ok_cancel(panel, accept, cancel, &mut actions);
        actions
    }
}

/// The dotted box around the chosen row.
pub(in crate::client) fn dotted(rect: Rect) {
    let mut x = rect.x;
    while x < rect.right() {
        for y in [rect.y, rect.bottom()] {
            draw_rectangle(x, y, 1.0, 1.0, INK);
        }
        x += 3.0;
    }
    let mut y = rect.y;
    while y < rect.bottom() {
        for x in [rect.x, rect.right()] {
            draw_rectangle(x, y, 1.0, 1.0, INK);
        }
        y += 3.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_advisor_answers_for_the_state_of_the_government() {
        assert_eq!(revolution_tag(true, true, false), "CHANGE_GOVERNMENT");
        assert_eq!(revolution_tag(false, true, false), "ALREADYREVOLTING");
        assert_eq!(
            revolution_tag(false, false, false),
            "REVOLUTIONNOTAVAILABLE"
        );
        assert_eq!(revolution_tag(false, false, true), "CONFIRMREVOLUTION");
    }

    #[test]
    fn asides_after_a_caret_are_left_out() {
        assert_eq!(spoken("We are revolting! ^ ^An aside"), "We are revolting!");
    }
}
