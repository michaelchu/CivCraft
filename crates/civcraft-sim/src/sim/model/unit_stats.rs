//! Combat, movement, and capability statistics associated with unit kinds.

use super::units::UnitKind;
use crate::rules::unit_capabilities::Capability;

#[derive(Clone, Copy)]
pub struct UnitStats {
    pub cost: i32,
    pub pop_cost: i32,
    pub attack: i32,
    pub defense: i32,
    pub hp: i32,
    pub firepower: i32,
    pub moves: i32,
    pub ignores_terrain: bool,
    pub can_work: bool,
    pub can_found: bool,
}

impl UnitKind {
    pub(crate) fn hit_points_at_rank(self, rank: usize) -> i32 {
        let rule = self.conquests_rule();
        crate::sim::unit_rules::experience_rank(rank).base_hit_points + rule.hit_point_bonus
    }

    pub fn stats(self) -> UnitStats {
        let rule = self.conquests_rule();
        let metadata = self.metadata();
        UnitStats {
            cost: rule.cost,
            pop_cost: rule.population_cost,
            attack: rule.attack,
            defense: rule.defense,
            hp: self.hit_points_at_rank(crate::sim::unit_rules::default_experience_rank()),
            // Conquests defines regular combat firepower as one hit point per
            // round; bombardment uses the separately imported rate-of-fire.
            firepower: 1,
            moves: rule.moves,
            ignores_terrain: rule.has_capability(Capability::IgnoreTerrain),
            can_work: metadata.flags & (1u64 << crate::sim::unit_catalog::UnitFlag::Workers as u32)
                != 0,
            can_found: rule.has_capability(Capability::FoundCity),
        }
    }
}
