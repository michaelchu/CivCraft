//! The question a captured city puts: install a governor, or raze it. A city
//! that wants to join us asks the same way: install one, or rebuff the rebels.

use super::advisor_popup::{Advisor, AdvisorPopup, rows, speaker_of};
use super::{Assets, Game, Rect, UiAction};

/// Our words, used if `script.txt` lacks Civ III's.
const OURS: &str = "$RULER_TITLE0, once again our magnificent armies are victorious! \
                    ^We captured $CITY1 and took $NUM0 gold.";
const OURS_WITH_WONDER: &str = "$RULER_TITLE0, once again our magnificent armies are \
                                victorious! ^We captured $CITY1 and took $NUM0 gold. \
                                ^We now control $WONDER3.";

const JOINS: &str = "$RULER_TITLE0, the citizens of $CITY1 have overthrown their \
                     oppressors and pledged allegiance to us!";
const JOINS_WITH_WONDER: &str = "$RULER_TITLE0, the citizens of $CITY1 have overthrown \
                                 their oppressors and pledged allegiance to us! \
                                 ^The city contains $WONDER3.";

impl Game {
    pub(in crate::client) fn draw_capture(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let (city_id, loot, joins) = if let Some(decision) = self.sim.capture_decision() {
            (decision.city_id, decision.loot, false)
        } else if let Some(offer) = self.sim.conversion_offer() {
            (offer.city_id, 0, true)
        } else {
            return vec![];
        };
        let Some((city, wonder)) = self.sim.captured_city_view(city_id) else {
            return vec![];
        };
        let (tag, ours) = match (joins, wonder.is_some()) {
            (false, true) => ("SEIZE_CITY_WITH_WONDER", OURS_WITH_WONDER),
            (false, false) => ("WE_CAPTURE_CITY_GOLD", OURS),
            (true, true) => ("WE_CONVERT_CITY_WITH_WONDER", JOINS_WITH_WONDER),
            (true, false) => ("WE_CONVERT_CITY", JOINS),
        };
        let second = if joins {
            "Rebuff the rebels."
        } else {
            "Raze the city!"
        };
        let popup = assets
            .standings()
            .popup(tag)
            .filter(|popup| !popup.words.is_empty());
        let words = popup.map_or(ours, |popup| &popup.words);
        let ruler = self.ruler_title();
        let wonder = wonder.unwrap_or_default();
        let gold = loot.to_string();
        let values = [
            ("$RULER_TITLE0", ruler.as_ref()),
            ("$CITY1", city.as_str()),
            ("$NUM0", gold.as_str()),
            ("$WONDER3", wonder.as_str()),
        ];
        let rows = rows(words, &values, "");
        let labels: Vec<String> = ["Install a new governor.", second]
            .into_iter()
            .enumerate()
            .map(|(index, ours)| {
                popup
                    .and_then(|popup| popup.items.get(index))
                    .map_or_else(|| ours.to_owned(), |item| item.replace("$CITY1", &city))
            })
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        let (advisor, mood) = speaker_of(popup, Advisor::Military);
        let picked = self.presentation.ceremonies.capture_choice;
        AdvisorPopup {
            advisor,
            mood,
            era: self.human_era().index(),
            rows: &rows,
            pulldown: None,
            labels: &labels,
            picked,
        }
        .draw(
            assets,
            UiAction::CaptureChoice,
            UiAction::AnswerCapture(picked == 1),
            UiAction::BlockMapClick,
            |_| UiAction::BlockMapClick,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::advisor_popup::{Row, Span};
    use super::*;

    #[test]
    fn popup_words_take_the_city_and_gold_and_break_at_carets() {
        let words = "$RULER_TITLE0, we [won!] ^We took $CITY1 and $NUM0 gold.";
        let values = [
            ("$RULER_TITLE0", "Caesar"),
            ("$CITY1", "Veii"),
            ("$NUM0", "12"),
        ];
        let line = |text: &str| Row {
            centred: false,
            spans: vec![Span::Words(text.to_owned())],
        };
        assert_eq!(
            rows(words, &values, ""),
            [line("Caesar, we won!"), line("We took Veii and 12 gold.")]
        );
    }
}
