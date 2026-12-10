//! Which screen opens by itself, and in what order.

use super::{Game, HUMAN, modes::Overlay};

impl Game {
    /// Opens the most pressing screen that is due, if nothing else is open and
    /// no turn is running. The order here is the priority order.
    pub(super) fn open_due_popup(&mut self, now: f64) {
        self.open_era_splash(now);
        self.open_celebration();
        self.open_city_notice();
        self.open_build_order_city();
        if self.screens.overlay != Overlay::None || self.turn_busy() {
            return;
        }
        // Some screens wait for the map's animations, some for the city screen.
        let animating = self.presentation.playback.pending();
        let city_open = self.play.selection.city.is_some();
        // A captured city waits for its fate once the fight has played out.
        if !animating && self.sim.capture_decision().is_some() {
            self.screens.overlay = Overlay::Capture;
            self.presentation.ceremonies.capture_choice = 0;
        } else if !city_open && !animating && self.sim.outbreak().is_some() {
            self.screens.overlay = Overlay::Outbreak;
            // Civ III starts on "Continue".
            self.presentation.ceremonies.outbreak_choice = 1;
        } else if !city_open && self.election_due() {
            self.screens.overlay = Overlay::Election;
            self.presentation.ceremonies.election_choice = 0;
        } else if !self.presentation.ceremonies.ranking_seen
            && !animating
            && !self.election_due()
            && self.sim.is_over()
        {
            // A finished game closes with its picture and then history's
            // verdict, after any vote.
            if self.presentation.ceremonies.verdict_seen {
                self.screens.overlay = Overlay::Ranking;
                self.presentation.ceremonies.ranking_opened = now;
            } else {
                self.screens.overlay = Overlay::Verdict;
            }
        } else if !city_open
            // As in Civ III, the choice comes up by itself when the anarchy ends.
            && self
                .sim
                .government_view(HUMAN)
                .is_some_and(|view| view.choice_due)
        {
            self.screens.overlay = Overlay::Government;
        } else if !city_open
            && !animating
            && let Some(owner) = self.presentation.ceremonies.proposals.pop_front()
        {
            // The AI's proposal waits at the start of the player's turn.
            if (self.sim.diplomacy_meeting_view(owner, None))
                .is_some_and(|view| view.ai_offer.is_some())
            {
                self.screens.overlay = Overlay::Diplomacy;
                self.screens.diplomacy = self.meeting_with(Some(owner));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::client::{Game, UiAction, diplomacy_screen::DiplomacyPage, modes::Overlay};
    use crate::rules::TechEra;
    use crate::sim::{PresentationEventView, Simulation, VictoryKind};

    fn game() -> Game {
        let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
        game.perform_action(UiAction::DismissIntro);
        game.play.selection.city = None;
        game
    }

    fn opened(game: &mut Game) -> Overlay {
        game.open_due_popup(7.0);
        game.screens.overlay
    }

    fn queue_celebration(game: &mut Game) {
        game.queue_celebrations(&[PresentationEventView::Celebration {
            x: 20,
            y: 24,
            city: "Rome".into(),
            ended: false,
            duration: 0.0,
        }]);
    }

    #[test]
    fn nothing_due_opens_nothing() {
        assert_eq!(opened(&mut game()), Overlay::None);
    }

    #[test]
    fn an_open_screen_holds_back_every_popup() {
        let mut game = game();
        game.sim.review_fixture().captured_city();
        queue_celebration(&mut game);
        game.screens.overlay = Overlay::Research;
        assert_eq!(opened(&mut game), Overlay::Research);
    }

    #[test]
    fn the_era_splash_comes_before_a_celebration() {
        let mut game = game();
        game.sim.review_fixture().modern_era();
        game.presentation.ceremonies.seen_era = TechEra::Ancient;
        queue_celebration(&mut game);
        assert_eq!(opened(&mut game), Overlay::EraSplash);
    }

    #[test]
    fn a_celebration_comes_before_a_captured_city() {
        let mut game = game();
        game.sim.review_fixture().captured_city();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        queue_celebration(&mut game);
        assert_eq!(opened(&mut game), Overlay::Celebration);
    }

    #[test]
    fn a_captured_city_is_asked_about_even_with_a_city_open() {
        let mut game = game();
        game.sim.review_fixture().captured_city();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        game.presentation.ceremonies.capture_choice = 3;
        game.play.selection.city = Some(crate::sim::CityId::new(1));
        assert_eq!(opened(&mut game), Overlay::Capture);
        assert_eq!(game.presentation.ceremonies.capture_choice, 0);
    }

    #[test]
    fn an_outbreak_comes_before_an_election_and_starts_on_continue() {
        let mut game = game();
        game.sim.review_fixture().outbreak();
        game.sim.review_fixture().election(0);
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        assert!(game.election_due());
        assert_eq!(opened(&mut game), Overlay::Outbreak);
        assert_eq!(game.presentation.ceremonies.outbreak_choice, 1);
    }

    #[test]
    fn an_election_comes_before_the_end_of_the_game() {
        let mut game = game();
        game.sim.review_fixture().outbreak();
        game.sim.review_fixture().election(0);
        game.sim.review_fixture().finished(true);
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        assert!(game.election_due());
        // A finished game no longer reports its outbreaks.
        assert_eq!(opened(&mut game), Overlay::Election);
    }

    #[test]
    fn a_finished_game_shows_the_verdict_then_the_ranking() {
        let mut game = game();
        game.sim.review_fixture().verdict(VictoryKind::Score, true);
        assert_eq!(opened(&mut game), Overlay::Verdict);
        game.screens.overlay = Overlay::None;
        game.presentation.ceremonies.verdict_seen = true;
        assert_eq!(opened(&mut game), Overlay::Ranking);
        assert_eq!(game.presentation.ceremonies.ranking_opened, 7.0);
        game.screens.overlay = Overlay::None;
        game.presentation.ceremonies.ranking_seen = true;
        assert_eq!(opened(&mut game), Overlay::None);
    }

    #[test]
    fn a_new_proposal_opens_the_table_once_the_turn_has_played_out() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        game.sim.review_fixture().proposal_from(1);
        game.presentation.ceremonies.proposals.push_back(1);
        game.play.selection.city = Some(crate::sim::CityId::new(1));
        assert_eq!(
            opened(&mut game),
            Overlay::None,
            "a city screen holds it back"
        );
        game.play.selection.city = None;
        assert_eq!(opened(&mut game), Overlay::Diplomacy);
        assert_eq!(game.screens.diplomacy.target, Some(1));
        assert_eq!(game.screens.diplomacy.page, DiplomacyPage::Table);
        assert!(game.presentation.ceremonies.proposals.is_empty());
    }

    #[test]
    fn simultaneous_proposals_open_one_after_another() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        for leader in [1, 2] {
            game.sim.review_fixture().proposal_from(leader);
            game.presentation.ceremonies.proposals.push_back(leader);
        }
        assert_eq!(opened(&mut game), Overlay::Diplomacy);
        assert_eq!(game.screens.diplomacy.target, Some(1));
        // The second waits while the first is open, then follows it.
        assert_eq!(opened(&mut game), Overlay::Diplomacy);
        assert_eq!(game.screens.diplomacy.target, Some(1));
        game.screens.overlay = Overlay::None;
        assert_eq!(opened(&mut game), Overlay::Diplomacy);
        assert_eq!(game.screens.diplomacy.target, Some(2));
        assert!(game.presentation.ceremonies.proposals.is_empty());
    }

    #[test]
    fn a_proposal_that_is_no_longer_waiting_opens_nothing() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        game.presentation.ceremonies.proposals.push_back(1);
        assert_eq!(opened(&mut game), Overlay::None);
        assert!(game.presentation.ceremonies.proposals.is_empty());
    }

    #[test]
    fn the_government_choice_waits_for_the_city_screen_to_close() {
        let mut game = game();
        game.sim.review_fixture().anarchy_over();
        game.play.selection.city = Some(crate::sim::CityId::new(1));
        assert_eq!(opened(&mut game), Overlay::None);
        game.play.selection.city = None;
        assert_eq!(opened(&mut game), Overlay::Government);
    }
}
