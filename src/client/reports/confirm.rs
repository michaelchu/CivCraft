//! Civ III's questions before an action that costs gold, lives or peace,
//! and its lines when the action cannot be taken: hurrying production
//! (`HURRY_GOLD`, `HURRY_PEOPLE` and the `HURRY_*` refusals), declaring war
//! (`DECLARE_WAR`), attacking a civilization we are at peace with
//! (`CONFIRMWAR`), upgrading a unit (`UPGRADE`), disbanding one
//! (`DISBAND`, `DISBAND_NONCOM`), selling a building (`IMPROVEMENT_SCRAP`),
//! switching production at a loss (`CONFIRMSWITCH`), abandoning a city
//! (`CONFIRM_ABANDON_CITY`), stopping a worker's job
//! (`CONFIRMCANCELTERRAFORM`), replacing a mine or irrigation (`MIMIMI`) and
//! taking citizens back from the governor (`CANCELGOVCITIZENS`). The action runs only on the first answer.
//! A submarine's choice of target (`SELECT_ASSASSIN`) runs the answer picked.

use super::Building;
use super::advisor_popup::{Advisor, AdvisorPopup, rows, speaker_of};
use super::{Assets, Game, Overlay, Rect, UiAction};
use crate::sim::{
    CityGovernor, CityId, Command, HurryRefusal, Production, UnitId, UnitKind, WorkKind,
};

/// An order that means war when given on another nation's land at peace.
#[derive(Clone, Copy)]
pub(in crate::client) enum Trespass {
    Found(UnitId),
    Pillage(UnitId, WorkKind),
}

/// What the first answer does.
enum Yes {
    /// Founds or pillages; the order itself declares war.
    Trespass(Trespass),
    Apply(Command),
    /// Disbands the selected unit, then moves on to the next one.
    Disband(Command),
    /// Applies each in turn while they succeed.
    Sequence(Vec<Command>),
    /// Makes a move whose job question was answered.
    Move {
        unit: UnitId,
        command: Command,
    },
    /// Declares war on `them`, then makes the move that broke the peace.
    Attack {
        them: usize,
        unit: UnitId,
        command: Command,
    },
    /// Attacks the ship picked: each answer is a ship with its name.
    Target {
        unit: UnitId,
        ships: Vec<(UnitId, String)>,
    },
}

/// A question waiting for its answer, or a refusal waiting to be read.
pub(in crate::client) struct Confirmation {
    /// The `script.txt` section.
    tag: &'static str,
    /// Our words, used if `script.txt` lacks the section.
    ours: &'static str,
    ours_items: &'static [&'static str],
    fallback: Advisor,
    values: Vec<(&'static str, String)>,
    /// Applied on the first answer; none for a refusal, which only has OK.
    on_yes: Option<Yes>,
    /// The overlay the question was asked over, opened again after it.
    behind: Overlay,
    /// Words of the section that do not apply here, left out.
    cut: &'static [&'static str],
    /// The answer that goes ahead: the first, or the second where Civ III
    /// lists "No" first (`MIMIMI`).
    yes_at: usize,
}

