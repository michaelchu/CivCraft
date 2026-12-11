//! Zones of control: which tiles an enemy controls, and the one-hit-point
//! shot a controlling unit takes at a passing enemy.

use super::{MovementRules, OnceLock, Simulation, Terrain, Unit, UnitId, UnitKind};
use crate::sim::Base;

impl Simulation {
    pub(in crate::sim) fn under_foreign_control(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        observer: Option<usize>,
    ) -> bool {
        self.enemy_zoc_controls_tile(owner, x, y, observer)
    }

    pub(in crate::sim) fn enemy_zoc_controls_tile(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        observer: Option<usize>,
    ) -> bool {
        // The memo keeps two layers per owner: live, and the viewer's
        // observations. Another observer's view is not memoized.
        let visibility = match observer {
            None => Some(0),
            Some(seat) if self.is_viewer(seat) => Some(1),
            Some(_) => None,
        };
        if let Some(visibility) = visibility
            && self.ai.advisor_cache.active()
        {
            let index = self.map_wrap.index(x, y);
            if let Some(controlled) = self
                .ai
                .advisor_cache
                .memos()
                .zone_control(owner, visibility, index)
            {
                self.trace
                    .count_operation("movement.route_zoc_cache_hits", 1);
                return controlled;
            }
            self.trace
                .count_operation("movement.route_zoc_cache_misses", 1);
            let controlled = self.enemy_zoc_controls_tile_uncached(owner, x, y, observer);
            self.ai.advisor_cache.memos().remember_zone_control(
                owner,
                visibility,
                index,
                self.tiles.len(),
                controlled,
            );
            return controlled;
        }
        self.enemy_zoc_controls_tile_uncached(owner, x, y, observer)
    }

    fn enemy_zoc_controls_tile_uncached(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        observer: Option<usize>,
    ) -> bool {
        std::iter::once((x, y))
            .chain(self.map_wrap.eight_way_neighbors(x, y))
            .any(|(tx, ty)| {
                let tile = if let Some(seat) = observer {
                    self.observed_route_tile(seat, tx, ty)
                } else {
                    Some(self.live_route_tile(tx, ty))
                };
                let Some(tile) = tile else {
                    // The client ignores unknown terrain and units under fog.
                    return false;
                };
                if Self::terrain_has_no_zoc(tile.terrain) {
                    return false;
                }

                if tile
                    .city_owner
                    .is_some_and(|city_owner| !self.diplomacy.military_access(owner, city_owner))
                {
                    if let Some(seat) = observer {
                        // Freeciv exposes an occupied bit for visible enemy
                        // cities and assumes fogged cities are occupied. The
                        // app does not persist that bit, so recover only the
                        // boolean from a live stack when the city is visible.
                        return !self.seat_sees_at(seat, tx, ty)
                            || self.any_unit_at(tx, ty, |_| true);
                    }
                    return self.any_unit_at(tx, ty, |_| true);
                }

                // Freeciv can also source ZOC from extras and their owners.
                // CivCraft's tile model has no generic extra-owner or ZOC
                // extra collection, so those ruleset sources are not yet
                // representable here.
                self.any_unit_at(tx, ty, |unit| {
                    observer.is_none_or(|seat| self.unit_visible_to_seat(seat, unit))
                        && !self.diplomacy.military_access(owner, unit.owner)
                        && unit.transport.is_none()
                        && Self::unit_projects_zoc(unit.kind)
                })
            })
    }

    pub(in crate::sim) fn unit_projects_zoc(kind: UnitKind) -> bool {
        Self::unit_class_uses_zoc(kind) && !crate::sim::native_unit_rules::get(kind).has_no_zoc
    }

    pub(in crate::sim) fn terrain_has_no_zoc(terrain: Terrain) -> bool {
        const TERRAIN_COUNT: usize = Terrain::GrasslandShield as usize + 1;
        static NO_ZOC: [OnceLock<bool>; TERRAIN_COUNT] = [const { OnceLock::new() }; TERRAIN_COUNT];
        *NO_ZOC[terrain as usize].get_or_init(|| {
            match MovementRules::campaign()
                .terrain_has_flag(terrain, crate::sim::movement_rules::TerrainFlag::NoZoc)
            {
                Ok(flag) => flag,
                // Volcano has no C2C3 terrain record. Its movement-cost mapping
                // does not imply any other terrain flags.
                Err(crate::sim::movement_rules::MovementRulesError::UnsupportedTerrain(_)) => false,
                Err(error) => panic!("campaign C2C3 terrain NoZoc data is invalid: {error:?}"),
            }
        })
    }

    fn unit_class_uses_zoc(kind: UnitKind) -> bool {
        MovementRules::campaign_unit_movement_data(kind).1.zoc
    }

    pub(in crate::sim) fn unit_ignores_zoc(kind: UnitKind) -> bool {
        !Self::unit_class_uses_zoc(kind) || crate::sim::native_unit_rules::get(kind).ignores_zoc
    }

