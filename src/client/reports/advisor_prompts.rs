//! The advisors' questions after a discovery or a finished building, as Civ III
//! asks them: the Science Advisor's "Shall we look into the secrets of…?"
//! (`TECH_FIRST`, `TECH_ADVANCED`) and the Domestic Advisor's "…has produced…
//! Shall we begin work on…?" (`IMPROVEMENT_COMPLETE`), each with a pull-down of
//! what can come next. The Foreign Advisor's "The … have requested an
//! audience. Will you see them?" (`CONFIRMDIPLOMACY`) comes first when an AI
//! leader brings a proposal.

use super::advisor_popup::{Advisor, AdvisorPopup, PULLDOWN_ROWS, Pulldown, rows, speaker_of};
use super::{Assets, Game, HUMAN, Overlay, Rect, UiAction};
use crate::rules::Tech;
use crate::sim::{CityId, Command, Production};

/// A question waiting to be asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) enum Prompt {
    /// Our researchers want a new subject: after learning `learned`, or at the
    /// start of the game when it is `None`.
    Research { learned: Option<Tech> },
    /// `city` finished `built` and needs its next build.
    Production { city: CityId, built: &'static str },
    /// `leader` waits with a proposal: see them, or turn them away.
    Audience { leader: usize },
}

/// One entry of the pull-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum PromptOption {
    Research(Tech),
    Build(Production),
}

/// The open question's answers so far.
#[derive(Default)]
pub(in crate::client) struct PromptState {
    /// The round button picked.
    pub(in crate::client) choice: usize,
    /// The pull-down's entries and their labels, fixed when the question opened.
    pub(in crate::client) options: Vec<(PromptOption, String)>,
    /// The pull-down entry picked.
    pub(in crate::client) option: usize,
    pub(in crate::client) open: bool,
    /// The first entry the open list shows.
    pub(in crate::client) first: usize,
    /// Which of the era's names the researchers go by in this question.
    pub(in crate::client) wise_men: usize,
    /// The plural name of the nation asking for an audience.
    pub(in crate::client) nation: String,
}

/// What each era calls its researchers: `conquests.biq`, ERAS records, the
/// five researcher name fields (empty ones left out).
const WISE_MEN: [&[&str]; 4] = [
    &["Mystics", "Sages", "Prophets"],
    &["Wise-Men", "Alchemists", "Sooth Sayers"],
    &["Scientists", "Scholars", "Inventors"],
    &[
        "Engineers",
        "Committees",
        "Think-Tanks",
        "Researchers",
        "Contractors",
    ],
];

/// The researchers' name in `era`, picked by `roll`.
pub(in crate::client) fn wise_men(era: usize, roll: usize) -> &'static str {
    let names = WISE_MEN[era.min(WISE_MEN.len() - 1)];
    names[roll % names.len()]
}

/// Our words for each question, used if `script.txt` lacks the tag.
const TECH_FIRST: (&str, &str, [&str; 2]) = (
    "TECH_FIRST",
    "$RULER_TITLE0, our $WISEMEN1 need direction. ^Shall we look into the secrets of ^^$DROPLINK0?",
    ["OK.", "What's the big picture?"],
);
const TECH_ADVANCED: (&str, &str, [&str; 2]) = (
    "TECH_ADVANCED",
    "^$RULER_TITLE0, our $WISEMEN1 have learned the secret of ^^$LINK0. \
     ^What shall we explore now? ^^$DROPLINK0.",
    ["OK. Sounds good.", "What's the big picture?"],
);
const IMPROVEMENT_COMPLETE: (&str, &str, [&str; 2]) = (
    "IMPROVEMENT_COMPLETE",
    "$RULER_TITLE0, $CITY1 has produced ^^$LINK0. ^Shall we begin work on ^^$DROPLINK0?",
    ["Zoom to [$CITY1].", "OK."],
);

const CONFIRM_DIPLOMACY: (&str, &str, [&str; 2]) = (
    "CONFIRMDIPLOMACY",
    "The $CIVNOUN0 have requested an audience. Will you see them?",
    ["Sure, we'll listen.", "No, not now!"],
);

