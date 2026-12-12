//! The revolution popups. Civ III has no government screen: the Domestic
//! Advisor's government box, or Shift+G, asks whether to revolt. When the
//! anarchy ends the "Government Types" popup takes the choice.

use super::super::{Assets, Game, HUMAN, Rect, UiAction, vec2};
use crate::client::ui::{
    INK, centred, choice_rows, choices_height, choosing, popup_panel, popup_text, wrap,
};

const WIDTH: f32 = 360.0;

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
            .then(|| self.screens.government_choice.min(choices.len() - 1));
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
        let height = top + choices_height(rows.len()) + 40.0;
        let art = &assets.menu;
        let (panel, mut actions) = popup_panel(art, vec2(WIDTH, height));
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
        popup_text(panel, &lines);
        if advisor {
            assets.domestic.draw_head(
                view.era,
                crate::client::script_text::HAPPY,
                panel.point() + vec2(WIDTH - 156.0, 6.0),
            );
        }
        let action = |index| match picked {
            Some(_) => UiAction::GovernmentChoice(index),
            None if index == 0 => UiAction::Revolt,
            None => UiAction::ToggleGovernment,
        };
        // A second click on a government adopts it; the revolt question
        // takes its answer from the first click alone.
        let adopt = |index: usize| match picked {
            Some(_) => UiAction::ChangeGovernment(choices[index].government),
            None => UiAction::BlockMapClick,
        };
        let action = |index| choosing(index, action(index), adopt(index));
        choice_rows(art, panel, top, &rows, picked, action, &mut actions);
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
