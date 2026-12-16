//! Unit veteran levels and combat experience.

use crate::rules::engine_rules::ActionId;
use crate::rules::engine_rules::{VeteranLevel, VeteranSystem};
use crate::sim::UnitId;
use crate::sim::{ACTIVITY_FACTOR, Building, City, Simulation, Unit, UnitKind};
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
    // Built from `UnitKind::all()`, so the row index is the kind index.
    match selected_veteran_systems().get(kind.index()) {
        Some((candidate, system)) if *candidate == kind => system,
        _ => panic!("selected C2C3 veterancy has no explicit unit identity for {kind:?}"),
    }
}

/// The veteran level of a unit of `kind` at Civ III experience `rank`
/// (see [`UnitKind::veteran_level_for_rank`]).
pub(in crate::sim) fn level_for_rank(kind: UnitKind, rank: usize) -> usize {
    debug_assert_eq!(
        kind.max_veteran_levels(),
        selected_veteran_system(kind).levels.len()
    );
    kind.veteran_level_for_rank(rank)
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

    /// Sets the Civ III experience rank `veteran` (display rank and max HP)
    /// and derives the ruleset `veteran_level` from it through
    /// [`level_for_rank`], so the two never drift apart. The rank is the
    /// source of truth and stays within the Conquests experience table
    /// (`experience_levels.toml`). Hit points are left to the caller.
    ///
    /// The rank sets the health-bar blocks (Conscript 2, Regular 3, Veteran
    /// 4, Elite 5): Conquests Civilopedia `#GCON_Experience`, Civilopedia.txt
    /// lines 1450-1458 and 1470-1472.
    pub(in crate::sim) fn set_experience_rank(&mut self, rank: usize) {
        let max_rank = crate::rules::native::experience()
            .levels
            .len()
            .saturating_sub(1);
        self.veteran = rank.min(max_rank);
        self.veteran_level = level_for_rank(self.kind, self.veteran);
    }

    /// Re-derives `veteran_level` from the rank, for state written before the
    /// two shared one mapping (older saves).
    pub(in crate::sim) fn normalize_veteran_level(&mut self) {
        self.veteran_level = level_for_rank(self.kind, self.veteran);
    }

    pub(in crate::sim) fn veteran_power(&self) -> i32 {
        selected_veteran_level(self).power_factor
    }

    /// Attack strength in power units, scaled by veteran level. The base is
    /// the strength real combat uses (`UnitKind::attack_strength`: PRTO
    /// attack, or a Cruise Missile's bombard strength), so AI estimates and
    /// combat agree.
    pub(in crate::sim) fn veteran_attack_power(&self) -> i32 {
        crate::sim::percent_of(
            self.kind.attack_strength() * crate::sim::POWER_FACTOR,
            self.veteran_power(),
        )
    }

    /// Bombard strength (PRTO `bombard_strength`) in power units, scaled by
    /// veteran level like `veteran_attack_power`.
    pub(in crate::sim) fn veteran_bombard_power(&self) -> i32 {
        crate::sim::percent_of(
            self.kind.bombard_strength() * crate::sim::POWER_FACTOR,
            self.veteran_power(),
        )
    }

    /// Defense strength in power units, scaled by veteran level.
    pub(in crate::sim) fn veteran_defense_power(&self) -> i32 {
        crate::sim::percent_of(
            self.kind.stats().defense * crate::sim::POWER_FACTOR,
            self.veteran_power(),
        )
    }

    pub(in crate::sim) fn veteran_move_bonus(&self) -> i32 {
        selected_veteran_level(self).move_bonus
    }
}

impl Simulation {
    /// The promotion roll of a unit that has just killed another. After a
    /// failed roll its next win before its next turn promotes it outright.
    pub(in crate::sim) fn promote_unit_after_combat(&mut self, id: UnitId, vs_barbarian: bool) {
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
        let Some(index) = self.unit_index_by_id(id) else {
            return;
        };
        if !unit.promotion_due && self.rand_below(denom) != 0 {
            self.units[index].promotion_due = true;
            return;
        }
        let promoted = &mut self.units[index];
        let max_hp_before = promoted.max_hit_points();
        promoted.set_experience_rank(promoted.veteran + 1);
        // The new rank's extra health block arrives filled, as the combat
        // playback contract in presentation.rs expects (a promotion adds
        // exactly the new rank's HP to the surviving unit).
        promoted.hp += (promoted.max_hit_points() - max_hp_before).max(0);
        if let Some(army) = unit.transport.filter(|_| self.is_army_member(&unit)) {
            self.rebuild_army(army);
        }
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
        // conquests.biq BLDG "Sun Tzu's Art of War" `gain_on_continent` =
        // Barracks: every city its owner has on the wonder's continent acts
        // as having Barracks (veteran land units and full healing).
        city.has_building(Building::BARRACKS)
            || self.has_active_wonder_on_continent(
                city.owner,
                Building::SUN_TZUS_WAR_ACADEMY,
                city.x,
                city.y,
            )
    }