/// The `script.txt` tags of these questions, for the art that loads them.
pub(in crate::client) const PROMPT_TAGS: [&str; 4] = [
    TECH_FIRST.0,
    TECH_ADVANCED.0,
    IMPROVEMENT_COMPLETE.0,
    CONFIRM_DIPLOMACY.0,
];

/// "Pottery (4 turns)": what is left of `cost` at `rate` a turn.
fn timed(name: &str, cost: i32, rate: i32) -> String {
    if rate <= 0 {
        return format!("{name} (-- turns)");
    }
    match ((cost.max(0) + rate - 1) / rate).max(1) {
        1 => format!("{name} (1 turn)"),
        turns => format!("{name} ({turns} turns)"),
    }
}

impl Game {
    /// Asks for the first subject of research, as a new game does.
    pub(crate) fn ask_first_research(&mut self) {
        self.queue_prompt(Prompt::Research { learned: None });
    }

    /// Opens the Foreign Advisor's question for `leader`'s waiting proposal
    /// at once, ahead of any other question.
    pub(in crate::client) fn ask_audience(&mut self, leader: usize) {
        let prompts = &mut self.presentation.ceremonies.prompts;
        prompts.retain(|queued| *queued != Prompt::Audience { leader });
        prompts.push_front(Prompt::Audience { leader });
        self.open_advisor_prompt();
    }

    /// Whether `leader` still has a proposal waiting for us.
    fn audience_waiting(&self, leader: usize) -> bool {
        self.sim
            .diplomacy_meeting_view(leader, None)
            .is_some_and(|view| view.ai_offer.is_some())
    }

    pub(in crate::client) fn queue_prompt(&mut self, prompt: Prompt) {
        let prompts = &mut self.presentation.ceremonies.prompts;
        let asked = |queued: &Prompt| {
            matches!(
                (queued, &prompt),
                (Prompt::Research { .. }, Prompt::Research { .. })
            )
        };
        if !prompts.iter().any(asked) {
            prompts.push_back(prompt);
        }
    }

    /// Queues the questions a finished turn raises: a building finished, or
    /// the advance we were after learned with no further goal set.
    pub(in crate::client) fn queue_turn_prompts(&mut self, researching_before: Option<Tech>) {
        for built in self.sim.take_built_improvements() {
            self.queue_prompt(Prompt::Production {
                city: built.city,
                built: built.building,
            });
        }
        let Some(learned) = researching_before else {
            return;
        };
        let known = |tech: Tech| {
            self.sim
                .technology_research_view(HUMAN, tech)
                .is_some_and(|view| view.known)
        };
        let goal_reached = self
            .sim
            .research_progress_view(HUMAN)
            .is_some_and(|progress| progress.goal == Tech::UNSET || known(progress.goal));
        if known(learned) && goal_reached {
            self.queue_prompt(Prompt::Research {
                learned: Some(learned),
            });
        }
    }

    /// Brings up the next question once nothing else holds the screen.
    pub(in crate::client) fn open_advisor_prompt(&mut self) {
        if self.screens.overlay != Overlay::None
            || self.play.selection.city.is_some()
            || self.turn_busy()
            || self.presentation.playback.pending()
            || !self.presentation.ceremonies.city_notices.is_empty()
        {
            return;
        }
        while let Some(prompt) = self.presentation.ceremonies.prompts.front().cloned() {
            if let Prompt::Audience { leader } = prompt {
                let Some(view) = self
                    .sim
                    .diplomacy_meeting_view(leader, None)
                    .filter(|view| view.ai_offer.is_some())
                else {
                    // The proposal lapsed before we could be asked.
                    self.presentation.ceremonies.prompts.pop_front();
                    continue;
                };
                self.presentation.ceremonies.prompt = PromptState {
                    nation: view.them.noun,
                    ..PromptState::default()
                };
                self.roll_ruler_title();
                self.screens.overlay = Overlay::AdvisorPrompt;
                return;
            }
            let (options, current) = self.prompt_options(&prompt);
            if options.is_empty() {
                // Nothing left to choose between, or the city is gone.
                self.presentation.ceremonies.prompts.pop_front();
                continue;
            }
            let option = current
                .and_then(|current| options.iter().position(|(option, _)| *option == current))
                .unwrap_or(0);
            self.presentation.ceremonies.prompt = PromptState {
                // Civ III starts on "OK", the last choice of the production
                // question and the first of the research ones.
                choice: usize::from(matches!(prompt, Prompt::Production { .. })),
                options,
                option,
                open: false,
                first: option.saturating_sub(PULLDOWN_ROWS / 2),
                wise_men: crate::client::popups::random_roll() as usize,
                nation: String::new(),
            };
            self.roll_ruler_title();
            self.screens.overlay = Overlay::AdvisorPrompt;
            return;
        }
    }

