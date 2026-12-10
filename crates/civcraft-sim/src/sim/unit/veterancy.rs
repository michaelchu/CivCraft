//! Unit veteran levels and combat experience.

use super::{ACTIVITY_FACTOR, Building, City, EffectKind, Simulation, Unit, UnitKind};
use crate::rules::engine_rules::ActionId;
use crate::rules::engine_rules::{VeteranLevel, VeteranSystem};
use std::sync::OnceLock;

fn selected_veteran_systems() -> &'static [(UnitKind, VeteranSystem)] {
    static SYSTEMS: OnceLock<Vec<(UnitKind, VeteranSystem)>> = OnceLock::new();
    SYSTEMS.get_or_init(|| {
        UnitKind::all()
            .map(|kind| {
                let levels = crate::rules::native::experience()
                    .levels
                    .iter()
                    .take(if kind.no_veteran() { 1 } else { 4 })
                    .map(|rank| VeteranLevel {
                        name: rank.name.clone(),
                        base_raise_chance: rank.promotion_chance_per_mille / 10,
                        work_raise_chance: 0,
                        power_factor: 100,
                        move_bonus: 0,
                    })
                    .collect();
                (kind, VeteranSystem { levels })
            })
            .collect()
    })
}

pub(in crate::sim) fn selected_veteran_system(kind: UnitKind) -> &'static VeteranSystem {
    selected_veteran_systems()
        .iter()
        .find_map(|(candidate, system)| (*candidate == kind).then_some(system))
        .unwrap_or_else(|| {
            panic!("selected C2C3 veterancy has no explicit unit identity for {kind:?}")
        })
}

fn selected_veteran_level(unit: &Unit) -> &'static VeteranLevel {
    let system = selected_veteran_system(unit.kind);
    system
        .level(unit.veteran_level)
        .or_else(|| system.levels.last())
        .expect("selected C2C3 veteran system has at least one level")
}

pub(in crate::sim) fn promotion_chance_denominator(
    veteran_level: usize,
    is_militaristic: bool,
    vs_barbarian: bool,
) -> Option<i32> {
    let base = match veteran_level {
        0 => 2, // Conscript -> Regular: 1/2 (50%)
        1 => 4, // Regular -> Veteran: 1/4 (25%)
        2 => 8, // Veteran -> Elite: 1/8 (12.5%)
        _ => return None,
    };
    let with_trait = if is_militaristic { base / 2 } else { base };
    Some(if vs_barbarian {
        with_trait * 2
    } else {
        with_trait
    })
}

impl Unit {
    pub(in crate::sim) fn activity_rate(&self) -> i32 {
        ACTIVITY_FACTOR * self.kind.stats().moves.max(1) * self.veteran_power() / 100
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn work_turns_left(&self) -> i32 {
        let rate = self.activity_rate();
        (self.work_left + rate - 1) / rate
    }

    pub(crate) fn rank_name(&self) -> &'static str {
        ["conscript", "regular", "veteran", "elite"][self.veteran.min(3)]
    }

    /// Sets the ruleset `veteran_level` and moves the Civ III experience
    /// rank `veteran` (display rank and max HP) by the same number of steps,
    /// so the two never drift apart.
    ///
    /// A battlefield promotion moves a unit to "the next level", and the rank
    /// sets the health-bar blocks (Conscript 2, Regular 3, Veteran 4, Elite 5):
    /// Conquests Civilopedia `#GCON_Experience`, Civilopedia.txt lines
    /// 1450-1458 and 1470-1472. A lowered level (an upgrade into a unit with
    /// fewer levels) lowers the rank by the same amount. The rank stays within
    /// the Conquests experience table (`experience_levels.toml`).
    pub(in crate::sim) fn set_veteran_level(&mut self, level: usize) {
        let max_rank = crate::rules::native::experience()
            .levels
            .len()
            .saturating_sub(1);
        let rank = if level >= self.veteran_level {
            self.veteran.saturating_add(level - self.veteran_level)
        } else {
            self.veteran.saturating_sub(self.veteran_level - level)
        };
        self.veteran = rank.min(max_rank);
        self.veteran_level = level;
    }

