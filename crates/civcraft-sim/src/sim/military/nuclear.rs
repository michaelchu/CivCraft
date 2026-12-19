//! Conquests city, unit and terrain outcomes for a nine-tile event.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::notifications::{NotificationCategory, NotificationPriority};
use crate::sim::state::deeds::Deed;
use crate::sim::state::war_damage::damage;
use crate::sim::{
    Building, Simulation, Unit, UnitKind, VisualEvent, lifecycle, military_observation,
    presentation,
};
/// Percent chance per disorder turn that a Nuclear Plant melts down.
const NUCLEAR_MELTDOWN_PERCENT: i32 = 10;

/// The launcher's classification of a known target, retained in the event log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum NuclearTarget {
    Origin,
    City,
    Tile,
}

impl NuclearTarget {
    fn trace_name(self) -> &'static str {
        match self {
            Self::Origin => "explode_nuclear",
            Self::City => "nuke_city",
            Self::Tile => "nuke_units",
        }
    }
}

impl Simulation {
    pub(in crate::sim) fn manhattan_project_completed(&self) -> bool {
        self.completed_wonders
            .contains(&Building::MANHATTAN_PROJECT)
    }

    pub(crate) fn can_begin_nuclear_strike(&self, unit: &Unit) -> bool {
        unit.owner < self.players.len() && unit.kind.is_nuclear_weapon()
    }

    pub fn can_launch_nuclear_strike_at(&self, unit: &Unit, x: i32, y: i32) -> bool {
        self.nuclear_target(unit, x, y).is_some()
    }

    /// Aim at a map square, independently of the units in the blast area.
    /// Civilopedia PRTO_ICBM gives global reach. Tactical range comes from PRTO.
    /// Known territory, diplomacy and in-place detonation are CivCraft policies.
    fn nuclear_target(&self, unit: &Unit, x: i32, y: i32) -> Option<NuclearTarget> {
        if !self.can_begin_nuclear_strike(unit)
            || !(0..self.map_wrap.width()).contains(&x)
            || !(0..self.map_wrap.height()).contains(&y)
            || !self.tile(x, y).known_by[unit.owner]
        {
            return None;
        }
        if (x, y) == (unit.x, unit.y) {
            return Some(NuclearTarget::Origin);
        }
        let range = unit.kind.bombard_range();
        let global = unit.kind == UnitKind::ICBM && range == 0;
        if unit.moves_left <= 0
            || (!global && self.map_wrap.step_distance(unit.x, unit.y, x, y) > range)
        {
            return None;
        }
        // Steam 0x5d2234 checks the city and 0x5d22c5 checks one unit.
        // Use only observed occupants. A hidden stack must not change a preview.
        let territory = self.known_tile_for(unit.owner, x, y)?.owner;
        let city = self.observed_city_owner(unit.owner, x, y);
        let occupant = self
            .tile_units_ordered(x, y)
            .find(|other| other.owner == unit.owner || self.unit_visible_to(unit.owner, other))
            .map(|other| other.owner);
        // CivCraft requires an existing war for strikes against a nation.
        // Unclaimed, empty land has no owner to check.
        if [city, occupant, territory]
            .into_iter()
            .flatten()
            .any(|owner| {
                owner == unit.owner || self.pact(unit.owner, owner) != crate::sim::Pact::War
            })
        {
            return None;
        }
        Some(if city.is_some() {
            NuclearTarget::City
        } else {
            NuclearTarget::Tile
        })
    }

    pub(in crate::sim) fn launch_nuclear_strike(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(unit) = self.units.iter().find(|unit| unit.id == id).cloned() else {
            return false;
        };
        let Some(action) = self.nuclear_target(&unit, x, y) else {
            return false;
        };
        self.nuclear_strike(&unit, action, x, y);
        true
    }

    fn nuclear_blast_tiles(&self, x: i32, y: i32) -> Vec<(i32, i32)> {
        // Recorded owner exception (Civ III): nuclear detonations affect the
        // full 3x3 square (ground zero plus all 8 Civ III compass neighbors).
        self.map_wrap
            .tiles_within_steps(x, y, 1)
            .into_iter()
            .map(|(tx, ty, _)| (tx, ty))
            .collect()
    }

    /// Removes `loss` citizens, which must leave the city at least one.
    pub(in crate::sim) fn reduce_city_by(&mut self, city_id: CityId, loss: i32) {
        let Some(index) = self.city_index_by_id(city_id) else {
            return;
        };
        if loss > 0 {
            self.apply_population_loss(index, loss);
            self.rebuild_city_ownership_for_city_event(city_id);
            self.arrange_city_event_workers(city_id);
        }
    }

    pub(in crate::sim) fn strip_improvements(&mut self, x: i32, y: i32) {
        let tile = self.tile_mut(x, y);
        tile.road = false;
        tile.railroad = false;
        tile.mine = false;
        tile.irrigation = false;
        tile.base = None;
    }

