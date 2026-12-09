//! Dispatch of UI actions into simulation commands and client state changes.

use super::diplomacy_screen::Said;
use super::{
    AppRequest, Command, ForeignTab, Game, HUMAN, MenuPage, Overlay, Pact, StandingsPage,
    TargetingMode, TreatyOffer, UiAction, city_manager, diplomacy_screen,
};
use crate::sim::DealVerdict;

impl Game {
    /// The screen as it opens on `target`: at the table if they have an offer.
    pub(super) fn meeting_with(&self, target: Option<usize>) -> diplomacy_screen::DiplomacyState {
        let offering = target.is_some_and(|owner| {
            self.sim
                .diplomacy_meeting_view(owner, None)
                .is_some_and(|view| view.ai_offer.is_some())
        });
        let page = if offering {
            diplomacy_screen::DiplomacyPage::Table
        } else {
            Default::default()
        };
        diplomacy_screen::DiplomacyState::opened(target, page)
    }

    /// Puts `offer` on the table and asks the advisor about it.
    pub(super) fn set_table(&mut self, owner: usize, offer: TreatyOffer) {
        self.diplomacy.target = Some(owner);
        self.diplomacy.amount = None;
        self.diplomacy.feedback = None;
        self.diplomacy.verdict = (offer.pact.is_some() || offer.bundled())
            .then(|| self.sim.deal_verdict_view(owner, &offer));
        self.diplomacy.draft = Some((owner, offer));
    }

    /// Enters `mode` when the selected unit offers it, replacing any other
    /// targeting mode; an unavailable action leaves plain tile selection.
    fn begin_targeting(
        &mut self,
        mode: TargetingMode,
        available: impl FnOnce(&crate::sim::UnitActionView) -> bool,
    ) {
        let available = self
            .selection
            .unit
            .and_then(|id| self.sim.unit_action_view(id))
            .is_some_and(|view| available(&view));
        self.targeting = mode.when(available);
    }

    /// Leaves `mode` once its target was chosen; another active mode stays.
    fn end_targeting(&mut self, mode: TargetingMode) {
        if self.targeting == mode {
            self.targeting = TargetingMode::None;
        }
    }

    pub(crate) fn perform_action(&mut self, action: UiAction) {
        self.sync_build_preferences();
        // The menu and sound stay usable while a turn runs or the game is over.
        let always = matches!(
            action,
            UiAction::ToggleMenu
                | UiAction::MenuPage(_)
                | UiAction::Confirmed(_)
                | UiAction::Preference(_)
                | UiAction::ClosePreferences(_)
                | UiAction::ElectionChoice(_)
                | UiAction::CloseElection
                | UiAction::CloseVerdict
                | UiAction::CloseRanking
                | UiAction::SavesPick(_)
                | UiAction::SavesStep(_)
                | UiAction::SavesScroll(_)
                | UiAction::SavesAccept
                | UiAction::SavesCancel
        );
        if (self.turn_busy() && !always) || self.city_panel.pending_city_view.is_some() {
            return;
        }
        if self.sim.is_over()
            && !always
            && !matches!(action, UiAction::EndTurn | UiAction::LoadGame)
        {
            return;
        }
        self.perform_menu_action(action);
    }

