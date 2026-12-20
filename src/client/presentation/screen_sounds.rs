//! What the interface sounds like: the sound of each click, of each screen that
//! opens or closes and of the pointer moving. The uses are those of
//! `Conquests/Civ3Conquests.exe`, read from its calls to the sound function
//! (`docs/superpowers/specs/2026-12-15-civ3-sounds-design.md`). Screens Civ III
//! does not have borrow from the nearest one it has.

use super::super::advisor_prompts::Prompt;
use super::super::game_sounds::GameSound;
use super::super::new_game;
use super::super::{Game, HUMAN, Overlay, Rect, UiAction, Vec2, spaceship_view};

/// The sounds waiting to be played, and the screen they were last chosen for.
#[derive(Default)]
pub(in crate::client) struct GameSounds {
    due: Vec<GameSound>,
    /// At most one interface sound plays per frame: a click's own comes before
    /// that of the screen it opens or closes.
    interface: Option<GameSound>,
    overlay: Overlay,
    city_open: bool,
    /// The row, or the spaceship component, the pointer was last on.
    row: Option<Rect>,
    part: Option<usize>,
}

/// The sound of clicking `action`, when it has one of its own.
pub(in crate::client) fn click_sound(action: &UiAction) -> Option<GameSound> {
    use UiAction as A;
    Some(match action {
        A::Choice { pick, .. } => return click_sound(pick),

        // The round O and X.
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
        | A::ExecuteEspionage
        | A::Revolt => GameSound::ButtonOk,
        A::ClosePreferences(false)
        | A::CloseGovernor(false)
        | A::SavesCancel
        | A::CloseEraSplash
        | A::CloseWonderSplash
        | A::CloseVerdict
        | A::CloseRanking
        | A::CloseCity
        | A::CancelEspionage => GameSound::ButtonCancel,

        // The row of buttons under the map.
        A::Sentry
        | A::SelectStack(_)
        | A::BeginGoto
        | A::HomeCity
        | A::BoardOrDeboard
        | A::UnloadAll
        | A::Disband(_)
        | A::BeginNuclearStrike
        | A::BeginConnect
        | A::BeginPatrol
        | A::CompleteProduction(_)
        | A::FormArmy
        | A::StartAgeOfScience
        | A::JoinCity(_)
        | A::Airlift(_)
        | A::AirliftToAirfield(..)
        | A::BeginParadrop
        | A::BeginCaptureUnits
        | A::BeginBombard
        | A::BeginAutoBombard
        | A::BeginPrecisionBombard
        | A::BeginAutoPrecisionBombard
        | A::AirSuperiority
        | A::BeginRebase
        | A::BeginRecon
        | A::CancelUnitOrder
        | A::UpgradeUnit(..)
        | A::FoundCity
        | A::Road
        | A::Irrigate
        | A::TerrainWork(_)
        | A::Mine
        | A::Colony
        | A::Fortify
        | A::Wait
        | A::Skip
        | A::Automate
        | A::ActionPage(_) => GameSound::UnitOrder,

        A::ToggleForeignFilter(_) | A::SetForeignFilters(_) | A::ToggleForeignDeals => {
            GameSound::Check
        }
        A::SelectListedUnit(..) | A::ShowRivalArmy(_) => GameSound::Select,
        // Drop-down lists.
        A::ToggleScrollSpeeds
        | A::GovernorList(_)
        | A::TogglePromptList
        | A::ToggleStandingsMenu => GameSound::Select2,
        A::PickScrollSpeed(_)
        | A::GovernorChoice(_)
        | A::PickPromptOption(_)
        | A::ShowStandings(_) => GameSound::Picked,
        // An advance, or an entry of the map's menu.
        A::ResearchGoal(_)
        | A::SelectUnit(_)
        | A::SelectUnitStack(_)
        | A::SelectSameUnitType(_)
        | A::ShowCityInfo(_)
        | A::AbandonCity(_)
        | A::ChangeProduction(..)
        | A::WakeUnit(_)
        | A::FortifyUnits(_) => GameSound::SelectText,
        A::OpenBuildMenu => GameSound::WhatToBuild,
        A::ResearchAge(_) => GameSound::EraArrow,
        A::PickForeignLeader(_) => GameSound::AddLeader,

        A::DiplomacyPage(_)
        | A::ProposeTreaty(..)
        | A::DemandTreaty(..)
        | A::AcceptOffer(..)
        | A::AnswerBorderDemand(..)
        | A::DemandWithdrawal(_)
        | A::DeclineOffer(_) => GameSound::PaperTurn,
        A::ClearTable(_) => GameSound::ClearTable,
        // Somebody's words change in their bubble.
        A::NextRemark(_) | A::AskPrice(..) | A::EditTreatyDraft(..) => GameSound::MorphText,

        A::WorkCityTile(..) => GameSound::CityTile,
        A::ViewCity(step) if *step > 0 => GameSound::SliderUp,
        A::ViewCity(_) => GameSound::SliderDown,
        A::ToggleSpaceRace => GameSound::SpaceshipSelect,
        _ => return None,
    })
}