    /// Only the center rolls building losses. Other cities lose at most one citizen.
    fn apply_nuclear_city_damage(&mut self, city_id: CityId, center: bool) -> i32 {
        let Some(index) = self.city_index_by_id(city_id) else {
            return 0;
        };
        let size = self.cities[index].size;
        if !center {
            if size > 1 {
                self.reduce_city_by(city_id, 1);
            }
            return 0;
        }
        self.reduce_city_by(city_id, size / 2);

        let Some(index) = self.city_index_by_id(city_id) else {
            return 0;
        };
        let candidates: Vec<Building> = self.cities[index]
            .buildings
            .iter()
            .copied()
            .filter(|&building| {
                !matches!(
                    building,
                    Building::PALACE | Building::AQUEDUCT | Building::HOSPITAL
                ) && building.data().genus == crate::rules::Genus::Improvement
            })
            .collect();
        let mut destroyed = Vec::new();
        for building in candidates {
            if self.rand_below(2) == 0 {
                destroyed.push(building);
            }
        }
        if !destroyed.is_empty()
            && let Some(city) = self.cities.iter_mut().find(|city| city.id == city_id)
        {
            for &building in &destroyed {
                city.buildings.retain(|&current| current != building);
                city.forget_culture_building(building);
            }
        }
        destroyed.len() as i32
    }

    /// The nations other than its launcher that a nuclear weapon on (`x`,
    /// `y`) hits: those with a city, territory or units in the 3x3 blast.
    pub(in crate::sim) fn nuclear_victims(
        &self,
        weapon: &Unit,
        x: i32,
        y: i32,
    ) -> std::collections::BTreeSet<usize> {
        let mut victims = std::collections::BTreeSet::new();
        for (tx, ty) in self.nuclear_blast_tiles(x, y) {
            victims.extend(self.city_at(tx, ty).map(|city| city.owner));
            victims.extend(self.tile(tx, ty).owner);
            victims.extend(self.tile_units_ordered(tx, ty).map(|unit| unit.owner));
        }
        victims.remove(&weapon.owner);
        victims
    }

    /// One shared roll for the first eligible civilization (0x5c2697).
    fn nuclear_sdi_intercepts(&mut self, weapon: &Unit, x: i32, y: i32) -> Option<usize> {
        let defender = self
            .nuclear_victims(weapon, x, y)
            .into_iter()
            .find(|&owner| {
                self.cities
                    .iter()
                    .any(|city| city.owner == owner && city.has_building(Building::SDI_DEFENSE))
            })?;
        (self.rand_below(4) != 0).then_some(defender)
    }

    fn place_nuclear_fallout(&mut self, x: i32, y: i32) {
        // Recorded owner exception (Civ III): every non-water, non-city land
        // tile inside the 3x3 blast radius receives nuclear fallout and loses
        // its terrain improvements. Water tiles and surviving city centers do
        // not receive tile fallout.
        if self.tile(x, y).terrain.is_water() || self.city_at(x, y).is_some() {
            return;
        }
        self.strip_improvements(x, y);
        self.tile_mut(x, y).fallout = true;
    }

    /// Applies a nuclear blast to the center and eight neighbors: unit rolls, city
    /// damage and fallout. `credit` is the nation credited with the kills.
    /// Returns (units killed, cities hit, new fallout tiles).
    fn detonate_blast(&mut self, center: (i32, i32), credit: usize) -> (i32, i32, i32) {
        let mut casualties = 0;
        let mut cities_hit = 0;
        let mut fallout_tiles = 0;
        for (tx, ty) in self.nuclear_blast_tiles(center.0, center.1) {
            // 0x5c2c15–0x5c2d2d: a blast hitting an Airfield destroys every
            // air unit stationed there before the normal survival rolls.
            if self.tile(tx, ty).base == Some(crate::sim::Base::Airfield) {
                let air_ids = self
                    .units
                    .iter()
                    .filter(|unit| (unit.x, unit.y) == (tx, ty) && unit.kind.is_air_domain())
                    .map(|unit| unit.id)
                    .collect::<Vec<_>>();
                for unit_id in air_ids {
                    let before = self.units.len();
                    self.remove_units_with_cargo_because(
                        vec![unit_id],
                        lifecycle::UnitRemoval::Nuclear,
                    );
                    let removed = before.saturating_sub(self.units.len()) as i32;
                    casualties += removed;
                    self.nation_scores[credit].units_killed += removed;
                }
            }
            let unit_ids = self
                .units
                .iter()
                .filter(|unit| (unit.x, unit.y) == (tx, ty))
                .map(|unit| unit.id)
                .collect::<Vec<_>>();
            for unit_id in unit_ids {
                let Some(unit) = self.unit_by_id(unit_id) else {
                    continue;
                };
                if (unit.x, unit.y) != (tx, ty)
                    || unit.kind.is_nuclear_weapon()
                    || self.is_army_member(unit)
                {
                    continue;
                }
                let automatic = unit.kind.stats().defense <= 0
                    || (unit.kind.conquests_rule().unit_type <= 1 && unit.hp <= 1);
                if automatic || self.rand_below(3) != 0 {
                    let before = self.units.len();
                    self.remove_units_with_cargo_because(
                        vec![unit_id],
                        lifecycle::UnitRemoval::Nuclear,
                    );
                    let removed = before.saturating_sub(self.units.len()) as i32;
                    casualties += removed;
                    self.nation_scores[credit].units_killed += removed;
                } else if let Some(unit) = self.units.iter_mut().find(|u| u.id == unit_id) {
                    let damage = (unit.hp + 1) / 2;
                    unit.hp = (unit.hp - damage).max(1);
                    self.sync_army_damage(unit_id);
                }
            }
            if let Some(index) = self.city_index_at(tx, ty) {
                cities_hit += 1;
                let city_id = self.cities[index].id;
                self.apply_nuclear_city_damage(city_id, (tx, ty) == center);
            }
            // 0x5c31d9: the blast wears the land down as global warming does.
            self.degrade_tile(tx, ty);
            let had_fallout = self.tile(tx, ty).fallout;
            self.place_nuclear_fallout(tx, ty);
            if !had_fallout && self.tile(tx, ty).fallout {
                fallout_tiles += 1;
            }
        }
        (casualties, cities_hit, fallout_tiles)
    }

