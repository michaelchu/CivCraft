//! The report that disease has struck one of our cities.

use super::{Assets, Game, HUMAN, Rect, UiAction};
use crate::client::ui::{POPUP_TEXT_WIDTH, choice_popup, wrap};
use crate::sim::CityId;

const OURS: &str = "$RULER_TITLE1, the people of $CITY0 are dying of disease. \
                    The surrounding $TERRAIN3 may be unhealthy.";

/// Civ III's wording as one paragraph: brackets only mark emphasis, a link
/// shows its text, and the names go where their placeholders stand.
fn report(words: &str, city: &str, terrain: &str, ruler: &str) -> String {
    let mut text = words
        .replace(['[', ']', '^'], "")
        .replace("$RULER_TITLE1", ruler)
        .replace("$CITY0", city)
        .replace("$TERRAIN3", terrain)
        .replace("$WISEMEN2", "wise men");
    while let Some(start) = text.find("$LINK<") {
        let Some(end) = text[start..].find('>').map(|end| start + end) else {
            break;
        };
        let shown = text[start + 6..end].split('=').next().unwrap_or_default();
        text = format!("{}{shown}{}", &text[..start], &text[end + 1..]);
    }
    text
}

impl Game {
    pub(in crate::client) fn draw_outbreak(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(outbreak) = self.sim.outbreak() else {
            return vec![];
        };
        let Some((city, _)) = self.sim.captured_city_view(CityId::new(outbreak.city_id)) else {
            return vec![];
        };
        let popup = assets
            .standings()
            .popup("VERBOSE_DISEASE_TERRAIN")
            .filter(|popup| !popup.words.is_empty());
        let words = popup.map_or(OURS, |popup| &popup.words);
        let ruler = self.sim.ruler_name(HUMAN);
        let paragraph = report(words, &city, outbreak.terrain.name(), &ruler);
        let text = wrap(&paragraph, 16, POPUP_TEXT_WIDTH);
        let labels: Vec<&str> = ["Zoom to city.", "Continue."]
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
            self.presentation.ceremonies.outbreak_choice,
            UiAction::OutbreakChoice,
            UiAction::AnswerOutbreak(self.presentation.ceremonies.outbreak_choice == 0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_the_city_and_terrain_and_shows_link_text() {
        let words = "$RULER_TITLE1, [$CITY0] has $LINK<disease=GCON_Disease> from $TERRAIN3.";
        assert_eq!(
            report(words, "Veii", "Jungle", "Caesar"),
            "Caesar, Veii has disease from Jungle."
        );
    }
}