/// Whether the pointer is heard moving from one `action` to another like it:
/// the rows of the advisors and the entries of a drop-down list.
fn is_row(action: &UiAction) -> bool {
    matches!(
        action,
        UiAction::ResearchGoal(_)
            | UiAction::OpenListedCity(_)
            | UiAction::ShowCityCulture(_)
            | UiAction::SelectListedUnit(..)
            | UiAction::ShowStandings(_)
            | UiAction::GovernorChoice(_)
            | UiAction::PickPromptOption(_)
            | UiAction::PickScrollSpeed(_)
    )
}

/// The screens that turn like a page, when they open and when they close.
fn is_page(overlay: Overlay) -> bool {
    matches!(
        overlay,
        Overlay::Research
            | Overlay::Cities
            | Overlay::Units
            | Overlay::Culture
            | Overlay::Foreign
            | Overlay::Trade
            | Overlay::Spaceship
            | Overlay::Standings
            | Overlay::Demographics
            | Overlay::Verdict
            | Overlay::Ranking
    )
}

/// The sound of leaving `overlay` by a key; a click has its own.
fn close_sound(overlay: Overlay) -> Option<GameSound> {
    match overlay {
        Overlay::None | Overlay::Intro | Overlay::Diplomacy => None,
        overlay if is_page(overlay) => Some(GameSound::PaperTurn),
        _ => Some(GameSound::ButtonOk),
    }
}

/// The sound of a choice on the screens that set up a new game.
pub(in crate::client) fn setup_sound(action: &new_game::Action) -> Option<GameSound> {
    use new_game::Action as A;
    Some(match action {
        A::Accept => GameSound::ButtonOk,
        A::Cancel => GameSound::ButtonCancel,
        A::Land(_) | A::Setting(..) => GameSound::SelectCulture,
        A::PickRival(_) => GameSound::Picked,
        A::ToggleVictory(_) | A::ToggleConversions => GameSound::Check,
        A::CloseList => return None,
        _ => GameSound::Select2,
    })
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
                UiAction::SetRates(to) | UiAction::DragRates(to) => self
                    .sim
                    .government_view(HUMAN)
                    .filter(|view| view.rates != *to)
                    .map(|_| GameSound::SliderDown),
                UiAction::LaunchSpaceship => {
                    let parts = &self.sim.spaceship_assembly_view(HUMAN).parts;
                    Some(if parts.iter().all(|part| part.built) {
                        GameSound::SpaceshipLaunch
                    } else {
                        GameSound::Buzzer
                    })
                }
                _ if pressed => click_sound(&action),
                _ => None,
            }
        } else {
            None
        };
        if sound.is_some() {
            self.presentation.game_sounds.interface = sound;
        }
        self.perform_action(action);
    }

    /// The pointer is at `mouse`, over what was last drawn.
    pub(in crate::client) fn hear_pointer(&mut self, mouse: Vec2, buttons: &[(Rect, UiAction)]) {
        let row = buttons
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(mouse))
            .filter(|(_, action)| is_row(action))
            .map(|&(rect, _)| rect);
        let spaceship = self.screens.overlay == Overlay::Spaceship;
        let part = spaceship.then(|| spaceship_view::part_at(mouse)).flatten();
        let seen = &mut self.presentation.game_sounds;
        let was_row = std::mem::replace(&mut seen.row, row);
        let was_part = std::mem::replace(&mut seen.part, part);
        if row.is_some() && row != was_row {
            seen.due.push(GameSound::PointAt);
        }
        if spaceship && part != was_part {
            seen.due.extend(part.map(|_| GameSound::SpaceshipIn));
            seen.due.extend(was_part.map(|_| GameSound::SpaceshipOut));
        }
    }

    /// Chooses the sounds of whatever opened or closed since the last frame,
    /// then hands over everything that is due.
    pub(in crate::client) fn take_game_sounds(&mut self) -> Vec<GameSound> {
        let overlay = self.screens.overlay;
        let city_open = self.play.selection.city.is_some();
        let seen = &mut self.presentation.game_sounds;
        let was = std::mem::replace(&mut seen.overlay, overlay);
        let city_was_open = std::mem::replace(&mut seen.city_open, city_open);
        let click = seen.interface.take();
        let changed = match (was, overlay) {
            (from, to) if from == to => None,
            (from, Overlay::None) => close_sound(from),
            // Back on the screen the question was asked over.
            (Overlay::Confirm, _) => Some(GameSound::ButtonOk),
            _ => self.open_sound(),
        }
        // A city screen opens in silence.
        .or((city_was_open && !city_open).then_some(GameSound::ButtonCancel));
        // An event's own sound is heard even when a click led to it.
        let event = changed.filter(|sound| sound.is_event());
        let interface = click.or(changed.filter(|sound| !sound.is_event()));
        let mut due = std::mem::take(&mut self.presentation.game_sounds.due);
        due.extend(interface);
        due.extend(event);
        due
    }

    /// The sound of the overlay that has just opened.
    fn open_sound(&self) -> Option<GameSound> {
        let ceremonies = &self.presentation.ceremonies;
        Some(match self.screens.overlay {
            overlay if is_page(overlay) => GameSound::PaperTurn,
            // The era splash plays its own.
            Overlay::None | Overlay::Intro | Overlay::EraSplash | Overlay::Diplomacy => {
                return None;
            }
            Overlay::WonderSplash => GameSound::Wonder,
            Overlay::Celebration => match ceremonies.celebrations.front() {
                Some(report) if !report.ended => GameSound::LoveTheKing,
                _ => GameSound::PopupAdvisor,
            },
            Overlay::AdvisorPrompt => match ceremonies.prompts.front() {
                Some(Prompt::News { id }) if self.news_lacks_advisor(*id) => GameSound::PopupInfo,
                _ => GameSound::PopupAdvisor,
            },
            // Popups without an `#advisor` line play `PopupInfo`.
            Overlay::EndGame
            | Overlay::Menu
            | Overlay::Saves
            | Overlay::Espionage
            | Overlay::Election => GameSound::PopupInfo,
            _ => GameSound::PopupAdvisor,
        })
    }

    fn news_lacks_advisor(&self, id: u64) -> bool {
        let tag = self
            .sim
            .campaign_notifications_view()
            .iter()
            .find(|notice| notice.id == id)
            .and_then(|notice| notice.script.as_ref())
            .map(|line| line.tag.as_str());
        let Some(tag) = tag else {
            return true;
        };
        tag.starts_with("GOODY_")
            || matches!(
                tag,
                "NODIPLOMACY"
                    | "ALREADYMOVED"
                    | "NONCOMBATANT"
                    | "NOTAMPHIB"
                    | "COMBATCONQUER"
                    | "NOALLIANCE_AGGRESSION"
                    | "SETTLEMENTTOONEAR"
            )
    }
}