    /// Menus, preferences and the city governor.
    fn perform_menu_action(&mut self, action: UiAction) {
        match action {
            UiAction::BlockMapClick => {}
            UiAction::DismissIntro => self.overlay.close(Overlay::Intro),
            UiAction::ToggleMenu => {
                self.overlay.toggle(Overlay::Menu);
                self.menu_page = MenuPage::Main;
            }
            UiAction::MenuPage(page) => {
                if page == MenuPage::Preferences {
                    self.preferences_before = self.preferences;
                }
                self.overlay = Overlay::Menu;
                self.menu_page = page;
            }
            UiAction::Confirmed(request) => {
                self.overlay.close(Overlay::Menu);
                if request == AppRequest::Retire {
                    self.sim.apply(Command::Retire);
                } else {
                    self.app_request = Some(request);
                }
            }
            UiAction::SaveGame => self.open_save_dialog(),
            UiAction::LoadGame => self.open_load_dialog(),
            UiAction::SavesPick(_)
            | UiAction::SavesStep(_)
            | UiAction::SavesScroll(_)
            | UiAction::SavesAccept
            | UiAction::SavesCancel => self.use_save_dialog(action),
            UiAction::Preference(change) => self.preferences.apply(change),
            UiAction::ClosePreferences(keep) => {
                if !keep {
                    self.preferences = self.preferences_before;
                }
                self.overlay.close(Overlay::Menu);
            }
            UiAction::SetRates(rates) => {
                self.sim.apply(Command::SetRates(rates));
            }
            UiAction::CityGovernorPage => {
                self.city_panel.governor_draft = self
                    .selection
                    .city
                    .and_then(|id| self.sim.city_manager_view(id))
                    .map(|city| city_manager::GovernorDraft::new(city.sheet));
            }
            UiAction::GovernorList(row) => {
                if let Some(draft) = &mut self.city_panel.governor_draft {
                    draft.open = row;
                }
            }
            UiAction::GovernorChoice(draft) => self.city_panel.governor_draft = Some(*draft),
            UiAction::GovernorTab(production) => {
                if let Some(draft) = &mut self.city_panel.governor_draft {
                    draft.production_page = production;
                    draft.open = None;
                }
            }
            UiAction::GovernorDefault => {
                if let Some(draft) = &mut self.city_panel.governor_draft {
                    draft.default_for_new = !draft.default_for_new;
                }
            }
            UiAction::CloseGovernor(accept) => {
                if let Some(draft) = self.city_panel.governor_draft.take()
                    && accept
                    && let Some(city_id) = self.selection.city
                {
                    self.sim.apply(Command::OrderGovernor {
                        city_id,
                        values: draft.values,
                        scopes: draft.scopes,
                        default_for_new: draft.default_for_new,
                    });
                }
            }
            other => self.perform_unit_action(other),
        }
    }

