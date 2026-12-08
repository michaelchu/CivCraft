//! The question a captured city puts: install a governor, or raze it.

use super::city_list::{centred, wrap};
use super::government_view::dotted;
use super::*;

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const WIDTH: f32 = 440.0;
const ROW: f32 = 34.0;
const LINE: f32 = 19.0;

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
    pub(super) fn draw_capture(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(decision) = self.sim.capture_decision() else {
            return vec![];
        };
        let Some((city, wonder)) = self.sim.captured_city_view(decision.city_id) else {
            return vec![];
        };
        let tag = if wonder.is_some() {
            "SEIZE_CITY_WITH_WONDER"
        } else {
            "WE_CAPTURE_CITY_GOLD"
        };
        let popup = assets
            .standings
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
            .flat_map(|line| wrap(line, 16, WIDTH - 24.0))
            .collect();
        let top = 50.0 + text.len() as f32 * LINE + 8.0;
        let height = top + 2.0 * ROW + 44.0;
        let panel = Rect::new(
            ((screen_width() - WIDTH) / 2.0).floor(),
            ((screen_height() - height) / 2.0).floor(),
            WIDTH,
            height,
        );
        let art = &assets.menu;
        art.frame(panel);
        centred(&city, vec2(panel.center().x, panel.y + 30.0), 24, INK);
        for (index, line) in text.iter().enumerate() {
            let y = panel.y + 56.0 + index as f32 * LINE;
            draw_text(line, panel.x + 12.0, y, 16.0, INK);
        }
        // Swallow clicks on the map behind the popup.
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        for (index, ours) in ["Install a new governor.", "Raze the city!"]
            .into_iter()
            .enumerate()
        {
            let label = popup
                .and_then(|popup| popup.items.get(index))
                .map_or(ours, String::as_str);
            let row = Rect::new(
                panel.x + 8.0,
                panel.y + top + index as f32 * ROW,
                WIDTH - 16.0,
                28.0,
            );
            art.orb(
                vec2(row.x + 16.0, row.center().y),
                row.contains(ui_pointer()),
            );
            draw_text(label, row.x + 34.0, row.y + 19.0, 18.0, INK);
            if self.capture_choice == index {
                dotted(Rect::new(row.x + 30.0, row.y, row.w - 30.0, row.h));
            }
            actions.push((row, UiAction::CaptureChoice(index)));
        }
        let accept = UiAction::AnswerCapture(self.capture_choice == 1);
        art.ok_cancel(panel, accept, None, &mut actions);
        actions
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
