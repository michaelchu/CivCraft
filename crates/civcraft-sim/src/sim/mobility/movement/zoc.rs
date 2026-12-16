//! Zones of control: which tiles an enemy controls, and the one-hit-point
//! shot a controlling unit takes at a passing enemy.

use super::{MovementRules, OnceLock, Simulation, Terrain, Unit, UnitId, UnitKind};
use crate::rules::Building;
use crate::rules::engine_rules::BombardDefense;
use crate::sim::Base;
use crate::sim::military::bombardment::same_domain;
use crate::sim::military::fight::{ODDS_SCALE, round_odds};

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

    /// The strength `unit` on (x, y) fires on a passing `mover` with, when it
    /// does: an armed unit at war with it, of its own land or sea kind, that
    /// sees it, and that has the PRTO `zoneOfControl` flag, is in an Army,
    /// stands in a Fort, Fortress or Barricade, or holds a town with Walls.
    fn zoc_strength(&self, unit: &Unit, mover: &Unit, x: i32, y: i32) -> Option<i32> {
        let bombard = if unit.kind.is_missile() {
            0
        } else {
            unit.kind.bombard_strength()
        };
        let strength = unit.kind.stats().attack.max(bombard);
        let in_army = self.is_army_member(unit);
        let controls = || {
            unit.kind.has_zone_of_control()
                || in_army
                || matches!(
                    self.tile(x, y).base,
                    Some(Base::Fort | Base::Fortress | Base::Barricade)
                )
                || self.city_at(x, y).is_some_and(|city| {
                    city.size <= crate::rules::native::economy().city.town_max_size
                        && city.has_building(Building::CITY_WALLS)
                })
        };
        (strength > 0
            && (unit.transport.is_none() || in_army)
            && self.at_war(unit.owner, mover.owner)
            && same_domain(unit.kind, mover.kind)
            && controls()
            && self.unit_is_visible_from_sources(unit.owner, mover))
        .then_some(strength)
    }

    /// The strength of the one shot a step from `from` to `to` draws: that of
    /// the strongest enemy on a tile next to both, a Coastal Fortress among
    /// them when a ship passes.
    fn zoc_shot(&self, mover: &Unit, from: (i32, i32), to: (i32, i32)) -> Option<i32> {
        self.map_wrap
            .eight_way_neighbors(from.0, from.1)
            .filter(|&(x, y)| {
                self.map_wrap
                    .eight_way_neighbors(to.0, to.1)
                    .any(|beside| beside == (x, y))
            })
            .filter_map(|(x, y)| {
                let units = self
                    .tile_units_ordered(x, y)
                    .filter_map(|unit| self.zoc_strength(unit, mover, x, y))
                    .max();
                let fortress = self
                    .city_at(x, y)
                    .is_some_and(|city| {
                        mover.kind.is_naval()
                            && self.at_war(city.owner, mover.owner)
                            && city.has_building(Building::COASTAL_DEFENSE)
                    })
                    .then_some(BombardDefense::CAMPAIGN.coastal_fortress_shot);
                units.max(fortress)
            })
            .max()
    }

    /// Civ III zone of control: a step on land, or on water, past an enemy
    /// next to both tiles draws one shot. It costs one hit point, never the
    /// last, with a chance of `A / (A + 16 * D)` on bare strengths. The step
    /// is never stopped. Aircraft, units without a defense and those on
    /// their last hit point draw none.
    pub(in crate::sim) fn resolve_zoc_attacks(&mut self, mover_id: UnitId, x: i32, y: i32) {
        let Some(mover) = self.unit_by_id(mover_id) else {
            return;
        };
        let from = (mover.x, mover.y);
        let water = |(x, y): (i32, i32)| self.tile(x, y).terrain.is_water();
        let defense = self.unit_defense_strength(mover);
        if from == (x, y)
            || mover.hp <= 1
            || defense <= 0
            || mover.transport.is_some()
            || mover.kind.is_aircraft()
            || water(from) != water((x, y))
        {
            return;
        }
        let Some(attack) = self.zoc_shot(mover, from, (x, y)) else {
            return;
        };
        if self.rand_below(ODDS_SCALE) >= round_odds(attack, ZOC_DEFENSE_FACTOR * defense)
            && let Some(unit) = self.units.iter_mut().find(|unit| unit.id == mover_id)
        {
            unit.hp -= 1;
            self.sync_army_damage(mover_id);
        }
    }
}

/// Civ III multiplies the mover's defense by 16 in the zone-of-control odds.
const ZOC_DEFENSE_FACTOR: i32 = 16;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Pact;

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
        candidate.resolve_zoc_attacks(mover, dest.0, dest.1);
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
    fn only_an_enemy_next_to_both_tiles_fires() {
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
        // Nor when another enemy stands beside the origin alone.
        let near = game
            .map_wrap
            .eight_way_neighbors(START.0, START.1)
            .find(|&t| game.map_wrap.step_distance(t.0, t.1, dest.0, dest.1) == 2)
            .unwrap();
        game.spawn_unit(1, UnitKind::Cavalry, near.0, near.1);
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_eq!(game.random_snapshot(), before);
        // One beside both fires.
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_ne!(game.random_snapshot(), before);
    }

    #[test]
    fn a_step_into_an_own_city_or_onto_a_friend_is_shot_at_too() {
        let (mut game, dest, beside) = fixture();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, START.0, START.1);
        game.spawn_unit(1, UnitKind::Cavalry, beside.0, beside.1);
        game.spawn_unit(HUMAN, UnitKind::Worker, dest.0, dest.1);
        game.create_city(HUMAN, dest.0, dest.1);
        let before = game.random_snapshot();
        game.resolve_zoc_attacks(mover, dest.0, dest.1);
        assert_ne!(game.random_snapshot(), before);
    }

    /// A Coastal Fortress hits a Frigate (defense 2) one time in five and a
    /// Destroyer (8) one in seventeen, and leaves land units alone.
    #[test]
    fn a_coastal_fortress_fires_on_a_passing_ship() {
        let mut game = Simulation::flat_world(Terrain::Coast);
        game.sign_pact(HUMAN, 1, Pact::War);
        let next = |direction| {
            game.map_wrap
                .eight_way_neighbor(START.0, START.1, direction)
                .unwrap()
        };
        let (dest, beside) = (next(2), next(1));
        game.tile_mut(beside.0, beside.1).terrain = Terrain::Grassland;
        game.create_city(1, beside.0, beside.1);
        let frigate = game.spawn_unit(HUMAN, UnitKind::Frigate, START.0, START.1);
        let shot =
            |game: &Simulation, ship| game.zoc_shot(game.unit_by_id(ship).unwrap(), START, dest);
        assert_eq!(shot(&game, frigate), None);
        game.cities
            .last_mut()
            .unwrap()
            .buildings
            .push(Building::COASTAL_DEFENSE);
        assert_eq!(shot(&game, frigate), Some(8));
        assert_eq!(round_odds(8, 16 * 2), 819); // 20.0%
        assert_eq!(round_odds(8, 16 * 8), 963); // 5.9%
        let hp = game.unit_by_id(frigate).unwrap().hp;
        let hits = (1..=4000)
            .filter(|&seed| hp_after(&game, seed, frigate, dest) < hp)
            .count();
        assert!((720..880).contains(&hits), "{hits}");
        // Ours lets our own ship pass.
        game.cities.last_mut().unwrap().owner = HUMAN;
        assert_eq!(shot(&game, frigate), None);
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
