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
    /// Bombard strength (conquests.biq PRTO `bombardStrength`); 0 for a
    /// unit that cannot bombard.
    pub bombard: i32,
    /// Tiles a bombard can reach: PRTO `bombardRange`, or an aircraft's
    /// operational range; 0 when the unit cannot bombard.
    pub bombard_range: i32,
    /// Shots per bombard run (PRTO `rateOfFire`); 0 when the unit cannot
    /// bombard.
    pub rate_of_fire: i32,
    /// Whether the unit can take a city (`UnitRule::can_occupy_city`).
    pub can_take_city: bool,
}

impl UnitKind {
    pub(crate) fn hit_points_at_rank(self, rank: usize) -> i32 {
        let rule = self.conquests_rule();
        crate::sim::unit_rules::experience_rank(rank).base_hit_points + rule.hit_point_bonus
    }

    pub fn stats(self) -> UnitStats {
        let rule = self.conquests_rule();
        let metadata = self.metadata();
        let bombards = self.can_bombard();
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
            bombard: if bombards { rule.bombard_strength } else { 0 },
            bombard_range: if bombards {
                crate::sim::Simulation::fixed_wing_bombard_range(self)
            } else {
                0
            },
            rate_of_fire: if bombards { rule.rate_of_fire } else { 0 },
            can_take_city: rule.can_occupy_city(),
        }
    }

    /// Whether the unit can bombard: the Conquests BIQ gives it bombard
    /// strength, a rate of fire and a tile or aircraft operational range.
    /// The one test `Simulation::has_bombard_capability` reads.
    pub fn can_bombard(self) -> bool {
        self.bombard_strength() > 0
            && self.bombard_rate() > 0
            && crate::sim::Simulation::fixed_wing_bombard_range(self) > 0
    }
}