    /// Conquests BLDG veteran flags by PRTO class, also used by paid upgrades.
    pub(in crate::sim) fn has_training_facility(&self, city: &City, kind: UnitKind) -> bool {
        match kind.conquests_rule().unit_type {
            0 => self.active_barracks(city),
            1 => city.has_building(Building::HARBOR),
            2 => city.has_building(Building::AIRPORT),
            _ => false,
        }
    }

    pub(in crate::sim) fn trained_rank(&self, city: &City, kind: UnitKind) -> usize {
        let default_rank = crate::sim::unit_rules::default_experience_rank();
        if kind.no_veteran() || kind.max_veteran_levels() <= 1 {
            return default_rank;
        }
        let trains_veterans = !kind.is_civilian()
            && (kind.conquests_rule().unit_type != 0 || kind.unit_class().has_barracks())
            && self.has_training_facility(city, kind);
        let rank = usize::from(trains_veterans);
        (default_rank + rank).min(kind.max_veteran_levels() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::military::fight::round_odds;
    use crate::sim::{Command, Government, POWER_FACTOR, Production, Terrain};

    /// A captured unit keeps its rank, and its level follows that rank.
    #[test]
    fn captured_units_keep_rank_and_matching_level() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.set_experience_rank(3);
        let victim = unit.clone();
        let gained = game.transfer_unit(&victim, 1, None);
        let gained = game.unit_by_id(gained).unwrap();
        assert_eq!(
            (gained.veteran, gained.veteran_level),
            (3, level_for_rank(UnitKind::Warrior, 3))
        );
        assert_eq!(
            (gained.veteran, gained.veteran_level),
            (victim.veteran, victim.veteran_level)
        );
    }

    /// conquests.biq BLDG: a Harbor trains veteran ships and an Airport
    /// veteran aircraft; neither helps the other domain or land units.
    #[test]
    fn harbor_and_airport_train_veterans_in_their_own_domain() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        let regular = crate::sim::unit_rules::default_experience_rank();
        let city = game.cities[0].clone();
        for kind in [UnitKind::Galley, UnitKind::Fighter, UnitKind::Warrior] {
            assert_eq!(game.trained_rank(&city, kind), regular, "{kind:?}");
        }
        let mut harbor = city.clone();
        harbor.buildings.push(Building::HARBOR);
        assert_eq!(game.trained_rank(&harbor, UnitKind::Galley), regular + 1);
        assert_eq!(game.trained_rank(&harbor, UnitKind::Fighter), regular);
        assert_eq!(game.trained_rank(&harbor, UnitKind::Warrior), regular);
        let mut airport = city;
        airport.buildings.push(Building::AIRPORT);
        assert_eq!(game.trained_rank(&airport, UnitKind::Fighter), regular + 1);
        assert_eq!(game.trained_rank(&airport, UnitKind::Galley), regular);
        assert_eq!(game.trained_rank(&airport, UnitKind::Warrior), regular);
    }

