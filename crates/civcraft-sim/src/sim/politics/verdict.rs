//! How a game ended, and who the closing picture shows.

use crate::sim::Simulation;
use crate::sim::VictoryKind;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    kind: VictoryKind,
    winner: Option<usize>,
}

pub struct VerdictRival {
    pub owner: usize,
    pub civilization_id: Option<String>,
    pub eliminated: bool,
}

pub struct VerdictView {
    pub kind: VictoryKind,
    pub won: bool,
    pub civilization_id: Option<String>,
    /// For a winner the wiped out come first; for a loser the victor does.
    pub rivals: Vec<VerdictRival>,
    /// Seconds spent playing the game, as the client counted them.
    pub play_seconds: u64,
}

impl Simulation {
    /// Ends the game, unless it has ended already.
    pub(in crate::sim) fn finish_game(
        &mut self,
        kind: VictoryKind,
        winner: Option<usize>,
        message: String,
    ) {
        if self.game_over.is_none() {
            self.game_over = Some(message);
            self.game_result = Some(GameResult { kind, winner });
        }
    }

    pub(in crate::sim) fn retire(&mut self) -> bool {
        let ends = self.game_over.is_none();
        self.finish_game(VictoryKind::Retired, None, "You have retired.".to_owned());
        ends
    }

    /// How the game ended and who won, once it has ended.
    pub fn game_result(&self) -> Option<(VictoryKind, Option<usize>)> {
        self.game_result.map(|result| (result.kind, result.winner))
    }

    pub fn verdict_view(&self) -> Option<VerdictView> {
        let GameResult { kind, winner } = self.game_result?;
        let won = winner == Some(self.viewer());
        let mut rivals: Vec<VerdictRival> = self
            .campaign_civilizations()
            .filter(|&owner| !self.is_viewer(owner))
            .map(|owner| VerdictRival {
                owner,
                civilization_id: self.players[owner].civilization_id.clone(),
                eliminated: !self.player_alive(owner),
            })
            .collect();
        rivals.sort_by_key(|rival| {
            if won {
                !rival.eliminated
            } else {
                winner != Some(rival.owner)
            }
        });
        Some(VerdictView {
            kind,
            won,
            civilization_id: self.players[self.viewer()].civilization_id.clone(),
            rivals,
            play_seconds: self.play_seconds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    fn game() -> Simulation {
        Simulation::new(crate::test_support::seeded_map())
    }

    #[test]
    fn a_finished_game_remembers_who_won_and_how() {
        let mut game = game();
        assert!(game.verdict_view().is_none());
        game.finish_game(VictoryKind::Space, Some(1), "A ship left.".into());
        let verdict = game.verdict_view().unwrap();
        assert_eq!((verdict.kind, verdict.won), (VictoryKind::Space, false));
        // The winner heads the faces around a beaten player.
        assert_eq!(verdict.rivals[0].owner, 1);
        assert!(verdict.rivals.iter().all(|rival| rival.owner != HUMAN));
    }

    #[test]
    fn retiring_ends_the_game_as_a_loss() {
        let mut game = game();
        assert!(game.apply(crate::sim::Command::Retire));
        let verdict = game.verdict_view().unwrap();
        assert_eq!((verdict.kind, verdict.won), (VictoryKind::Retired, false));
        assert!(!game.apply(crate::sim::Command::Retire));
    }

    #[test]
    fn only_the_first_ending_counts() {
        let mut game = game();
        game.finish_game(VictoryKind::Culture, Some(HUMAN), "First.".into());
        game.finish_game(VictoryKind::Score, Some(1), "Second.".into());
        let verdict = game.verdict_view().unwrap();
        assert_eq!((verdict.kind, verdict.won), (VictoryKind::Culture, true));
    }

    #[test]
    fn rivals_wiped_out_come_first_for_a_winner() {
        let mut game = game();
        let last = game.campaign_civilizations().last().unwrap();
        game.units.retain(|unit| unit.owner != last);
        game.cities.retain(|city| city.owner != last);
        game.finish_game(VictoryKind::Domination, Some(HUMAN), "Ours.".into());
        let rivals = game.verdict_view().unwrap().rivals;
        assert_eq!((rivals[0].owner, rivals[0].eliminated), (last, true));
        assert!(!rivals[1].eliminated);
    }
}
