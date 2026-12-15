//! What the interface sounds like: the sound of each click, and of each screen
//! that opens or closes. No source says when Civ III plays these files; the
//! uses are ours, from the file names
//! (`docs/superpowers/specs/2026-12-15-civ3-sounds-design.md`).

use super::super::advisor_prompts::Prompt;
use super::super::game_sounds::GameSound;
use super::super::new_game;
use super::super::preferences_screen::Change;
use super::super::{Building, Game, HUMAN, Overlay, UiAction};
use crate::sim::CityId;

/// The sounds waiting to be played, and the screen they were last chosen for.
#[derive(Default)]
pub(in crate::client) struct GameSounds {
    due: Vec<GameSound>,
    /// At most one interface sound plays per frame: a click's own comes before
    /// that of the screen it opens or closes.
    interface: Option<GameSound>,
    overlay: Overlay,
    city: Option<CityId>,
    map_menu: bool,
}

/// The sound of clicking `action`; none when the screen it opens or closes has
/// its own, or when `Game::click` works it out.
pub(in crate::client) fn click_sound(action: &UiAction) -> Option<GameSound> {
    use UiAction as A;
    Some(match action {
        A::Choice { pick, .. } => return click_sound(pick),
        A::BlockMapClick
        | A::EndTurn
        | A::SetRates(_)
        | A::DragRates(_)
        | A::Preference(Change::SetVolume(..))
        | A::ToggleMenu
        | A::SaveGame
        | A::LoadGame
        | A::CycleCity(_)
        | A::CycleUnit(_)
        | A::ToggleSpaceship
        | A::ToggleGovernment
        | A::ToggleCityList
        | A::ToggleUnitList
        | A::ToggleCultureList
        | A::ToggleForeignList
        | A::ToggleTradeList
        | A::ToggleDemographics
        | A::ToggleStandings
        | A::ToggleReligion
        | A::ToggleDiplomacy
        | A::ToggleEspionage
        | A::OpenResearch
        | A::OpenEspionageFor(_)
        | A::OpenDiplomacyWith(_)
        | A::OpenListedCity(_)
        | A::ShowCityInfo(_)
        | A::ZoomToWonderCity => return None,

        A::DismissIntro
        | A::ClosePreferences(true)
        | A::CloseGovernor(true)
        | A::SavesAccept
        | A::AnswerCapture(_)
        | A::AnswerOutbreak(_)
        | A::AnswerConfirm
        | A::AnswerPrompt
        | A::AcceptEraSplash
        | A::CloseCelebration
        | A::CloseEndGame
        | A::CloseCityNotice
        | A::CloseElection
        | A::CastVote(_)
        | A::HoldElection(_)
        | A::AcceptOffer(..)
        | A::ProposeTreaty(..)
        | A::DemandTreaty(..)
        | A::ExecuteEspionage
        | A::FoundReligion
        | A::ConfirmReligion
        | A::Revolt => GameSound::ButtonOk,
        A::ClosePreferences(false)
        | A::CloseGovernor(false)
        | A::SavesCancel
        | A::CloseEraSplash
        | A::CloseWonderSplash
        | A::CloseVerdict
        | A::CloseRanking
        | A::CloseResearch
        | A::CloseCity
        | A::CancelEspionage
        | A::CancelUnitOrder
        | A::CancelDeal(_)
        | A::ClearTable(_)
        | A::DeclineOffer(_) => GameSound::ButtonCancel,
        A::Confirmed(_) => GameSound::GreenButton,

        A::Preference(_)
        | A::GovernorDefault
        | A::ToggleForeignFilter(_)
        | A::SetForeignFilters(_)
        | A::ToggleForeignDeals => GameSound::Check,
        A::PickScrollSpeed(_)
        | A::GovernorChoice(_)
        | A::GovernmentChoice(_)
        | A::ElectionChoice(_)
        | A::CaptureChoice(_)
        | A::OutbreakChoice(_)
        | A::CityNoticeChoice(_)
        | A::ConfirmChoice(_)
        | A::PromptChoice(_)
        | A::PickEraChoice(_)
        | A::ReligionPolicy(_)
        | A::EspionageType(_)
        | A::EspionageRisk(_) => GameSound::Select,
        A::SavesPick(_)
        | A::PickPromptOption(_)
        | A::ForeignClick(_)
        | A::PickForeignLeader(_)
        | A::SwapForeignSeat(_)
        | A::ShowRivalArmy(_)
        | A::ReligionCity(_)
        | A::EspionageOpponent(_)
        | A::EspionageCity(_)
        | A::EspionageMission(_)
        | A::ResearchGoal(_)
        | A::SelectUnit(_)
        | A::SelectListedUnit(..)
        | A::SelectUnitStack(_)
        | A::SelectSameUnitType(_)
        | A::SelectStack(_)
        | A::WakeUnit(_) => GameSound::SelectRow,
        A::ToggleScrollSpeeds
        | A::GovernorList(_)
        | A::TogglePromptList
        | A::ToggleStandingsMenu
        | A::OpenBuildMenu
        | A::ShowTerrainInfo => GameSound::SelectText,
        A::Produce(_) | A::ChangeProduction(..) | A::EditWorklist(..) => {
            GameSound::SelectImprovement
        }
        A::ShowCityCulture(_) => GameSound::SelectCulture,

        A::MenuPage(_)
        | A::ActionPage(_)
        | A::GovernorTab(_)
        | A::ShowStandings(_)
        | A::ForeignPage(_)
        | A::ForeignTab(_)
        | A::DiplomacyPage(_)
        | A::ResearchAge(_)
        | A::CityBuildingsPage(_)
        | A::WorklistPage(_)
        | A::QueuedPage(_)
        | A::ViewCity(_) => GameSound::PaperTurn,
        // The advisor's words change in their bubble.
        A::NextRemark(_) | A::AskPrice(..) => GameSound::MorphText,
        A::ToggleSpaceRace => GameSound::SpaceshipSelect,
        A::LaunchSpaceship => GameSound::SpaceshipLaunch,
        _ => GameSound::Button,
    })
}

