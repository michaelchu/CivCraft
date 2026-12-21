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

/// What the Civilopedia shows of a unit's part in the air war (Conquests
/// PRTO records): an aircraft's operational range and the mission it can
/// fly, and a ground unit's anti-air defence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirStats {
    /// A fixed-wing aircraft: base-only, one mission a turn.
    pub fixed_wing: bool,
    /// Tiles a mission (bombard, recon) reaches from its base; 0 for a unit
    /// that flies none.
    pub operational_range: i32,
    /// Tiles a rebase may cover: six times the operational range.
    pub rebase_range: i32,
    /// It can fly a recon mission (every aircraft but the Bombers).
    pub recon: bool,
    /// It can fly air superiority (Fighter, Jet Fighter, F-15), covering
    /// tiles within half its operational range.
    pub air_superiority: bool,
    /// Stealth: detected far less often by fighters and SAM Batteries.
    pub stealth: bool,
    /// Anti-air defence (PRTO `airDefence`): a Flak or Mobile SAM unit's
    /// shot at a bombing run over its tile; 0 for most units.
    pub air_defense: i32,
    /// It can answer aircraft: it attacks them or carries anti-air defence.
    pub counters_air: bool,
}

impl UnitKind {
    /// The Privateer's flag: it may attack, and be attacked, without a war.
    pub(crate) fn hides_nationality(self) -> bool {
        self.conquests_rule()
            .has_capability(crate::rules::unit_capabilities::Capability::HiddenNationality)
    }

    /// BIQ PRTO `invisible`: the Submarines.
    pub(crate) fn is_invisible(self) -> bool {
        self.conquests_rule().has_capability(Capability::Submarine)
    }

    /// Whether this is a Fighter-class aircraft that can fly air superiority
    /// (Fighter, Jet Fighter, F-15).
    pub(crate) fn is_air_superiority_class(self) -> bool {
        matches!(
            self,
            UnitKind::Fighter | UnitKind::JetFighter | UnitKind::F15
        )
    }

    /// The unit's air rules (see [`AirStats`]).
    pub fn air_stats(self) -> AirStats {
        let fixed_wing = self.is_fixed_wing_aircraft();
        AirStats {
            fixed_wing,
            operational_range: if fixed_wing || self.can_fly_recon() {
                self.operational_range()
            } else {
                0
            },
            rebase_range: if fixed_wing { self.rebase_range() } else { 0 },
            recon: self.can_fly_recon(),
            air_superiority: self.is_air_superiority_class(),
            stealth: self.is_stealth_aircraft(),
            air_defense: self.air_defense(),
            counters_air: self.can_counter_air(),
        }
    }

    pub(crate) fn hit_points_at_rank(self, rank: usize) -> i32 {
        let rule = self.conquests_rule();
        crate::sim::unit_rules::experience_rank(rank).base_hit_points + rule.hit_point_bonus
    }

    /// Published PRTO capability to attack from aboard a transport.
    pub fn amphibious(self) -> bool {
        self.conquests_rule().has_capability(Capability::Amphibious)
    }

    /// Published PRTO capability to spend movement on repeated attacks.
    pub fn blitz(self) -> bool {
        self.conquests_rule().has_capability(Capability::Blitz)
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

#[cfg(test)]
mod tests {
    use super::UnitKind;

    #[test]
    fn published_assault_capabilities_come_from_the_unit_catalog() {
        assert!(UnitKind::Berserk.amphibious());
        assert!(UnitKind::Marine.amphibious());
        assert!(!UnitKind::Warrior.amphibious());
        assert!(UnitKind::Panzer.blitz());
        assert!(UnitKind::Cossack.blitz());
        assert!(!UnitKind::Berserk.blitz());
    }
}
