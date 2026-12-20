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

/// Splits `^`-separated paragraphs and substitutes `$TITLE0` with the ruler title.
fn format_words(words: &str, ruler_title: &str) -> Vec<String> {
    words
        .split('^')
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .map(|paragraph| paragraph.replace("$TITLE0", ruler_title))
        .collect()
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
        let ruler = self.ruler_title();
        let paragraphs = format_words(&popup.words, &ruler);
        let mut lines = Vec::new();
        for paragraph in &paragraphs {
            lines.extend(wrap(paragraph, 16, text_width));
        }
        let rows: Vec<&str> = match picked {
            Some(_) => choices.iter().map(|option| option.name).collect(),
            None if asking => popup.items.iter().map(String::as_str).collect(),
            None => Vec::new(),
        };
        let top =
            (if advisor { 126.0_f32 } else { 78.0 }).max(56.0 + lines.len() as f32 * 19.0 + 8.0);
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
            let mood = popup
                .speaker
                .as_ref()
                .map_or(crate::client::script_text::HAPPY, |speaker| speaker.mood);
            assets
                .domestic
                .draw_head(view.era, mood, panel.point() + vec2(WIDTH - 156.0, 6.0));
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
    fn paragraphs_after_carets_are_kept_and_title_is_substituted() {
        assert_eq!(
            format_words("$TITLE0, we are revolting! ^ ^An aside", "Caesar"),
            vec!["Caesar, we are revolting!", "An aside"]
        );
    }
}