/// The sound of a slider moving from `before` to `after`.
fn slider_sound(before: i32, after: i32) -> Option<GameSound> {
    match after.cmp(&before) {
        std::cmp::Ordering::Greater => Some(GameSound::SliderUp),
        std::cmp::Ordering::Less => Some(GameSound::SliderDown),
        std::cmp::Ordering::Equal => None,
    }
}

/// The sound of an advisor's popup about the notice tagged `tag`.
fn news_sound(tag: &str) -> GameSound {
    match tag {
        "GOODY_BARBARIANS"
        | "COLONY_BARBS"
        | "BARBARIAN_CAPTURE_CITY_PRODUCTION"
        | "BARBARIAN_CAPTURE_CITY_POPULATION"
        | "BARBARIAN_CAPTURE_CITY_GOLD"
        | "SUMMARY_BARBARIAN_EXPLOSION_CITY" => GameSound::BarbarianRaid,
        "HAVE_RESOURCE" | "HAVE_RESOURCE_NO_UNIT" | "HAVE_LUXURY" | "GOODAPPEARED" => {
            GameSound::Resources
        }
        "GOODY_MONEY" => GameSound::BagOfMoney,
        "ALREADYMOVED"
        | "NONCOMBATANT"
        | "NOTAMPHIB"
        | "COMBATCONQUER"
        | "NOALLIANCE_AGGRESSION"
        | "SETTLEMENTTOONEAR"
        | "NODIPLOMACY" => GameSound::Buzzer,
        _ => GameSound::PopupAdvisor,
    }
}

/// The sound of leaving `overlay`.
fn close_sound(overlay: Overlay) -> Option<GameSound> {
    match overlay {
        Overlay::None
        | Overlay::Intro
        | Overlay::EraSplash
        | Overlay::WonderSplash
        | Overlay::Celebration => None,
        Overlay::Spaceship => Some(GameSound::SpaceshipOut),
        _ => Some(GameSound::WindowDown),
    }
}