    /// conquests.biq BLDG "Sun Tzu's Art of War" `gain_on_continent` = Barracks
    /// (tests/fixtures/civ3_building_records.json): veteran land units and full
    /// healing in the owner's cities on the wonder's continent only.
    #[test]
    fn sun_tzu_acts_as_barracks_on_its_continent_only() {
        let mut game = Simulation::flat_world(Terrain::Ocean);
        for (x0, x1) in [(2, 14), (20, 30)] {
            for x in x0..=x1 {
                for y in 20..=28 {
                    game.tile_mut(x, y).terrain = Terrain::Grassland;
                }
            }
        }
        for (x, y) in [(4, 24), (10, 24), (24, 24)] {
            game.create_city(HUMAN, x, y);
        }
        game.cities[0]
            .buildings
            .push(Building::SUN_TZUS_WAR_ACADEMY);
        let regular = crate::sim::unit_rules::default_experience_rank();
        let rank = |game: &Simulation, city: usize| {
            game.trained_rank(&game.cities[city], UnitKind::Warrior)
        };
        assert_eq!(rank(&game, 0), regular + 1);
        assert_eq!(rank(&game, 1), regular + 1);
        assert_eq!(rank(&game, 2), regular, "another continent");
        assert!(game.active_barracks(&game.cities[1]));
        assert!(!game.active_barracks(&game.cities[2]));
        // The wonder's effect needs an active wonder owned by the same player.
        game.cities[0].buildings.clear();
        assert_eq!(rank(&game, 1), regular);
    }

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
        unit.set_experience_rank(2);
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
        ruleset_veteran.set_experience_rank(3);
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
                && unit.veteran_level == expected_rank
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
    fn elite_unit_does_not_promote_further() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[HUMAN].civilization_id = Some("rome".into()); // Militaristic
        let elite_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        game.units
            .iter_mut()
            .find(|u| u.id == elite_id)
            .unwrap()
            .set_experience_rank(3);

