//! Which screen opens by itself, and in what order.

use super::{Game, HUMAN, diplomacy_screen, modes::Overlay};

/// One of a government's forms of address, chosen by `roll`.
fn pick_title<'a>(titles: &[&'a str], roll: u64) -> Option<&'a str> {
    let count = u64::try_from(titles.len())
        .ok()
        .filter(|&count| count > 0)?;
    titles.get(usize::try_from(roll % count).ok()?).copied()
}

/// How a ruler is addressed: a title chosen by `roll`, or `name` under a
/// government that has none.
fn address(titles: &[&str], roll: u64, name: impl FnOnce() -> String) -> String {
    pick_title(titles, roll).map_or_else(name, str::to_owned)
}

/// A fresh random number. Each `RandomState` gets new keys, so nothing
/// seeded by the campaign is drawn from.
fn random_roll() -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new().hash_one(0_u8)
}

impl Game {
    /// A random pick for a popup: `random_roll`, except in a UI review, which
    /// draws 0 so its captures repeat from run to run.
    pub(in crate::client) fn popup_roll(&self) -> u64 {
        #[cfg(any(test, feature = "ui-review"))]
        if self.presentation.ceremonies.fixed_rolls {
            return 0;
        }
        random_roll()
    }

    /// Picks how the popup now opening addresses the ruler: as in Civ III, one
    /// of the government's titles at random each time.
    pub(super) fn roll_ruler_title(&mut self) {
        self.presentation.ceremonies.ruler_title =
            address(&self.sim.ruler_titles(HUMAN), self.popup_roll(), || {
                self.sim.ruler_name(HUMAN)
            });
    }