    /// Whether `unit` fires on passing enemies: a unit with the PRTO
    /// `zoneOfControl` flag, any military unit in a Fort or Fortress, or any
    /// military unit in a size 1-6 city with Walls. Community sources (Editor
    /// text, CivFanatics "Zones of Control"); owner decisions 2026-12-11.
    fn zoc_shooter_at(&self, unit: &Unit, mover_owner: usize, x: i32, y: i32) -> bool {
        if !self.at_war(unit.owner, mover_owner)
            || unit.transport.is_some()
            || unit.hp <= 0
            || !(unit.kind.is_military() || unit.kind.bombard_strength() > 0)
        {
            return false;
        }
        Self::unit_projects_zoc(unit.kind)
            || matches!(self.tile(x, y).base, Some(Base::Fort | Base::Fortress))
            || self.city_at(x, y).is_some_and(|city| {
                city.size <= ZOC_WALLED_CITY_MAX_SIZE
                    && city.has_building(crate::rules::Building::CITY_WALLS)
            })
    }

    /// The strongest hostile unit adjacent to `tile` that exerts a zone of
    /// control, with its strength (the higher of attack and bombard).
    fn strongest_zoc_shooter(&self, mover: &Unit, tile: (i32, i32)) -> Option<(UnitId, i32)> {
        self.map_wrap
            .eight_way_neighbors(tile.0, tile.1)
            .flat_map(|(sx, sy)| {
                self.tile_units_ordered(sx, sy)
                    .filter(move |unit| self.zoc_shooter_at(unit, mover.owner, sx, sy))
                    .map(|unit| {
                        (
                            unit.id,
                            unit.kind
                                .attack_strength()
                                .max(unit.kind.bombard_strength()),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .max_by_key(|&(id, strength)| (strength, std::cmp::Reverse(id)))
    }

    /// Civ III zone of control: a step from a tile next to an enemy shooter to
    /// another tile next to one never stops the mover, but the strongest
    /// shooter may cost it one hit point (never the last), with chance
    /// `A / (A + 16 * D)` on unmodified strengths (CivFanatics "Zones of
    /// Control", owner decision 2026-12-11). Freeciv's exemptions stay: a step
    /// into or out of the mover's own city, or onto an allied stack, is free.
    /// A mover with one hit point is exempt and draws no random number.
    /// Always returns true: the step is never stopped.
    pub(in crate::sim) fn resolve_zoc_attacks(&mut self, mover_id: UnitId, x: i32, y: i32) -> bool {
        let Some(mover) = self.unit_by_id(mover_id).cloned() else {
            return true;
        };
        let from = (mover.x, mover.y);
        if from == (x, y)
            || mover.hp <= 1
            || mover.transport.is_some()
            || Self::unit_ignores_zoc(mover.kind)
            || mover.kind.is_aircraft()
            || mover.kind.is_missile()
        {
            return true;
        }
        let own_city = |tile: (i32, i32)| {
            self.city_at(tile.0, tile.1)
                .is_some_and(|city| self.diplomacy.military_access(mover.owner, city.owner))
        };
        if own_city(from)
            || own_city((x, y))
            || self.any_unit_at(x, y, |other| {
                self.diplomacy.military_access(mover.owner, other.owner)
            })
        {
            return true;
        }
        // Both ends must lie in an enemy zone; any shooter adjacent to the
        // destination qualifies, the strongest one beside the origin fires.
        if self.strongest_zoc_shooter(&mover, (x, y)).is_none() {
            return true;
        }
        let Some((_, attack)) = self.strongest_zoc_shooter(&mover, from) else {
            return true;
        };
        let defense = if mover.kind == UnitKind::Army {
            self.army_combat_member(&mover, false)
                .map_or(0, |member| member.kind.stats().defense)
        } else {
            mover.kind.stats().defense
        };
        let total = attack + ZOC_DEFENSE_FACTOR * defense;
        if total > 0
            && self.rand_below(total) < attack
            && let Some(unit) = self.units.iter_mut().find(|unit| unit.id == mover_id)
        {
            unit.hp = (unit.hp - 1).max(1);
            self.sync_army_damage(mover_id);
        }
        true
    }
}

/// Civ III multiplies the mover's defence by 16 in the zone-of-control odds.
const ZOC_DEFENSE_FACTOR: i32 = 16;
/// Walls give their units a zone of control only in towns and cities up to
/// size 6 (community, secondhand).
const ZOC_WALLED_CITY_MAX_SIZE: i32 = 6;

#[cfg(test)]
mod tests {
    use crate::sim::{Base, Pact, Simulation, Terrain, UnitId, UnitKind};

    const HUMAN: usize = 0;
    const START: (i32, i32) = (10, 20);

    /// A war between the human and nation 1, a mover at `START`, its
    /// destination, and a tile beside both for a shooter.
    fn fixture() -> (Simulation, (i32, i32), (i32, i32)) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.sign_pact(HUMAN, 1, Pact::War);
        let dest = game
            .map_wrap
            .eight_way_neighbor(START.0, START.1, 2)
            .unwrap();
        let beside = game
            .map_wrap
            .eight_way_neighbor(START.0, START.1, 1)
            .unwrap();
        assert_eq!(
            game.map_wrap
                .step_distance(beside.0, beside.1, dest.0, dest.1),
            1
        );
        (game, dest, beside)
    }

    fn hp_after(game: &Simulation, seed: u32, mover: UnitId, dest: (i32, i32)) -> i32 {
        let mut candidate = game.clone();
        candidate.set_random_seed(seed);
        assert!(candidate.resolve_zoc_attacks(mover, dest.0, dest.1));
        candidate.unit_by_id(mover).unwrap().hp
    }

    #[test]
    fn a_zoc_hit_costs_one_hp_and_never_the_last() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, START.0, START.1);
        game.units.last_mut().unwrap().hp = 3;
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        let results: Vec<i32> = (1..=200)
            .map(|seed| hp_after(&game, seed, mover, dest))
            .collect();
        assert!(results.iter().all(|&hp| hp == 3 || hp == 2));
        assert!(results.contains(&2) && results.contains(&3));
        game.units.iter_mut().find(|u| u.id == mover).unwrap().hp = 2;
        assert!((1..=200).all(|seed| hp_after(&game, seed, mover, dest) >= 1));
    }

    #[test]
    fn a_one_hp_mover_draws_no_random_number() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, START.0, START.1);
        game.units.last_mut().unwrap().hp = 1;
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        let before = game.random_snapshot();
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before);
    }

    #[test]
    fn hit_chance_is_attack_over_attack_plus_sixteen_defense() {
        let (mut game, dest, beside) = fixture();
        // Cavalry attack 6 against Spearman defense 2: 6 / (6 + 32) = 15.8%.
        let mover = game.spawn_unit(HUMAN, UnitKind::Spearman, START.0, START.1);
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        let attack = i32::from(UnitKind::Cavalry.attack_strength() as i16);
        let defense = UnitKind::Spearman.stats().defense;
        let hp = game.unit_by_id(mover).unwrap().hp;
        let trials = 4000;
        let hits = (1..=trials)
            .filter(|&seed| hp_after(&game, seed, mover, dest) < hp)
            .count() as f64;
        let expected = f64::from(attack) / f64::from(attack + 16 * defense);
        assert!(
            (hits / trials as f64 - expected).abs() < 0.02,
            "{} vs {expected}",
            hits / trials as f64
        );
    }

    #[test]
    fn any_adjacent_shooter_exerts_and_the_strongest_fires() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, START.0, START.1);
        game.units.last_mut().unwrap().hp = 5;
        // Different shooters beside the origin and beside the destination.
        let far = game
            .map_wrap
            .eight_way_neighbors(dest.0, dest.1)
            .find(|&t| game.map_wrap.step_distance(t.0, t.1, START.0, START.1) == 2)
            .unwrap();
        game.spawn_unit(1, UnitKind::Cavalry, far.0, far.1);
        // Only the destination side is controlled: no shot, no draw.
        let before = game.random_snapshot();
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before);
        // A shooter beside the origin completes the zone: now it rolls.
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_ne!(game.random_snapshot(), before);
    }

    #[test]
    fn own_city_and_allied_stack_steps_roll_nothing() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, START.0, START.1);
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        let before = game.random_snapshot();
        game.spawn_unit(HUMAN, UnitKind::Worker, dest.0, dest.1);
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before, "allied stack");
        game.units.retain(|u| u.kind != UnitKind::Worker);
        game.create_city(HUMAN, dest.0, dest.1);
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before, "own city destination");
    }

    #[test]
    fn fortress_units_and_small_walled_cities_exert_zoc() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, START.0, START.1);
        game.spawn_unit(1, UnitKind::Warrior, beside.0, beside.1);
        let before = game.random_snapshot();
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(
            game.random_snapshot(),
            before,
            "plain warrior exerts nothing"
        );
        game.tile_mut(beside.0, beside.1).base = Some(Base::Fortress);
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_ne!(game.random_snapshot(), before, "fortress unit");

        game.tile_mut(beside.0, beside.1).base = None;
        game.create_city(1, beside.0, beside.1);
        let before = game.random_snapshot();
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before, "no walls");
        game.cities
            .last_mut()
            .unwrap()
            .buildings
            .push(crate::rules::Building::CITY_WALLS);
        game.cities.last_mut().unwrap().size = 6;
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_ne!(game.random_snapshot(), before, "size 6 walls");
        let after_walled = game.random_snapshot();
        game.cities.last_mut().unwrap().size = 7;
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), after_walled, "size 7 walls");
    }

    #[test]
    fn aircraft_are_exempt() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Fighter, START.0, START.1);
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        let before = game.random_snapshot();
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before);
    }
}
