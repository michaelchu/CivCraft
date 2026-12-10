//! The question a captured city puts: install a governor, or raze it.

use super::{Assets, Game, HUMAN, Rect, UiAction};
use crate::client::ui::{POPUP_TEXT_WIDTH, choice_popup, wrap};
use crate::sim::CityId;

/// A Civ III popup's text as lines: `^` starts one, brackets only mark
/// emphasis, and the city, gold and wonder go where their names stand.
fn sentences(words: &str, city: &str, gold: i32, wonder: &str, ruler: &str) -> Vec<String> {
    words
        .replace(['[', ']'], "")
        .replace("$CITY1", city)
        .replace("$NUM0", &gold.to_string())
        .replace("$WONDER3", wonder)
        .replace("$RULER_TITLE0", ruler)
        .split('^')
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

impl Game {
    pub(in crate::client) fn draw_capture(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(decision) = self.sim.capture_decision() else {
            return vec![];
        };
        let Some((city, wonder)) = self.sim.captured_city_view(CityId::new(decision.city_id))
        else {
            return vec![];
        };
        let tag = if wonder.is_some() {
            "SEIZE_CITY_WITH_WONDER"
        } else {
            "WE_CAPTURE_CITY_GOLD"
        };
        let popup = assets
            .standings()
            .popup(tag)
            .filter(|popup| !popup.words.is_empty());
        let ours = format!(
            "We captured $CITY1 and took $NUM0 gold.{}",
            if wonder.is_some() {
                "^We now control $WONDER3."
            } else {
                ""
            }
        );
        let words = popup.map_or(ours.as_str(), |popup| &popup.words);
        let ruler = self.sim.ruler_name(HUMAN);
        let wonder = wonder.unwrap_or_default();
        let text: Vec<String> = sentences(words, &city, decision.loot, &wonder, &ruler)
            .iter()
            .flat_map(|line| wrap(line, 16, POPUP_TEXT_WIDTH))
            .collect();
        let labels: Vec<&str> = ["Install a new governor.", "Raze the city!"]
            .into_iter()
            .enumerate()
            .map(|(index, ours)| {
                popup
                    .and_then(|popup| popup.items.get(index))
                    .map_or(ours, String::as_str)
            })
            .collect();
        choice_popup(
            &assets.menu,
            &city,
            &text,
            &labels,
            self.presentation.ceremonies.capture_choice,
            UiAction::CaptureChoice,
            UiAction::AnswerCapture(self.presentation.ceremonies.capture_choice == 1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_words_take_the_city_and_gold_and_break_at_carets() {
        let words = "$RULER_TITLE0, we [won!] ^We took $CITY1 and $NUM0 gold.";
        assert_eq!(
            sentences(words, "Veii", 12, "", "Caesar"),
            ["Caesar, we won!", "We took Veii and 12 gold."]
        );
    }
}
