//! The report that disease has struck one of our cities.

use super::advisor_popup::{Advisor, AdvisorPopup, rows, speaker_of};
use super::advisor_prompts::wise_men;
use super::{Assets, Game, HUMAN, Rect, UiAction};
use std::cell::RefCell;
use std::collections::HashSet;

const OURS: &str = "$RULER_TITLE1, the people of $CITY0 are dying of disease. \
                    The surrounding $TERRAIN3 may be unhealthy.";

#[derive(Default)]
struct OutbreakReportState {
    wise_men_roll: usize,
    verbose: bool,
    shown_leaders: HashSet<usize>,
}

thread_local! {
    static OUTBREAK_STATE: RefCell<OutbreakReportState> = RefCell::new(OutbreakReportState::default());
}

impl Game {
    /// Rolls the `wise_men` variant and tracks per-leader `VERBOSE_DISEASE_TERRAIN`
    /// display (`0x4bb323`) when an outbreak popup opens.
    pub(in crate::client) fn begin_outbreak_report(&self) {
        let roll = self.popup_roll() as usize;
        OUTBREAK_STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.wise_men_roll = roll;
            state.verbose = state.shown_leaders.insert(HUMAN);
        });
    }

    pub(in crate::client) fn draw_outbreak(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(outbreak) = self.sim.outbreak() else {
            return vec![];
        };
        let Some((city, _)) = self.sim.captured_city_view(outbreak.city_id) else {
            return vec![];
        };
        let (wise_roll, verbose) = OUTBREAK_STATE.with(|state| {
            let state = state.borrow();
            (state.wise_men_roll, state.verbose)
        });
        let standings = assets.standings();
        let popup = if verbose {
            standings.popup("VERBOSE_DISEASE_TERRAIN")
        } else {
            standings
                .popup("DISEASE_TERRAIN")
                .or_else(|| standings.popup("VERBOSE_DISEASE_TERRAIN"))
        }
        .filter(|popup| !popup.words.is_empty());
        let words = popup.map_or(OURS, |popup| &popup.words);
        let ruler = self.ruler_title();
        let era = self.human_era().index();
        let values = [
            ("$RULER_TITLE1", ruler.as_ref()),
            ("$CITY0", city.as_str()),
            ("$TERRAIN3", outbreak.terrain.name()),
            ("$WISEMEN2", wise_men(era, wise_roll)),
        ];
        let rows = rows(words, &values, "");
        let labels: Vec<&str> = ["Zoom to city.", "Continue."]
            .into_iter()
            .enumerate()
            .map(|(index, ours)| {
                popup
                    .and_then(|popup| popup.items.get(index))
                    .map_or(ours, String::as_str)
            })
            .collect();
        let (advisor, mood) = speaker_of(popup, Advisor::Domestic);
        let picked = self.presentation.ceremonies.outbreak_choice;
        AdvisorPopup {
            advisor,
            mood,
            era,
            rows: &rows,
            pulldown: None,
            labels: &labels,
            picked,
        }
        .draw(
            assets,
            UiAction::OutbreakChoice,
            UiAction::AnswerOutbreak(picked == 0),
            UiAction::BlockMapClick,
            |_| UiAction::BlockMapClick,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::advisor_popup::Span;
    use super::*;

    #[test]
    fn the_report_names_the_city_and_terrain_and_links_the_disease() {
        let words = "$RULER_TITLE1, [$CITY0] has $LINK<disease=GCON_Disease> from $TERRAIN3.";
        let values = [
            ("$RULER_TITLE1", "Caesar"),
            ("$CITY0", "Veii"),
            ("$TERRAIN3", "Jungle"),
        ];
        let spans = &rows(words, &values, "")[0].spans;
        assert_eq!(
            spans,
            &[
                Span::Words("Caesar, Veii has ".to_owned()),
                Span::Link("disease".to_owned()),
                Span::Words(" from Jungle.".to_owned()),
            ]
        );
    }
}
