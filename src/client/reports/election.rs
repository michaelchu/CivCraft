//! The United Nations popups: whether to hold an election, the ballot and how
//! everyone voted. They look like the other popups of Civ III's `script.txt`.

use super::{Assets, Game, Rect, UiAction};
use crate::client::ui::{POPUP_TEXT_WIDTH, choice_popup, wrap};
use crate::sim::{Election, ElectionQuestion};

impl Game {
    /// Whether the United Nations has something to show.
    pub(in crate::client) fn election_due(&self) -> bool {
        self.sim.election_question().is_some() || self.unseen_election().is_some()
    }

    pub(in crate::client) fn unseen_election(&self) -> Option<&Election> {
        self.sim
            .last_election()
            .filter(|election| self.presentation.ceremonies.election_seen != Some(election.turn))
    }

    pub(in crate::client) fn draw_election(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let words = assets.standings();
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
                    POPUP_TEXT_WIDTH,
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
                text.extend(wrap(&outcome, 16, POPUP_TEXT_WIDTH));
            }
        }

        let picked = self
            .presentation
            .ceremonies
            .election_choice
            .min(rows.len().saturating_sub(1));
        let accept = match self.sim.election_question() {
            Some(ElectionQuestion::Hold) => UiAction::HoldElection(picked == 0),
            Some(ElectionQuestion::Ballot(_)) => {
                UiAction::CastVote(rows.get(picked).and_then(|row| row.1))
            }
            None => UiAction::CloseElection,
        };
        let labels: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
        choice_popup(
            &assets.menu,
            caption,
            &text,
            &labels,
            picked,
            UiAction::ElectionChoice,
            accept,
        )
    }
}
