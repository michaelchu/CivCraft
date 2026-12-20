//! The popup that ends a game, before the picture: "You Win!!",
//! "Congratulations!" or "We are disgraced!", with what was won or suffered.

use super::{Assets, Game, HUMAN, Rect, UiAction, screen_height, screen_width, vec2};
use crate::client::ui::{INK, POPUP_TEXT_WIDTH, centred, popup_text, wrap};
use crate::sim::ScriptLine;
use crate::sim::VictoryKind;

/// The `script.txt` sections for this ending: the `_TT` (time-tracked) tag and
/// its non-`_TT` fallback (`0x4fa246`).
fn tags(won: bool, kind: VictoryKind) -> (&'static str, &'static str) {
    match (won, kind) {
        (true, VictoryKind::Score) => ("END_GAME_WIN2_TT", "END_GAME_WIN2"),
        (true, _) => ("END_GAME_WIN_TT", "END_GAME_WIN"),
        (false, _) => ("END_GAME_LOSS_TT", "END_GAME_LOSS"),
    }
}

/// The `#LABELS` entry that names what was achieved or suffered (`$TYPE0`):
/// "a Conquest Victory", "an embarrassing Space Race defeat", and so on.
fn type_label(won: bool, kind: VictoryKind) -> Option<usize> {
    use VictoryKind::*;
    let (victory, defeat) = match kind {
        Domination => (572, 589),
        Space => (573, 590),
        Diplomatic => (574, 591),
        Conquest => (575, 592),
        Culture => (576, 593),
        Score => (0, 595),
        // Gave up or wiped out: no one's victory is named.
        Retired | Elimination => (0, 588),
    };
    match (won, victory) {
        (true, 0) => None,
        (true, at) => Some(at),
        (false, _) => Some(defeat),
    }
}

/// The popup's paragraphs, with `$WHO1` (our leader), `$TYPE0` and the time
/// spent put in. A `^` starts each line of script.txt's text; a lone one is
/// the blank line between paragraphs.
fn paragraphs(text: &str, who: &str, kind: &str, play_seconds: u64) -> Vec<String> {
    let values = [
        ("$NUM0", play_seconds / 3600),
        ("$NUM1", play_seconds / 60 % 60),
        ("$NUM2", play_seconds % 60),
    ];
    let line = ScriptLine {
        tag: String::new(),
        values: values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.to_string()))
            .collect(),
    };
    let mut text = crate::client::reports::notices::plurals(text, &line)
        .replace("$WHO1", who)
        .replace("$TYPE0", kind);
    for (name, value) in &line.values {
        text = text.replace(name.as_str(), value);
    }
    text.split('^')
        .map(str::trim)
        .skip(1)
        .map(str::to_owned)
        .collect()
}

impl Game {
    /// The caption and words of the closing popup, or `None` when the game is
    /// not over.
    pub(in crate::client) fn end_game_popup(
        &self,
        assets: &Assets,
    ) -> Option<(String, Vec<String>)> {
        let verdict = self.sim.verdict_view()?;
        let standings = assets.standings();
        let (tt, plain) = tags(verdict.won, verdict.kind);
        let popup = if verdict.play_seconds > 0 {
            standings.popup(tt).or_else(|| standings.popup(plain))
        } else {
            standings.popup(plain).or_else(|| standings.popup(tt))
        }?;
        let kind =
            type_label(verdict.won, verdict.kind).map_or("", |index| standings.label(index, ""));
        Some((
            popup.caption.clone(),
            paragraphs(
                &popup.words,
                &self.sim.ruler_name(HUMAN),
                kind,
                verdict.play_seconds,
            ),
        ))
    }

    pub(in crate::client) fn end_game_keys(&mut self, enter: bool, escape: bool) {
        if enter || escape {
            self.perform_action(UiAction::CloseEndGame);
        }
    }

    pub(in crate::client) fn draw_end_game(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some((caption, text)) = self.end_game_popup(assets) else {
            return vec![];
        };
        // A blank line stays blank between the paragraphs.
        let text: Vec<String> = text
            .iter()
            .flat_map(|paragraph| {
                if paragraph.is_empty() {
                    vec![String::new()]
                } else {
                    wrap(paragraph, 16, POPUP_TEXT_WIDTH)
                }
            })
            .collect();
        let size = vec2(POPUP_TEXT_WIDTH + 24.0, 96.0 + text.len() as f32 * 19.0);
        let panel = Rect::new(
            (screen_width() - size.x) / 2.0,
            (screen_height() - size.y) / 2.0,
            size.x,
            size.y,
        );
        assets.menu.frame(panel);
        centred(&caption, vec2(panel.center().x, panel.y + 30.0), 24, INK);
        popup_text(panel, &text);
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        assets
            .menu
            .ok_cancel(panel, UiAction::CloseEndGame, None, &mut actions);
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_ending_reads_its_own_section_and_fallback() {
        assert_eq!(
            tags(true, VictoryKind::Space),
            ("END_GAME_WIN_TT", "END_GAME_WIN")
        );
        assert_eq!(
            tags(true, VictoryKind::Score),
            ("END_GAME_WIN2_TT", "END_GAME_WIN2")
        );
        assert_eq!(
            tags(false, VictoryKind::Score),
            ("END_GAME_LOSS_TT", "END_GAME_LOSS")
        );
        assert_eq!(
            tags(false, VictoryKind::Retired),
            ("END_GAME_LOSS_TT", "END_GAME_LOSS")
        );
    }

    #[test]
    fn only_a_real_victory_or_defeat_names_its_kind() {
        assert_eq!(type_label(true, VictoryKind::Culture), Some(576));
        assert_eq!(type_label(false, VictoryKind::Culture), Some(593));
        assert_eq!(type_label(true, VictoryKind::Score), None);
        assert_eq!(type_label(false, VictoryKind::Score), Some(595));
        assert_eq!(type_label(false, VictoryKind::Retired), Some(588));
        assert_eq!(type_label(false, VictoryKind::Elimination), Some(588));
    }

    #[test]
    fn the_words_name_our_leader_what_was_won_and_the_time_spent() {
        let text = "^Congratulations $WHO1!  You have achieved $TYPE0. ^ \
                    ^Time Spent: $NUM0 $<#0:hour:hours>, $NUM1 $<#1:minute:minutes>, \
                    and $NUM2 $<#2:second:seconds>.";
        assert_eq!(
            paragraphs(
                text,
                "Caesar",
                "a Conquest Victory",
                42 * 3600 + 56 * 60 + 23
            ),
            [
                "Congratulations Caesar!  You have achieved a Conquest Victory.",
                "",
                "Time Spent: 42 hours, 56 minutes, and 23 seconds."
            ]
        );
        let one = paragraphs(text, "Caesar", "x", 3600 + 60 + 1);
        assert_eq!(one[2], "Time Spent: 1 hour, 1 minute, and 1 second.");
    }
}