    /// What the pull-down offers, and what is chosen now.
    fn prompt_options(
        &self,
        prompt: &Prompt,
    ) -> (Vec<(PromptOption, String)>, Option<PromptOption>) {
        match prompt {
            Prompt::Research { .. } => {
                let Some(progress) = self.sim.research_progress_view(HUMAN) else {
                    return (Vec::new(), None);
                };
                let rate = self.sim.research_rate_view(HUMAN);
                let mut options: Vec<_> = Tech::all()
                    .filter(|&tech| tech.is_researchable_advance())
                    .filter_map(|tech| {
                        let view = self.sim.technology_research_view(HUMAN, tech)?;
                        (!view.known && view.available).then(|| {
                            let label =
                                timed(tech.name(), view.target_cost - progress.points, rate);
                            (PromptOption::Research(tech), label)
                        })
                    })
                    .collect();
                options.sort_by(|a, b| a.1.cmp(&b.1));
                (options, Some(PromptOption::Research(progress.researching)))
            }
            Prompt::Audience { .. } => (Vec::new(), None),
            Prompt::Production { city, .. } => {
                let Some(view) = self.sim.city_manager_view(*city) else {
                    return (Vec::new(), None);
                };
                let label =
                    |name: &str, cost: i32| timed(name, cost - view.shields, view.shield_net);
                let units = view
                    .units
                    .iter()
                    .filter(|unit| unit.available && unit.can_change)
                    .map(|unit| {
                        let production = Production::Unit(unit.kind);
                        (
                            PromptOption::Build(production),
                            label(unit.kind.name(), unit.cost),
                        )
                    });
                let buildings = view
                    .buildings
                    .iter()
                    .filter(|item| !item.built && item.blocker.is_none() && item.can_change)
                    .map(|item| {
                        let production = Production::Building(item.building);
                        (PromptOption::Build(production), label(item.name, item.cost))
                    });
                let options: Vec<_> = buildings.chain(units).collect();
                let current =
                    options
                        .iter()
                        .map(|(option, _)| *option)
                        .find(|option| match option {
                            PromptOption::Build(production) => {
                                production.name() == view.production_name
                            }
                            PromptOption::Research(_) => false,
                        });
                (options, current)
            }
        }
    }

    /// Takes the answer: the pull-down's choice goes ahead, and "What's the
    /// big picture?" or "Zoom to" open the research or city screen. An
    /// audience granted opens the meeting; one refused turns the leader away.
    pub(in crate::client) fn answer_prompt(&mut self) {
        let Some(prompt) = self.presentation.ceremonies.prompts.pop_front() else {
            self.screens.overlay.close(Overlay::AdvisorPrompt);
            return;
        };
        let state = std::mem::take(&mut self.presentation.ceremonies.prompt);
        self.screens.overlay.close(Overlay::AdvisorPrompt);
        if let Prompt::Audience { leader } = prompt {
            if !self.audience_waiting(leader) {
                return;
            }
            if state.choice == 0 {
                self.screens.overlay = Overlay::Diplomacy;
                self.screens.diplomacy = self.meeting_with(Some(leader));
            } else {
                self.sim.apply(Command::RefuseAudience(leader));
            }
            return;
        }
        let picked = state.options.get(state.option).map(|(option, _)| *option);
        match (prompt, picked) {
            (Prompt::Research { .. }, Some(PromptOption::Research(tech))) => {
                self.sim.apply(Command::Research(tech));
                if state.choice == 1 {
                    self.perform_action(UiAction::OpenResearch);
                }
            }
            (Prompt::Production { city, .. }, Some(PromptOption::Build(production))) => {
                let current = self
                    .sim
                    .city_manager_view(city)
                    .map(|view| view.production_name.clone());
                if current.as_deref() != Some(production.name()) {
                    self.sim.apply(Command::Produce(city, production));
                }
                if state.choice == 0 {
                    self.show_city_info(city);
                }
            }
            _ => {}
        }
    }

