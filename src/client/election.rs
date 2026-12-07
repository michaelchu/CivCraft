//! The United Nations popups: whether to hold an election, the ballot and how
//! everyone voted. They look like the other popups of Civ III's `script.txt`.

use super::city_list::{centred, wrap};
use super::government_view::dotted;
use super::*;
use crate::sim::{Election, ElectionQuestion};

const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const WIDTH: f32 = 440.0;
const ROW: f32 = 34.0;
const LINE: f32 = 19.0;

impl Game {
    /// Whether the United Nations has something to show.
    pub(super) fn election_due(&self) -> bool {
        self.sim.election_question().is_some() || self.unseen_election().is_some()
    }

    pub(super) fn unseen_election(&self) -> Option<&Election> {
        self.sim
            .last_election()
            .filter(|election| self.election_seen != Some(election.turn))
    }

    pub(super) fn draw_election(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let words = &assets.standings;
        // Results name the leaders, so that each line reads as a sentence.
        let name = |owner: usize| self.sim.ruler_name(owner);
        let full = |owner: usize| format!("{} ({})", name(owner), self.sim.nation_name(owner));
        let (tag, caption) = match self.sim.election_question() {
            Some(ElectionQuestion::Hold) => ("DIPLOVICTORYVOTEOPTION", "United Nations Vote"),
            Some(ElectionQuestion::Ballot(_)) => {
                ("DIPLOVICTORYVOTE", "Vote for the Secretary-General")
            }
            None => ("DIPLOVICTORYVOTERESULTS", "Voting Results"),
        };
        let popup = words.popup(tag);
        let caption = popup
            .map(|popup| popup.caption.as_str())
            .filter(|caption| !caption.is_empty())
            .unwrap_or(caption);

        let mut text = Vec::new();
        let mut rows: Vec<(String, Option<usize>)> = Vec::new();
        match self.sim.election_question() {
            Some(ElectionQuestion::Hold) => {
                text = wrap(
                    popup.map_or("Hold an election?", |popup| &popup.words),
                    16,
                    WIDTH - 24.0,
                );
                for (index, ours) in ["Yes.", "No."].into_iter().enumerate() {
                    let item = popup.and_then(|popup| popup.items.get(index));
                    rows.push((item.map_or(ours, String::as_str).to_owned(), None));
                }
            }
            Some(ElectionQuestion::Ballot(candidates)) => {
                rows.extend(candidates.iter().map(|&owner| (full(owner), Some(owner))));
                rows.push((words.label(353, "Abstain").to_owned(), None));
            }
            None => {
                let Some(election) = self.unseen_election() else {
                    return vec![];
                };
                for &(voter, choice) in &election.votes {
                    text.push(match choice {
                        Some(choice) => format!(
                            "{} {} {}",
                            name(voter),
                            words.label(355, "votes for"),
                            name(choice)
                        ),
                        None => format!("{} {}", name(voter), words.label(354, "abstains")),
                    });
                }
                text.push(String::new());
                let outcome = match election.winner {
                    Some(winner) => format!("{} is elected Secretary-General.", full(winner)),
                    None => words
                        .popup("NODIPLOVICTORY")
                        .map_or("No majority was found.", |popup| &popup.words)
                        .to_owned(),
                };
                text.extend(wrap(&outcome, 16, WIDTH - 24.0));
            }
        }

        let top = 50.0 + text.len() as f32 * LINE + 8.0;
        let height = top + rows.len() as f32 * ROW + 44.0;
        let panel = Rect::new(
            ((screen_width() - WIDTH) / 2.0).floor(),
            ((screen_height() - height) / 2.0).floor(),
            WIDTH,
            height,
        );
        let art = &assets.menu;
        art.frame(panel);
        centred(caption, vec2(panel.center().x, panel.y + 30.0), 24, INK);
        for (index, line) in text.iter().enumerate() {
            let y = panel.y + 56.0 + index as f32 * LINE;
            draw_text(line, panel.x + 12.0, y, 16.0, INK);
        }
        // Swallow clicks on the map behind the popup.
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        let picked = self.election_choice.min(rows.len().saturating_sub(1));
        for (index, (label, _)) in rows.iter().enumerate() {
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
            if picked == index {
                dotted(Rect::new(row.x + 30.0, row.y, row.w - 30.0, row.h));
            }
            actions.push((row, UiAction::ElectionChoice(index)));
        }
        let accept = match self.sim.election_question() {
            Some(ElectionQuestion::Hold) => UiAction::HoldElection(picked == 0),
            Some(ElectionQuestion::Ballot(_)) => {
                UiAction::CastVote(rows.get(picked).and_then(|row| row.1))
            }
            None => UiAction::CloseElection,
        };
        art.ok_cancel(panel, accept, None, &mut actions);
        actions
    }
}
