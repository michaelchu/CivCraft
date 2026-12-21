//! Compare short research paths by time to useful capability. Only the
//! immediate choice spends beakers. Longer alternatives must earn back a
//! detour and are reconsidered when the threat or our supplies change.
use super::{GOAL_DEPTH, GOVERNMENT_GOAL_DEPTH, Knowledge, Research};
use crate::sonata::{director::Priorities, memory::Memory, victory::Plan};
use civcraft_sim::agent_api::{SeatView, Tech};

#[derive(Clone, Copy)]
pub(super) struct Policy {
    p: Priorities,
    victory: Plan,
    crisis: bool,
    blocked_at_sea: bool,
}

impl Policy {
    pub(super) fn from_memory(memory: &Memory) -> Self {
        Self {
            p: memory.director.priorities,
            victory: memory.victory,
            crisis: memory.director.crisis,
            blocked_at_sea: crate::sonata::naval::exploration::tech_blocked(memory),
        }
    }

    pub(super) fn value(self, tech: Tech, arms: f64, defense: f64, catch_up: f64) -> f64 {
        let p = self.p;
        let weight = |score| 0.5 + f64::from(score) / 100.;
        let naval = if matches!(
            tech,
            Tech::MAP_MAKING | Tech::MAGNETISM | Tech::NAVIGATION | Tech::ASTRONOMY
        ) {
            f64::from(p.maritime.saturating_sub(40)) / 3.
        } else {
            0.
        };
        // A real frontier blocked by safe ship range can justify a detour.
        // Use the same value when pricing a trade or researching prerequisites.
        let range = if self.blocked_at_sea && !self.crisis {
            match tech {
                Tech::ALPHABET | Tech::WRITING => 5.,
                Tech::MAP_MAKING | Tech::ASTRONOMY | Tech::NAVIGATION | Tech::MAGNETISM => 16.,
                _ => 0.,
            }
        } else {
            0.
        };
        // A known seller is a possible shortcut, never a guaranteed deal.
        // Keep the catch-up incentive on defense and in an emergency.
        let exchange = if p.diplomacy >= 60 && defense == 0. && !self.crisis {
            0.5
        } else {
            1.
        };
        let contact = if tech == Tech::WRITING {
            f64::from(p.diplomacy.saturating_sub(40)) / 4.
        } else {
            0.
        };
        arms * weight(p.offense.max(p.defense))
            + defense * weight(p.defense)
            + catch_up * exchange
            + naval
            + range
            + contact
            + self.victory.research(tech)
    }
}

#[derive(Clone, Copy)]
struct Route {
    goal: Tech,
    turns: i32,
    yield_per_turn: f64,
    keeps_progress: bool,
}

fn rate(value: f64, via: f64, turns: i32) -> f64 {
    // Credit useful prerequisites, but don't pay for the same advance twice.
    // Beyond forty turns uncertainty rises as the economy or rivals change.
    let horizon = 40.0 / f64::from(turns.max(40));
    (value * horizon + via.min(value) * 0.35) / f64::from(turns.max(1))
}

fn choose(
    held: Option<Route>,
    best: Option<Route>,
    crisis: bool,
    remaining: Option<i32>,
) -> (Option<Route>, &'static str) {
    let Some(old) = held else {
        return (best, "open");
    };
    let Some(next) = best.filter(|r| r.goal != old.goal) else {
        return (Some(old), "continue");
    };
    if !next.keeps_progress && old.keeps_progress && remaining.is_some_and(|n| n <= 2) {
        return (Some(old), "finish");
    }
    // A course change forfeits the progress on the current advance if it
    // is absent from the new path. Stable ties stay on course.
    let threshold = if next.keeps_progress {
        1.08
    } else if crisis {
        1.2
    } else {
        1.5
    };
    if next.yield_per_turn > old.yield_per_turn * threshold {
        (Some(next), "redirect")
    } else {
        (Some(old), "protect_progress")
    }
}

impl Research {
    fn candidate(&self, view: &SeatView<'_>, tech: Tech, science: i32) -> Option<Route> {
        let depth = if self.unlocks_better_government(tech)
            || self.signature.is_some_and(|s| s.0 == tech)
            || self.route?.victory.research(tech) > 0.
        {
            GOVERNMENT_GOAL_DEPTH
        } else {
            GOAL_DEPTH
        };
        let path = view.research_path(tech);
        if path.is_empty() || path.len() > depth {
            return None;
        }
        let value = self.unlocked_value(tech);
        let mut turns = 0;
        let mut via = 0.;
        for &step in path.iter() {
            turns += view
                .research_turns_left(step, science)
                .unwrap_or_else(|| view.tech_cost(step).max(1));
            if step != tech {
                via += self.unlocked_value(step);
            }
        }
        if science > 0 && turns as u32 > view.turn_limit().saturating_sub(view.turn()) {
            return None;
        }
        Some(Route {
            goal: tech,
            turns,
            yield_per_turn: rate(value, via, turns),
            keeps_progress: path.contains(&view.researching()),
        })
    }

    pub(in crate::sonata) fn directed_goal(
        &self,
        view: &SeatView<'_>,
        held: Option<Tech>,
    ) -> (Option<Tech>, String) {
        let science = view.budget_at_rates(view.rates()).map_or(0, |b| b.science);
        let known = Knowledge::new(view);
        let mut old = None;
        let best = Tech::all()
            .filter(|&tech| !known.knows(tech))
            .filter_map(|t| self.candidate(view, t, science))
            .inspect(|r| {
                if Some(r.goal) == held {
                    old = Some(*r);
                }
            })
            .filter(|r| r.yield_per_turn > 0.)
            .max_by(|a, b| {
                a.yield_per_turn
                    .total_cmp(&b.yield_per_turn)
                    .then(a.keeps_progress.cmp(&b.keeps_progress))
                    .then(b.goal.0.cmp(&a.goal.0))
            });
        let remaining = view.research_turns_left(view.researching(), science);
        let (chosen, why) = choose(old, best, self.route.is_some_and(|p| p.crisis), remaining);
        let describe = |r: Option<Route>| {
            r.map_or_else(
                || "-".to_owned(),
                |r| {
                    format!(
                        "{}@{}:{:.3}",
                        r.goal.name().replace(' ', "_"),
                        r.turns,
                        r.yield_per_turn
                    )
                },
            )
        };
        let unit = self.signature.map(|(t, _)| t.name());
        (
            chosen.map(|r| r.goal),
            format!(
                "decision={why} held={} alternative={} selected={} cost={} signature_unlock={unit:?}",
                describe(old),
                describe(best),
                describe(chosen),
                if science > 0 { "turns" } else { "beakers" }
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_a_nearly_complete_advance_and_reprice_a_real_emergency() {
        let old = Route {
            goal: Tech::POTTERY,
            turns: 7,
            yield_per_turn: 2.,
            keeps_progress: true,
        };
        let next = Route {
            goal: Tech::MASONRY,
            turns: 5,
            yield_per_turn: 2.6,
            keeps_progress: false,
        };
        let decision = |crisis, left| {
            choose(Some(old), Some(next), crisis, Some(left))
                .0
                .unwrap()
                .goal
        };
        assert_eq!(decision(false, 7), old.goal);
        assert_eq!(decision(true, 7), next.goal);
        assert_eq!(decision(true, 2), old.goal);
        assert!(rate(40., 0., 40) > rate(80., 0., 80));
        assert!(rate(40., 10., 20) > rate(40., 0., 20));
    }
}