    /// Unit orders and terrain work.
    fn perform_unit_action(&mut self, action: UiAction) {
        match action {
            UiAction::WorkCityTile(city, x, y) => {
                self.sim.apply(Command::WorkCityTile {
                    city_id: city,
                    x,
                    y,
                });
            }
            UiAction::Specialist(city, index, delta) => {
                self.sim.apply(Command::Specialist {
                    city_id: city,
                    index,
                    delta,
                });
            }
            UiAction::Disband(city) => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::Disband {
                        unit_id: id,
                        city_id: city,
                    })
                {
                    self.select_next_unit();
                }
            }
            UiAction::UpgradeUnit(target, price) => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::UpgradeUnit {
                        unit_id: id,
                        target,
                        price,
                    });
                }
            }
            UiAction::FormArmy => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::FormArmy(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::CompleteProduction(city) => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::CompleteProduction {
                        unit_id: id,
                        city_id: city,
                    })
                {
                    self.select_next_unit();
                }
            }
            UiAction::CancelUnitOrder => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::CancelOrder(id));
                }
            }
            UiAction::AirSuperiority => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::AirSuperiority(id));
                }
            }
            UiAction::Airlift(city) => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::Airlift(id, city))
                    && let Some(unit) = self.sim.unit_action_view(id)
                {
                    self.focus_camera_on(unit.x, unit.y);
                }
            }
            UiAction::JoinCity(city) => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::JoinCity {
                        unit_id: id,
                        city_id: city,
                    })
                {
                    self.select_next_unit();
                }
            }
            UiAction::BoardOrDeboard => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::BoardOrDeboard(id));
                }
            }
            UiAction::UnloadAll => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::UnloadAll(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::HomeCity => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::HomeCity(id));
                }
            }
            UiAction::FoundCity => {
                if let Some(id) = self.selection.unit {
                    self.found_city(id);
                }
            }
            UiAction::Road => {
                if let Some(id) = self.selection.unit
                    && let Some(view) = self.sim.unit_action_view(id)
                {
                    self.sim.apply(Command::Work(id, view.road_work));
                }
            }
            UiAction::Irrigate => {
                if let Some(id) = self.selection.unit
                    && let Some(view) = self.sim.unit_action_view(id)
                {
                    self.sim.apply(Command::Work(id, view.irrigation_work));
                }
            }
            UiAction::TerrainWork(kind) => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::Work(id, kind));
                }
            }
            UiAction::Mine => {
                if let Some(id) = self.selection.unit
                    && let Some(view) = self.sim.unit_action_view(id)
                {
                    self.sim.apply(Command::Work(id, view.mine_work));
                }
            }
            UiAction::Fortify => {
                if let Some(id) = self.selection.unit
                    && self.sim.apply(Command::Fortify(id))
                {
                    self.select_next_unit();
                }
            }
            UiAction::Automate => {
                if let Some(id) = self.selection.unit {
                    self.sim.apply(Command::Automate(id));
                }
            }
            other => self.perform_unit_targeting_action(other),
        }
    }

    /// Targeted orders: begin a targeting mode and apply it to the clicked tile.
    fn perform_unit_targeting_action(&mut self, action: UiAction) {
        match action {
            UiAction::BeginParadrop => {
                self.begin_targeting(TargetingMode::Paradrop, |view| view.paradrop);
            }
            UiAction::ParadropTo(x, y) => {
                if self.targeting == TargetingMode::Paradrop
                    && let Some(id) = self.selection.unit
                {
                    self.move_selected(Command::Paradrop(id, x, y), id);
                }
                self.end_targeting(TargetingMode::Paradrop);
            }
            UiAction::BeginCaptureUnits => {
                self.begin_targeting(TargetingMode::CaptureUnits, |view| view.capture_units);
            }
            UiAction::CaptureUnitsTo(x, y) => {
                if self.targeting == TargetingMode::CaptureUnits
                    && let Some(id) = self.selection.unit
                {
                    self.move_selected(Command::CaptureUnits(id, x, y), id);
                }
                self.end_targeting(TargetingMode::CaptureUnits);
            }
            UiAction::BeginBombard
            | UiAction::BeginAutoBombard
            | UiAction::BeginPrecisionBombard
            | UiAction::BeginAutoPrecisionBombard => {
                let precision = matches!(
                    action,
                    UiAction::BeginPrecisionBombard | UiAction::BeginAutoPrecisionBombard
                );
                let auto = matches!(
                    action,
                    UiAction::BeginAutoBombard | UiAction::BeginAutoPrecisionBombard
                );
                self.begin_targeting(TargetingMode::Bombard { precision, auto }, |view| {
                    if precision {
                        view.precision_bombard
                    } else {
                        view.bombard
                    }
                });
            }
            UiAction::BombardTo(x, y) => {
                if let TargetingMode::Bombard { precision, auto } = self.targeting {
                    if let Some(id) = self.selection.unit {
                        let command = match (precision, auto) {
                            (true, true) => Command::AutoPrecisionBombard(id, x, y),
                            (true, false) => Command::PrecisionBombard(id, x, y),
                            (false, true) => Command::AutoBombard(id, x, y),
                            (false, false) => Command::Bombard(id, x, y),
                        };
                        self.move_selected(command, id);
                    }
                    self.targeting = TargetingMode::None;
                }
            }
            UiAction::BeginRebase => {
                self.begin_targeting(TargetingMode::Rebase, |view| view.rebase);
            }
            UiAction::RebaseTo(x, y) => {
                if self.targeting == TargetingMode::Rebase
                    && let Some(id) = self.selection.unit
                    && self.move_selected(Command::Rebase(id, x, y), id)
                {
                    self.focus_camera_on(x, y);
                }
                self.end_targeting(TargetingMode::Rebase);
            }
            UiAction::BeginRecon => {
                self.begin_targeting(TargetingMode::Recon, |view| view.recon);
            }
            UiAction::ReconTo(x, y) => {
                if self.targeting == TargetingMode::Recon
                    && let Some(id) = self.selection.unit
                {
                    self.move_selected(Command::Recon(id, x, y), id);
                }
                self.end_targeting(TargetingMode::Recon);
            }
            UiAction::NuclearStrikeTo(x, y) => {
                if self.targeting == TargetingMode::NuclearStrike
                    && let Some(id) = self.selection.unit
                    && self.sim.apply(Command::NuclearStrike(id, x, y))
                {
                    self.select_next_unit();
                }
                self.end_targeting(TargetingMode::NuclearStrike);
            }
            UiAction::BeginNuclearStrike => {
                self.begin_targeting(TargetingMode::NuclearStrike, |view| view.nuclear_strike);
            }
            UiAction::BeginConnect => {
                self.begin_targeting(TargetingMode::Connect, |view| view.can_connect);
            }
            UiAction::ConnectTo(x, y) => {
                if self.targeting == TargetingMode::Connect
                    && let Some(id) = self.selection.unit
                    && self.move_selected(Command::Connect(id, x, y), id)
                {
                    self.select_next_unit();
                }
                self.end_targeting(TargetingMode::Connect);
            }
            UiAction::BeginPatrol => {
                self.begin_targeting(TargetingMode::Patrol, |view| view.can_patrol);
            }
            UiAction::PatrolTo(x, y) => {
                if self.targeting == TargetingMode::Patrol
                    && let Some(id) = self.selection.unit
                    && self.move_selected(Command::Patrol(id, x, y), id)
                {
                    self.select_next_unit();
                }
                self.end_targeting(TargetingMode::Patrol);
            }
            other => self.perform_selection_action(other),
        }
    }

    /// Unit selection, cycling, the spaceship and turn end.
    fn perform_selection_action(&mut self, action: UiAction) {
        match action {
            UiAction::ToggleSpaceship => {
                self.spaceship.race_shown = false;
                self.overlay.toggle(Overlay::Spaceship);
            }
            UiAction::ToggleSpaceRace => self.spaceship.race_shown = !self.spaceship.race_shown,
            UiAction::LaunchSpaceship => {
                if self.sim.apply(Command::LaunchSpaceship(HUMAN)) {
                    self.overlay = Overlay::None;
                }
            }
            UiAction::EndTurn => self.start_background_turn(),
            UiAction::CloseCity => {
                self.selection.city = None;
            }
            UiAction::SelectUnit(id) => {
                if self
                    .sim
                    .unit_action_view(id)
                    .is_some_and(|unit| unit.owner == HUMAN)
                {
                    self.select_unit_group(vec![id], Some(id));
                }
            }
            UiAction::ShowTerrainInfo => {
                if let Some(menu) = &mut self.stack_menu {
                    menu.terrain_info = true;
                }
            }
            UiAction::WakeUnit(id) => {
                self.sim.apply(Command::Wake(id));
                self.select_unit_group(vec![id], Some(id));
            }
            UiAction::FortifyUnits(ids) => {
                for id in ids {
                    self.sim.apply(Command::Fortify(id));
                }
                self.stack_menu = None;
                self.select_next_unit();
            }
            UiAction::ShowCityInfo(city_id) => {
                self.show_city_info(city_id);
            }
            UiAction::SelectUnitStack(ids) => {
                self.select_unit_group(ids, None);
            }
            UiAction::SelectSameUnitType(ids) => {
                let active = self.selection.unit.filter(|id| ids.contains(id));
                self.select_unit_group(ids, active);
            }
            UiAction::BeginGoto => self.toggle_goto(),
            UiAction::Sentry => self.sentry_selected_unit(),
            UiAction::SelectStack(same_type) => self.select_stack(same_type),
            UiAction::CycleCity(step) => self.cycle_city(step),
            UiAction::CycleUnit(step) => self.cycle_unit(step),
            UiAction::Wait => {
                self.wait_selected_unit();
            }
            UiAction::Skip => self.skip_selected_unit(),
            other => self.perform_city_screen_action(other),
        }
    }

    /// The city screen, worklists and purchases.
    fn perform_city_screen_action(&mut self, action: UiAction) {
        match action {
            UiAction::DraftCitizen(id) => {
                self.sim.apply(Command::Draft(id));
            }
            UiAction::RushProduction(id) => {
                self.sim.apply(Command::RushProduction(id));
            }
            UiAction::SellBuilding(id, building) => {
                self.sim.apply(Command::SellBuilding(id, building));
            }
            UiAction::Produce(kind) => {
                if let Some(id) = self.selection.city {
                    self.sim.apply(Command::Produce(id, kind));
                }
            }
            UiAction::ActionPage(page) => self.action_page = page,
            UiAction::CityBuildingsPage(page) => self.city_panel.buildings_page = page,
            UiAction::ViewCity(step) => {
                self.city_panel.queued_first = 0;
                self.selection.viewed_city = self.selection.city;
                self.cycle_city(step);
                if let Some(id) = self.selection.viewed_city {
                    self.show_city_info(id);
                }
            }
            UiAction::CycleSpecialist(id, job) => {
                // Back to the land first, so that the new job takes them off it.
                self.perform_action(UiAction::Specialist(id, job, -1));
                self.perform_action(UiAction::Specialist(id, (job + 1) % 3, 1));
            }
            UiAction::AskSellBuilding(building) => self.city_panel.pending_sale = Some(building),
            UiAction::CloseSaleQuestion => self.city_panel.pending_sale = None,
            UiAction::WorklistPage(page) => self.city_panel.worklist_page = page,
            UiAction::QueuedPage(first) => self.city_panel.queued_first = first,
            UiAction::EditWorklist(id, edit) => {
                // Show what was just added.
                if matches!(edit, crate::sim::WorklistEdit::Append(_)) {
                    self.city_panel.queued_first = usize::MAX;
                }
                self.sim.apply(Command::EditWorklist { city_id: id, edit });
            }
            other => self.perform_diplomacy_action(other),
        }
    }

    /// Espionage and the diplomacy screen.
    fn perform_diplomacy_action(&mut self, action: UiAction) {
        match action {
            UiAction::ToggleDiplomacy => {
                self.overlay.toggle(Overlay::Diplomacy);
                let target = self.first_leader();
                self.diplomacy = self.meeting_with(target);
            }
            UiAction::ToggleEspionage => {
                self.overlay.toggle(Overlay::Espionage);
                self.espionage.reset();
            }
            UiAction::OpenEspionageFor(owner) => {
                self.overlay = Overlay::Espionage;
                self.espionage.reset();
                if owner != HUMAN {
                    self.espionage.pick(owner);
                }
            }
            UiAction::EspionageOpponent(owner) => self.espionage.pick(owner),
            UiAction::EspionageType(spy) => {
                self.espionage.spy = spy;
                self.espionage.drop_mission();
            }
            UiAction::EspionageMission(mission) => {
                self.espionage.drop_mission();
                self.espionage.mission = Some(mission);
            }
            UiAction::EspionageCity(city) => self.espionage.city = Some(city),
            UiAction::EspionageRisk(risk) => self.espionage.risk = Some(risk),
            UiAction::EspionageRivalsFrom(row) => self.espionage.rivals_from = row,
            UiAction::EspionageCitiesFrom(row) => self.espionage.cities_from = row,
            UiAction::ExecuteEspionage => {
                if let Some((owner, mission, city, risk)) =
                    self.espionage.order(&self.sim.espionage_rivals_view())
                {
                    let before = self.sim.campaign_notifications_view().len();
                    self.sim
                        .apply(Command::Espionage(owner, mission, city, risk));
                    self.espionage.report = self.sim.campaign_notifications_view()[before..]
                        .iter()
                        .map(|notice| notice.text.clone())
                        .collect();
                    self.espionage.drop_mission();
                }
            }
            UiAction::CancelEspionage => self.espionage.drop_mission(),
            UiAction::OpenDiplomacyWith(owner) => {
                self.overlay = Overlay::Diplomacy;
                self.diplomacy = self.meeting_with(Some(owner));
            }
            UiAction::DiplomacyPage(page) => {
                self.diplomacy.page = page;
                self.diplomacy.amount = None;
                self.diplomacy.scroll = [0; 4];
            }
            UiAction::DiplomacyGroup(side, group) => {
                let open = &mut self.diplomacy.open[side];
                *open = (*open != Some(group)).then_some(group);
                self.diplomacy.scroll[side] = 0;
            }
            UiAction::DiplomacyScroll(list, first) => self.diplomacy.scroll[list] = first,
            UiAction::DiplomacyAmount(amount) => self.diplomacy.amount = amount,
            UiAction::EditTreatyDraft(owner, offer) => {
                let previous = self
                    .diplomacy
                    .draft
                    .as_ref()
                    .filter(|(target, _)| *target == owner)
                    .map(|(_, draft)| draft.clone())
                    .or_else(|| {
                        self.sim
                            .diplomacy_meeting_view(owner, None)
                            .map(|view| view.offer)
                    });
                if let Some(previous) = previous {
                    for side in 0..offer.terms.len() {
                        for &city in offer.terms[side].cities() {
                            if !previous.terms[side].cities().contains(&city) {
                                self.sim.apply(Command::ShareTreatyCityMap(owner, city));
                            }
                        }
                    }
                }
                self.set_table(owner, offer);
            }
            UiAction::ClearTable(owner) => {
                self.diplomacy.page = diplomacy_screen::DiplomacyPage::Table;
                self.set_table(owner, TreatyOffer::default());
            }
            UiAction::AskPrice(owner, wanted) => {
                let war = self.sim.pact(HUMAN, owner) == Pact::War;
                match self.sim.asking_price_view(owner, &wanted) {
                    Some(price) => {
                        self.set_table(owner, price);
                        self.diplomacy.say(owner, Said::Price { war });
                    }
                    None => self.diplomacy.say(owner, Said::NoPrice { war }),
                }
            }
            UiAction::CancelDeal(id) => {
                self.sim.apply(Command::CancelDeal(id));
                self.diplomacy.scroll = [0; 4];
            }
            UiAction::ProposeTreaty(owner, offer) => {
                let war = self.sim.pact(HUMAN, owner) == Pact::War;
                let view = self.sim.diplomacy_meeting_view(owner, None);
                let distrusted =
                    view.is_some_and(|view| view.distrusts_us) && offer.terms[HUMAN].has_per_turn();
                let verdict = self.sim.deal_verdict_view(owner, &offer);
                let vassalage = offer.vassalage.is_some();
                let gift = offer.pact.is_none() && offer.terms[1] == Default::default();
                let accepted = self.sim.apply(Command::ProposeTreaty(owner, offer));
                let said = if vassalage {
                    Said::Words(
                        self.sim
                            .campaign_messages_view()
                            .last()
                            .cloned()
                            .unwrap_or_else(|| "The proposal could not be delivered.".to_owned()),
                    )
                } else if accepted && gift {
                    Said::Gift
                } else if accepted {
                    Said::Accepted { war }
                } else if distrusted {
                    Said::BrokenWord
                } else if verdict == DealVerdict::Never {
                    Said::Never
                } else {
                    Said::Short
                };
                if accepted {
                    self.set_table(owner, TreatyOffer::default());
                }
                self.diplomacy.say(owner, said);
            }
            UiAction::ReleaseVassal(other) => {
                self.sim.apply(Command::ReleaseVassal(other));
            }
            UiAction::CancelPact(other) => {
                self.sim.apply(Command::CancelPact(other));
            }
            UiAction::AcceptOffer(other, offer) => {
                let accepted = self.sim.apply(Command::AcceptOffer(other, offer));
                self.diplomacy.draft = None;
                self.diplomacy.page = diplomacy_screen::DiplomacyPage::Talk;
                if accepted {
                    self.diplomacy.say(other, Said::Thanks);
                }
            }
            UiAction::DeclineOffer(other) => {
                self.sim.apply(Command::DeclineOffer(other));
                self.diplomacy.draft = None;
                self.diplomacy.page = diplomacy_screen::DiplomacyPage::Talk;
                self.diplomacy.say(other, Said::Declined);
            }
            other => self.perform_religion_action(other),
        }
    }

    /// Religion and government.
    fn perform_religion_action(&mut self, action: UiAction) {
        match action {
            UiAction::ToggleReligion => {
                self.overlay.toggle(Overlay::Religion);
                self.religion.draft = None;
                self.religion.feedback.clear();
            }
            UiAction::ReligionCity(index) => self.religion.city = index,
            UiAction::ReligionFoundingChoice => {
                self.religion.choice =
                    (self.religion.choice + 1) % self.sim.religion_management_view().founding.len()
            }
            UiAction::ReligionFaith => {
                let view = self.sim.religion_management_view();
                let (faith, policy) = self
                    .religion
                    .draft
                    .unwrap_or((view.current.declared, view.current.policy));
                let choices: Vec<_> = std::iter::once(None)
                    .chain(view.faiths.iter().map(|(id, _)| Some(*id)))
                    .collect();
                let i = choices.iter().position(|f| *f == faith).unwrap_or(0);
                self.religion.draft = Some((choices[(i + 1) % choices.len()], policy));
            }
            UiAction::ReligionPolicy(policy) => {
                let view = self.sim.religion_management_view();
                self.religion.draft = Some((
                    self.religion.draft.map_or(view.current.declared, |x| x.0),
                    policy,
                ));
            }
            UiAction::FoundReligion => {
                let view = self.sim.religion_management_view();
                if let Some((id, _)) = view
                    .cities
                    .get(self.religion.city.min(view.cities.len().saturating_sub(1)))
                {
                    let ok = self.sim.apply(Command::FoundReligion(
                        *id,
                        view.founding[self.religion.choice % view.founding.len()].id,
                    ));
                    self.religion.feedback = if ok {
                        "Religion founded. You can now declare it below."
                    } else {
                        "Cannot found: check required technology, founding city and availability."
                    }
                    .into();
                }
            }
            UiAction::ConfirmReligion => {
                if let Some((faith, policy)) = self.religion.draft {
                    let ok = self.sim.apply(Command::DeclareFaith(faith, policy));
                    self.religion.feedback = if ok {
                        "Declared faith and policy updated."
                    } else {
                        "No change applied. Check cooldown and faith presence."
                    }
                    .into();
                    if ok {
                        self.religion.draft = None;
                    }
                }
            }
            UiAction::ToggleGovernment => self.overlay.toggle(Overlay::Government),
            UiAction::GovernmentChoice(index) => self.government_choice = index,
            UiAction::Revolt => {
                self.sim.apply(Command::Revolution);
                self.overlay = Overlay::None;
            }
            UiAction::ToggleCityList => {
                self.overlay.toggle(Overlay::Cities);
                self.pointer.dragging = false;
                self.lists.city_scroll = 0;
            }
            UiAction::ToggleUnitList => {
                self.overlay.toggle(Overlay::Units);
                self.pointer.dragging = false;
                self.lists.unit_scroll = [0; 2];
            }
            UiAction::ToggleCultureList => {
                self.overlay.toggle(Overlay::Culture);
                self.pointer.dragging = false;
                self.lists.culture_scroll = [0; 2];
            }
            UiAction::ToggleTradeList => {
                self.overlay.toggle(Overlay::Trade);
                self.pointer.dragging = false;
                self.lists.trade_scroll = [0; 3];
            }
            other => self.perform_dialog_action(other),
        }
    }

    /// Dialogs, rankings, foreign lists and research.
    fn perform_dialog_action(&mut self, action: UiAction) {
        match action {
            UiAction::TradeScroll(column, up) => self.step_trade_list(column, up),
            UiAction::ElectionChoice(index) => self.ceremonies.election_choice = index,
            UiAction::CaptureChoice(index) => self.ceremonies.capture_choice = index,
            UiAction::OutbreakChoice(index) => self.ceremonies.outbreak_choice = index,
            UiAction::PickEraChoice(choice) => self.pick_era_choice(choice),
            UiAction::AcceptEraSplash => self.close_era_splash(true),
            UiAction::CloseEraSplash => self.close_era_splash(false),
            UiAction::CloseCelebration => {
                self.ceremonies.celebrations.pop_front();
                self.overlay.close(Overlay::Celebration);
            }
            UiAction::CloseCityNotice => {
                self.ceremonies.city_notices.pop_front();
                self.overlay.close(Overlay::CityNotice);
            }
            UiAction::AnswerOutbreak(zoom) => {
                let outbreak = self.sim.outbreak();
                self.sim.apply(Command::DismissOutbreak);
                self.overlay.close(Overlay::Outbreak);
                if zoom && let Some(outbreak) = outbreak {
                    self.show_city_info(outbreak.city_id);
                }
            }
            UiAction::AnswerCapture(raze) => {
                self.sim.apply(Command::AnswerCapture(raze));
                self.overlay.close(Overlay::Capture);
            }
            UiAction::HoldElection(hold) => {
                self.sim.apply(Command::HoldElection(hold));
                self.overlay.close(Overlay::Election);
            }
            UiAction::CastVote(choice) => {
                self.sim.apply(Command::Vote(choice));
                self.overlay.close(Overlay::Election);
            }
            UiAction::CloseElection => {
                self.ceremonies.election_seen =
                    self.sim.last_election().map(|election| election.turn);
                self.overlay.close(Overlay::Election);
            }
            UiAction::CloseVerdict => {
                self.overlay.close(Overlay::Verdict);
                self.ceremonies.verdict_seen = true;
            }
            UiAction::CloseRanking => {
                self.overlay.close(Overlay::Ranking);
                self.ceremonies.ranking_seen = true;
                self.app_request = Some(AppRequest::MainMenu);
            }
            UiAction::ToggleDemographics => self.overlay.toggle(Overlay::Demographics),
            UiAction::ToggleStandings => {
                self.overlay.toggle(Overlay::Standings);
                self.pointer.dragging = false;
                self.standings_page = StandingsPage::Score;
                self.standings_menu = false;
            }
            UiAction::ShowStandings(page) => {
                self.standings_page = page;
                self.standings_menu = false;
            }
            UiAction::ToggleStandingsMenu => self.standings_menu = !self.standings_menu,
            UiAction::ToggleForeignList => {
                self.overlay.toggle(Overlay::Foreign);
                self.pointer.dragging = false;
                self.foreign.picked.clear();
                self.foreign.seats.clear();
                self.foreign.page = 0;
                self.foreign.tab = ForeignTab::Treaties;
            }
            UiAction::ForeignClick(owner) => self.click_foreign_leader(owner),
            UiAction::PickForeignLeader(owner) => self.pick_foreign_leader(owner),
            UiAction::SwapForeignSeat(owner) => self.swap_foreign_seat(owner),
            UiAction::ForeignPage(page) => {
                self.foreign.page = page;
                self.foreign.seats.clear();
            }
            UiAction::ToggleForeignFilter(kind) => {
                self.foreign.filters[kind] = !self.foreign.filters[kind];
            }
            UiAction::SetForeignFilters(on) => self.foreign.filters = [on; 6],
            UiAction::ForeignTab(tab) => self.foreign.tab = tab,
            UiAction::ToggleForeignDeals => self.foreign.deal_lines = !self.foreign.deal_lines,
            UiAction::ShowCityCulture(city_id) => {
                self.lists.culture_city = Some(city_id);
                self.lists.culture_scroll[1] = 0;
            }
            UiAction::SelectListedUnit(id, x, y) => {
                self.overlay = Overlay::None;
                // An order waiting for a target belongs to the unit left behind.
                self.targeting = TargetingMode::None;
                self.select_unit_group(vec![id], Some(id));
                self.focus_camera_on(x, y);
            }
            UiAction::ScrollUnitList(side, first) => self.lists.unit_scroll[side] = first,
            UiAction::ShowRivalArmy(index) => {
                self.lists.unit_rival = index;
                self.lists.unit_scroll[1] = 0;
            }
            UiAction::OpenListedCity(city_id) => {
                self.overlay = Overlay::None;
                self.show_city_info(city_id);
            }
            UiAction::ChangeGovernment(target) => {
                self.sim.apply(Command::Government(target));
                self.government_choice = 0;
                self.overlay = Overlay::None;
            }
            UiAction::Mobilize => {
                self.sim.apply(Command::Mobilize);
            }
            UiAction::OpenResearch => {
                self.overlay = Overlay::Research;
                self.pointer.dragging = false;
                self.center_research();
            }
            UiAction::CloseResearch => self.overlay.close(Overlay::Research),
            UiAction::ResearchAge(age) => {
                self.research_screen.age = age;
                self.research_screen.inspected = None;
            }
            UiAction::ResearchGoal(goal) => {
                self.research_screen.inspected = Some(goal);
                self.sim.apply(Command::Research(goal));
            }
            _ => unreachable!("every UiAction belongs to exactly one handler group"),
        }
    }
}