    /// Conquests `0x4bb970` (ENV-03): a Nuclear Plant in a city already in disorder
    /// has one chance in ten each turn of melting down. The city loses half its
    /// citizens, rounded down, and the land around it is polluted. Buildings,
    /// units and improvements are spared.
    pub(in crate::sim) fn check_nuclear_meltdown(&mut self, city_id: CityId) -> bool {
        self.check_nuclear_meltdown_at(city_id, NUCLEAR_MELTDOWN_PERCENT)
    }

    fn check_nuclear_meltdown_at(&mut self, city_id: CityId, percent: i32) -> bool {
        let Some(index) = self.city_index_by_id(city_id) else {
            return false;
        };
        let city = &self.cities[index];
        if !city.has_building(Building::NUCLEAR_PLANT) || city.anarchy == 0 {
            return false;
        }
        let (x, y, owner, name) = (city.x, city.y, city.owner, city.name.clone());
        let loss = city.size / 2;
        if self.rand_below(100) >= percent {
            return false;
        }
        self.climate.record_nuclear_event();
        self.reduce_city_by(city_id, loss);
        for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
            if !self.tile(nx, ny).terrain.is_water() && self.city_at(nx, ny).is_none() {
                self.tile_mut(nx, ny).pollution = true;
            }
        }
        self.refresh_visibility();
        // The owner is told; so is anyone who sees the city.
        if self.is_viewer(owner) || self.viewer_sees_at(x, y) {
            self.add_contextual_notification(
                format!("The Nuclear Plant in {name} has melted down!"),
                NotificationCategory::General,
                NotificationPriority::Important,
                Some(city_id),
                Some(owner),
            );
            self.caption_last_notice_at(x, y);
        }
        true
    }

    pub(in crate::sim) fn nuclear_strike(
        &mut self,
        weapon: &Unit,
        action: NuclearTarget,
        x: i32,
        y: i32,
    ) {
        let target_city = self.city_at(x, y).map(|city| (city.id, city.owner));
        let initial_target_owner = target_city
            .map(|(_, owner)| owner)
            .or_else(|| self.tile(x, y).owner)
            .or_else(|| {
                self.tile_units_ordered(x, y)
                    .find(|unit| unit.owner != weapon.owner)
                    .map(|unit| unit.owner)
            });
        if let Some(defending_city_owner) = self.nuclear_sdi_intercepts(weapon, x, y) {
            self.publish_visual_event(VisualEvent::AirMission(Box::new(
                presentation::AirMissionVisual {
                    aircraft: weapon.clone(),
                    from: (weapon.x, weapon.y),
                    to: (x, y),
                    kind: presentation::AirMissionVisualKind::NuclearStrike {
                        intercepted_by_sdi: true,
                    },
                },
            )));
            self.remove_units_with_cargo_because(vec![weapon.id], lifecycle::UnitRemoval::Combat);
            self.add_event("SDI Defense intercepted the incoming nuclear attack.");
            if self.is_viewer(weapon.owner) {
                self.in_script_words("OURNUKEFAILED", &[]);
            } else if self.is_viewer(defending_city_owner) {
                self.in_script_words(
                    "THEIRNUKEFAILEDBYUS",
                    &[("$CIVADJ0", self.civilization_adjective(weapon.owner))],
                );
            } else if self.viewer_knows(weapon.owner) && self.viewer_knows(defending_city_owner) {
                self.in_script_words(
                    "THEIRNUKEFAILEDBYOTHERS",
                    &[
                        ("$CIVADJ0", self.civilization_adjective(weapon.owner)),
                        (
                            "$CIVADJ1",
                            self.civilization_adjective(defending_city_owner),
                        ),
                    ],
                );
            }
            self.caption_last_notice_at(x, y);
            if self
                .trace
                .wants::<military_observation::NuclearStrikeEvent>()
            {
                self.trace_nuclear_strike(military_observation::NuclearStrikeEvent {
                    city_id: target_city.map(|(id, _)| id),
                    target_owner: initial_target_owner.or(Some(defending_city_owner)),
                    intercepted_by_sdi: Some(defending_city_owner),
                    ..military_observation::NuclearStrikeEvent::new(
                        weapon,
                        action.trace_name(),
                        (x, y),
                    )
                });
            }
            return;
        }

        self.publish_visual_event(VisualEvent::AirMission(Box::new(
            presentation::AirMissionVisual {
                aircraft: weapon.clone(),
                from: (weapon.x, weapon.y),
                to: (x, y),
                kind: presentation::AirMissionVisualKind::NuclearStrike {
                    intercepted_by_sdi: false,
                },
            },
        )));

        self.remove_units_with_cargo_because(vec![weapon.id], lifecycle::UnitRemoval::Expended);

        let victims = self.nuclear_victims(weapon, x, y);
        let mut appalled = Vec::new();
        for other in 0..self.players.len() {
            if victims.contains(&other) {
                self.diplomacy.remember(other, weapon.owner, Deed::NukedUs);
                self.diplomacy.remember(other, weapon.owner, Deed::Attacked);
            } else if self.player_alive(other)
                && !victims
                    .iter()
                    .any(|&victim| self.diplomatic_at_war(other, victim))
            {
                self.diplomacy
                    .remember(other, weapon.owner, Deed::NukedOthers);
                appalled.push(other);
            }
        }
        for victim in victims {
            self.diplomacy
                .record_war_damage(weapon.owner, victim, damage::NUCLEAR_STRIKE);
        }

        self.climate.record_nuclear_event();
        let (casualties, cities_hit, fallout_tiles) = self.detonate_blast((x, y), weapon.owner);
        self.refresh_visibility();
        for witness in appalled {
            self.provoke(witness, weapon.owner);
        }
        self.check_game_over_by(&[weapon.owner]);
        // Civ III's script.txt has no line for a nuke that goes off: the
        // blast speaks for itself, so no turn message is written.
        if self
            .trace
            .wants::<military_observation::NuclearStrikeEvent>()
        {
            self.trace_nuclear_strike(military_observation::NuclearStrikeEvent {
                city_id: target_city.map(|(id, _)| id),
                target_owner: initial_target_owner,
                units_killed: casualties,
                cities_hit: cities_hit as usize,
                fallout_tiles: fallout_tiles as usize,
                ..military_observation::NuclearStrikeEvent::new(weapon, action.trace_name(), (x, y))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::GameRng;
    use crate::sim::UnitId;
    use crate::sim::{City, Command, HUMAN, MOVE_FRAGMENTS, Pact, Tech, Terrain};

    fn nuclear_game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        for tile in &mut game.tiles {
            tile.owner = None;
            tile.terrain = Terrain::Grassland;
            tile.fallout = false;
        }
        game
    }

    fn make_nuke(game: &mut Simulation, x: i32, y: i32) -> UnitId {
        game.tile_mut(x, y).known_by.set(HUMAN, true);
        game.spawn_unit(HUMAN, UnitKind::TacticalNuke, x, y)
    }

    #[test]
    fn tactical_nuke_uses_source_technology_and_movement_rules() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[HUMAN].known.push(Tech::SPACE_FLIGHT);
        assert!(!game.unit_available(HUMAN, UnitKind::TacticalNuke));
        game.completed_wonders.push(Building::MANHATTAN_PROJECT);
        assert!(game.unit_available(HUMAN, UnitKind::TacticalNuke));
        let unit = game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::TacticalNuke, 10, 20);
        assert_eq!(
            game.unit_move_rate(&unit),
            UnitKind::TacticalNuke.stats().moves * MOVE_FRAGMENTS
        );
    }

    #[test]
    fn nuclear_launch_checks_range_war_and_movement_independently_of_stack() {
        let mut game = nuclear_game();
        let (x, y) = (10, 20);
        game.sign_pact(HUMAN, 1, Pact::War);
        let nuke = make_nuke(&mut game, x, y);
        let unit = game.unit_by_id(nuke).unwrap().clone();
        assert!(game.can_launch_nuclear_strike_at(&unit, x, y));

        let adjacent_city = game.map_wrap.eight_way_offset(x, y, 2, 0).unwrap();
        game.create_city(1, adjacent_city.0, adjacent_city.1);
        game.tile_mut(adjacent_city.0, adjacent_city.1)
            .known_by
            .set(HUMAN, true);
        let city_nuke = game.unit_by_id(nuke).unwrap().clone();
        assert!(game.can_launch_nuclear_strike_at(&city_nuke, adjacent_city.0, adjacent_city.1));

        let mut spent = city_nuke.clone();
        spent.moves_left = 0;
        assert!(!game.can_launch_nuclear_strike_at(&spent, adjacent_city.0, adjacent_city.1));
        assert!(game.can_launch_nuclear_strike_at(&spent, x, y));
        game.sign_pact(HUMAN, 1, Pact::Peace);
        assert!(!game.can_launch_nuclear_strike_at(&city_nuke, adjacent_city.0, adjacent_city.1));
        game.sign_pact(HUMAN, 1, Pact::War);
        let empty_units_tile = game.map_wrap.eight_way_offset(x, y, 0, 2).unwrap();
        game.tile_mut(empty_units_tile.0, empty_units_tile.1).owner = Some(1);
        game.tile_mut(empty_units_tile.0, empty_units_tile.1)
            .known_by
            .set(HUMAN, true);
        let empty_stack_nuke = game.unit_by_id(nuke).unwrap().clone();
        assert!(
            game.can_launch_nuclear_strike_at(
                &empty_stack_nuke,
                empty_units_tile.0,
                empty_units_tile.1
            ),
            "an empty enemy tile is a legal target"
        );

        let adjacent_units = game.map_wrap.eight_way_offset(x, y, -2, 0).unwrap();
        game.tile_mut(adjacent_units.0, adjacent_units.1).owner = Some(1);
        game.tile_mut(adjacent_units.0, adjacent_units.1)
            .known_by
            .set(HUMAN, true);
        game.spawn_unit(1, UnitKind::Warrior, adjacent_units.0, adjacent_units.1);
        let units_nuke = game.unit_by_id(nuke).unwrap().clone();
        assert!(game.can_launch_nuclear_strike_at(&units_nuke, adjacent_units.0, adjacent_units.1));

        let mixed_stack = game.map_wrap.eight_way_offset(x, y, 1, -1).unwrap();
        game.set_viewer_view_at(mixed_stack.0, mixed_stack.1, true, true);
        game.tile_mut(mixed_stack.0, mixed_stack.1).owner = Some(1);
        game.tile_mut(mixed_stack.0, mixed_stack.1)
            .known_by
            .set(HUMAN, true);
        game.spawn_unit(1, UnitKind::Warrior, mixed_stack.0, mixed_stack.1);
        game.spawn_unit(1, UnitKind::Fighter, mixed_stack.0, mixed_stack.1);
        let mixed_stack_nuke = game.unit_by_id(nuke).unwrap().clone();
        assert!(
            game.can_launch_nuclear_strike_at(&mixed_stack_nuke, mixed_stack.0, mixed_stack.1),
            "aircraft cannot shield the tile from an area strike"
        );

        let width = game.map_wrap.width();
        let edge = ((x - 6).rem_euclid(width), y);
        let beyond = ((x - 7).rem_euclid(width), y);
        for (tx, ty) in [edge, beyond] {
            game.create_city(1, tx, ty);
        }
        game.spawn_unit(HUMAN, UnitKind::Warrior, beyond.0, y + 1);
        game.refresh_visibility();
        assert_eq!(game.observed_city_owner(HUMAN, beyond.0, beyond.1), Some(1));
        assert!(!game.apply(Command::NuclearStrike(nuke, beyond.0, beyond.1)));
        assert!(game.apply(Command::NuclearStrike(nuke, edge.0, edge.1)));
        assert!(game.unit_by_id(nuke).is_none());
    }

    #[test]
    fn unclaimed_ground_is_targetable_but_a_friendly_unit_blocks_it() {
        let mut game = nuclear_game();
        let id = make_nuke(&mut game, 10, 20);
        let unit = game.unit_by_id(id).unwrap().clone();
        let (x, y) = (12, 20);
        game.tile_mut(x, y).known_by.set(HUMAN, true);
        game.set_viewer_view_at(x, y, true, true);
        assert_eq!(game.nuclear_target(&unit, x, y), Some(NuclearTarget::Tile));
        game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        assert!(!game.can_launch_nuclear_strike_at(&unit, x, y));
        assert!(!game.apply(Command::NuclearStrike(id, x, y)));
        assert!(game.unit_by_id(id).is_some());
    }

    #[test]
    fn a_hidden_fighter_cannot_reveal_itself_by_blocking_a_strike() {
        let mut game = nuclear_game();
        game.sign_pact(HUMAN, 1, Pact::War);
        let id = make_nuke(&mut game, 10, 20);
        let (x, y) = (12, 20);
        game.tile_mut(x, y).owner = Some(1);
        game.tile_mut(x, y).known_by.set(HUMAN, true);
        game.observed_map = Default::default();
        game.set_viewer_view_at(x, y, true, false);
        let mut seen = vec![vec![false; game.tiles.len()]; game.players.len()];
        seen[HUMAN][game.map_wrap.index(x, y)] = true;
        game.remember_render_map(&seen);
        game.spawn_unit(1, UnitKind::Warrior, x, y);
        let unit = game.unit_by_id(id).unwrap().clone();
        assert_eq!(game.nuclear_target(&unit, x, y), Some(NuclearTarget::Tile));
        game.spawn_unit(1, UnitKind::Fighter, x, y);
        game.set_viewer_visible_at(x, y, false);
        assert_eq!(game.nuclear_target(&unit, x, y), Some(NuclearTarget::Tile));
        assert!(game.apply(Command::NuclearStrike(id, x, y)));
        assert!(game.tile(x, y).fallout);
    }

    #[test]
    fn icbm_can_launch_across_the_map_for_player_and_ai() {
        for ai in [false, true] {
            let mut game = nuclear_game();
            let owner = if ai { 1 } else { HUMAN };
            let enemy = if ai { HUMAN } else { 1 };
            let target = (game.map_wrap.width() / 2, game.map_wrap.height() - 2);
            game.create_city(enemy, target.0, target.1);
            game.sign_pact(owner, enemy, Pact::War);
            let id = game.spawn_unit(owner, UnitKind::ICBM, 0, 2);
            let watch = game.spawn_unit(owner, UnitKind::Warrior, target.0, target.1 - 1);
            game.refresh_visibility();
            assert_eq!(
                game.observed_city_owner(owner, target.0, target.1),
                Some(enemy)
            );
            if ai {
                // Not with its own soldier beside the city.
                game.hold_scenario_attitude(owner, enemy, game.attitude_limit());
                game.run_ai_nuclear_strike(id);
                assert!(game.unit_by_id(id).is_some());
                game.hold_scenario_attitude(owner, enemy, 0);
                game.remove_units_with_cargo(vec![watch]);
                // Only against those it hates, or who used such weapons.
                game.run_ai_nuclear_strike(id);
                assert!(game.unit_by_id(id).is_some());
                game.hold_scenario_attitude(owner, enemy, game.attitude_limit());
                game.run_ai_nuclear_strike(id);
            } else {
                assert!(game.apply(Command::NuclearStrike(id, target.0, target.1)));
            }
            assert!(game.unit_by_id(id).is_none());
        }
    }

    #[test]
    fn nuclear_action_selection_uses_remembered_city_state() {
        let mut game = nuclear_game();
        game.observed_map = Default::default();
        let (x, y) = (10, 20);
        game.sign_pact(HUMAN, 1, Pact::War);
        let nuke = make_nuke(&mut game, x, y);
        let unit = game.unit_by_id(nuke).unwrap().clone();
        let target = game.map_wrap.eight_way_offset(x, y, 2, 0).unwrap();

        // The remembered tile belongs to the enemy but contains no known city.
        // A city is added at the same position after the observation, hidden
        // from the actor. The live site must not change the selected action.
        let target_index = game.map_wrap.index(target.0, target.1);
        let tile = game.tile_mut(target.0, target.1);
        tile.owner = Some(1);
        tile.known_by.set(HUMAN, true);
        game.set_viewer_view_at(target.0, target.1, true, false);
        let mut remembered = vec![vec![false; game.tiles.len()]; game.players.len()];
        remembered[HUMAN][target_index] = true;
        game.remember_render_map(&remembered);

        game.cities.push(City::new(
            CityId::new(10_000),
            1,
            target.0,
            target.1,
            "Hidden City".to_owned(),
            game.turn,
        ));
        game.set_viewer_visible_at(target.0, target.1, false);
        assert!(
            game.observed_city_owner(HUMAN, target.0, target.1)
                .is_none()
        );
        assert_eq!(
            game.nuclear_target(&unit, target.0, target.1),
            Some(NuclearTarget::Tile)
        );
        assert!(game.can_launch_nuclear_strike_at(&unit, target.0, target.1));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn fallout_uses_the_blast_square_without_sampling_a_city_radius() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        let rng = game.random_snapshot();
        for terrain in [
            Terrain::Sea,
            Terrain::Lake,
            Terrain::Coast,
            Terrain::Ocean,
            Terrain::Volcano,
            Terrain::Grassland,
        ] {
            game.tile_mut(11, 20).terrain = terrain;
            game.tile_mut(11, 20).fallout = false;
            game.place_nuclear_fallout(11, 20);
            assert_eq!(
                game.tile(11, 20).fallout,
                !terrain.is_water(),
                "{terrain:?}"
            );
        }
        game.place_nuclear_fallout(10, 20);
        assert!(!game.tile(10, 20).fallout);
        assert_eq!(rng, game.random_snapshot());
    }

    #[test]
    fn native_nuclear_blast_covers_full_three_by_three_square() {
        let game = nuclear_game();
        let (x, y) = (10, 20);
        let affected = game.nuclear_blast_tiles(x, y);
        assert_eq!(affected.len(), 9);
        assert!(affected.contains(&(x, y)));
        assert!(
            affected
                .iter()
                .all(|&(tx, ty)| game.map_wrap.step_distance(x, y, tx, ty) <= 1)
        );
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_nuke_halves_population_kills_or_redlines_units_destroys_half_improvements_and_pollutes_3x3()
     {
        let mut game = nuclear_game();
        let (x, y) = (10, 20);
        game.create_city(HUMAN, x, y);
        let city_index = game.city_index_at(x, y).unwrap();
        game.cities[city_index].size = 10;
        game.cities[city_index].food = 100;
        // Palace, Great Wonder, Small Wonder must always survive; regular
        // improvements each roll 50% destruction.
        game.cities[city_index].buildings.extend([
            Building::PALACE,
            Building::GREAT_LIBRARY,
            Building::PENTAGON,
            Building::BARRACKS,
            Building::TEMPLE,
            Building::MARKETPLACE,
            Building::LIBRARY,
            Building::UNIVERSITY,
            Building::BANK,
            Building::FACTORY,
            Building::CATHEDRAL,
        ]);
        let nearby = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
        game.tile_mut(nearby.0, nearby.1).owner = Some(HUMAN);
        game.tile_mut(nearby.0, nearby.1).road = true;
        game.tile_mut(nearby.0, nearby.1).mine = true;
        let ocean = game.map_wrap.eight_way_neighbor(x, y, 6).unwrap();
        game.tile_mut(ocean.0, ocean.1).terrain = Terrain::Ocean;
        let coast = game.map_wrap.eight_way_neighbor(x, y, 0).unwrap();
        game.tile_mut(coast.0, coast.1).terrain = Terrain::Coast;
        let nuke = make_nuke(&mut game, x, y);
        let mut tracked_units = Vec::new();
        for _ in 0..10 {
            let id = game.spawn_unit(HUMAN, UnitKind::Infantry, x, y);
            game.units.iter_mut().find(|u| u.id == id).unwrap().hp = 4;
            tracked_units.push(id);
        }
        let exposed = game.spawn_unit(HUMAN, UnitKind::Infantry, nearby.0, nearby.1);
        game.units.iter_mut().find(|u| u.id == exposed).unwrap().hp = 4;
        tracked_units.push(exposed);
        game.random.native = Some(GameRng::new(87));

        let blast_tiles = game.nuclear_blast_tiles(x, y);
        assert_eq!(blast_tiles.len(), 9);
        assert!(game.apply(Command::NuclearStrike(nuke, x, y)));
        assert_eq!(game.cities[city_index].size, 5);
        assert_eq!(
            game.cities[city_index].food, 0,
            "without a Granary a smaller size class keeps no food"
        );
        // Palace, Great Wonder, and Small Wonder always survive.
        let city = &game.cities[city_index];
        assert!(city.has_building(Building::PALACE));
        assert!(city.has_building(Building::GREAT_LIBRARY));
        assert!(city.has_building(Building::PENTAGON));
        let remaining_regular = city
            .buildings
            .iter()
            .filter(|b| {
                **b != Building::PALACE && b.data().genus == crate::rules::Genus::Improvement
            })
            .count();
        assert!(
            remaining_regular < 8,
            "expected some regular improvements destroyed by 50% roll; remaining={remaining_regular}"
        );
        // Ordinary defenders survive one roll in three; any survivor is halved from 4 HP -> 2 HP.
        let mut killed = 0;
        let mut survived = 0;
        for id in tracked_units {
            if let Some(u) = game.unit_by_id(id) {
                survived += 1;
                assert_eq!(u.hp, 2, "surviving 4-HP unit should lose half its HP");
            } else {
                killed += 1;
            }
        }
        assert!(
            killed > 0 && survived > 0,
            "expected mixed unit kills ({killed}) and survivors ({survived})"
        );
        // Every non-water, non-city tile in the 3x3 gets fallout; water tiles
        // (both Coast and Ocean) and the surviving city center stay clear.
        for (tx, ty) in blast_tiles {
            let expected_fallout = (tx, ty) != (x, y) && (tx, ty) != ocean && (tx, ty) != coast;
            assert_eq!(
                game.tile(tx, ty).fallout,
                expected_fallout,
                "tile ({tx}, {ty}) fallout mismatch"
            );
        }
        assert!(!game.tile(nearby.0, nearby.1).road);
        assert!(!game.tile(nearby.0, nearby.1).mine);
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_nuclear_strike_never_razes_a_size_one_city() {
        let mut game = nuclear_game();
        game.create_city(HUMAN, 10, 20);
        let city_id = game.cities[0].id;
        game.cities[0].size = 1;
        game.players[HUMAN].gold = 0;

        game.apply_nuclear_city_damage(city_id, true);

        let city = game
            .city_by_id(city_id)
            .expect("Civ III nukes never raze cities");
        assert_eq!(city.size, 1);
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_sdi_small_wonder_uses_one_shared_three_in_four_roll() {
        // Place SDI Defense in a distant city (15 tiles away from the target)
        // belonging to civ 1; it still protects civ 1's target city.
        let mut icbm_intercepts = 0;
        let mut tact_intercepts = 0;
        let trials = 400;
        let base = nuclear_game();
        for seed in 0..trials {
            for (kind, counter) in [
                (UnitKind::ICBM, &mut icbm_intercepts),
                (UnitKind::TacticalNuke, &mut tact_intercepts),
            ] {
                let mut game = base.clone();
                let target = (10, 20);
                let distant_sdi = (25, 20);
                game.sign_pact(HUMAN, 1, Pact::War);
                game.create_city(1, target.0, target.1);
                game.create_city(1, distant_sdi.0, distant_sdi.1);
                let sdi_index = game.city_index_at(distant_sdi.0, distant_sdi.1).unwrap();
                game.cities[sdi_index].buildings.push(Building::SDI_DEFENSE);
                let weapon = Unit::new(UnitId::new(99), HUMAN, kind, 10, 20);
                game.random.native = Some(GameRng::new(seed + 1));
                if game.nuclear_sdi_intercepts(&weapon, target.0, target.1) == Some(1) {
                    *counter += 1;
                }
            }
        }
        assert!((250..=350).contains(&icbm_intercepts));
        assert_eq!(tact_intercepts, icbm_intercepts);
    }

    #[test]
    fn only_the_center_city_loses_half_its_people_and_rolls_for_buildings() {
        let mut game = nuclear_game();
        game.create_city(HUMAN, 10, 20);
        let id = game.cities[0].id;
        game.cities[0].size = 7;
        game.cities[0]
            .buildings
            .extend([Building::AQUEDUCT, Building::HOSPITAL, Building::TEMPLE]);
        game.apply_nuclear_city_damage(id, false);
        assert_eq!(game.cities[0].size, 6);
        assert!(game.cities[0].has_building(Building::TEMPLE));
        game.cities[0].size = 7;
        game.apply_nuclear_city_damage(id, true);
        assert_eq!(game.cities[0].size, 4);
        assert!(game.cities[0].has_building(Building::AQUEDUCT));
        assert!(game.cities[0].has_building(Building::HOSPITAL));
    }

    #[test]
    fn own_sdi_defense_does_not_intercept_own_nuclear_strike() {
        let mut game = nuclear_game();
        let (x, y) = (10, 20);
        game.sign_pact(HUMAN, 1, Pact::War);
        let nuke = make_nuke(&mut game, x, y);
        game.create_city(HUMAN, x, y);
        let city_index = game.city_index_at(x, y).unwrap();
        game.cities[city_index]
            .buildings
            .push(Building::SDI_DEFENSE);
        game.random.native = Some(GameRng::new(32));
        assert!(game.apply(Command::NuclearStrike(nuke, x, y)));
        assert!(game.events.iter().all(|event| !event.contains("SDI")));
    }

    /// A size-5 city with no luxury under a Republic riots; its Nuclear Plant
    /// and Palace sit beside a Temple and the Pyramids.
    fn meltdown_city() -> (Simulation, CityId) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        game.cities[0].size = 5;
        game.cities[0].anarchy = 1;
        game.cities[0].specialists = [0; 3];
        game.players[HUMAN].government = crate::sim::Government::REPUBLIC;
        game.players[HUMAN].known.push(Tech::THE_REPUBLIC);
        game.players[HUMAN].rates = [0, 100, 0];
        game.cities[0].buildings.extend([
            Building::NUCLEAR_PLANT,
            Building::TEMPLE,
            Building::PYRAMIDS,
        ]);
        let id = game.cities[0].id;
        (game, id)
    }

    #[test]
    fn meltdown_uses_prior_disorder_on_entry_and_exit() {
        let (mut game, id) = meltdown_city();
        game.cities[0].anarchy = 0;
        assert!(game.city_forecast(&game.cities[0]).disorder);
        assert!(!game.check_nuclear_meltdown_at(id, 100));
        game.resolve_city_disorder(id);
        assert_eq!(game.cities[0].anarchy, 1);

        // Today's Entertainers will restore order, but the plant still rolls.
        game.cities[0].specialists = [0, 0, 3];
        assert!(!game.city_forecast(&game.cities[0]).disorder);
        assert!(game.check_nuclear_meltdown_at(id, 100));
        assert_eq!(game.cities[0].size, 3);
        // Keep order after the population loss reassigns workers.
        game.cities[0].specialists = [0, 0, 3];
        game.resolve_city_disorder(id);
        assert_eq!(game.cities[0].anarchy, 0);
        assert!(!game.check_nuclear_meltdown_at(id, 100));
    }

    #[test]
    fn a_meltdown_roll_of_zero_percent_never_happens_and_the_odds_are_one_in_ten() {
        let (mut game, id) = meltdown_city();
        assert!(game.city_forecast(&game.cities[0]).disorder);
        assert!(!game.check_nuclear_meltdown_at(id, 0));
        assert_eq!(game.cities[0].size, 5);
        assert_eq!(NUCLEAR_MELTDOWN_PERCENT, 10);
    }

    #[test]
    fn a_meltdown_halves_the_city_and_pollutes_the_land_around_it() {
        let (mut game, id) = meltdown_city();
        let (x, y) = (game.cities[0].x, game.cities[0].y);
        let next = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
        game.tile_mut(next.0, next.1).road = true;
        let guard = game.spawn_unit(HUMAN, UnitKind::Warrior, next.0, next.1);
        let buildings = game.cities[0].buildings.clone();
        assert!(game.check_nuclear_meltdown_at(id, 100));
        let city = &game.cities[0];
        assert_eq!(city.size, 3);
        assert_eq!(city.buildings, buildings);
        assert!(
            game.map_wrap
                .eight_way_neighbors(x, y)
                .all(|(nx, ny)| { game.tile(nx, ny).pollution && !game.tile(nx, ny).fallout })
        );
        assert!(game.tile(next.0, next.1).road && game.unit_by_id(guard).is_some());
        assert!(!game.tile(x, y).pollution);
        assert!(game.events.iter().any(|e| e.contains("melted down")));
    }

    #[test]
    fn a_city_without_a_nuclear_plant_cannot_melt_down() {
        let (mut game, id) = meltdown_city();
        game.cities[0]
            .buildings
            .retain(|&building| building != Building::NUCLEAR_PLANT);
        assert!(!game.check_nuclear_meltdown_at(id, 100));
        assert_eq!(game.cities[0].size, 5);
    }

    /// One rival's missile stopped by another rival's SDI is news to a viewer
    /// who knows both of them.
    #[test]
    fn a_rival_missile_shot_down_by_another_rival_is_news_when_we_know_both() {
        let mut game = nuclear_game();
        let (x, y) = (10, 20);
        game.create_city(2, x, y);
        let city = game.city_index_at(x, y).unwrap();
        game.cities[city].buildings.push(Building::SDI_DEFENSE);
        for other in [1, 2] {
            game.diplomacy
                .relations
                .entry(Simulation::relation_key(HUMAN, other))
                .or_default()
                .first_contact = Some(1);
        }
        let weapon = Unit::new(UnitId::new(99), 1, UnitKind::TacticalNuke, x, y);
        game.random.native = None;
        for roll in 0..40 {
            let mut trial = game.clone();
            trial.random.legacy = roll;
            trial.nuclear_strike(&weapon, NuclearTarget::Origin, x, y);
            if trial
                .events
                .iter()
                .any(|event| event.contains("SDI Defense intercepted"))
            {
                let last = trial.notifications.last().unwrap();
                assert_eq!(
                    last.script.as_ref().map(|line| line.tag.as_str()),
                    Some("THEIRNUKEFAILEDBYOTHERS")
                );
                return;
            }
        }
        panic!("no roll was intercepted");
    }
}