    pub(in crate::client) fn pick_prompt_option(&mut self, index: usize) {
        let state = &mut self.presentation.ceremonies.prompt;
        if index < state.options.len() {
            state.option = index;
        }
        state.open = false;
    }

    pub(in crate::client) fn toggle_prompt_list(&mut self) {
        let state = &mut self.presentation.ceremonies.prompt;
        state.open = !state.open;
        if state.open {
            state.first = state.option.saturating_sub(PULLDOWN_ROWS / 2);
        }
    }

    /// Keys while a question is up: Enter answers, Escape closes the open
    /// list or answers, the arrows move through the list or the choices and
    /// the wheel scrolls the open list.
    pub(in crate::client) fn prompt_keys(
        &mut self,
        enter: bool,
        escape: bool,
        step: i32,
        wheel: f32,
    ) {
        let state = &mut self.presentation.ceremonies.prompt;
        if escape && state.open {
            state.open = false;
        } else if enter || escape {
            if state.open {
                state.open = false;
            } else {
                self.answer_prompt();
            }
            return;
        }
        let state = &mut self.presentation.ceremonies.prompt;
        if step != 0 {
            if state.open {
                let last = state.options.len().saturating_sub(1);
                state.option = state.option.saturating_add_signed(step as isize).min(last);
                if state.option < state.first {
                    state.first = state.option;
                } else if state.option >= state.first + PULLDOWN_ROWS {
                    state.first = state.option + 1 - PULLDOWN_ROWS;
                }
            } else {
                state.choice = state.choice.saturating_add_signed(step as isize).min(1);
            }
        }
        if state.open && wheel != 0.0 {
            let most = state.options.len().saturating_sub(PULLDOWN_ROWS);
            let by = if wheel > 0.0 { -1 } else { 1 };
            state.first = state.first.saturating_add_signed(by).min(most);
        }
    }

