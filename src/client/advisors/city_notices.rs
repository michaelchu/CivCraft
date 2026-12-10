//! The Domestic Advisor's notices that a city fell into civil disorder or began
//! a Great Wonder, as the Show Civil Disorder and Show Wonder Initiation
//! Pop-Up preferences ask for. Disorder is told in Civ III's words
//! (`DISORDER_REPORT`), with its choice to leave the city or go to it.

use std::collections::BTreeMap;

use crate::sim::CityId;

use super::advisor_popup::{Advisor, AdvisorPopup, Row, Span, rows, speaker_of};
use super::preferences_screen::Toggle;
use super::script_text::{ANGRY, HAPPY};
use super::{Assets, Game, HUMAN, Overlay, Rect, UiAction};

/// One of the Domestic Advisor's notices: its words and the face she wears,
/// angry at disorder as in Civ III's `DISORDER_REPORT_*` popups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) struct CityNotice {
    /// Our own words, used when `script.txt` lacks the section.
    pub(in crate::client) words: String,
    pub(in crate::client) mood: usize,
    /// The city in disorder, for Civ III's report and its "Zoom to" choice.
    pub(in crate::client) disorder: Option<(CityId, String)>,
}

/// Civ III's disorder report, and our words for it if `script.txt` lacks it.
const DISORDER_REPORT: (&str, &str, [&str; 2]) = (
    "DISORDER_REPORT",
    "$CITY1 has basically [Shut Down]. ^The people are rioting! ^What shall we do?",
    [
        "Don't worry about it. I'll tend to $CITY1 later.",
        "Zoom to $CITY1.",
    ],
);

/// A city's state as the notices compare it: its name, whether it is in
/// disorder, and the Great Wonder it is building, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) struct CityState {
    pub(in crate::client) name: String,
    pub(in crate::client) disorder: bool,
    pub(in crate::client) wonder: Option<&'static str>,
}

impl Game {
    /// Every city we own, as it stands now.
    pub(in crate::client) fn city_states_now(&self) -> BTreeMap<CityId, CityState> {
        self.sim
            .domestic_view(HUMAN)
            .cities
            .iter()
            .map(|row| {
                let state = CityState {
                    name: row.name.clone(),
                    disorder: row.disorder,
                    wonder: row.producing_great_wonder.then_some(row.producing),
                };
                (row.id, state)
            })
            .collect()
    }

    /// Queues a notice for each city that went into disorder, or began a Great
    /// Wonder it was not building, between `before` and `after`.
    pub(in crate::client) fn queue_city_notices(
        &mut self,
        before: &BTreeMap<CityId, CityState>,
        after: &BTreeMap<CityId, CityState>,
    ) {
        for (id, now) in after {
            let was = before.get(id);
            if now.disorder
                && was.is_none_or(|was| !was.disorder)
                && self.shell.preferences.is_on(Toggle::DisorderPopup)
            {
                self.presentation
                    .ceremonies
                    .city_notices
                    .push_back(CityNotice {
                        words: format!("Civil disorder has broken out in {}.", now.name),
                        mood: ANGRY,
                        disorder: Some((*id, now.name.clone())),
                    });
            }
            if let Some(wonder) = now.wonder
                && was.is_none_or(|was| was.wonder != Some(wonder))
                && self.shell.preferences.is_on(Toggle::WonderPopup)
            {
                self.presentation
                    .ceremonies
                    .city_notices
                    .push_back(CityNotice {
                        words: format!("{} has begun work on {wonder}.", now.name),
                        mood: HAPPY,
                        disorder: None,
                    });
            }
        }
    }

    /// Brings up the next notice once nothing else holds the screen.
    pub(in crate::client) fn open_city_notice(&mut self) {
        if self.screens.overlay == Overlay::None
            && self.play.selection.city.is_none()
            && !self.turn_busy()
            && !self.presentation.playback.pending()
            && !self.presentation.ceremonies.city_notices.is_empty()
        {
            // Civ III starts on "Don't worry about it" (`#active 0`).
            self.presentation.ceremonies.city_notice_choice = 0;
            self.screens.overlay = Overlay::CityNotice;
        }
    }

    /// Closes the notice, going to the city in disorder if that was picked.
    pub(in crate::client) fn close_city_notice(&mut self) {
        let notice = self.presentation.ceremonies.city_notices.pop_front();
        self.screens.overlay.close(Overlay::CityNotice);
        if self.presentation.ceremonies.city_notice_choice == 1
            && let Some((city, _)) = notice.and_then(|notice| notice.disorder)
            && self.sim.city_name_view(city).is_some()
        {
            self.show_city_info(city);
        }
    }

    /// Opens the city screen for the next city that finished a unit, so its
    /// build orders can be set, once nothing else is up.
    pub(in crate::client) fn open_build_order_city(&mut self) {
        if self.screens.overlay != Overlay::None
            || self.play.selection.city.is_some()
            || self.turn_busy()
            || self.presentation.playback.pending()
            || !self.presentation.ceremonies.city_notices.is_empty()
        {
            return;
        }
        while let Some(city) = self.presentation.ceremonies.build_order_cities.pop_front() {
            // A city that was lost since it finished the unit has nothing to order.
            if self.sim.city_name_view(city).is_some() {
                self.show_city_info(city);
                return;
            }
        }
    }

    pub(in crate::client) fn city_notice_keys(&mut self, enter: bool, escape: bool) {
        if enter || escape {
            self.perform_action(UiAction::CloseCityNotice);
        }
    }

