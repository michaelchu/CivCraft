//! Default AI offensive production and its research side effects.
//! daimilitary.c:kill_something_with/process_attacker_want; target selection
//! follows daiunit.c:find_something_to_kill (Normal's H_TARGETS policy).
use crate::sim::CityId;
use crate::sim::UnitId;

mod targeting;
use crate::sim::normal_paths::NormalPaths;
use crate::sim::unit_catalog::{UnitAiStrategy, UnitFlag};
use crate::sim::{City, Simulation, Unit, UnitKind, campaign_move_fragments};

#[derive(Clone)]
pub(in crate::sim) struct OffensiveTarget {
    pub(in crate::sim) x: i32,
    pub(in crate::sim) y: i32,
    pub(in crate::sim) city: Option<CityId>,
    pub(in crate::sim) path: Vec<(i32, i32)>,
    want: f32,
    pub(in crate::sim) ferry: Option<Unit>,
}

fn kill_desire(benefit: f32, attack: i32, loss: i32, vulnerability: i32, victims: i32) -> f32 {
    let denominator = attack + vulnerability * victims;
    if denominator == 0 {
        return 0.0;
    }
    (benefit * attack as f32 - (loss * vulnerability) as f32) * victims as f32 * 17.0
        / denominator as f32
}

impl Simulation {
    fn offensive_attack_rating(unit: &Unit) -> i32 {
        crate::sim::unit_rating(
            Self::attack_power(unit),
            unit.hp,
            unit.kind.stats().firepower,
        )
    }

    fn offensive_balanced_cost(kind: UnitKind) -> i32 {
        let s = kind.stats();
        2 * s.cost * s.attack / (s.attack + s.defense)
    }

    fn amortize_attack(value: f32, delay: i32, cost: i32, output: i32) -> f32 {
        (f64::from(value.max(0.0)) * (23.0_f64 / 24.0).powi(delay + cost / output)) as f32
    }

    fn offensive_defense_squared(
        &self,
        defender: &Unit,
        attacker: UnitKind,
        x: i32,
        y: i32,
        full_hp: bool,
    ) -> i32 {
        let hp = if full_hp {
            defender.max_hit_points()
        } else {
            defender.hp
        };
        let rating = crate::sim::unit_rating(
            self.defense_power_against(defender, x, y, attacker),
            hp,
            defender.kind.stats().firepower,
        );
        rating * rating
    }

    pub(in crate::sim) fn assigned_attack_strength(
        &self,
        unit: &Unit,
    ) -> std::collections::HashMap<CityId, (i32, i32)> {
        let mut totals = std::collections::HashMap::new();
        for (&id, &target) in &self.ai.memory.ground_targets {
            if id == unit.id && unit.id != UnitId::VIRTUAL {
                continue;
            }
            let Some(helper) = self.unit_by_id(id).filter(|u| u.owner == unit.owner) else {
                continue;
            };
            let rating = Self::offensive_attack_rating(helper);
            if rating != 0 {
                let entry = totals.entry(target).or_insert((0, 0));
                entry.0 += rating;
                entry.1 += helper.kind.stats().cost;
            }
        }
        totals
    }

    pub(in crate::sim) fn offensive_helpers(
        &self,
        unit: &Unit,
        city: &City,
        assigned: &std::collections::HashMap<CityId, (i32, i32)>,
    ) -> (i32, i32) {
        let (mut attack, mut cost) = assigned.get(&city.id).copied().unwrap_or_default();
        let mut nearby_ids = std::collections::HashSet::new();
        // Freeciv's reinforcements_cost_and_value checks the local radius
        // around a target. Query those tiles directly instead of scanning the
        // entire unit roster for every target city.
        for (x, y, _) in self.map_wrap.tiles_within_steps(city.x, city.y, 1) {
            for helper in self.tile_units_ordered(x, y) {
                if helper.id == unit.id && unit.id != UnitId::VIRTUAL
                    || unit.owner != helper.owner
                    || !nearby_ids.insert(helper.id)
                {
                    continue;
                }
                let rating = Self::offensive_attack_rating(helper);
                if rating == 0 {
                    continue;
                }
                attack += rating;
                cost += helper.kind.stats().cost;
            }
        }
        (attack, cost)
    }

    /// The PF/executor destination rule (`pf_attack_destination_possible`)
    /// for a unit with an attack.
    pub(in crate::sim) fn offensive_can_attack(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        kind.attack_strength() > 0 && self.pf_attack_destination_possible(kind, x, y)
    }
}

#[cfg(test)]
mod tests;
