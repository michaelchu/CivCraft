//! The report that one of our cities is celebrating We Love the King Day.

use super::*;
use crate::client::ui::{POPUP_TEXT_WIDTH, choice_popup, wrap};

const OURS: &str = "'We love the $TITLE0' day celebrated.";

fn report(words: &str) -> String {
    words.replace("$TITLE0", "King")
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
        choice_popup(
            &assets.menu,
            city,
            &wrap(&report(words), 16, POPUP_TEXT_WIDTH),
            &["Continue."],
            0,
            |_| UiAction::CloseCelebration,
            UiAction::CloseCelebration,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_fills_in_the_title() {
        assert_eq!(report("Long live the $TITLE0!"), "Long live the King!");
    }
}