/// The sound of a choice on the screens that set up a new game.
pub(in crate::client) fn setup_sound(action: &new_game::Action) -> GameSound {
    use new_game::Action as A;
    match action {
        A::Accept => GameSound::GreenButton,
        A::Cancel => GameSound::ButtonCancel,
        A::Civ(_) | A::PickRival(_) => GameSound::SelectCulture,
        A::OpenRival(_) | A::CloseList => GameSound::SelectText,
        A::ToggleVictory(_) => GameSound::Check,
        A::AllRandom | A::DefaultRules => GameSound::Button,
        _ => GameSound::Select,
    }
}

impl Game {
    pub(in crate::client) fn play_sound(&mut self, sound: GameSound) {
        self.presentation.game_sounds.due.push(sound);
    }

    /// The player clicked `action`. `pressed` is false while a held button
    /// keeps repeating it.
    pub(in crate::client) fn click(&mut self, action: UiAction, pressed: bool) {
        let sound = if self.accepts(&action) {
            match &action {
                UiAction::SetRates(to) | UiAction::DragRates(to) => {
                    self.sim.government_view(HUMAN).and_then(|view| {
                        (0..3).find_map(|rate| slider_sound(view.rates[rate], to[rate]))
                    })
                }
                UiAction::Preference(Change::SetVolume(channel, to)) if pressed => {
                    let now = self.shell.preferences.volume(*channel);
                    slider_sound(now.into(), (*to).into())
                }
                _ => click_sound(&action),
            }
        } else {
            None
        };
        if sound.is_some() {
            self.presentation.game_sounds.interface = sound;
        }
        self.perform_action(action);
    }

    /// Chooses the sounds of whatever opened or closed since the last frame,
    /// then hands over everything that is due.
    pub(in crate::client) fn take_game_sounds(&mut self) -> Vec<GameSound> {
        let (overlay, city) = (self.screens.overlay, self.play.selection.city);
        let map_menu = self.play.stack_menu.is_some();
        let seen = &mut self.presentation.game_sounds;
        let was = (
            std::mem::replace(&mut seen.overlay, overlay),
            std::mem::replace(&mut seen.city, city),
            std::mem::replace(&mut seen.map_menu, map_menu),
        );
        let click = seen.interface.take();
        let mut opened = None;
        if overlay != was.0 {
            opened = match (was.0, overlay) {
                (Overlay::None | Overlay::Intro, Overlay::None) => None,
                (from, Overlay::None) => close_sound(from),
                // Back on the screen the question was asked over.
                (Overlay::Confirm, _) => None,
                _ => self.open_sound(),
            };
        }
        match (was.1, city) {
            (None, Some(city)) => opened = Some(self.city_sound(city)),
            (Some(_), None) if opened.is_none() => opened = Some(GameSound::WindowDown),
            _ => {}
        }
        if map_menu && !was.2 {
            opened = Some(GameSound::PopupInfo);
        }
        // An event's own sound is heard even when a click led to it.
        let event = opened.filter(|sound| sound.is_event());
        let interface = click.or(opened.filter(|sound| !sound.is_event()));
        let mut due = std::mem::take(&mut self.presentation.game_sounds.due);
        due.extend(interface);
        due.extend(event);
        due
    }

    fn city_sound(&self, city: CityId) -> GameSound {
        let walled = self.sim.city_manager_view(city).is_some_and(|view| {
            view.buildings
                .iter()
                .any(|row| row.built && row.building == Building::CITY_WALLS)
        });
        if walled {
            GameSound::CityFortress
        } else {
            GameSound::CityView
        }
    }