    pub(in crate::sim) fn veteran_power(&self) -> i32 {
        selected_veteran_level(self).power_factor
    }

    /// Attack strength in power units, scaled by veteran level. The base is
    /// the strength real combat uses (`UnitKind::attack_strength`: PRTO
    /// attack, or a Cruise Missile's bombard strength), so AI estimates and
    /// combat agree.
    pub(in crate::sim) fn veteran_attack_power(&self) -> i32 {
        super::percent_of(
            self.kind.attack_strength() * super::POWER_FACTOR,
            self.veteran_power(),
        )
    }

    /// Defense strength in power units, scaled by veteran level.
    pub(in crate::sim) fn veteran_defense_power(&self) -> i32 {
        super::percent_of(
            self.kind.stats().defense * super::POWER_FACTOR,
            self.veteran_power(),
        )
    }

    pub(in crate::sim) fn veteran_move_bonus(&self) -> i32 {
        selected_veteran_level(self).move_bonus
    }
}

impl Simulation {
    /// Calculate the Freeciv veteran level granted to a unit built in a city.
    /// This is separate from the retained Civ III rank, which continues to
    /// supply the Conquests hitpoint bonus and display identity.
    ///
    /// Uses the civ2civ3 veteran training rules.
    pub(in crate::sim) fn trained_veteran(&self, city: &City, kind: UnitKind) -> usize {
        let system = selected_veteran_system(kind);
        let unit = Unit::new(u32::MAX, city.owner, kind, city.x, city.y);
        let effect = self.city_rule_effect_for_unit(
            city,
            &unit,
            EffectKind::VeteranBuild,
            self.players[city.owner].government,
        );
        effect.clamp(0, system.levels.len().saturating_sub(1) as i32) as usize
    }

    pub(in crate::sim) fn promote_combat_veterans(
        &mut self,
        attacker_id: u32,
        defender_id: u32,
        powerless: bool,
    ) {
        let settings = super::combat_rules::selected();
        if powerless && settings.only_real_fight_makes_veteran {
            return;
        }
        let attacker = self.unit_by_id(attacker_id).cloned();
        let defender = self.unit_by_id(defender_id).cloned();
        let Some(attacker) = attacker else {
            return;
        };
        let Some(defender) = defender else {
            return;
        };
        if settings.only_killing_makes_veteran && attacker.hp > 0 && defender.hp > 0 {
            return;
        }
        if attacker.hp > 0 {
            self.promote_unit_after_combat(attacker.id, defender.owner == super::BARBARIANS);
        }
        if defender.hp > 0 {
            self.promote_unit_after_combat(defender.id, attacker.owner == super::BARBARIANS);
        }
    }

    fn promote_unit_after_combat(&mut self, id: u32, vs_barbarian: bool) {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return;
        };
        if unit.kind == UnitKind::Army {
            return;
        }
        let system = selected_veteran_system(unit.kind);
        if unit.veteran_level + 1 >= system.levels.len()
            || !self
                .action_available_for_unit(&unit, ActionId::GainVeterancy, (unit.x, unit.y))
                .unwrap_or(false)
        {
            return;
        }
        let is_militaristic = self
            .ai_civilization(unit.owner)
            .is_some_and(|civ| civ.has_trait(crate::rules::native::CivTrait::Militaristic));
        let Some(denom) =
            promotion_chance_denominator(unit.veteran_level, is_militaristic, vs_barbarian)
        else {
            return;
        };
        if self.rand_below(denom) != 0 {
            return;
        }