    /// How the open popup addresses the ruler.
    pub(super) fn ruler_title(&self) -> std::borrow::Cow<'_, str> {
        let title = &self.presentation.ceremonies.ruler_title;
        if title.is_empty() {
            // A popup staged without opening (a review scene) takes the first.
            let first = self.sim.ruler_titles(HUMAN).first().copied();
            first.map_or_else(|| self.sim.ruler_name(HUMAN).into(), Into::into)
        } else {
            title.into()
        }
    }

    /// Opens the most pressing screen that is due, if nothing else is open and
    /// no turn is running. The order here is the priority order.
    pub(super) fn open_due_popup(&mut self, now: f64) {
        self.queue_news();
        if self.has_urgent_news_prompt() {
            self.open_advisor_prompt();
        }
        self.open_era_splash(now);
        self.open_wonder_splash();
        self.open_celebration();
        self.open_city_notice();
        self.open_advisor_prompt();
        self.open_build_order_city();
        if self.screens.overlay != Overlay::None || self.turn_busy() {
            return;
        }
        // Some screens wait for the map's animations, some for the city screen.
        let animating =
            self.presentation.playback.pending() || self.presentation.playback.holding();
        let city_open = self.play.selection.city.is_some();
        // A captured city waits for its fate once the fight has played out.
        // So does one that wants to join us.
        let city_asks =
            self.sim.capture_decision().is_some() || self.sim.conversion_offer().is_some();
        if !animating && city_asks {
            self.screens.overlay = Overlay::Capture;
            self.presentation.ceremonies.capture_choice = 0;
            self.roll_ruler_title();
        } else if !city_open && !animating && self.sim.outbreak().is_some() {
            self.screens.overlay = Overlay::Outbreak;
            self.roll_ruler_title();
            self.begin_outbreak_report();
            // Civ III starts on "Continue".
            self.presentation.ceremonies.outbreak_choice = 1;
        } else if !city_open && !animating && self.election_due() {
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
            } else if self.presentation.ceremonies.end_game_seen {
                self.screens.overlay = Overlay::Verdict;
            } else {
                // Civ III says so in a popup before it shows the picture.
                self.screens.overlay = Overlay::EndGame;
            }
        } else if !city_open
            && !animating
            // As in Civ III, the choice comes up by itself when the anarchy ends.
            && self
                .sim
                .government_view(HUMAN)
                .is_some_and(|view| view.choice_due)
        {
            self.screens.overlay = Overlay::Government;
        } else if !city_open
            && !animating
            && !self.sim.is_over()
            && let Some(owner) = self.sim.border_demand_due()
        {
            // A leader with our units on its land speaks first.
            self.screens.overlay = Overlay::Diplomacy;
            self.screens.diplomacy = diplomacy_screen::DiplomacyState::opened(
                Some(owner),
                diplomacy_screen::DiplomacyPage::Talk,
            );
        } else if !city_open
            && !animating
            && let Some(owner) = self.presentation.ceremonies.proposals.pop_front()
        {
            // The AI's proposal waits at the start of the player's turn, and
            // as in Civ III the Foreign Advisor first asks whether to see them.
            if self.sim.renewing_peace(owner) {
                self.screens.overlay = Overlay::Diplomacy;
                self.screens.diplomacy = self.meeting_with(Some(owner));
            } else {
                self.ask_audience(owner);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::client::{Game, UiAction, diplomacy_screen::DiplomacyPage, modes::Overlay};
    use crate::rules::TechEra;
    use crate::sim::{Simulation, VictoryKind};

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
        game.presentation
            .ceremonies
            .celebrations
            .push_back(super::super::celebration::Report {
                city: "Rome".into(),
                at: (20, 24),
                ended: false,
            });
    }

    #[test]
    fn a_roll_picks_each_title_and_none_from_an_empty_list() {
        let titles = ["Sire", "Your Grace", "Excellency", "Lord"];
        let picked: Vec<_> = (0..4)
            .map(|roll| super::pick_title(&titles, roll).unwrap())
            .collect();
        assert_eq!(picked, titles);
        assert_eq!(super::pick_title(&titles, 6), Some("Excellency"));
        assert_eq!(super::pick_title(&[], 3), None);
    }

    #[test]
    fn an_opening_popup_addresses_the_ruler_by_a_government_title() {
        let mut game = game();
        let titles = game.sim.ruler_titles(crate::client::HUMAN);
        assert_eq!(titles, ["Sir", "Supreme Lord", "Master", "Great One"]);
        for _ in 0..20 {
            game.roll_ruler_title();
            assert!(titles.contains(&game.ruler_title().as_ref()));
        }
        // Staged without opening, a popup uses the first title.
        game.presentation.ceremonies.ruler_title.clear();
        assert_eq!(game.ruler_title(), "Sir");
    }

    #[test]
    fn a_ui_review_popup_always_uses_the_first_title() {
        let mut game = game();
        game.presentation.ceremonies.fixed_rolls = true;
        for _ in 0..20 {
            game.roll_ruler_title();
            assert_eq!(game.ruler_title(), "Sir");
            assert_eq!(game.popup_roll(), 0);
        }
    }

    const FEMALE_MONARCH: [&str; 4] = ["Madame", "Your Grace", "Excellency", "Lady"];

    #[test]
    fn a_female_leaders_popup_uses_the_female_titles() {
        let mut game = game();
        game.sim
            .review_fixture()
            .ruler("egypt", crate::sim::Government::MONARCHY);
        assert_eq!(game.sim.ruler_titles(crate::client::HUMAN), FEMALE_MONARCH);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..200 {
            game.roll_ruler_title();
            let title = game.ruler_title().into_owned();
            assert!(FEMALE_MONARCH.contains(&title.as_str()), "{title}");
            seen.insert(title);
        }
        // Cleopatra is never "Sire" or "Lord", and the female forms come up.
        assert!(seen.contains("Madame") && seen.contains("Lady"), "{seen:?}");
        // Staged without opening, her popup takes the first female title.
        game.presentation.ceremonies.ruler_title.clear();
        assert_eq!(game.ruler_title(), "Madame");
    }

    #[test]
    fn a_male_leader_under_the_same_government_gets_the_male_titles() {
        let mut game = game();
        game.sim
            .review_fixture()
            .ruler("rome", crate::sim::Government::MONARCHY);
        for _ in 0..50 {
            game.roll_ruler_title();
            let title = game.ruler_title();
            assert!(
                ["Sire", "Your Grace", "Excellency", "Lord"].contains(&title.as_ref()),
                "{title}"
            );
        }
    }

    #[test]
    fn without_titles_the_ruler_is_addressed_by_name() {
        assert_eq!(super::address(&[], 5, || "Caesar".to_owned()), "Caesar");
        assert_eq!(
            super::address(&["Sire", "Lord"], 5, || unreachable!()),
            "Lord"
        );
    }

    /// The title is drawn when a popup opens, kept while it stays open, and
    /// drawn afresh for the next one.
    #[test]
    fn each_opening_popup_draws_a_title_and_keeps_it_while_open() {
        let mut game = game();
        game.sim
            .review_fixture()
            .ruler("egypt", crate::sim::Government::MONARCHY);
        let completion = |wonder| crate::client::wonder_splash::Completion {
            city: crate::sim::CityId::new(1),
            city_name: "Thebes".into(),
            wonder,
        };
        let queue = &mut game.presentation.ceremonies.wonder_splashes;
        queue.extend([completion("Pyramids"), completion("Colossus")]);
        let drawn = |game: &Game| game.presentation.ceremonies.ruler_title.clone();
        let unset = "not yet drawn";

        game.presentation.ceremonies.ruler_title = unset.into();
        assert_eq!(opened(&mut game), Overlay::WonderSplash);
        let first = drawn(&game);
        assert!(FEMALE_MONARCH.contains(&first.as_str()), "{first}");
        // Frames go by with the splash open: no new draw.
        for _ in 0..10 {
            game.open_due_popup(8.0);
            assert_eq!(drawn(&game), first);
            assert_eq!(game.ruler_title(), first);
        }

        game.perform_action(UiAction::CloseWonderSplash);
        game.presentation.ceremonies.ruler_title = unset.into();
        assert_eq!(opened(&mut game), Overlay::WonderSplash);
        let second = drawn(&game);
        assert!(FEMALE_MONARCH.contains(&second.as_str()), "{second}");
    }

    /// Every popup that speaks to the ruler draws its title as it opens.
    #[test]
    fn the_era_capture_and_outbreak_popups_draw_a_title_when_they_open() {
        type Stage = fn(&mut Game);
        let stages: [(Stage, Overlay); 3] = [
            (
                |game| {
                    game.sim.review_fixture().modern_era();
                    game.presentation.ceremonies.seen_era = TechEra::Ancient;
                },
                Overlay::EraSplash,
            ),
            (
                |game| game.sim.review_fixture().captured_city(),
                Overlay::Capture,
            ),
            (
                |game| game.sim.review_fixture().outbreak(),
                Overlay::Outbreak,
            ),
        ];
        for (stage, overlay) in stages {
            let mut game = game();
            stage(&mut game);
            game.sim
                .review_fixture()
                .ruler("egypt", crate::sim::Government::MONARCHY);
            if overlay != Overlay::EraSplash {
                game.presentation.ceremonies.seen_era = TechEra::Modern;
            }
            game.presentation.ceremonies.ruler_title = "not yet drawn".into();
            assert_eq!(opened(&mut game), overlay);
            let title = game.presentation.ceremonies.ruler_title.clone();
            assert!(
                FEMALE_MONARCH.contains(&title.as_str()),
                "{overlay:?}: {title}"
            );
        }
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
    fn a_finished_game_says_so_then_shows_the_verdict_then_the_ranking() {
        let mut game = game();
        game.sim.review_fixture().verdict(VictoryKind::Score, true);
        assert_eq!(opened(&mut game), Overlay::EndGame);
        game.perform_action(UiAction::CloseEndGame);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(opened(&mut game), Overlay::Verdict);
        game.screens.overlay = Overlay::None;
        game.presentation.ceremonies.verdict_seen = true;
        assert_eq!(opened(&mut game), Overlay::Ranking);
        assert_eq!(game.presentation.ceremonies.ranking_opened, 7.0);
        game.screens.overlay = Overlay::None;
        game.presentation.ceremonies.ranking_seen = true;
        assert_eq!(opened(&mut game), Overlay::None);
    }

    /// Says "Sure, we'll listen." to the Foreign Advisor's question.
    fn grant_audience(game: &mut Game) {
        game.perform_action(UiAction::PromptChoice(0));
        game.perform_action(UiAction::AnswerPrompt);
    }

    #[test]
    fn a_new_proposal_asks_for_an_audience_once_the_turn_has_played_out() {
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
        assert_eq!(opened(&mut game), Overlay::AdvisorPrompt);
        assert!(game.presentation.ceremonies.proposals.is_empty());
        grant_audience(&mut game);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy);
        assert_eq!(game.screens.diplomacy.target, Some(1));
        assert_eq!(game.screens.diplomacy.page, DiplomacyPage::Table);
        assert!(game.presentation.ceremonies.prompts.is_empty());
    }

    #[test]
    fn turning_away_an_audience_drops_the_proposal() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        game.sim.review_fixture().proposal_from(1);
        game.presentation.ceremonies.proposals.push_back(1);
        assert_eq!(opened(&mut game), Overlay::AdvisorPrompt);
        game.perform_action(UiAction::PromptChoice(1));
        game.perform_action(UiAction::AnswerPrompt);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert!(
            game.sim
                .diplomacy_meeting_view(1, None)
                .is_some_and(|view| view.ai_offer.is_none())
        );
        assert_eq!(opened(&mut game), Overlay::None);
    }

    /// Leaving the talk turns a demand for tribute down.
    #[test]
    fn closing_the_talk_on_a_demand_refuses_it() {
        let mut game = game();
        game.sim.review_fixture().tribute_demand_from(1);
        game.screens.overlay = Overlay::Diplomacy;
        game.screens.diplomacy.target = Some(1);
        assert!(game.sim.demands_tribute(1));
        game.perform_action(UiAction::ToggleDiplomacy);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert!(!game.sim.demands_tribute(1));
    }

    /// Leaving the talk refuses the last demand, which is war, so it asks.
    #[test]
    fn a_leader_demanding_we_leave_its_land_waits_for_an_answer() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        game.sim.review_fixture().border_demand_from(1);
        assert_eq!(opened(&mut game), Overlay::Diplomacy);
        assert_eq!(game.screens.diplomacy.target, Some(1));
        assert_eq!(game.screens.diplomacy.page, DiplomacyPage::Talk);
        game.perform_action(UiAction::ToggleDiplomacy);
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        game.perform_action(UiAction::ConfirmChoice(1));
        game.perform_action(UiAction::AnswerConfirm);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy, "still talking");
        assert!(game.sim.border_demand(1).is_some());
        game.perform_action(UiAction::AnswerBorderDemand(1, true));
        assert!(game.sim.border_demand(1).is_none());
        game.perform_action(UiAction::ToggleDiplomacy);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(opened(&mut game), Overlay::None);
    }

    #[test]
    fn simultaneous_proposals_ask_one_after_another() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = TechEra::Modern;
        for leader in [1, 2] {
            game.sim.review_fixture().proposal_from(leader);
            game.presentation.ceremonies.proposals.push_back(leader);
        }
        assert_eq!(opened(&mut game), Overlay::AdvisorPrompt);
        grant_audience(&mut game);
        assert_eq!(game.screens.diplomacy.target, Some(1));
        // The second waits while the first meeting is open, then follows it.
        assert_eq!(opened(&mut game), Overlay::Diplomacy);
        game.screens.overlay = Overlay::None;
        assert_eq!(opened(&mut game), Overlay::AdvisorPrompt);
        grant_audience(&mut game);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy);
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
