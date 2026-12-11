//! Civ III's questions before an action that costs gold, lives or peace,
//! and its lines when the action cannot be taken: hurrying production
//! (`HURRY_GOLD`, `HURRY_PEOPLE` and the `HURRY_*` refusals), declaring war
//! (`DECLARE_WAR`), attacking a civilization we are at peace with
//! (`CONFIRMWAR`), upgrading a unit (`UPGRADE`) and disbanding one
//! (`DISBAND`, `DISBAND_NONCOM`). The action runs only on the first answer.

use super::advisor_popup::{Advisor, AdvisorPopup, rows, speaker_of};
use super::{Assets, Game, Overlay, Rect, UiAction};
use crate::sim::{CityId, Command, HurryRefusal, UnitId, UnitKind};

/// What the first answer does.
enum Yes {
    Apply(Command),
    /// Disbands the selected unit, then moves on to the next one.
    Disband(Command),
    /// Declares war on `them`, then makes the move that broke the peace.
    Attack {
        them: usize,
        unit: UnitId,
        command: Command,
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
            }
        } else {
            return;
        };
        self.ask(question, 0);
    }

    /// "We are ending our pact": cancelling one is a declaration of war, so
    /// the Foreign Advisor asks first.
    pub(in crate::client) fn ask_to_declare_war(&mut self, other: usize) {
        let question = Confirmation {
            tag: "DECLARE_WAR",
            ours: "$RULER_TITLE1, this will cause war with the $CIVADJ0 people. Are you sure?",
            ours_items: &["Declare war.", "No, reconsider."],
            fallback: Advisor::Foreign,
            values: vec![("$CIVADJ0", self.sim.civilization_adjective(other))],
            on_yes: Some(Yes::Apply(Command::CancelPact(other))),
            behind: Overlay::None,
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
        };
        // `#active 1`: Civ III starts on "No".
        self.ask(question, 1);
        None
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
        };
        self.ask(question, 0);
    }

    /// The answer picked: runs the action on the first, then goes back.
    pub(in crate::client) fn answer_confirm(&mut self) {
        let Some(question) = self.presentation.ceremonies.confirm.take() else {
            self.screens.overlay.close(Overlay::Confirm);
            return;
        };
        self.screens.overlay = question.behind;
        if self.presentation.ceremonies.confirm_choice != 0 {
            return;
        }
        match question.on_yes {
            Some(Yes::Apply(command)) => {
                self.sim.apply(command);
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
                self.move_selected(command, unit);
            }
            Some(Yes::Attack { .. }) => {}
            None => {}
        }
    }

    pub(in crate::client) fn confirm_keys(&mut self, enter: bool, escape: bool, step: i32) {
        let choices = self
            .presentation
            .ceremonies
            .confirm
            .as_ref()
            .map_or(0, |question| question.ours_items.len());
        if escape {
            // Escape is the last answer: "never mind", or OK.
            self.presentation.ceremonies.confirm_choice = choices.saturating_sub(1);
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
        let words = popup.map_or(question.ours, |popup| &popup.words);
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
        let words = super::notices::plurals(words, &line);
        let rows = rows(&words, &values, "");
        let labels: Vec<String> = question
            .ours_items
            .iter()
            .enumerate()
            .map(|(index, ours)| {
                let label = popup
                    .and_then(|popup| popup.items.get(index))
                    .map_or(*ours, String::as_str);
                plain(label, &values)
            })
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
    fn hurrying_asks_first_and_only_never_mind_keeps_the_gold() {
        let (mut game, city) = game();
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
        assert!(game.sim.city_manager_view(city).unwrap().bought_production);
    }

    #[test]
    fn a_refused_hurry_only_says_why() {
        let (mut game, city) = game();
        game.sim.review_fixture().anarchy_over();
        game.perform_action(UiAction::RushProduction(city));
        let question = game.presentation.ceremonies.confirm.as_ref().unwrap();
        assert_eq!(question.tag, "GOVERNMENT_CANNOT_HURRY");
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
        game.screens.overlay = Overlay::Diplomacy;

        game.perform_action(UiAction::CancelPact(rival));
        assert_eq!(game.screens.overlay, Overlay::Confirm);
        assert_eq!(game.presentation.ceremonies.confirm_choice, 1);
        game.confirm_keys(true, false, 0);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy);
        assert!(!at_war(&game, rival));

        game.perform_action(UiAction::CancelPact(rival));
        game.perform_action(UiAction::ConfirmChoice(0));
        game.perform_action(UiAction::AnswerConfirm);
        assert_eq!(game.screens.overlay, Overlay::Diplomacy);
        assert!(at_war(&game, rival));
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
}