    pub(in crate::client) fn draw_advisor_prompt(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let Some(prompt) = self.presentation.ceremonies.prompts.front() else {
            return vec![];
        };
        let state = &self.presentation.ceremonies.prompt;
        let era = self.human_era().index();
        let ruler = self.ruler_title();
        let researchers = wise_men(era, state.wise_men);
        let (question, fallback, link, city) = match prompt {
            Prompt::Audience { .. } => (CONFIRM_DIPLOMACY, Advisor::Foreign, "", String::new()),
            Prompt::Research { learned: None } => (TECH_FIRST, Advisor::Science, "", String::new()),
            Prompt::Research {
                learned: Some(tech),
            } => (TECH_ADVANCED, Advisor::Science, tech.name(), String::new()),
            Prompt::Production { city, built } => (
                IMPROVEMENT_COMPLETE,
                Advisor::Domestic,
                *built,
                self.sim.city_name_view(*city).unwrap_or_default(),
            ),
        };
        let (tag, ours, our_items) = question;
        let popup = assets
            .standings()
            .popup(tag)
            .filter(|popup| !popup.words.is_empty());
        let (advisor, mood) = speaker_of(popup, fallback);
        let words = popup.map_or(ours, |popup| &popup.words);
        let values = [
            ("$RULER_TITLE0", ruler.as_ref()),
            ("$WISEMEN1", researchers),
            ("$CITY1", city.as_str()),
            ("$CIVNOUN0", state.nation.as_str()),
        ];
        let rows = rows(words, &values, link);
        let items: Vec<String> = (0..2)
            .map(|index| {
                let item = popup
                    .and_then(|popup| popup.items.get(index))
                    .map_or(our_items[index], String::as_str);
                item.replace(['[', ']'], "").replace("$CITY1", &city)
            })
            .collect();
        let labels: Vec<&str> = items.iter().map(String::as_str).collect();
        let options: Vec<String> = state
            .options
            .iter()
            .map(|(_, label)| label.clone())
            .collect();
        AdvisorPopup {
            advisor,
            mood,
            era,
            rows: &rows,
            pulldown: (!matches!(prompt, Prompt::Audience { .. })).then_some(Pulldown {
                options: &options,
                picked: state.option,
                open: state.open,
                first: state.first,
            }),
            labels: &labels,
            picked: state.choice,
        }
        .draw(
            assets,
            UiAction::PromptChoice,
            UiAction::AnswerPrompt,
            UiAction::TogglePromptList,
            UiAction::PickPromptOption,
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

    #[test]
    fn turns_round_up_and_say_one_turn_alone() {
        assert_eq!(timed("Pottery", 10, 4), "Pottery (3 turns)");
        assert_eq!(timed("Pottery", 3, 4), "Pottery (1 turn)");
        assert_eq!(timed("Pottery", 3, 0), "Pottery (-- turns)");
    }

    #[test]
    fn each_era_has_its_own_researchers() {
        assert_eq!(wise_men(0, 0), "Mystics");
        assert_eq!(wise_men(1, 4), "Alchemists");
        assert_eq!(wise_men(3, 4), "Contractors");
    }

    #[test]
    fn the_first_research_question_offers_what_can_be_learned_now() {
        let mut game = game();
        game.ask_first_research();
        game.ask_first_research();
        assert_eq!(game.presentation.ceremonies.prompts.len(), 1);
        game.open_advisor_prompt();
        assert_eq!(game.screens.overlay, Overlay::AdvisorPrompt);
        let state = &game.presentation.ceremonies.prompt;
        assert!(!state.options.is_empty());
        let researching = game.sim.research_progress_view(HUMAN).unwrap().researching;
        assert_eq!(
            state.options[state.option].0,
            PromptOption::Research(researching)
        );
    }

    #[test]
    fn answering_the_research_question_sets_the_goal_and_closes_it() {
        let mut game = game();
        game.ask_first_research();
        game.open_advisor_prompt();
        let last = game.presentation.ceremonies.prompt.options.len() - 1;
        game.perform_action(UiAction::TogglePromptList);
        assert!(game.presentation.ceremonies.prompt.open);
        game.perform_action(UiAction::PickPromptOption(last));
        let PromptOption::Research(tech) = game.presentation.ceremonies.prompt.options[last].0
        else {
            panic!("a research question offers advances");
        };
        game.perform_action(UiAction::AnswerPrompt);
        assert_eq!(game.screens.overlay, Overlay::None);
        assert!(game.presentation.ceremonies.prompts.is_empty());
        let progress = game.sim.research_progress_view(HUMAN).unwrap();
        assert_eq!((progress.goal, progress.researching), (tech, tech));
    }

    #[test]
    fn the_big_picture_opens_the_research_screen() {
        let mut game = game();
        game.ask_first_research();
        game.open_advisor_prompt();
        game.perform_action(UiAction::PromptChoice(1));
        game.perform_action(UiAction::AnswerPrompt);
        assert_eq!(game.screens.overlay, Overlay::Research);
    }

    #[test]
    fn a_question_waits_while_another_screen_is_open() {
        let mut game = game();
        game.ask_first_research();
        game.screens.overlay = Overlay::Research;
        game.open_advisor_prompt();
        assert_eq!(game.screens.overlay, Overlay::Research);
        assert_eq!(game.presentation.ceremonies.prompts.len(), 1);
    }

    #[test]
    fn keys_walk_the_list_and_escape_closes_it_before_answering() {
        let mut game = game();
        game.ask_first_research();
        game.open_advisor_prompt();
        game.perform_action(UiAction::TogglePromptList);
        let before = game.presentation.ceremonies.prompt.option;
        game.prompt_keys(false, false, 1, 0.0);
        let after = game.presentation.ceremonies.prompt.option;
        let count = game.presentation.ceremonies.prompt.options.len();
        assert_eq!(after, (before + 1).min(count - 1));
        game.prompt_keys(false, true, 0, 0.0);
        assert!(!game.presentation.ceremonies.prompt.open);
        assert_eq!(game.screens.overlay, Overlay::AdvisorPrompt);
        game.prompt_keys(false, true, 0, 0.0);
        assert_eq!(game.screens.overlay, Overlay::None);
    }
}
