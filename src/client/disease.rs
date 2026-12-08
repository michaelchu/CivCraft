//! The report that disease has struck one of our cities.

use super::city_list::{centred, wrap};
use super::government_view::dotted;
use super::*;

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const WIDTH: f32 = 440.0;
const ROW: f32 = 34.0;
const LINE: f32 = 19.0;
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
    pub(super) fn draw_outbreak(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(outbreak) = self.sim.outbreak() else {
            return vec![];
        };
        let Some((city, _)) = self.sim.captured_city_view(outbreak.city_id) else {
            return vec![];
        };
        let popup = assets
            .standings
            .popup("VERBOSE_DISEASE_TERRAIN")
            .filter(|popup| !popup.words.is_empty());
        let words = popup.map_or(OURS, |popup| &popup.words);
        let ruler = self.sim.ruler_name(HUMAN);
        let paragraph = report(words, &city, outbreak.terrain.name(), &ruler);
        let text = wrap(&paragraph, 16, WIDTH - 24.0);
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
        for (index, ours) in ["Zoom to city.", "Continue."].into_iter().enumerate() {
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
            if self.outbreak_choice == index {
                dotted(Rect::new(row.x + 30.0, row.y, row.w - 30.0, row.h));
            }
            actions.push((row, UiAction::OutbreakChoice(index)));
        }
        let accept = UiAction::AnswerOutbreak(self.outbreak_choice == 0);
        art.ok_cancel(panel, accept, None, &mut actions);
        actions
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