    pub(in crate::client) fn draw_city_notice(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(notice) = self.presentation.ceremonies.city_notices.front() else {
            return vec![];
        };
        let era = self.human_era().index();
        if let Some((_, city)) = &notice.disorder {
            let popup = assets
                .standings()
                .popup(DISORDER_REPORT.0)
                .filter(|popup| !popup.words.is_empty());
            let (advisor, mood) = speaker_of(popup, Advisor::Domestic);
            let mood = if popup.is_some() { mood } else { notice.mood };
            let words = popup.map_or(DISORDER_REPORT.1, |popup| &popup.words);
            let values = [("$CITY1", city.as_str())];
            let rows = rows(words, &values, "");
            let items: Vec<String> = (0..DISORDER_REPORT.2.len())
                .map(|index| {
                    popup
                        .and_then(|popup| popup.items.get(index))
                        .map_or(DISORDER_REPORT.2[index], String::as_str)
                        .replace(['[', ']'], "")
                        .replace("$CITY1", city)
                })
                .collect();
            let labels: Vec<&str> = items.iter().map(String::as_str).collect();
            return AdvisorPopup {
                advisor,
                mood,
                era,
                rows: &rows,
                pulldown: None,
                labels: &labels,
                picked: self.presentation.ceremonies.city_notice_choice,
            }
            .draw(
                assets,
                UiAction::CityNoticeChoice,
                UiAction::CloseCityNotice,
                UiAction::BlockMapClick,
                |_| UiAction::BlockMapClick,
            );
        }
        let rows = [Row {
            centred: false,
            spans: vec![Span::Words(notice.words.clone())],
        }];
        AdvisorPopup {
            advisor: Advisor::Domestic,
            mood: notice.mood,
            era,
            rows: &rows,
            pulldown: None,
            labels: &[],
            picked: 0,
        }
        .draw(
            assets,
            |_| UiAction::BlockMapClick,
            UiAction::CloseCityNotice,
            UiAction::BlockMapClick,
            |_| UiAction::BlockMapClick,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Simulation;

    fn game() -> Game {
        Game::new(Simulation::new(crate::test_support::seeded_map()))
    }

    fn words(game: &Game) -> Vec<String> {
        let notices = &game.presentation.ceremonies.city_notices;
        notices.iter().map(|notice| notice.words.clone()).collect()
    }

    fn city(name: &str, disorder: bool, wonder: Option<&'static str>) -> CityState {
        CityState {
            name: name.into(),
            disorder,
            wonder,
        }
    }

    #[test]
    fn a_city_entering_disorder_or_starting_a_wonder_is_noticed_once() {
        let mut game = game();
        let before = BTreeMap::from([
            (CityId::new(1), city("Rome", false, None)),
            (CityId::new(2), city("Ur", false, None)),
        ]);
        let after = BTreeMap::from([
            (CityId::new(1), city("Rome", true, None)),
            (CityId::new(2), city("Ur", false, Some("Pyramids"))),
        ]);
        game.queue_city_notices(&before, &after);
        assert_eq!(
            words(&game),
            vec![
                "Civil disorder has broken out in Rome.".to_string(),
                "Ur has begun work on Pyramids.".to_string(),
            ]
        );
        assert_eq!(
            game.presentation.ceremonies.city_notices[0].mood, ANGRY,
            "disorder angers the advisor"
        );
        // A city that was already in disorder, or already building the wonder, is not news.
        game.presentation.ceremonies.city_notices.clear();
        game.queue_city_notices(&after, &after);
        assert!(game.presentation.ceremonies.city_notices.is_empty());
    }

    #[test]
    fn zoom_to_the_city_in_disorder_opens_it() {
        let mut game = game();
        let settler = game
            .sim
            .review_simulation()
            .units()
            .iter()
            .find(|unit| unit.owner == HUMAN && unit.kind == crate::sim::UnitKind::Settler)
            .map(|unit| unit.unit_id())
            .expect("human settler");
        game.set_unit_selection(vec![settler], Some(settler));
        game.perform_action(UiAction::FoundCity);
        // Founding opens the new city; close it.
        game.play.city_panel.pending_city_view = None;
        game.play.selection.city = None;
        game.screens.overlay = Overlay::None;
        let (id, name) = {
            let view = game.sim.domestic_view(HUMAN);
            let row = view.cities.first().expect("the seeded map has a city");
            (row.id, row.name.clone())
        };
        let before = BTreeMap::from([(id, city(&name, false, None))]);
        let after = BTreeMap::from([(id, city(&name, true, None))]);
        for (choice, opens) in [(0, None), (1, Some(id))] {
            game.presentation.ceremonies.city_notices.clear();
            game.queue_city_notices(&before, &after);
            game.open_city_notice();
            assert_eq!(game.screens.overlay, Overlay::CityNotice);
            game.perform_action(UiAction::CityNoticeChoice(choice));
            game.perform_action(UiAction::CloseCityNotice);
            assert_eq!(game.play.selection.city, opens, "choice {choice}");
            game.play.selection.city = None;
            game.screens.overlay = Overlay::None;
        }
    }

    #[test]
    fn a_city_that_is_gone_is_dropped_and_no_screen_opens() {
        let mut game = game();
        game.presentation
            .ceremonies
            .build_order_cities
            .push_back(CityId::new(u32::MAX));
        game.open_build_order_city();
        assert!(game.presentation.ceremonies.build_order_cities.is_empty());
        assert_eq!(game.play.selection.city, None);
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn the_preferences_silence_their_own_notices() {
        let mut game = game();
        game.shell
            .preferences
            .apply(crate::client::preferences_screen::Change::Toggle(
                Toggle::DisorderPopup,
            ));
        let before = BTreeMap::from([(CityId::new(1), city("Rome", false, None))]);
        let after = BTreeMap::from([(CityId::new(1), city("Rome", true, Some("Pyramids")))]);
        game.queue_city_notices(&before, &after);
        assert_eq!(
            words(&game),
            vec!["Rome has begun work on Pyramids.".to_string()]
        );
    }
}
