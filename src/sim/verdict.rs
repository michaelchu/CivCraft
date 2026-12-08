//! How a game ended, and who the closing picture shows.

use super::{HUMAN, Simulation};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum VictoryKind {
    Conquest,
    Domination,
    Culture,
    Diplomatic,
    Space,
    /// The turns ran out.
    Score,
    /// We gave up.
    Retired,
    /// We were wiped off the map.
    Elimination,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GameResult {
    kind: VictoryKind,
    winner: Option<usize>,
}

pub(crate) struct VerdictRival {
    pub(crate) owner: usize,
    pub(crate) civilization_id: Option<String>,
    pub(crate) eliminated: bool,
}

pub(crate) struct VerdictView {
    pub(crate) kind: VictoryKind,
    pub(crate) won: bool,
    pub(crate) civilization_id: Option<String>,
    /// For a winner the wiped out come first; for a loser the victor does.
    pub(crate) rivals: Vec<VerdictRival>,
}

impl Simulation {
    /// Ends the game, unless it has ended already.
    pub(super) fn finish_game(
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

    pub(super) fn retire(&mut self) -> bool {
        let ends = self.game_over.is_none();
        self.finish_game(VictoryKind::Retired, None, "You have retired.".to_owned());
        ends
    }

    pub(crate) fn verdict_view(&self) -> Option<VerdictView> {
        let GameResult { kind, winner } = self.game_result?;
        let won = winner == Some(HUMAN);
        let mut rivals: Vec<VerdictRival> = self
            .campaign_civilizations()
            .filter(|&owner| owner != HUMAN)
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
            civilization_id: self.players[HUMAN].civilization_id.clone(),
            rivals,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(game.apply(super::super::Command::Retire));
        let verdict = game.verdict_view().unwrap();
        assert_eq!((verdict.kind, verdict.won), (VictoryKind::Retired, false));
        assert!(!game.apply(super::super::Command::Retire));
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