        game.promote_unit_after_combat(elite_id, true);
        assert_eq!(game.unit_by_id(elite_id).unwrap().veteran_level, 3);
    }

    /// AD-1 regression: a battlefield promotion moves the unit to "the next
    /// level" and the rank sets its health-bar blocks (Conquests Civilopedia
    /// `#GCON_Experience`, Civilopedia.txt lines 1450-1458 and 1470-1472), so
    /// the displayed rank and max HP follow the promotion. The new health
    /// block arrives filled (the presentation.rs combat playback contract).
    #[test]
    fn a_promotion_raises_the_rank_and_fills_its_native_hit_point() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        // Militaristic civs promote Conscript -> Regular with 1/1 (100%) probability.
        game.players[HUMAN].civilization_id = Some("rome".into());
        game.players[1].civilization_id = Some("germany".into());
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        let defender_id = game.spawn_unit(1, UnitKind::Warrior, 11, 24);
        for unit in &mut game.units {
            unit.set_experience_rank(0);
            unit.hp = unit.max_hit_points();
        }
        let original_attacker = game.unit_by_id(attacker_id).unwrap().clone();
        let original_defender = game.unit_by_id(defender_id).unwrap().clone();

        game.promote_unit_after_combat(attacker_id, false);
        game.promote_unit_after_combat(defender_id, false);

        let attacker = game.unit_by_id(attacker_id).unwrap();
        let defender = game.unit_by_id(defender_id).unwrap();
        assert_eq!(attacker.veteran_level, 1);
        assert_eq!(defender.veteran_level, 1);
        assert_eq!(attacker.veteran, original_attacker.veteran + 1);
        assert_eq!(defender.veteran, original_defender.veteran + 1);
        assert_eq!(attacker.rank_name(), "regular");
        assert_eq!(
            attacker.max_hit_points(),
            original_attacker.max_hit_points() + 1
        );
        assert_eq!(attacker.hp, original_attacker.hp + 1);
        assert_eq!(defender.hp, original_defender.hp + 1);
        assert!(
            game.events
                .iter()
                .any(|event| event.contains("gained Regular experience")),
            "the promotion event names the rank the unit panel shows"
        );
    }

    /// AD-1: the rank is the source of truth and the level is
    /// `level_for_rank`, the Conquests rank index (Civilopedia
    /// `#GCON_Experience`; `experience_levels.toml`).
    #[test]
    fn set_experience_rank_sets_the_level_of_the_same_rank_and_clamps_it() {
        let mut unit = Unit::new(UnitId::new(1), HUMAN, UnitKind::Warrior, 0, 0);
        assert_eq!((unit.veteran, unit.veteran_level), (1, 1), "a Regular");
        unit.set_experience_rank(2);
        assert_eq!((unit.veteran, unit.veteran_level), (2, 2));
        assert_eq!(unit.rank_name(), "veteran");
        // The rank never passes Elite, the last Conquests experience level.
        unit.set_experience_rank(9);
        assert_eq!((unit.veteran, unit.veteran_level), (3, 3));
        assert_eq!(unit.rank_name(), "elite");
        unit.set_experience_rank(0);
        assert_eq!((unit.veteran, unit.veteran_level), (0, 0));

        let fixed = UnitKind::all()
            .find(|kind| kind.no_veteran() && kind.conquests_id().is_some())
            .expect("a Conquests unit that cannot gain ranks");
        let mut unit = Unit::new(UnitId::new(2), HUMAN, fixed, 0, 0);
        assert_eq!(unit.veteran_level, 0);
        unit.set_experience_rank(3);
        assert_eq!((unit.veteran, unit.veteran_level), (3, 0));
        for kind in UnitKind::all() {
            assert_eq!(
                kind.max_veteran_levels(),
                selected_veteran_system(kind).levels.len(),
                "{kind:?}"
            );
            let unit = Unit::new(UnitId::new(3), HUMAN, kind, 0, 0);
            assert_eq!(
                unit.veteran_level,
                level_for_rank(kind, unit.veteran),
                "{kind:?}"
            );
        }
    }

    /// Each rank rolls its own Conquests promotion odds: a city-built
    /// Regular 1/4, a drafted Conscript 1/2, a Veteran 1/8. A built Regular
    /// is elite, and so can produce a Great Leader, after two promotions.
    #[test]
    fn promotion_odds_and_elite_status_follow_the_displayed_rank() {
        let game = Simulation::new(crate::test_support::seeded_map());
        let mut unit = Unit::new(UnitId::new(1), HUMAN, UnitKind::Swordsman, 0, 0);
        assert_eq!(unit.rank_name(), "regular");
        assert_eq!(
            promotion_chance_denominator(unit.veteran_level, false, false),
            Some(4)
        );
        assert!(!game.unit_is_elite(&unit));
        unit.set_experience_rank(unit.veteran + 1);
        assert_eq!(
            promotion_chance_denominator(unit.veteran_level, false, false),
            Some(8)
        );
        assert!(!game.unit_is_elite(&unit));
        unit.set_experience_rank(unit.veteran + 1);
        assert_eq!(unit.rank_name(), "elite");
        assert!(game.unit_is_elite(&unit));
        assert_eq!(
            promotion_chance_denominator(unit.veteran_level, false, false),
            None
        );

        let mut conscript = Unit::new(UnitId::new(2), HUMAN, UnitKind::Swordsman, 0, 0);
        conscript.set_experience_rank(0);
        assert_eq!(
            promotion_chance_denominator(conscript.veteran_level, false, false),
            Some(2)
        );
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
            tile.terrain = crate::sim::Terrain::Grassland;
            tile.river = false;
            tile.road = false;
            tile.railroad = false;
            tile.base = None;
            tile.hut = false;
        }
        game.players[HUMAN].civilization_id = Some("france".into()); // non-Militaristic
        game.players[HUMAN].government = crate::sim::Government::DESPOTISM;
        game.players[1].government = crate::sim::Government::DESPOTISM;
        game.sign_pact(HUMAN, 1, crate::sim::Pact::War);
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let defender_id = game.spawn_unit(1, UnitKind::Warrior, tx, ty);
        for unit in &mut game.units {
            unit.set_experience_rank(0);
            unit.hp = unit.max_hit_points();
        }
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
                    if probe.rand_below(1024) >= round_odds(attack_power, defense_power) {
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

    #[test]
    fn a_failed_promotion_roll_makes_the_next_win_certain_until_the_next_turn() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[HUMAN].civilization_id = Some("france".into()); // non-Militaristic
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        let unit = |game: &Simulation| game.unit_by_id(id).unwrap().clone();
        while !unit(&game).promotion_due {
            game.units[0].set_experience_rank(1);
            game.promote_unit_after_combat(id, false);
        }
        assert_eq!(unit(&game).veteran, 1);
        let mut rested = game.clone();
        // The next win needs no roll, and the one after neither.
        let before = game.random_snapshot();
        game.promote_unit_after_combat(id, false);
        game.promote_unit_after_combat(id, false);
        assert_eq!(unit(&game).veteran, 3);
        assert_eq!(game.random_snapshot(), before);
        rested.restore_player_units(HUMAN);
        assert!(!unit(&rested).promotion_due);
    }

    #[test]
    fn powerless_fights_cannot_promote_under_selected_ruleset_setting() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let attacker_id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
        let defender_id = game.spawn_unit(1, UnitKind::Worker, 11, 24);
        game.units[0].promotion_due = true;
        game.resolve_combat(attacker_id, defender_id, 11, 24, None);
        assert!(game.unit_by_id(defender_id).is_none());
        let regular = crate::sim::unit_rules::default_experience_rank();
        assert_eq!(game.unit_by_id(attacker_id).unwrap().veteran, regular);
    }
}
