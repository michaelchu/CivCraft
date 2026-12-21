//! Endgame priorities from the same races a player sees. A plan can veto
//! an optional declaration, never authorize one or remove a required guard.
mod outlook;

use super::{
    Actor, builds::Category, constants::REVIEW_TURNS, director::Priorities, memory::Memory,
};
use civcraft_sim::agent_api::view::{VictoryProgress, spaceship_component as component};
use civcraft_sim::agent_api::{Building, CityId, Command, SeatView, Tech};
pub(super) use outlook::Trend;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Goal {
    #[default]
    Develop,
    Protect,
    Chase,
    Culture,
    Domination,
    Conquest,
    Space,
    Diplomacy,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Plan {
    pub(super) goal: Goal,
    left: u32,
    directed: bool,
    culture_city: Option<CityId>,
    /// A credible competing race, even if the leader isn't identified.
    urgent: bool,
}

fn choose(p: VictoryProgress, turn: u32, left: u32) -> Plan {
    let (own, rival) = p.scores;
    // Only specialize when both domination requirements are within a
    // quarter of the target, or culture is close on BOTH requirements.
    let goal = if p
        .culture
        .is_some_and(|(ours, theirs, target)| ours * 4 >= 3 * target.max(2 * theirs))
    {
        Goal::Culture
    } else if p
        .domination
        .is_some_and(|(land, people, target)| land.min(people) * 4 >= 3 * target)
    {
        Goal::Domination
    } else if turn >= left * 2 {
        // Score is a running average. Protect a lead only if erasing it
        // requires a sustained per-turn swing of >25% of our average.
        if (own - rival) * i64::from(turn) * 4 > own * i64::from(left) {
            Goal::Protect
        } else {
            Goal::Chase
        }
    } else {
        Goal::Develop
    };
    Plan {
        goal,
        left,
        ..Plan::default()
    }
}

pub(crate) fn observe(actor: &mut Actor<'_, '_>, memory: &mut Memory) -> Plan {
    if memory.director.enabled {
        return outlook::review(actor, memory);
    }
    let view = actor.view();
    let turn = view.turn();
    let left = view.turn_limit().saturating_sub(turn);
    if turn < left {
        return Plan::default();
    }
    let p = view.victory_progress();
    let mut plan = choose(p, turn, left);
    // Start investing a little earlier only in a race already close on
    // BOTH public requirements. Never undo a late score protection plan.
    if plan.goal == Goal::Develop {
        let traits = super::civilization::Strategy::read(&view);
        if traits.religious
            && p.culture
                .is_some_and(|(own, rival, target)| own * 10 >= 7 * target.max(2 * rival))
        {
            plan.goal = Goal::Culture;
        } else if (traits.agricultural || traits.expansionist)
            && p.domination
                .is_some_and(|(land, people, target)| land.min(people) * 10 >= 7 * target)
        {
            plan.goal = Goal::Domination;
        }
    }
    if turn.is_multiple_of(REVIEW_TURNS) {
        actor.turn.trace(
            "victory_plan",
            &format!(
                "goal={:?} left={left} score={}/{} offensive={}",
                plan.goal,
                p.scores.0,
                p.scores.1,
                plan.allows_offensive()
            ),
        );
    }
    plan
}

/// A ship's last part may complete between reviews. Never wait for the
/// next strategic plan to issue the actual winning command.
pub(super) fn launch(actor: &mut Actor<'_, '_>, memory: &Memory) -> bool {
    if memory.director.enabled && actor.view().can_launch_spaceship() {
        let launched = actor.apply(Command::LaunchSpaceship(actor.view().seat()));
        actor.turn.trace(
            "space_launch",
            if launched { "accepted" } else { "refused" },
        );
        return launched;
    }
    false
}

/// Public sentiment predicts votes, but cannot tell us other players'
/// ballots. Only the UN owner may call an election.
pub(super) fn hold_election(view: &SeatView<'_>, memory: &Memory) -> bool {
    if !memory.director.enabled {
        return false;
    }
    let screen = view.victory_races();
    screen.election == Some(civcraft_sim::agent_api::view::Election::Ours)
        && outlook::majority(outlook::support(view, memory), screen.rivals_alive)
}

/// Direct unlocks of the Apollo Program or spaceship components from
/// `content/buildings.toml`. Rocketry and Fission reveal the inputs.
pub(super) fn space_advance(tech: Tech) -> bool {
    matches!(
        tech,
        Tech::ROCKETRY
            | Tech::FISSION
            | Tech::SPACE_FLIGHT
            | Tech::SATELLITES
            | Tech::SUPERCONDUCTOR
            | Tech::ROBOTICS
            | Tech::SYNTHETIC_FIBERS
            | Tech::THE_LASER
    )
}

impl Plan {
    pub(super) fn prioritize(self, p: &mut Priorities) {
        // Establish a floor, leaving room for opportunities and the
        // director's final survival, solvency and recovery constraints.
        match self.goal {
            Goal::Develop => {}
            Goal::Conquest => {
                p.offense = p.offense.max(78);
                p.industry = p.industry.max(65);
            }
            Goal::Domination => {
                p.expansion = p.expansion.max(76);
                p.culture = p.culture.max(62);
            }
            Goal::Space => {
                p.science = p.science.max(83);
                p.industry = p.industry.max(72);
            }
            Goal::Culture => {
                p.culture = p.culture.max(85);
                p.defense = p.defense.max(58);
            }
            Goal::Diplomacy => {
                p.diplomacy = p.diplomacy.max(82);
                p.economy = p.economy.max(64);
            }
            Goal::Protect => {
                p.defense = p.defense.max(72);
                p.economy = p.economy.max(67);
            }
            Goal::Chase => {
                p.expansion = p.expansion.max(64);
                p.economy = p.economy.max(65);
            }
        }
        if self.urgent {
            p.diplomacy = p.diplomacy.max(72);
        }
    }

    pub(super) fn research(self, tech: Tech) -> f64 {
        match self.goal {
            Goal::Space if space_advance(tech) => 30.,
            Goal::Diplomacy if tech == Tech::FISSION => 35.,
            _ => 0.,
        }
    }

    /// Only the building picker may act on this value: the city must
    /// still be able to finish, pay for and legally select the project.
    pub(super) fn project(self, building: Building) -> Option<f64> {
        match (self.goal, building) {
            (Goal::Diplomacy, Building::UNITED_NATIONS) => Some(42.),
            (Goal::Space, Building::APOLLO_PROGRAM) => Some(40.),
            (Goal::Space, part) if component(part) => Some(32.),
            _ => None,
        }
    }

    pub(super) fn weighted_building(self, building: Building) -> f64 {
        if self.directed && self.goal == Goal::Culture && building.data().culture_per_turn > 0 {
            1.5
        } else {
            1.
        }
    }

    pub(super) fn culture_city(self) -> Option<CityId> {
        self.culture_city
    }

    pub(crate) fn allows_offensive(self) -> bool {
        self.goal == Goal::Develop
            || (self.left > REVIEW_TURNS
                && !matches!(
                    self.goal,
                    Goal::Protect | Goal::Culture | Goal::Space | Goal::Diplomacy
                ))
    }
    pub(crate) fn can_finish(self, turns: f64) -> bool {
        self.goal == Goal::Develop || turns < f64::from(self.left)
    }
    pub(crate) fn weight(self, category: Category) -> f64 {
        match (self.goal, category) {
            (Goal::Culture, Category::Culture) => 2.0,
            (Goal::Domination, Category::Growth | Category::Culture) => 1.5,
            (Goal::Protect | Goal::Chase, Category::Happiness | Category::Growth) => 1.5,
            (Goal::Protect, Category::Defence) => 1.25,
            (Goal::Space, Category::Science | Category::Production) => 1.4,
            (Goal::Conquest, Category::Military | Category::Production) => 1.35,
            (Goal::Diplomacy, Category::Gold | Category::Production) => 1.25,
            (Goal::Chase, Category::Culture) => 1.25,
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lead_depends_on_remaining_time() {
        let p = VictoryProgress {
            scores: (100, 95),
            ..Default::default()
        };
        assert_eq!(choose(p, 360, 180).goal, Goal::Chase);
        let safe = choose(p, 500, 40);
        assert_eq!(safe.goal, Goal::Protect);
        assert!(!safe.allows_offensive());
        assert!(safe.can_finish(39.0));
        assert!(!safe.can_finish(40.0));
        assert!(Plan::default().allows_offensive());
        assert!(!choose(VictoryProgress::default(), 535, 5).allows_offensive());
    }
    #[test]
    fn both_requirements_must_be_close() {
        let mut p = VictoryProgress {
            culture: Some((80, 70, 100)),
            domination: Some((60, 25, 70)),
            ..Default::default()
        };
        assert_eq!(choose(p, 300, 240).goal, Goal::Develop);
        p.domination = Some((60, 60, 70));
        assert_eq!(choose(p, 300, 240).goal, Goal::Domination);
        p.culture = Some((80, 40, 100));
        let plan = choose(p, 300, 240);
        assert_eq!(plan.goal, Goal::Culture);
        assert!(!plan.allows_offensive());
        assert!(plan.weight(Category::Culture) > plan.weight(Category::Science));
    }
}
