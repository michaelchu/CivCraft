//! Elections for the United Nations Secretary-General, and with them the
//! diplomatic victory.

use crate::rules::Building;
use crate::rules::engine_rules::VictoryCondition;
use crate::sim::{Attitude, BARBARIANS, PlayerSlot, Simulation};

/// Turns from one chance to hold an election to the next.
const INTERVAL: i32 = 11;
/// Percent of the world's land or people that puts a civilization up.
const CANDIDATE_PERCENT: i64 = 25;
const MAX_CANDIDATES: usize = 3;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct UnitedNations {
    /// The first turn the owner may be asked again.
    next_turn: i32,
    /// What the human is being asked.
    waiting: Option<ElectionQuestion>,
    pub(in crate::sim) last: Option<Election>,
}

impl UnitedNations {
    /// What anyone knows: the last election's result. When the next one
    /// may be called, and any question waiting for the owner, stay out.
    pub(in crate::sim) fn public(&self) -> Self {
        Self {
            last: self.last.clone(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ElectionQuestion {
    /// Whether to hold an election.
    Hold,
    /// Which of these to vote for.
    Ballot(Vec<usize>),
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Election {
    pub turn: i32,
    /// Each voter and their choice; none is an abstention.
    pub votes: Vec<(usize, Option<usize>)>,
    pub winner: Option<usize>,
}

/// A valid answer to a ballot. A rejected answer cannot close the poll.
#[derive(Clone, Copy)]
pub(in crate::sim) enum BallotChoice {
    Abstain,
    Candidate(PlayerSlot),
}

impl BallotChoice {
    /// Election records and the brain interface use the original slot indices.
    pub(in crate::sim) fn candidate(self) -> Option<usize> {
        match self {
            Self::Abstain => None,
            Self::Candidate(slot) => Some(slot.index()),
        }
    }
}

impl Simulation {
    /// Who holds the United Nations.
    pub(in crate::sim) fn united_nations_owner(&self) -> Option<usize> {
        self.cities
            .iter()
            .find(|city| city.buildings.contains(&Building::UNITED_NATIONS))
            .map(|city| city.owner)
    }

    pub fn election_question(&self) -> Option<&ElectionQuestion> {
        self.diplomacy.united_nations.waiting.as_ref()
    }

    pub fn nation_name(&self, owner: usize) -> String {
        self.players
            .get(owner)
            .map_or_else(String::new, |player| player.name.clone())
    }

    pub fn ruler_name(&self, owner: usize) -> String {
        self.players
            .get(owner)
            .map_or_else(String::new, |player| player.leader_name())
    }

    pub fn last_election(&self) -> Option<&Election> {
        self.diplomacy.united_nations.last.as_ref()
    }

    /// Offers or holds an election when one is due.
    pub(in crate::sim) fn advance_united_nations(&mut self) {
        // A question left unanswered is a refusal or an abstention.
        match self.diplomacy.united_nations.waiting.take() {
            Some(ElectionQuestion::Ballot(candidates)) => {
                self.hold_election(&candidates, BallotChoice::Abstain)
            }
            Some(ElectionQuestion::Hold) | None => {}
        }
        if self.game_over.is_some() || !self.victory_enabled(VictoryCondition::Diplomatic) {
            return;
        }
        let Some(owner) = self.united_nations_owner() else {
            return;
        };
        if owner == BARBARIANS || self.turn < self.diplomacy.united_nations.next_turn {
            return;
        }
        self.diplomacy.united_nations.next_turn = self.turn + INTERVAL;
        let viewer = self.viewer();
        let human = self.is_human_controlled(viewer) && self.player_alive(viewer);
        if human && self.is_viewer(owner) {
            self.diplomacy.united_nations.waiting = Some(ElectionQuestion::Hold);
            return;
        }
        let candidates = self.election_candidates(owner);
        if candidates.len() < 2 {
            return;
        }
        // A computer owner's brain decides whether to call it (the classic
        // one always does); a person or an inert seat away from the screen
        // has it called as before.
        if let Some(brain) = self.brain(owner)
            && !brain.hold_election(self, owner)
        {
            return;
        }
        if human {
            self.diplomacy.united_nations.waiting = Some(ElectionQuestion::Ballot(candidates));
        } else {
            self.hold_election(&candidates, BallotChoice::Abstain);
        }
    }

    /// The human owner's answer to holding an election. Only the person at
    /// the screen is asked, so another seat's command is refused.
    pub(in crate::sim) fn answer_election_offer(&mut self, hold: bool) -> bool {
        if !self.is_viewer(self.actor())
            || self.diplomacy.united_nations.waiting != Some(ElectionQuestion::Hold)
        {
            return false;
        }
        self.diplomacy.united_nations.waiting = None;
        if hold {
            let candidates = self.election_candidates(self.viewer());
            if candidates.len() >= 2 {
                self.diplomacy.united_nations.waiting = Some(ElectionQuestion::Ballot(candidates));
            }
        }
        true
    }

    /// Check the live roster independently of the (possibly saved) ballot.
    pub(in crate::sim) fn checked_vote(
        &self,
        candidates: &[usize],
        choice: Option<usize>,
    ) -> Option<BallotChoice> {
        let Some(index) = choice else {
            return Some(BallotChoice::Abstain);
        };
        let slot = self.player_slot(index)?;
        candidates
            .contains(&slot.index())
            .then_some(BallotChoice::Candidate(slot))
    }

    /// The human's vote, which closes the ballot. Only the person at the
    /// screen is asked, so another seat's command is refused.
    pub(in crate::sim) fn cast_vote(&mut self, choice: Option<usize>) -> bool {
        if !self.is_viewer(self.actor()) {
            return false;
        }
        let Some(ElectionQuestion::Ballot(candidates)) =
            self.diplomacy.united_nations.waiting.clone()
        else {
            return false;
        };
        let Some(choice) = self.checked_vote(&candidates, choice) else {
            return false;
        };
        self.diplomacy.united_nations.waiting = None;
        self.hold_election(&candidates, choice);
        true
    }

    /// The owner, then up to two others with enough of the world. With nobody
    /// else qualified, the most populous stands against the owner.
    pub(in crate::sim) fn election_candidates(&self, owner: usize) -> Vec<usize> {
        let mut others: Vec<(usize, i64, i64)> = self
            .voters()
            .filter(|&other| other != owner)
            .map(|other| {
                let (land, people) = self.world_shares(other);
                (other, land, people)
            })
            .collect();
        let size = |other: usize| -> i64 {
            self.cities_owned_by(other)
                .map(|city| i64::from(city.size))
                .sum()
        };
        others.sort_by_key(|&(other, ..)| std::cmp::Reverse(size(other)));
        let mut candidates = vec![owner];
        candidates.extend(
            others
                .iter()
                .filter(|&&(_, land, people)| {
                    land >= CANDIDATE_PERCENT || people >= CANDIDATE_PERCENT
                })
                .take(MAX_CANDIDATES - 1)
                .map(|&(other, ..)| other),
        );
        if candidates.len() == 1 {
            candidates.extend(others.first().map(|&(other, ..)| other));
        }
        candidates
    }

    fn voters(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.players.len()).filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
    }

    /// A computer owner of the United Nations calls a vote only when itself
    /// and the nations Gracious towards it are more than half (`0x443920`).
    pub(in crate::sim) fn expects_to_win_election(&self, owner: usize) -> bool {
        let backers = self
            .voters()
            .filter(|&voter| {
                let score = self.attitude_score_ignoring_power(voter, owner);
                voter == owner || self.attitude_word(score) == Attitude::Gracious
            })
            .count();
        backers * 2 > self.voters().count()
    }

    /// A candidate backs itself. Others back the one with the lowest attitude
    /// score below 0, the first of equals, whatever its power (`0x443990`).
    pub(in crate::sim) fn computer_vote(
        &self,
        voter: usize,
        candidates: &[usize],
    ) -> Option<usize> {
        if candidates.contains(&voter) {
            return Some(voter);
        }
        candidates
            .iter()
            .map(|&candidate| {
                let score = self.attitude_score_ignoring_power(voter, candidate);
                (score, candidate)
            })
            .filter(|&(score, _)| score < 0)
            .min()
            .map(|(_, candidate)| candidate)
    }

    fn hold_election(&mut self, candidates: &[usize], human_choice: BallotChoice) {
        let voters: Vec<_> = self.voters().collect();
        let mut votes = Vec::with_capacity(voters.len());
        for voter in voters {
            let choice = if self.is_interactive_viewer(voter) {
                human_choice.candidate()
            } else if self.is_agent(voter)
                && let Some(brain) = self.brain(voter)
            {
                // A vote for someone not standing is an abstention.
                let answer = brain.vote(self, voter, candidates);
                self.checked_vote(candidates, answer)
                    .and_then(BallotChoice::candidate)
            } else {
                self.computer_vote(voter, candidates)
            };
            votes.push((voter, choice));
        }
        let winner = candidates.iter().copied().find(|&candidate| {
            let backing = votes
                .iter()
                .filter(|vote| vote.1 == Some(candidate))
                .count();
            backing * 2 > votes.len()
        });
        if let Some(winner) = winner {
            self.finish_game(
                crate::sim::VictoryKind::Diplomatic,
                Some(winner),
                format!(
                    "{} wins a diplomatic victory in the United Nations.",
                    self.players[winner].name
                ),
            );
        }
        self.diplomacy.united_nations.last = Some(Election {
            turn: self.turn,
            votes,
            winner,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::diplomacy::war_planning_game;

    /// The human holds the United Nations.
    fn game() -> Simulation {
        let mut game = war_planning_game();
        let city = game
            .cities
            .iter_mut()
            .find(|city| city.owner == HUMAN)
            .unwrap();
        city.buildings.push(Building::UNITED_NATIONS);
        game
    }

    #[test]
    fn the_human_owner_is_asked_and_again_eleven_turns_later() {
        let mut game = game();
        game.turn = 20;
        game.advance_united_nations();
        assert_eq!(game.election_question(), Some(&ElectionQuestion::Hold));
        assert!(game.answer_election_offer(false));
        game.turn = 30;
        game.advance_united_nations();
        assert_eq!(game.election_question(), None);
        game.turn = 31;
        game.advance_united_nations();
        assert_eq!(game.election_question(), Some(&ElectionQuestion::Hold));
    }

    #[test]
    fn two_stand_even_when_only_the_owner_qualifies() {
        let game = game();
        let candidates = game.election_candidates(HUMAN);
        assert!((2..=MAX_CANDIDATES).contains(&candidates.len()));
        assert_eq!(candidates[0], HUMAN);
    }

    #[test]
    fn an_invalid_slot_never_counts_as_an_abstention_or_closes_the_ballot() {
        use crate::sim::Command;
        let mut game = game();
        game.advance_united_nations();
        assert!(game.answer_election_offer(true));
        let ballot = game.election_question().cloned();
        let outside = game.players.len();
        // Even an out-of-date candidate list cannot confer roster membership.
        assert!(game.checked_vote(&[outside], Some(outside)).is_none());
        for index in [BARBARIANS, outside, usize::MAX] {
            assert!(!game.apply(Command::Vote(Some(index))));
            assert_eq!(game.election_question(), ballot.as_ref());
            assert!(game.last_election().is_none());
        }
        assert!(game.apply(Command::Vote(None)));
        assert!(game.election_question().is_none());
        assert!(game.last_election().unwrap().votes.contains(&(HUMAN, None)));
    }

    #[test]
    fn a_majority_of_all_voters_wins_and_abstentions_count_against() {
        let mut game = game();
        game.advance_united_nations();
        game.answer_election_offer(true);
        let voters = game.voters().count();
        for voter in game.voters().collect::<Vec<_>>() {
            for other in 0..game.players.len() {
                game.set_scenario_attitude(voter, other, 100);
            }
        }
        assert!(game.cast_vote(Some(HUMAN)));
        let election = game.last_election().unwrap();
        assert_eq!(election.votes.len(), voters);
        assert_eq!(election.winner, None);
        assert!(game.game_over().is_none());
    }

    #[test]
    fn friends_elect_the_candidate_they_like() {
        let mut game = game();
        let rivals: Vec<_> = game.voters().filter(|&owner| owner != HUMAN).collect();
        for &rival in &rivals {
            game.make_diplomatic_contact(HUMAN, rival);
            game.sign_pact(HUMAN, rival, crate::sim::Pact::Peace);
            game.set_scenario_attitude(rival, HUMAN, -20);
        }
        game.advance_united_nations();
        game.answer_election_offer(true);
        let candidates = game.election_candidates(HUMAN);
        game.cast_vote(Some(HUMAN));
        let backing = rivals.len() - (candidates.len() - 1) + 1;
        let expected = (backing * 2 > rivals.len() + 1).then_some(HUMAN);
        assert_eq!(game.last_election().unwrap().winner, expected);
    }

    /// `0x443920`, `0x443990`: eight nations need four Gracious friends.
    #[test]
    fn a_computer_calls_a_vote_it_expects_to_win_and_only_friends_back_it() {
        let mut game = game();
        let voters: Vec<_> = game.voters().collect();
        let owner = voters[1];
        let others: Vec<_> = voters.iter().copied().filter(|&v| v != owner).collect();
        let needed = voters.len() / 2;
        let set = |game: &mut Simulation, voter, score: i32| {
            game.make_diplomatic_contact(owner, voter);
            game.sign_pact(owner, voter, crate::sim::Pact::Peace);
            game.set_scenario_attitude(voter, owner, 0);
            let base = game.attitude_score_ignoring_power(voter, owner);
            game.set_scenario_attitude(voter, owner, score - base);
        };
        let gracious = -game.attitude_limit() / 10 - 1;
        for &voter in &others {
            set(&mut game, voter, gracious + 1);
        }
        assert!(!game.expects_to_win_election(owner), "Polite is not enough");
        for (friends, &voter) in others.iter().enumerate().take(needed) {
            assert!(!game.expects_to_win_election(owner), "{friends} friends");
            set(&mut game, voter, gracious);
        }
        assert!(game.expects_to_win_election(owner));
        let voter = others[needed];
        assert_eq!(game.computer_vote(voter, &[owner]), Some(owner));
        set(&mut game, voter, 0);
        assert_eq!(game.computer_vote(voter, &[owner]), None, "Cautious");
    }

    #[test]
    fn no_election_when_the_victory_is_off() {
        let mut game = game();
        game.game_rules.victories.diplomatic = false;
        game.advance_united_nations();
        assert_eq!(game.election_question(), None);
    }
}