impl GameSound {
    /// Whether it tells of something that happened, not of the interface.
    fn is_event(self) -> bool {
        matches!(self, Self::Wonder | Self::LoveTheKing)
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
            assert_eq!(press(&mut game), [GameSound::PaperTurn]);
            assert!(game.take_game_sounds().is_empty());
            assert_eq!(press(&mut game), [GameSound::PaperTurn]);
        }
    }

    #[test]
    fn a_click_with_its_own_sound_replaces_the_screens() {
        let mut game = game();
        let city = Some(crate::sim::CityId::new(1));
        game.play.selection.city = city;
        assert!(game.take_game_sounds().is_empty(), "it opens in silence");
        game.click(UiAction::ViewCity(1), true);
        assert_eq!(game.take_game_sounds()[0], GameSound::SliderUp);
        game.play.selection.city = city;
        game.take_game_sounds();
        game.play.selection.city = None;
        assert_eq!(game.take_game_sounds(), [GameSound::ButtonCancel]);
    }

    /// Owner, 2026-12-15: `City View.wav` is for a view we do not have.
    #[test]
    fn looking_at_a_city_or_at_terrain_is_silent() {
        let city = crate::sim::CityId::new(1);
        for action in [
            UiAction::ShowTerrainInfo,
            UiAction::OpenListedCity(city),
            UiAction::ShowCityCulture(city),
        ] {
            assert_eq!(click_sound(&action), None);
        }
    }

    #[test]
    fn a_rate_sounds_only_when_it_changes() {
        let mut game = game();
        let rates = game.sim.government_view(HUMAN).unwrap().rates;
        game.click(UiAction::DragRates(rates), false);
        assert!(game.take_game_sounds().is_empty());
        game.click(UiAction::EndTurn, true);
        assert!(game.take_game_sounds().is_empty(), "a turn ends in silence");
    }

    #[test]
    fn the_pointer_is_heard_once_on_each_row() {
        let mut game = game();
        let row = |y| Rect::new(0.0, y, 100.0, 20.0);
        let city = crate::sim::CityId::new(1);
        let buttons = [
            (Rect::new(0.0, 0.0, 100.0, 80.0), UiAction::BlockMapClick),
            (row(20.0), UiAction::OpenListedCity(city)),
            (row(40.0), UiAction::OpenListedCity(city)),
        ];
        let mut heard = |y| {
            game.hear_pointer(Vec2::new(50.0, y), &buttons);
            game.take_game_sounds()
        };
        assert!(heard(10.0).is_empty());
        assert_eq!(heard(30.0), [GameSound::PointAt]);
        assert!(heard(32.0).is_empty());
        assert_eq!(heard(50.0), [GameSound::PointAt]);
        assert!(heard(70.0).is_empty());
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
