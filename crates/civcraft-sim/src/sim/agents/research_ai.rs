//! AI research choice: Freeciv's `dai_manage_tech` and its goal scoring.
//!
//! Moved here from `science/research.rs` so core research does not name the
//! AI strategy (B5 follow-up 5).

use super::ai_strategy;
use crate::sim::{BARBARIANS, Simulation, Tech};

impl Simulation {
    #[cfg(test)]
    pub(in crate::sim) fn next_ai_research_target(&mut self, owner: usize) -> Tech {
        self.select_ai_research(owner).0
    }

    pub(in crate::sim) fn select_ai_research(&mut self, owner: usize) -> (Tech, i32, i32) {
        if !self.is_ai_controlled(owner) {
            return (self.research_target(owner), 0, 0);
        }
        // Score vectors are indexed by serialized tech ID, including gaps in
        // the player-facing Civ III subset. Legacy advances have empty paths.
        let advances: Vec<_> = Tech::all().collect();
        let slots = advances.iter().map(|t| t.0).max().unwrap_or(0) + 1;
        let mut paths = vec![std::sync::Arc::<[Tech]>::from([]); slots];
        for &tech in &advances {
            paths[tech.0] = self.shared_research_path(owner, tech);
        }
        if self.players[owner].researching == Tech::FUTURE
            && !advances
                .iter()
                .any(|&tech| self.tech_available(owner, tech))
        {
            self.set_research_goal(owner, Tech::UNSET);
            return (Tech::FUTURE, 1, 1);
        }
        // Government, city and effect contributions already belong to the
        // phase's persistent adv_want (float) snapshot. Selection consumes it
        // without recomputing after cities or technologies have changed.
        let strategy = self.strategic_priorities(owner);
        let cities = self.cities_owned_by(owner).count().max(1);
        let mut wants = vec![0.0; slots];
        for &tech in &advances {
            wants[tech.0] = self.strategic_research_want(
                owner,
                tech,
                self.advisor_tech_want(owner, tech),
                &strategy,
                cities,
            );
        }
        let (mut values, goal_values) = Self::source_research_scores(&wants, &paths);
        let space_goal = strategy
            .space_research_goal
            .filter(|_| !strategy.economic_crisis);
        if let Some(goal) = space_goal {
            let path = self.shared_research_path(owner, goal);
            let current = self.players[owner].researching;
            let step = path
                .iter()
                .copied()
                .filter(|&tech| self.tech_available(owner, tech))
                .min_by_key(|&tech| (tech != current, self.target_cost(owner, tech), tech.0));
            if let Some(step) = step {
                values[step.0] = values[step.0]
                    .saturating_add(ai_strategy::space_research_want() * cities as i32);
            }
        }
        let mut goal = None;
        let mut choice = None;
        for &tech in &advances {
            let index = tech.0;
            let path = &paths[index];
            if !path.is_empty() {
                let goal_value = goal_values[index];
                if goal_value > -1 && goal.is_none_or(|(_, current)| goal_value > current) {
                    goal = Some((tech, goal_value));
                }
            }
            // research_invention_gettable(..., TRUE) accepts known root
            // requirements, not ordinary prerequisites. Classic has no
            // restrictive roots; choose_tech performs the frontier check later.
            if values[index] > -1 && choice.is_none_or(|(_, current)| values[index] > current) {
                choice = Some((tech, values[index]));
            }
        }
        self.set_research_goal(
            owner,
            space_goal
                .or(goal.map(|(tech, _)| tech))
                .unwrap_or(Tech::UNSET),
        );
        let cities = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .count()
            .max(1) as i32;
        let current = values
            .get(self.players[owner].researching.0)
            .copied()
            .unwrap_or(0)
            / cities;
        let (tech, want) = choice.unwrap_or((self.players[owner].researching, -1));
        (tech, want / cities, current)
    }

    pub(in crate::sim) fn source_research_scores(
        wants: &[f32],
        paths: &[impl AsRef<[Tech]>],
    ) -> (Vec<i32>, Vec<i32>) {
        let mut values = vec![0_i32; wants.len()];
        // daitech.c123-127 uses int += adv_want. Each compound addition
        // converts the existing integer to f32, adds, then truncates back to
        // int. Truncating wants once before this loop changes the result.
        for (index, path) in paths
            .iter()
            .map(AsRef::as_ref)
            .enumerate()
            .filter(|(_, path)| !path.is_empty())
        {
            values[index] = (values[index] as f32 + wants[index]) as i32;
            for prerequisite in path.iter().filter(|&&tech| tech != Tech(index)) {
                let target = &mut values[prerequisite.0];
                *target = (*target as f32 + wants[index] / path.len() as f32) as i32;
            }
        }
        // The goal pass is entirely integer arithmetic, including division;
        // neither the path average nor the later per-city average is f32.
        let goals = paths
            .iter()
            .map(AsRef::as_ref)
            .enumerate()
            .map(|(index, path)| {
                if path.is_empty() {
                    return -1;
                }
                let mut value = values[index];
                for prerequisite in path.iter().filter(|&&tech| tech != Tech(index)) {
                    value += values[prerequisite.0];
                }
                value / path.len() as i32
            })
            .collect();
        (values, goals)
    }

    pub(in crate::sim) fn manage_ai_research(&mut self, owner: usize) {
        if !self.is_ai_controlled(owner) || owner == BARBARIANS {
            return;
        }
        let (choice, want, current_want) = self.select_ai_research(owner);
        let current = self.players[owner].researching;
        if choice == current {
            return;
        }
        let researched = self.players[owner].research;
        let free = self.ai.memory.free_bulbs.get(&owner).copied().unwrap_or(0);
        let penalty = (researched - free).max(0);
        // daitech.c:dai_manage_tech compares the per-city gain with invested
        // bulbs, and refuses to abandon a project already near completion.
        if want - current_want > penalty
            && penalty.saturating_add(researched) <= self.target_cost(owner, current)
            && self.tech_available(owner, choice)
        {
            self.choose_research_tech(owner, choice, free);
        }
    }
}