    /// The sound of the overlay that has just opened.
    fn open_sound(&self) -> Option<GameSound> {
        let ceremonies = &self.presentation.ceremonies;
        Some(match self.screens.overlay {
            // The era's fanfare is played by the splash itself.
            Overlay::None | Overlay::Intro | Overlay::EraSplash => return None,
            Overlay::WonderSplash => GameSound::Wonder,
            Overlay::Celebration => match ceremonies.celebrations.front() {
                Some(report) if !report.ended => GameSound::LoveTheKing,
                _ => GameSound::PopupAdvisor,
            },
            Overlay::Spaceship => GameSound::SpaceshipIn,
            Overlay::Units => GameSound::MilitaryAdvisor,
            Overlay::Culture => GameSound::SelectCulture,
            Overlay::EndGame => GameSound::PopupInfo,
            Overlay::Confirm => match &ceremonies.confirm {
                Some(question) if question.refuses() => GameSound::Buzzer,
                _ => GameSound::PopupAdvisor,
            },
            Overlay::AdvisorPrompt => match ceremonies.prompts.front() {
                Some(Prompt::Production { .. }) => GameSound::WhatToBuild,
                Some(Prompt::News { id }) => self
                    .sim
                    .campaign_notifications_view()
                    .iter()
                    .find(|notice| notice.id == *id)
                    .and_then(|notice| notice.script.as_ref())
                    .map_or(GameSound::PopupAdvisor, |line| news_sound(&line.tag)),
                _ => GameSound::PopupAdvisor,
            },
            Overlay::Capture | Overlay::Outbreak | Overlay::Election | Overlay::CityNotice => {
                GameSound::PopupAdvisor
            }
            _ => GameSound::WindowUp,
        })
    }
}

impl GameSound {
    /// Whether it tells of something that happened, not of the interface.
    fn is_event(self) -> bool {
        matches!(
            self,
            Self::Wonder
                | Self::LoveTheKing
                | Self::BarbarianRaid
                | Self::Resources
                | Self::BagOfMoney
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Simulation;

    fn game() -> Game {
        let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
        game.perform_action(UiAction::DismissIntro);
        game.play.selection.city = None;
        game.take_game_sounds();
        game
    }

    #[test]
    fn a_screen_sounds_the_same_by_key_or_by_click() {
        for by_click in [false, true] {
            let mut game = game();
            let press = |game: &mut Game| {
                if by_click {
                    game.click(UiAction::ToggleCityList, true);
                } else {
                    game.perform_action(UiAction::ToggleCityList);
                }
                game.take_game_sounds()
            };
            assert_eq!(press(&mut game), [GameSound::WindowUp]);
            assert!(game.take_game_sounds().is_empty());
            assert_eq!(press(&mut game), [GameSound::WindowDown]);
        }
    }

    #[test]
    fn a_click_with_its_own_sound_replaces_the_windows() {
        let mut game = game();
        game.perform_action(UiAction::OpenResearch);
        assert_eq!(game.take_game_sounds(), [GameSound::WindowUp]);
        game.click(UiAction::CloseResearch, true);
        assert_eq!(game.take_game_sounds(), [GameSound::ButtonCancel]);
    }

    #[test]
    fn events_have_their_own_sounds() {
        assert_eq!(news_sound("COLONY_BARBS"), GameSound::BarbarianRaid);
        assert_eq!(news_sound("HAVE_LUXURY"), GameSound::Resources);
        assert_eq!(news_sound("REVOLUTION"), GameSound::PopupAdvisor);
        for tag in [
            "GOODY_BARBARIANS",
            "GOODAPPEARED",
            "GOODY_MONEY",
            "NOTAMPHIB",
        ] {
            assert!(
                super::super::super::reports::notices::NEWS_TAGS.contains(&tag),
                "{tag}"
            );
        }
    }

    #[test]
    fn a_slider_sounds_only_when_it_moves() {
        assert_eq!(slider_sound(30, 40), Some(GameSound::SliderUp));
        assert_eq!(slider_sound(40, 30), Some(GameSound::SliderDown));
        assert_eq!(slider_sound(40, 40), None);
        let mut game = game();
        let rates = game.sim.government_view(HUMAN).unwrap().rates;
        game.click(UiAction::DragRates(rates), false);
        assert!(game.take_game_sounds().is_empty());
    }

    #[cfg(feature = "desktop-audio")]
    #[test]
    fn every_sound_is_installed_when_source_is_configured() {
        let keys: std::collections::BTreeSet<_> = GameSound::ALL
            .iter()
            .map(|sound| sound.source().0)
            .collect();
        assert_eq!(keys.len(), GameSound::ALL.len());
        let Ok(root) = super::super::super::tileset::locate_source_root() else {
            return;
        };
        let media = super::super::super::media::MediaResolver::installation(&root);
        for sound in GameSound::ALL {
            let path = sound.source().1;
            let file = media.lookup(path).unwrap().expect(path);
            super::super::super::audio_assets::decode(&file.path).expect(path);
        }
    }
}