/// What a refused hurry says, and who says it, in Civ III's sections.
fn refusal(
    refused: HurryRefusal,
    item: &str,
) -> (&'static str, &'static str, Vec<(&'static str, String)>) {
    match refused {
        HurryRefusal::Revolt => (
            "GOVERNMENT_CANNOT_HURRY",
            "We are in the midst of a revolt. We cannot hurry production.",
            vec![],
        ),
        HurryRefusal::Government => (
            "HURRY_UNAVAILABLE",
            "Our government cannot hurry production.",
            vec![],
        ),
        HurryRefusal::Resistance => (
            "HURRY_RESISTANCE",
            "We cannot hurry production while the city resists.",
            vec![],
        ),
        HurryRefusal::Disorder => (
            "HURRY_CIVIL_DISORDER",
            "We cannot hurry production during civil disorder.",
            vec![],
        ),
        HurryRefusal::Cannot => (
            "HURRY_CANNOT",
            "$IMPROVEMENT_WONDER_OR_UNIT0 cannot be hurried.",
            vec![("$IMPROVEMENT_WONDER_OR_UNIT0", item.to_owned())],
        ),
        HurryRefusal::NotNecessary => ("HURRY_NOT_NECESSARY", "It is already finished.", vec![]),
        HurryRefusal::NotEnoughPeople => (
            "HURRY_NOT_ENOUGH_PEOPLE",
            "The city has too few citizens to hurry this.",
            vec![],
        ),
        HurryRefusal::NotEnoughGold(cost) => (
            "HURRY_NOT_ENOUGH_GOLD",
            "Hurrying this needs $NUM0 gold.",
            vec![("$NUM0", cost.to_string())],
        ),
    }
}

/// Civ III's brackets and braces mark emphasis; a choice shows the words.
fn plain(label: &str, values: &[(&str, &str)]) -> String {
    let mut label = label.replace(['[', ']', '{', '}'], "");
    for (name, value) in values {
        label = label.replace(name, value);
    }
    label
}

impl Confirmation {
    /// The ships to pick from, when that is the question.
    fn ships(&self) -> &[(UnitId, String)] {
        match &self.on_yes {
            Some(Yes::Target { ships, .. }) => ships,
            _ => &[],
        }
    }

    /// The overlay it was asked over.
    pub(in crate::client) fn behind(&self) -> Overlay {
        self.behind
    }
}

impl Game {
    fn ask(&mut self, confirmation: Confirmation, active: usize) {
        self.presentation.ceremonies.confirm_choice = active;
        self.presentation.ceremonies.confirm = Some(Confirmation {
            behind: self.screens.overlay,
            ..confirmation
        });
        self.roll_ruler_title();
        self.screens.overlay = Overlay::Confirm;
    }

    /// The Hurry button: asks what hurrying `city` would cost, or says why
    /// it cannot be hurried.
    pub(in crate::client) fn ask_to_rush(&mut self, city: CityId) {
        let Some(view) = self.sim.city_manager_view(city) else {
            return;
        };
        let item = view.production_name.clone();
        let question = if let Some(cost) = view.rush_cost.filter(|&cost| cost <= view.treasury) {
            Confirmation {
                tag: "HURRY_GOLD",
                ours: "Hurrying $IMPROVEMENT_WONDER_OR_UNIT0 will cost $NUM0 gold.",
                ours_items: &["Hurry it.", "Never mind."],
                fallback: Advisor::Domestic,
                values: vec![
                    ("$IMPROVEMENT_WONDER_OR_UNIT0", item),
                    ("$NUM0", cost.to_string()),
                ],
                on_yes: Some(Yes::Apply(Command::RushProduction(city))),
                behind: Overlay::None,
                cut: &[],
                yes_at: 0,
            }
        } else if let Some(citizens) = view.pop_rush_cost {
            Confirmation {
                tag: "HURRY_PEOPLE",
                ours: "Hurrying $IMPROVEMENT_WONDER_OR_UNIT0 will cost $NUM0 citizens.",
                ours_items: &["Hurry it.", "Never mind."],
                fallback: Advisor::Domestic,
                values: vec![
                    ("$IMPROVEMENT_WONDER_OR_UNIT0", item),
                    ("$NUM0", citizens.to_string()),
                ],
                on_yes: Some(Yes::Apply(Command::RushProduction(city))),
                behind: Overlay::None,
                cut: &[],
                yes_at: 0,
            }
        } else if let Some(refused) = view.hurry_refusal {
            let (tag, ours, values) = refusal(refused, &item);
            Confirmation {
                tag,
                ours,
                ours_items: &[],
                fallback: Advisor::Domestic,
                values,
                on_yes: None,
                behind: Overlay::None,
                cut: &[],
                yes_at: 0,
            }
        } else {
            return;
        };
        self.ask(question, 0);
    }

    /// "We are ending our pact": cancelling one is a declaration of war, so
    /// the Foreign Advisor asks first.
    pub(in crate::client) fn ask_to_declare_war(&mut self, other: usize) {
        self.ask_for_war(other, Command::CancelPact(other));
    }

    /// Leaving the talk without taking our units off their land is a
    /// declaration of war, so the Foreign Advisor asks first.
    pub(in crate::client) fn ask_to_refuse_border_demand(&mut self, other: usize) {
        self.ask_for_war(other, Command::AnswerBorderDemand(other, false));
    }

    /// Founding or pillaging on another nation's land at peace: asks first.
    /// False when the order breaks no peace.
    pub(in crate::client) fn ask_to_trespass(&mut self, order: Trespass) -> bool {
        let (Trespass::Found(unit) | Trespass::Pillage(unit, _)) = order;
        let Some(them) = self.sim.peace_broken_on_land(unit) else {
            return false;
        };
        self.ask_war_question(them, Yes::Trespass(order));
        true
    }

    pub(in crate::client) fn ask_for_war(&mut self, other: usize, command: Command) {
        self.ask_war_question(other, Yes::Apply(command));
    }

    fn ask_war_question(&mut self, other: usize, yes: Yes) {
        let question = Confirmation {
            tag: "DECLARE_WAR",
            ours: "$RULER_TITLE1, this will cause war with the $CIVADJ0 people. Are you sure?",
            ours_items: &["Declare war.", "No, reconsider."],
            fallback: Advisor::Foreign,
            values: vec![("$CIVADJ0", self.sim.civilization_adjective(other))],
            on_yes: Some(yes),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        // `#active 1`: Civ III starts on "No".
        self.ask(question, 1);
    }

    /// A move onto a unit or city of a civilization we are at peace with:
    /// the Military Advisor asks first (owner decision, AGENTS.md "Attacking
    /// in peace"). Gives the command back when the move breaks no peace.
    pub(in crate::client) fn ask_to_attack(
        &mut self,
        command: Command,
        unit: UnitId,
    ) -> Option<Command> {
        let target = match &command {
            Command::MoveByDirection(id, direction) => self.sim.step_target(*id, *direction),
            Command::GoTo(_, x, y) | Command::GoToGroup(_, x, y) => Some((*x, *y)),
            _ => None,
        };
        let Some(them) = target.and_then(|(x, y)| self.sim.peace_broken_by_move(unit, x, y)) else {
            return Some(command);
        };
        let question = Confirmation {
            tag: "CONFIRMWAR",
            ours: "Attacking them means war with the $CIVADJ0. Shall we?",
            ours_items: &["Attack them.", "No, respect our neighbors."],
            fallback: Advisor::Military,
            values: vec![("$CIVADJ0", self.sim.civilization_adjective(them))],
            on_yes: Some(Yes::Attack {
                them,
                unit,
                command,
            }),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        // `#active 1`: Civ III starts on "No".
        self.ask(question, 1);
        None
    }

    /// A submarine's move onto a stack of enemy ships: asks which to attack,
    /// starting on the one that would defend. Gives the command back when
    /// there is nothing to pick.
    pub(in crate::client) fn ask_stealth_target(
        &mut self,
        command: Command,
        unit: UnitId,
    ) -> Option<Command> {
        let target = match &command {
            Command::MoveByDirection(id, direction) => self.sim.step_target(*id, *direction),
            Command::GoTo(_, x, y) => Some((*x, *y)),
            _ => None,
        };
        let ships = target.map_or(vec![], |(x, y)| self.sim.stealth_targets(unit, x, y));
        if ships.is_empty() {
            return Some(command);
        }
        let question = Confirmation {
            tag: "SELECT_ASSASSIN",
            ours: "Select a target for attack:",
            ours_items: &[],
            fallback: Advisor::Military,
            values: vec![],
            on_yes: Some(Yes::Target { unit, ships }),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 0);
        None
    }

    /// Shift-U quotes all eligible units before any gold changes hands.
    pub(in crate::client) fn ask_to_upgrade_all(&mut self, unit: UnitId) {
        let Some((kind, count, total, affordable)) = self.sim.upgrade_all_view(unit) else {
            return;
        };
        let mut question = Confirmation {
            tag: "UPGRADE_ALL",
            ours: "Upgrade all eligible $UNIT0 units ($NUM0 total) for $NUM1 gold?",
            ours_items: &["Yes.", "No."],
            fallback: Advisor::Military,
            values: vec![
                ("$UNIT0", kind.name().to_owned()),
                ("$NUM0", count.to_string()),
                ("$NUM1", total.to_string()),
            ],
            on_yes: None,
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        if count == 0 {
            question.tag = "NO_UNITS_TO_UPGRADE_ALL";
            question.ours = "No $UNIT0 units can be upgraded.";
            question.ours_items = &[];
        } else if !affordable {
            question.tag = "NO_GOLD_TO_UPGRADE_ALL";
            question.ours = "We need $NUM0 gold to complete all the upgrades.";
            question.ours_items = &[];
            question.values = vec![("$NUM0", total.to_string())];
        } else {
            question.on_yes = Some(Yes::Apply(Command::UpgradeAll {
                unit_id: unit,
                kind,
                count,
                total,
            }));
        }
        self.ask(question, 0);
    }

    /// The Upgrade order: the Military Advisor asks before spending the gold.
    pub(in crate::client) fn ask_to_upgrade(&mut self, unit: UnitId, target: UnitKind, price: i32) {
        let Some(kind) = self.sim.unit_kind_view(unit) else {
            return;
        };
        let question = Confirmation {
            tag: "UPGRADE",
            ours: "Upgrade $UNIT0 to $UNIT1 for $NUM0 gold?",
            ours_items: &["Yes.", "No."],
            fallback: Advisor::Military,
            values: vec![
                ("$UNIT0", kind.name().to_owned()),
                ("$UNIT1", target.name().to_owned()),
                ("$NUM0", price.to_string()),
            ],
            on_yes: Some(Yes::Apply(Command::UpgradeUnit {
                unit_id: unit,
                target,
                price,
            })),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 0);
    }

    /// The Disband order, in the field or recycled in a city: the Military
    /// Advisor asks for a fighting unit, the Domestic Advisor for workers,
    /// settlers and other noncombatants ("these are OUR people").
    pub(in crate::client) fn ask_to_disband(&mut self, unit: UnitId, city: Option<CityId>) {
        let Some(kind) = self.sim.unit_kind_view(unit) else {
            return;
        };
        let (tag, fallback) = if kind.is_military() {
            ("DISBAND", Advisor::Military)
        } else {
            ("DISBAND_NONCOM", Advisor::Domestic)
        };
        let question = Confirmation {
            tag,
            ours: "Disband $UNIT0? Are you sure?",
            ours_items: &["Yes, disband it.", "No, keep it."],
            fallback,
            values: vec![("$UNIT0", kind.name().to_owned())],
            on_yes: Some(Yes::Disband(Command::Disband {
                unit_id: unit,
                city_id: city,
            })),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 0);
    }

    /// The Sell button: the Domestic Advisor asks before the building goes.
    pub(in crate::client) fn ask_to_sell(&mut self, city: CityId, building: Building) {
        let Some((price, shields)) = self.sim.city_manager_view(city).and_then(|view| {
            view.buildings
                .iter()
                .find(|row| row.building == building)
                .and_then(|row| row.sale_price.map(|price| (price, row.sale_shields)))
        }) else {
            return;
        };
        let question = Confirmation {
            tag: "IMPROVEMENT_SCRAP",
            ours: if shields > 0 {
                "Are you sure you want to sell this improvement for $NUM0 gold and $NUM1 $<#1:shield:shields>?"
            } else {
                "Are you sure you want to sell this improvement for $NUM0 gold?"
            },
            ours_items: &["Sell it.", "Keep it."],
            fallback: Advisor::Domestic,
            values: vec![("$NUM0", price.to_string()), ("$NUM1", shields.to_string())],
            on_yes: Some(Yes::Apply(Command::SellBuilding(city, building))),
            behind: Overlay::None,
            cut: if shields > 0 {
                &[]
            } else {
                &[" and $NUM1 $<#1:shield:shields>"]
            },
            yes_at: 0,
        };
        self.ask(question, 0);
    }

    /// A new build for `city`: the Domestic Advisor warns first when the
    /// switch would waste shields; otherwise it is made at once.
    pub(in crate::client) fn ask_to_switch(&mut self, city: CityId, target: Production) {
        let waste = self.sim.production_switch_waste(city, target);
        if waste <= 0 {
            self.sim.apply(Command::Produce(city, target));
            return;
        }
        let question = Confirmation {
            tag: "CONFIRMSWITCH",
            ours: "Switching to $IMPROVEMENT_WONDER_OR_UNIT0 will waste $NUM0 $<#0:shield:shields>.",
            ours_items: &["Switch anyway.", "No, reconsider."],
            fallback: Advisor::Domestic,
            values: vec![
                ("$IMPROVEMENT_WONDER_OR_UNIT0", target.name().to_owned()),
                ("$NUM0", waste.to_string()),
            ],
            on_yes: Some(Yes::Apply(Command::Produce(city, target))),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 0);
    }

    /// Abandon City, from the city's right-click menu: the Domestic Advisor
    /// asks, starting on "No" (`#active 1`).
    pub(in crate::client) fn ask_to_abandon(&mut self, city: CityId) {
        if !self.sim.can_abandon_city(city) {
            return;
        }
        let Some(name) = self
            .sim
            .city_manager_view(city)
            .map(|view| view.name.clone())
        else {
            return;
        };
        let question = Confirmation {
            tag: "CONFIRM_ABANDON_CITY",
            ours: "Are you sure you want to abandon $CITY0?",
            ours_items: &["Abandon it.", "No."],
            fallback: Advisor::Domestic,
            values: vec![("$CITY0", name)],
            on_yes: Some(Yes::Apply(Command::AbandonCity(city))),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 1);
    }

    /// A worker part-way through a job, moved or given another job: the
    /// Domestic Advisor asks whether it should stop. Gives the command back
    /// when there is nothing to ask.
    pub(in crate::client) fn ask_to_stop_work(
        &mut self,
        command: Command,
        unit: UnitId,
    ) -> Option<Command> {
        let Some((job, turns)) = self.sim.unit_work_view(unit) else {
            return Some(command);
        };
        let on_yes = match &command {
            Command::Work(_, kind) if *kind == job => return Some(command),
            Command::Work(..) => Yes::Sequence(vec![Command::StopWork(unit), command]),
            Command::MoveByDirection(..)
            | Command::InvalidMoveOffset(_)
            | Command::GoTo(..)
            | Command::GoToGroup(..) => Yes::Move { unit, command },
            _ => return Some(command),
        };
        let question = Confirmation {
            tag: "CONFIRMCANCELTERRAFORM",
            ours: "This worker has been ordered to $ORDERS0 and will be done in $NUM0 turns. Stop?",
            ours_items: &["Stop.", "Carry on."],
            fallback: Advisor::Domestic,
            values: vec![("$ORDERS0", job_words(job)), ("$NUM0", turns.to_string())],
            on_yes: Some(on_yes),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 0);
        None
    }

    /// A Worker order: asks first when it stops a job part-way through, or
    /// would replace a mine with irrigation or the other way round.
    pub(in crate::client) fn order_work(&mut self, unit: UnitId, kind: WorkKind) {
        let Some(command) = self.ask_to_stop_work(Command::Work(unit, kind), unit) else {
            return;
        };
        let lost = self.sim.work_replaces(unit, kind);
        let Some(lost) = lost else {
            self.sim.apply(command);
            return;
        };
        let question = Confirmation {
            tag: "MIMIMI",
            ours: "The $MINE_OR_IRRIGATION0 here will be replaced. Continue?",
            ours_items: &["Cancel.", "Continue."],
            fallback: Advisor::Domestic,
            values: vec![("$MINE_OR_IRRIGATION0", lost.to_owned())],
            on_yes: Some(Yes::Apply(command)),
            behind: Overlay::None,
            cut: &[],
            // Civ III lists "Cancel action." first.
            yes_at: 1,
        };
        self.ask(question, 0);
    }

    /// A citizen moved by hand in a city whose governor manages them: the
    /// Domestic Advisor asks first, starting on "No" (`#active 1`); "yes"
    /// stops the governor and makes the change.
    pub(in crate::client) fn citizens_by_hand(&mut self, city: CityId, change: Vec<Command>) {
        let governor = self.sim.city_manager_view(city).map(|view| view.governor);
        let Some(CityGovernor {
            active: true,
            settings,
        }) = governor
        else {
            for command in change {
                if !self.sim.apply(command) {
                    break;
                }
            }
            return;
        };
        let mut commands = vec![Command::SetCityGovernor {
            city_id: city,
            state: CityGovernor {
                active: false,
                settings,
            },
        }];
        commands.extend(change);
        let question = Confirmation {
            tag: "CANCELGOVCITIZENS",
            ours: "Stop the governor from managing this city's citizens?",
            ours_items: &["Yes.", "No."],
            fallback: Advisor::Domestic,
            values: vec![],
            on_yes: Some(Yes::Sequence(commands)),
            behind: Overlay::None,
            cut: &[],
            yes_at: 0,
        };
        self.ask(question, 1);
    }

    /// The answer picked: runs the action on the first, then goes back.
    pub(in crate::client) fn answer_confirm(&mut self) {
        let Some(question) = self.presentation.ceremonies.confirm.take() else {
            self.screens.overlay.close(Overlay::Confirm);
            return;
        };
        self.screens.overlay = question.behind;
        if let Some(Yes::Target { unit, ships }) = question.on_yes {
            if let Some((ship, _)) = ships.get(self.presentation.ceremonies.confirm_choice) {
                self.move_selected_now(Command::StealthAttack(unit, *ship), unit);
            }
            return;
        }
        if self.presentation.ceremonies.confirm_choice != question.yes_at {
            return;
        }
        match question.on_yes {
            Some(Yes::Apply(command)) => {
                self.sim.apply(command);
            }
            Some(Yes::Sequence(commands)) => {
                for command in commands {
                    if !self.sim.apply(command) {
                        break;
                    }
                }
            }
            Some(Yes::Move { unit, command }) => {
                // The job is given up first: a unit at work does not move.
                if self.sim.apply(Command::StopWork(unit)) {
                    self.move_selected_at_peace(command, unit);
                }
            }
            Some(Yes::Disband(command)) => {
                if self.sim.apply(command) {
                    self.select_next_unit();
                }
            }
            Some(Yes::Attack {
                them,
                unit,
                command,
            }) if self.sim.apply(Command::CancelPact(them)) => {
                self.move_selected_at_peace(command, unit);
            }
            Some(Yes::Attack { .. } | Yes::Target { .. }) | None => {}
            Some(Yes::Trespass(Trespass::Found(unit))) => {
                self.found_city(unit);
            }
            Some(Yes::Trespass(Trespass::Pillage(unit, kind))) => self.order_work(unit, kind),
        }
    }

    pub(in crate::client) fn confirm_keys(&mut self, enter: bool, escape: bool, step: i32) {
        let (choices, yes_at) =
            self.presentation
                .ceremonies
                .confirm
                .as_ref()
                .map_or((0, 0), |question| {
                    let ships = question.ships().len();
                    (question.ours_items.len().max(ships), question.yes_at)
                });
        let picking = (self.presentation.ceremonies.confirm.as_ref())
            .is_some_and(|question| !question.ships().is_empty());
        if escape && picking {
            // No pick: the ship that would defend fights, the first listed.
            self.presentation.ceremonies.confirm_choice = 0;
            self.answer_confirm();
        } else if escape {
            // Escape is "No" (or OK): the last answer, or the first where
            // the second goes ahead.
            self.presentation.ceremonies.confirm_choice = if yes_at == 0 {
                choices.saturating_sub(1)
            } else {
                0
            };
            self.answer_confirm();
        } else if enter {
            self.answer_confirm();
        } else if step != 0 && choices > 0 {
            let picked = self.presentation.ceremonies.confirm_choice as i32 + step;
            self.presentation.ceremonies.confirm_choice =
                picked.clamp(0, choices as i32 - 1) as usize;
        }
    }

    pub(in crate::client) fn draw_confirm(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(question) = &self.presentation.ceremonies.confirm else {
            return vec![];
        };
        let popup = assets
            .standings()
            .popup(question.tag)
            .filter(|popup| !popup.words.is_empty());
        let (advisor, mood) = speaker_of(popup, question.fallback);
        let words = question.cut.iter().fold(
            popup.map_or(question.ours, |popup| &popup.words).to_owned(),
            |words, cut| words.replace(cut, ""),
        );
        let ruler = self.ruler_title();
        let mut values: Vec<(&str, &str)> = question
            .values
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        values.push(("$RULER_TITLE0", ruler.as_ref()));
        values.push(("$RULER_TITLE1", ruler.as_ref()));
        let line = crate::sim::ScriptLine {
            tag: question.tag.to_owned(),
            values: question
                .values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        };
        let words = super::notices::plurals(&words, &line);
        let rows = rows(&words, &values, "");
        let labels: Vec<String> = question
            .ours_items
            .iter()
            .enumerate()
            .map(|(index, ours)| {
                let label = popup
                    .and_then(|popup| {
                        let items = if popup.items.is_empty() {
                            &popup.later
                        } else {
                            &popup.items
                        };
                        items.get(index)
                    })
                    .map_or(*ours, String::as_str);
                plain(label, &values)
            })
            .chain(question.ships().iter().map(|(_, name)| name.clone()))
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        AdvisorPopup {
            advisor,
            mood,
            era: self.human_era().index(),
            rows: &rows,
            pulldown: None,
            labels: &labels,
            picked: self.presentation.ceremonies.confirm_choice,
        }
        .draw(
            assets,
            UiAction::ConfirmChoice,
            UiAction::AnswerConfirm,
            UiAction::BlockMapClick,
            |_| UiAction::BlockMapClick,
        )
    }
}

/// `$ORDERS0`: what a worker was told to do, "build a road".
fn job_words(job: WorkKind) -> String {
    match job {
        WorkKind::Road => "build a road".to_owned(),
        WorkKind::Railroad => "build a railroad".to_owned(),
        WorkKind::Irrigation => "irrigate".to_owned(),
        WorkKind::Mine => "build a mine".to_owned(),
        WorkKind::Pillage(_) => "pillage".to_owned(),
        WorkKind::Colony => "build a colony".to_owned(),
        other => format!("build {}", other.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_drops_civ_iii_emphasis() {
        assert_eq!(plain("I said [DO IT!]", &[]), "I said DO IT!");
        assert_eq!(
            plain("Zoom to $CITY1.", &[("$CITY1", "Rome")]),
            "Zoom to Rome."
        );
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;
    use crate::sim::{Government, Simulation};

    fn game() -> (Game, CityId) {
        let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
        let (city, _) = game.sim.review_fixture().fixture();
        game.sim
            .review_fixture()
            .ruler("rome", Government::MONARCHY);
        game.sim.review_fixture().settled();
        // The fixture knows every advance, so its Warrior is obsolete.
        let worker = crate::sim::Production::Unit(crate::sim::UnitKind::Worker);
        assert!(game.sim.apply(Command::Produce(city, worker)));
        (game, city)
    }

    fn treasury(game: &Game, city: CityId) -> i32 {
        game.sim.city_manager_view(city).unwrap().treasury
    }

    #[test]
    fn upgrade_all_requires_one_confirmation_and_keeps_the_selected_unit() {
        let (mut game, city) = game();
        let unit = game.sim.review_fixture().upgradeable_warrior();
        game.set_unit_selection(vec![unit], Some(unit));
        let (kind, count, total, affordable) = game.sim.upgrade_all_view(unit).unwrap();
        assert!(affordable && count >= 2 && total > 0);
        let gold = treasury(&game, city);
        game.ask_to_upgrade_all(unit);
        assert_eq!(tag(&game), Some("UPGRADE_ALL"));
        game.confirm_keys(false, true, 0);
        assert_eq!(treasury(&game, city), gold);
        game.ask_to_upgrade_all(unit);
        game.confirm_keys(true, false, 0);
        assert_eq!(treasury(&game, city), gold - total as i32);
        assert_eq!(game.play.selection.active_unit(), Some(unit));
        assert_ne!(game.sim.unit_kind_view(unit), Some(kind));
    }

    #[test]
    fn upgrade_all_distinguishes_no_units_from_no_gold() {
        let (mut game, _) = game();
        let worker = game.sim.review_fixture().worker(20, 24);
        game.ask_to_upgrade_all(worker);
        assert_eq!(tag(&game), Some("NO_UNITS_TO_UPGRADE_ALL"));
        game.confirm_keys(true, false, 0);
        let warrior = game.sim.review_fixture().upgradeable_warrior();
        game.sim.review_fixture().low_treasury();
        game.ask_to_upgrade_all(warrior);
        assert_eq!(tag(&game), Some("NO_GOLD_TO_UPGRADE_ALL"));
        game.confirm_keys(true, false, 0);
        assert_eq!(game.sim.unit_kind_view(warrior), Some(UnitKind::Warrior));
    }

    #[test]
    fn hurrying_asks_first_and_only_never_mind_keeps_the_gold() {
        let (mut game, city) = game();
        game.sim.review_fixture().calm_for_hurry(city);
        let before = treasury(&game, city);
        assert!(
            game.sim
                .city_manager_view(city)
                .unwrap()
                .rush_cost
                .is_some()
        );

        game.perform_action(UiAction::RushProduction(city));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        game.confirm_keys(false, true, 0);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(treasury(&game, city), before);

        game.perform_action(UiAction::RushProduction(city));
        game.confirm_keys(true, false, 0);
        assert!(treasury(&game, city) < before);
        let hurried = game.sim.city_manager_view(city).unwrap();
        assert_eq!(hurried.rush_cost, None, "nothing is left to pay");
    }

    #[test]
    fn a_refused_hurry_only_says_why() {
        let (mut game, city) = game();
        game.sim.review_fixture().anarchy_over();
        game.perform_action(UiAction::RushProduction(city));
        let question = game.presentation.ceremonies.confirm.as_ref().unwrap();
        // Anarchy leaves this city in disorder, which takes precedence.
        assert_eq!(question.tag, "HURRY_CIVIL_DISORDER");
        assert!(question.on_yes.is_none());
        game.confirm_keys(true, false, 0);
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn ending_a_pact_asks_and_starts_on_no() {
        let (mut game, _) = game();
        let at_war = |game: &Game, rival| {
            game.sim
                .diplomacy_meeting_view(rival, None)
                .is_some_and(|view| view.pact == crate::sim::Pact::War)
        };
        let rival = (1..8)
            .find(|&other| {
                game.sim
                    .diplomacy_meeting_view(other, None)
                    .is_some_and(|view| view.can_cancel_pact)
            })
            .expect("a rival we could end a pact with");
        assert_eq!(game.talks_cue(), None);
        game.perform_action(UiAction::OpenDiplomacyWith(rival));
        let peaceful = game.talks_cue();
        assert!(peaceful.is_some_and(|cue| !cue.at_war));

        game.perform_action(UiAction::CancelPact(rival));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        assert_eq!(game.talks_cue(), peaceful, "still in talks");
        assert_eq!(game.presentation.ceremonies.confirm_choice, 1);
        game.confirm_keys(true, false, 0);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy);
        assert!(!at_war(&game, rival));

        game.perform_action(UiAction::CancelPact(rival));
        game.perform_action(UiAction::ConfirmChoice(0));
        game.perform_action(UiAction::AnswerConfirm);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy);
        assert!(at_war(&game, rival));
        assert!(game.talks_cue().is_some_and(|cue| cue.at_war));
    }

    #[test]
    fn moving_onto_a_neighbour_at_peace_asks_before_war() {
        let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
        let (unit, target) = game.sim.review_fixture().peaceful_neighbour();
        let direction = (0..8)
            .find(|&direction| game.sim.step_target(unit, direction) == Some(target))
            .unwrap();
        let at_war = |game: &Game| {
            game.sim
                .diplomacy_meeting_view(1, None)
                .is_some_and(|view| view.pact == crate::sim::Pact::War)
        };
        game.set_unit_selection(vec![unit], Some(unit));

        assert!(!game.move_selected(Command::MoveByDirection(unit, direction), unit));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        assert_eq!(game.presentation.ceremonies.confirm_choice, 1);
        game.confirm_keys(true, false, 0);
        assert!(!at_war(&game));

        game.move_selected(Command::MoveByDirection(unit, direction), unit);
        game.perform_action(UiAction::ConfirmChoice(0));
        game.perform_action(UiAction::AnswerConfirm);
        assert!(at_war(&game));
        // The move went ahead as an attack.
        assert_eq!(
            game.sim.unit_moves_left_view(unit).map(|left| left > 0),
            Some(false)
        );
    }

    #[test]
    fn a_submarine_picks_its_target_from_a_list() {
        for (escape, step, untouched) in [(true, 1, "Transport"), (false, 1, "Destroyer")] {
            let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
            let (unit, target) = game.sim.review_fixture().submarine_beside_ships();
            let direction = (0..8)
                .find(|&direction| game.sim.step_target(unit, direction) == Some(target))
                .unwrap();
            game.set_unit_selection(vec![unit], Some(unit));

            assert!(!game.move_selected(Command::MoveByDirection(unit, direction), unit));
            let question = game.presentation.ceremonies.confirm.as_ref().unwrap();
            assert_eq!(question.tag, "SELECT_ASSASSIN");
            let ships = question.ships().to_vec();
            assert!(ships[0].1.starts_with("Destroyer ("));
            assert!(ships[1].1.starts_with("Transport ("));

            // The second ship when picked; Escape meets the first.
            game.confirm_keys(false, false, step);
            game.confirm_keys(!escape, escape, 0);
            assert_eq!(game.screens.overlay, Overlay::None);
            let (other, name) = &ships[usize::from(escape)];
            assert!(name.starts_with(untouched));
            assert!(game.sim.unit_kind_view(*other).is_some());
            // The attack is spent, whoever won.
            let (x, y) = target;
            assert!(game.sim.stealth_targets(unit, x, y).is_empty());
        }
    }

    #[test]
    fn disbanding_asks_first_and_no_keeps_the_unit() {
        let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
        let (unit, _) = game.sim.review_fixture().peaceful_neighbour();
        game.set_unit_selection(vec![unit], Some(unit));

        game.perform_action(UiAction::Disband(None));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        let tag = game.presentation.ceremonies.confirm.as_ref().map(|q| q.tag);
        assert_eq!(tag, Some("DISBAND"));
        game.confirm_keys(false, true, 0);
        assert!(game.sim.unit_kind_view(unit).is_some());

        game.perform_action(UiAction::Disband(None));
        game.confirm_keys(true, false, 0);
        assert!(game.sim.unit_kind_view(unit).is_none());
    }

    #[test]
    fn selling_asks_first_and_only_pays_on_confirmation() {
        let (mut game, city) = game();
        game.play.selection.city = Some(city);
        let view = game.sim.city_manager_view(city).unwrap();
        let (building, price) = view
            .buildings
            .iter()
            .find_map(|row| row.sale_price.map(|price| (row.building, price)))
            .unwrap();
        let before = view.treasury;

        game.perform_action(UiAction::AskSellBuilding(building));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        game.confirm_keys(false, true, 0);
        assert_eq!(treasury(&game, city), before);

        game.perform_action(UiAction::AskSellBuilding(building));
        game.confirm_keys(true, false, 0);
        assert_eq!(treasury(&game, city), before + price);
    }

    #[test]
    fn switching_to_a_cheaper_item_asks_and_reconsidering_keeps_the_shields() {
        let (mut game, city) = game();
        game.play.selection.city = Some(city);
        let shields = |game: &Game| game.sim.city_manager_view(city).unwrap().shields;
        let granary = Production::Building(crate::client::Building::GRANARY);
        game.perform_action(UiAction::Produce(granary));
        game.sim.review_fixture().shields(city, 20);
        let worker = Production::Unit(UnitKind::Worker);
        assert_eq!(game.sim.production_switch_waste(city, worker), 10);
        game.perform_action(UiAction::Produce(worker));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        assert_eq!(tag(&game), Some("CONFIRMSWITCH"));
        game.confirm_keys(false, true, 0);
        assert_eq!(shields(&game), 20);

        game.perform_action(UiAction::Produce(worker));
        game.confirm_keys(true, false, 0);
        assert_eq!(shields(&game), 10);
        game.perform_action(UiAction::Produce(granary));
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(shields(&game), 10);
    }

    #[test]
    fn the_map_menu_switches_production_and_still_warns_about_waste() {
        let (mut game, city) = game();
        game.sim.review_fixture().shields(city, 20);
        let building = |game: &Game| {
            let view = game.sim.city_manager_view(city).unwrap();
            view.production_name.clone()
        };
        let settler = Production::Unit(UnitKind::Settler);
        game.perform_action(UiAction::ChangeProduction(city, settler));
        assert_eq!(game.screens.overlay, Overlay::None);
        assert_eq!(building(&game), settler.name());

        let worker = Production::Unit(UnitKind::Worker);
        game.perform_action(UiAction::ChangeProduction(city, worker));
        assert_eq!(tag(&game), Some("CONFIRMSWITCH"));
        assert_eq!(building(&game), settler.name());
        game.confirm_keys(true, false, 0);
        assert_eq!(building(&game), worker.name());
    }

    #[test]
    fn abandoning_asks_starting_on_no() {
        let (mut game, capital) = game();
        // Our last city is never offered.
        game.perform_action(UiAction::AbandonCity(capital));
        assert_eq!(game.screens.overlay, Overlay::None);

        let city = game.sim.review_fixture().second_city();
        game.perform_action(UiAction::AbandonCity(city));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        assert_eq!(game.presentation.ceremonies.confirm_choice, 1);
        game.confirm_keys(true, false, 0);
        assert!(game.sim.city_manager_view(city).is_some());

        game.perform_action(UiAction::AbandonCity(city));
        game.confirm_keys(false, false, -1);
        game.confirm_keys(true, false, 0);
        assert!(game.sim.city_manager_view(city).is_none());
    }

    fn tag(game: &Game) -> Option<&'static str> {
        game.presentation.ceremonies.confirm.as_ref().map(|q| q.tag)
    }

    #[test]
    fn a_busy_worker_asks_before_another_job_and_a_mine_asks_before_irrigation_goes() {
        let (mut game, _) = game();
        let worker = game.sim.review_fixture().busy_worker(30, 30);
        game.set_unit_selection(vec![worker], Some(worker));
        assert_eq!(game.sim.unit_work_view(worker), Some((WorkKind::Road, 3)));

        game.order_work(worker, WorkKind::Mine);
        assert_eq!(tag(&game), Some("CONFIRMCANCELTERRAFORM"));
        game.confirm_keys(false, true, 0);
        assert_eq!(
            game.sim.unit_work_view(worker).map(|work| work.0),
            Some(WorkKind::Road)
        );

        // The same job again asks nothing.
        game.order_work(worker, WorkKind::Road);
        assert_eq!(game.screens.overlay, Overlay::None);

        // Stop the road; the mine then replaces the irrigation, so it asks.
        game.order_work(worker, WorkKind::Mine);
        game.confirm_keys(true, false, 0);
        assert_eq!(
            game.sim.unit_work_view(worker).map(|work| work.0),
            Some(WorkKind::Mine)
        );

        let idle = game.sim.review_fixture().busy_worker(36, 30);
        assert!(game.sim.apply(Command::StopWork(idle)));
        game.order_work(idle, WorkKind::Mine);
        assert_eq!(tag(&game), Some("MIMIMI"));
        // Escape is "Cancel action.", Civ III's first answer.
        game.confirm_keys(false, true, 0);
        assert!(game.sim.unit_work_view(idle).is_none());
        game.order_work(idle, WorkKind::Mine);
        game.confirm_keys(false, false, 1);
        game.confirm_keys(true, false, 0);
        assert_eq!(
            game.sim.unit_work_view(idle).map(|work| work.0),
            Some(WorkKind::Mine)
        );
    }

    #[test]
    fn a_busy_worker_moved_asks_and_yes_gives_up_the_job_and_moves() {
        let (mut game, _) = game();
        let worker = game.sim.review_fixture().busy_worker(30, 30);
        game.set_unit_selection(vec![worker], Some(worker));
        let (x, y) = game.sim.step_target(worker, 0).unwrap();
        // The tile ahead is land too.
        game.sim.review_fixture().busy_worker(x, y);

        assert!(!game.move_selected(Command::MoveByDirection(worker, 0), worker));
        assert_eq!(tag(&game), Some("CONFIRMCANCELTERRAFORM"));
        game.confirm_keys(true, false, 0);
        assert_eq!(game.sim.unit_position_view(worker), Some((x, y)));
        assert!(game.sim.unit_work_view(worker).is_none());
    }

    #[test]
    fn a_citizen_moved_under_the_governor_asks_starting_on_no() {
        let (mut game, city) = game();
        game.sim.review_fixture().governed(city);
        game.play.selection.city = Some(city);
        let view = game.sim.city_manager_view(city).unwrap();
        let tile = view
            .map_tiles
            .iter()
            .find(|tile| tile.worked && tile.can_assign)
            .unwrap();
        let (x, y) = (tile.x, tile.y);

        game.perform_action(UiAction::WorkCityTile(city, x, y));
        assert_eq!(tag(&game), Some("CANCELGOVCITIZENS"));
        assert_eq!(game.presentation.ceremonies.confirm_choice, 1);
        game.confirm_keys(true, false, 0);
        assert!(game.sim.city_manager_view(city).unwrap().governor.active);

        game.perform_action(UiAction::WorkCityTile(city, x, y));
        game.confirm_keys(false, false, -1);
        game.confirm_keys(true, false, 0);
        let after = game.sim.city_manager_view(city).unwrap();
        assert!(!after.governor.active);
        assert!(
            !after
                .map_tiles
                .iter()
                .any(|tile| (tile.x, tile.y) == (x, y) && tile.worked)
        );
    }
}