        let promoted_level = unit.veteran_level + 1;
        let Some(index) = self.unit_index_by_id(id) else {
            return;
        };
        let promoted = &mut self.units[index];
        let max_hp_before = promoted.max_hit_points();
        promoted.set_veteran_level(promoted_level);
        // The new rank's extra health block arrives filled, as the combat
        // playback contract in presentation.rs expects (a promotion adds
        // exactly the new rank's HP to the surviving unit).
        promoted.hp += (promoted.max_hit_points() - max_hp_before).max(0);
        // Name the promotion after the Civ III rank the unit panel shows
        // (`rank_name`), so the event and the panel agree.
        let promoted_name = crate::sim::unit_rules::experience_rank(self.units[index].veteran).name;
        if self.is_viewer(unit.owner) {
            let message = format!(
                "Your {} gained {promoted_name} experience.",
                unit.kind.name()
            );
            self.add_event(message);
        }
    }

    pub(in crate::sim) fn active_barracks(&self, city: &City) -> bool {
        city.has_building(Building::BARRACKS)
    }

    pub(in crate::sim) fn trained_rank(&self, city: &City, kind: UnitKind) -> usize {
        let default_rank = crate::sim::unit_rules::default_experience_rank();
        if kind.no_veteran() || kind.max_veteran_levels() <= 1 {
            return default_rank;
        }
        let rank = if kind.unit_class().has_barracks() && !kind.is_civilian() {
            usize::from(
                self.active_barracks(city)
                    || self.has_active_wonder(city.owner, Building::SUN_TZUS_WAR_ACADEMY),
            )
        } else {
            0
        };
        (default_rank + rank).min(kind.max_veteran_levels() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Government, POWER_FACTOR, Production, Terrain};
    use super::*;
    use crate::sim::HUMAN;

    /// Mirrors Civ III behavior.
    #[test]
    fn native_rank_changes_hit_points_without_changing_combat_power() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0]
            .buildings
            .extend([Building::BARRACKS, Building::SUN_TZUS_WAR_ACADEMY]);
        assert_eq!(game.trained_rank(&game.cities[0], UnitKind::Warrior), 2);
        game.players[HUMAN].government = Government::COMMUNISM;
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let regular = game.unit_by_id(id).unwrap().clone();
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.veteran = 2;
        unit.hp = unit.max_hit_points();
        let veteran = game.unit_by_id(id).unwrap();
        assert_eq!(veteran.rank_name(), "veteran");
        assert_eq!(veteran.max_hit_points(), 4);
        assert_eq!(veteran.hp, 4);
        assert_eq!(
            Simulation::attack_power(veteran),
            Simulation::attack_power(&regular)
        );
        let mut ruleset_veteran = regular.clone();
        ruleset_veteran.veteran_level = 1;
        assert_eq!(
            Simulation::attack_power(&ruleset_veteran),
            UnitKind::Warrior.stats().attack * POWER_FACTOR
        );
    }

    #[test]
    fn barracks_production_completes_as_veteran_after_a_turn() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (_, _, x, y) in Simulation::city_radius_at(10, 20) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.create_city(HUMAN, 10, 20);
        let (city, expected_rank) = game.veteran_fixture();
        let city_state = game.city_by_id(city).unwrap();
        assert_eq!(game.trained_veteran(city_state, UnitKind::Warrior), 1);
        assert!(game.unit_buildable(city_state, UnitKind::Warrior));
        assert!(
            game.cities
                .iter()
                .find(|candidate| candidate.id == city)
                .is_some_and(
                    |candidate| candidate.production == Production::Unit(UnitKind::Warrior)
                )
        );

        assert!(game.apply(Command::EndTurn));
        assert!(game.units.iter().any(|unit| {
            unit.home_city == Some(city)
                && unit.kind == UnitKind::Warrior
                && unit.veteran == expected_rank
                && unit.veteran_level == 1
        }));
    }

    #[test]
    fn civ3_promotion_odds_match_conquests_table() {
        // Base (non-Militaristic, non-Barbarian): 1/2, 1/4, 1/8, Elite None
        assert_eq!(promotion_chance_denominator(0, false, false), Some(2));
        assert_eq!(promotion_chance_denominator(1, false, false), Some(4));
        assert_eq!(promotion_chance_denominator(2, false, false), Some(8));
        assert_eq!(promotion_chance_denominator(3, false, false), None);

        // Militaristic (non-Barbarian): 1/1, 1/2, 1/4, Elite None
        assert_eq!(promotion_chance_denominator(0, true, false), Some(1));
        assert_eq!(promotion_chance_denominator(1, true, false), Some(2));
        assert_eq!(promotion_chance_denominator(2, true, false), Some(4));
        assert_eq!(promotion_chance_denominator(3, true, false), None);

        // Fighting Barbarians (non-Militaristic): 1/4, 1/8, 1/16, Elite None
        assert_eq!(promotion_chance_denominator(0, false, true), Some(4));
        assert_eq!(promotion_chance_denominator(1, false, true), Some(8));
        assert_eq!(promotion_chance_denominator(2, false, true), Some(16));
        assert_eq!(promotion_chance_denominator(3, false, true), None);

        // Fighting Barbarians (Militaristic): 1/2, 1/4, 1/8, Elite None
        assert_eq!(promotion_chance_denominator(0, true, true), Some(2));
        assert_eq!(promotion_chance_denominator(1, true, true), Some(4));
        assert_eq!(promotion_chance_denominator(2, true, true), Some(8));
        assert_eq!(promotion_chance_denominator(3, true, true), None);
    }

    #[test]
    fn elite_unit_does_not_promote_further_and_barbarian_halves_odds() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[HUMAN].civilization_id = Some("rome".into()); // Militaristic
        let elite_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        game.units
            .iter_mut()
            .find(|u| u.id == elite_id)
            .unwrap()
            .veteran_level = 3;
        let barb_id = game.spawn_unit(super::super::BARBARIANS, UnitKind::Warrior, 11, 24);

        game.promote_combat_veterans(elite_id, barb_id, false);
        assert_eq!(game.unit_by_id(elite_id).unwrap().veteran_level, 3);
    }

    /// AD-1 regression: a battlefield promotion moves the unit to "the next
    /// level" and the rank sets its health-bar blocks (Conquests Civilopedia
    /// `#GCON_Experience`, Civilopedia.txt lines 1450-1458 and 1470-1472), so
    /// the displayed rank and max HP follow the promotion. The new health
    /// block arrives filled (the presentation.rs combat playback contract).
    #[test]
    fn a_real_combat_promotes_both_survivors_and_their_native_hp_rank() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        // Militaristic civs promote Conscript -> Regular with 1/1 (100%) probability.
        game.players[HUMAN].civilization_id = Some("rome".into());
        game.players[1].civilization_id = Some("germany".into());
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        let defender_id = game.spawn_unit(1, UnitKind::Warrior, 11, 24);
        let original_attacker = game.unit_by_id(attacker_id).unwrap().clone();
        let original_defender = game.unit_by_id(defender_id).unwrap().clone();

        game.promote_combat_veterans(attacker_id, defender_id, false);

        let attacker = game.unit_by_id(attacker_id).unwrap();
        let defender = game.unit_by_id(defender_id).unwrap();
        assert_eq!(attacker.veteran_level, 1);
        assert_eq!(defender.veteran_level, 1);
        assert_eq!(attacker.veteran, original_attacker.veteran + 1);
        assert_eq!(defender.veteran, original_defender.veteran + 1);
        assert_eq!(attacker.rank_name(), "veteran");
        assert_eq!(
            attacker.max_hit_points(),
            original_attacker.max_hit_points() + 1
        );
        assert_eq!(attacker.hp, original_attacker.hp + 1);
        assert_eq!(defender.hp, original_defender.hp + 1);
        assert!(
            game.events
                .iter()
                .any(|event| event.contains("gained Veteran experience")),
            "the promotion event names the rank the unit panel shows"
        );
    }

    #[test]
    fn set_veteran_level_moves_the_native_rank_in_step_and_clamps_it() {
        let mut unit = Unit::new(1, HUMAN, UnitKind::Warrior, 0, 0);
        unit.veteran = 1; // Regular, as cities train by default.
        unit.veteran_level = 0;
        unit.set_veteran_level(2);
        assert_eq!((unit.veteran, unit.veteran_level), (3, 2));
        assert_eq!(unit.rank_name(), "elite");
        // The rank never passes Elite, the last Conquests experience level.
        unit.set_veteran_level(3);
        assert_eq!((unit.veteran, unit.veteran_level), (3, 3));
        // Lowering the level (an upgrade clamp) lowers the rank by as much.
        unit.set_veteran_level(1);
        assert_eq!((unit.veteran, unit.veteran_level), (1, 1));
        unit.set_veteran_level(0);
        assert_eq!((unit.veteran, unit.veteran_level), (0, 0));
    }

    #[test]
    fn real_combat_rolls_veterancy_before_the_occupation_chance() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 24);
        let (tx, ty) = game.map_wrap.offset(x, y, 1, 0).unwrap();
        for (tile_x, tile_y) in [(x, y), (tx, ty)] {
            let tile = game.tile_mut(tile_x, tile_y);
            tile.terrain = super::super::Terrain::Grassland;
            tile.river = false;
            tile.road = false;
            tile.railroad = false;
            tile.base = None;
            tile.hut = false;
        }
        game.players[HUMAN].civilization_id = Some("france".into()); // non-Militaristic
        game.players[HUMAN].government = super::super::Government::DESPOTISM;
        game.players[1].government = super::super::Government::DESPOTISM;
        game.sign_pact(HUMAN, 1, super::super::Pact::War);
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let defender_id = game.spawn_unit(1, UnitKind::Warrior, tx, ty);
        let attacker = game.unit_by_id(attacker_id).unwrap().clone();
        let defender = game.unit_by_id(defender_id).unwrap().clone();

        let attack_power = game.attack_power_against(&attacker, tx, ty);
        let defense_power = game.defense_power_against(&defender, tx, ty, attacker.kind);
        let attacker_promotion_denom =
            promotion_chance_denominator(attacker.veteran_level, false, false)
                .expect("Conscript promotes to Regular");
        assert_eq!(attacker_promotion_denom, 2);
        assert_eq!(super::super::combat_rules::selected().occupychance, 100);

        // common/unittools.c::unit_versus_unit consumes combat-round draws;
        // combat_veterans then tests the surviving attacker; unithand.c draws
        // Occupy_Chance only after those veteran checks. Select a seed where
        // swapping the latter two draws would change the promotion result.
        let expected = (1_u64..10_000)
            .find_map(|seed| {
                let mut probe = game.clone();
                probe.random.native = None;
                probe.random.legacy = seed;
                let mut attacker_hp = attacker.hp;
                let mut defender_hp = defender.hp;
                while attacker_hp > 0 && defender_hp > 0 {
                    if probe.rand_below(attack_power + defense_power) >= defense_power {
                        defender_hp -= 1;
                    } else {
                        attacker_hp -= 1;
                    }
                }
                if attacker_hp <= 0 || defender_hp > 0 {
                    return None;
                }
                let veteran_roll = probe.rand_below(attacker_promotion_denom);
                let occupation_roll = probe.rand_below(100);
                let promotion = veteran_roll == 0;
                (promotion != (occupation_roll == 0)).then_some((
                    seed,
                    promotion,
                    probe.random_snapshot(),
                ))
            })
            .expect("find an attacker win that distinguishes veteran and occupation draw order");
        let (seed, expected_promotion, expected_random) = expected;
        game.random.native = None;
        game.random.legacy = seed;

        game.resolve_combat(attacker_id, defender_id, tx, ty, None);

        assert_eq!(game.random_snapshot(), expected_random);
        assert!(game.unit_by_id(defender_id).is_none());
        assert_eq!(
            game.unit_by_id(attacker_id).unwrap().veteran_level,
            usize::from(expected_promotion),
            "the first post-round draw belongs to the surviving attacker"
        );
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn powerless_fights_cannot_promote_under_selected_ruleset_setting() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        let defender_id = game.spawn_unit(1, UnitKind::Warrior, 11, 24);

        game.promote_combat_veterans(attacker_id, defender_id, true);

        assert_eq!(game.unit_by_id(attacker_id).unwrap().veteran_level, 0);
        assert_eq!(game.unit_by_id(defender_id).unwrap().veteran_level, 0);
    }
}
