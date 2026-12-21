//! Endgame priorities from the same races a player sees. A plan can veto
//! an optional declaration, never authorize one or remove a required guard.
use super::{Actor, builds::Category, constants::REVIEW_TURNS};
use civcraft_sim::agent_api::view::VictoryProgress;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Goal {
    #[default]
    Develop,
    Protect,
    Chase,
    Culture,
    Domination,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    goal: Goal,
    left: u32,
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
    Plan { goal, left }
}

pub(crate) fn observe(actor: &mut Actor<'_, '_>) -> Plan {
    let view = actor.view();
    let turn = view.turn();
    let left = view.turn_limit().saturating_sub(turn);
    if turn < left {
        return Plan::default();
    }
    let p = view.victory_progress();
    let plan = choose(p, turn, left);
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

impl Plan {
    pub(crate) fn allows_offensive(self) -> bool {
        self.goal == Goal::Develop
            || (self.left > REVIEW_TURNS && !matches!(self.goal, Goal::Protect | Goal::Culture))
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
