//! Campaign actions and checks for projected or remembered tiles.

use crate::rules::engine_rules::{ActionEvaluationError, ActionId};
use crate::rules::unit_capabilities::Capability;
use crate::sim::UnitId;
use crate::sim::{Base, Contamination, Simulation, Tile, Unit, UnitKind, WorkKind};
use crate::world::Terrain;

mod requirements;
mod tile_work;

pub(crate) use crate::sim::unit_lookups::{
    unit_class_flag, unit_class_rule_name, unit_has_class_flag, unit_has_role,
    unit_paratroopers_range, unit_type_flag,
};
pub use requirements::SimulationRequirementContext;
pub(crate) use requirements::selected_building_is_obsolete;
pub(crate) use tile_work::apply_work_extra;

/// Whether `owner` may build `base` on `tile`, beyond what its record in the
/// extra table asks. conquests.biq allows an Outpost on any land but Volcano,
/// and the others, forts too, on any but Marsh and Volcano. A Radar Tower needs one's own
/// territory; an Airfield or an Outpost may also stand on nobody's.
fn base_site_allowed(base: Base, owner: usize, tile: &Tile) -> bool {
    let terrain = match base {
        Base::Outpost => tile.terrain != Terrain::Volcano,
        _ => !matches!(tile.terrain, Terrain::Marsh | Terrain::Volcano),
    };
    let land = match base {
        Base::RadarTower => tile.owner == Some(owner),
        Base::Airfield | Base::Outpost => tile.owner.is_none_or(|it| it == owner),
        _ => true,
    };
    terrain && land
}

impl Simulation {
    /// Whether irrigation can draw water at `at` without Electricity
    /// (`0x5e7890`): a river on the tile, a lake on it or beside it, an
    /// irrigated neighbour, or a city beside it that has one of those. Salt
    /// water and a neighbour's river do not count.
    pub(in crate::sim) fn has_water_source(&self, at: (i32, i32), tile: &Tile) -> bool {
        let watered = |at: (i32, i32), tile: &Tile| {
            tile.river
                || tile.terrain == Terrain::Lake
                || self.map_wrap.eight_way_neighbors(at.0, at.1).any(|(x, y)| {
                    let beside = self.tile(x, y);
                    beside.terrain == Terrain::Lake || beside.irrigation
                })
        };
        watered(at, tile)
            || self
                .map_wrap
                .eight_way_neighbors(at.0, at.1)
                .any(|(x, y)| self.city_at(x, y).is_some() && watered((x, y), self.tile(x, y)))
    }

    fn report_action_evaluation_error(action: ActionId, error: &ActionEvaluationError) {
        // Unsupported rule requirements fail closed in release builds. In
        // debug/test runs, surface the exact action and requirement where it
        // was encountered instead of silently treating it as unavailable.
        debug_assert!(
            false,
            "could not evaluate campaign action {action}: {error:?}"
        );
    }

    pub(crate) fn action_available_fail_closed(
        &self,
        actor_id: UnitId,
        action: ActionId,
        target_xy: (i32, i32),
    ) -> bool {
        match self.action_available(actor_id, action, target_xy) {
            Ok(available) => available,
            Err(error) => {
                Self::report_action_evaluation_error(action, &error);
                false
            }
        }
    }

    pub(crate) fn action_available_for_unit_fail_closed(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
    ) -> bool {
        match self.action_available_for_unit(actor, action, target_xy) {
            Ok(available) => available,
            Err(error) => {
                Self::report_action_evaluation_error(action, &error);
                false
            }
        }
    }

    /// Check the order before movement geometry and project conflicts.
    pub(crate) fn action_available(
        &self,
        actor_id: UnitId,
        action: ActionId,
        target_xy: (i32, i32),
    ) -> Result<bool, ActionEvaluationError> {
        let Some(actor) = self.unit_by_id(actor_id) else {
            return Ok(false);
        };
        self.action_available_for_unit(actor, action, target_xy)
    }

    /// Borrowed-unit form used by rule evaluators that already hold a stable
    /// Civ III actor record.
    pub fn action_available_for_unit(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
    ) -> Result<bool, ActionEvaluationError> {
        self.action_available_for_unit_with_tile(actor, action, target_xy, None)
    }

    fn action_available_for_unit_with_tile(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
        target_state: Option<&Tile>,
    ) -> Result<bool, ActionEvaluationError> {
        let actor_tile_xy = (actor.x, actor.y);
        let target_unit = self.action_target_unit(actor, action, target_xy);

        // Projected jobs use the destination's water and improvements.
        let target = || target_state.unwrap_or_else(|| self.tile(target_xy.0, target_xy.1));
        let origin = || {
            if actor_tile_xy == target_xy {
                target()
            } else {
                self.tile(actor_tile_xy.0, actor_tile_xy.1)
            }
        };
        let city_here = || self.city_at(actor.x, actor.y).is_some();
        let can_stand = |kind| {
            city_here() || self.pf_movement_native_tile(kind, actor_tile_xy.0, actor_tile_xy.1)
        };
        let worker = || actor.kind.is_worker();
        use crate::sim::{Tech, UnitState};
        use ActionId::*;
        match action {
            BuildRoad => Ok(worker()
                && target()
                    .terrain
                    .engine_spec()
                    .is_some_and(|spec| spec.road_time > 0)),
            BuildMine => Ok(worker() && target().terrain.mine_bonus() > 0),
            BuildBase => Ok(target()
                .terrain
                .engine_spec()
                .is_some_and(|spec| spec.base_time > 0)),
            BuildIrrigation => Ok(worker()
                && !target().irrigation
                && target().terrain.irrigation_bonus() > 0
                && (self.has_tech(actor.owner, Tech::ELECTRICITY)
                    || self.has_water_source(target_xy, target()))),
            Plant => Ok(worker() && self.has_tech(actor.owner, Tech::ENGINEERING)),
            Cultivate | Clean => Ok(worker()),
            Pillage => Ok(actor.moves_left > 0
                && actor.kind.unit_class().is_ground()
                && actor.kind.conquests_rule().attack > 0),
            Fortify => Ok(actor.kind.can_fortify()
                && actor.state != UnitState::Fortified
                && (!origin().terrain.is_water() || city_here())),
            TransportBoard | TransportEmbark => {
                Ok(target_unit.is_some() && (action == TransportBoard || actor.moves_left > 0))
            }
            TransportDeboard => Ok(target_unit.is_some() && can_stand(actor.kind)),
            TransportUnload => Ok(target_unit.is_some_and(|cargo| {
                self.city_at(target_xy.0, target_xy.1).is_some()
                    || self.pf_movement_native_tile(cargo.kind, target_xy.0, target_xy.1)
            })),
        }
    }

    /// Road and rail share the same basic terrain check.
    pub(crate) fn action_for_work(kind: WorkKind) -> ActionId {
        match kind {
            WorkKind::Road | WorkKind::Railroad => ActionId::BuildRoad,
            WorkKind::Irrigation => ActionId::BuildIrrigation,
            WorkKind::Mine => ActionId::BuildMine,
            WorkKind::Cultivate => ActionId::Cultivate,
            WorkKind::Plant => ActionId::Plant,
            // A colony is checked by `colony_resource`, not by an enabler.
            WorkKind::BuildBase(_) | WorkKind::Colony => ActionId::BuildBase,
            WorkKind::Pillage(_) => ActionId::Pillage,
            WorkKind::Clean(_) => ActionId::Clean,
        }
    }

    /// Evaluate worker eligibility and site
    /// requirements for worker orders that create an extra. Existing terrain,
    /// project and target-conflict checks are still the caller's responsibility.
    pub(crate) fn work_action_available(
        &self,
        actor_id: UnitId,
        kind: WorkKind,
        target_xy: (i32, i32),
    ) -> Result<bool, ActionEvaluationError> {
        let Some(actor) = self.unit_by_id(actor_id) else {
            return Ok(false);
        };
        self.work_action_available_for_unit(actor, kind, target_xy)
    }

    pub(crate) fn work_action_available_for_unit(
        &self,
        actor: &Unit,
        kind: WorkKind,
        target_xy: (i32, i32),
    ) -> Result<bool, ActionEvaluationError> {
        self.work_action_available_for_unit_with_tile(actor, kind, target_xy, None)
    }

    /// Whether iron and coal each reach one of the nation's cities.
    pub(in crate::sim) fn can_supply_rails(&self, owner: usize) -> bool {
        use crate::sim::Resource;
        [Resource::Iron, Resource::Coal].into_iter().all(|good| {
            self.cities_owned_by(owner)
                .any(|city| self.resource_connected_to_city(city, good))
        })
    }

    pub(crate) fn work_action_available_for_unit_with_tile(
        &self,
        actor: &Unit,
        kind: WorkKind,
        target_xy: (i32, i32),
        target_state: Option<&Tile>,
    ) -> Result<bool, ActionEvaluationError> {
        use crate::sim::Tech;
        let tile = target_state.unwrap_or_else(|| self.tile(target_xy.0, target_xy.1));
        if kind == WorkKind::Clean(Contamination::Craters)
            && (!tile.craters || tile.pollution || tile.fallout)
        {
            return Ok(false);
        }
        let action = Self::action_for_work(kind);
        if !self.action_available_for_unit_with_tile(actor, action, target_xy, target_state)? {
            return Ok(false);
        }
        Ok(match kind {
            WorkKind::Road => !tile.road && !tile.terrain.is_water(),
            WorkKind::Railroad => {
                // Check the trade network only after local requirements pass.
                tile.road
                    && !tile.railroad
                    && !tile.terrain.is_water()
                    && self.has_tech(actor.owner, Tech::STEAM_POWER)
                    && match self.ai.rails {
                        Some((owner, supplied)) if owner == actor.owner => supplied,
                        _ => self.can_supply_rails(actor.owner),
                    }
            }
            WorkKind::Mine => !tile.mine && !tile.terrain.is_water(),
            WorkKind::BuildBase(base) => {
                if tile.terrain.is_water()
                    || self.city_at(target_xy.0, target_xy.1).is_some()
                    || !base_site_allowed(base, actor.owner, tile)
                    || (matches!(base, Base::Airfield | Base::Outpost)
                        && self.has_colony_at(target_xy.0, target_xy.1))
                {
                    return Ok(false);
                }
                let tech = match base {
                    Base::Fortress | Base::Barricade => Tech::CONSTRUCTION,
                    Base::Airfield => Tech::FLIGHT,
                    Base::Outpost => Tech::MASONRY,
                    Base::RadarTower => Tech::ADVANCED_FLIGHT,
                };
                self.has_tech(actor.owner, tech)
                    && match base {
                        Base::Fortress | Base::Barricade => {
                            actor
                                .kind
                                .conquests_rule()
                                .has_capability(Capability::BuildFortress)
                                && tile.base
                                    == if base == Base::Barricade {
                                        Some(Base::Fortress)
                                    } else {
                                        None
                                    }
                        }
                        _ => {
                            actor.kind.is_worker()
                                && tile.base.is_none()
                                && (base != Base::Airfield || (!tile.mine && !tile.irrigation))
                        }
                    }
            }
            _ => true,
        })
    }

    /// Check the selected ruleset extra's placement requirements at a tile.
    /// This is used by non-worker outcomes, such as Freeciv city fallout,
    /// that create an extra without an actor or worker action.
    pub(crate) fn extra_requirements_met_at(
        &self,
        owner: usize,
        extra_name: &str,
        tile: (i32, i32),
        tile_state: Option<&Tile>,
    ) -> Result<bool, ActionEvaluationError> {
        let context = SimulationRequirementContext::for_player_at(self, owner, Some(tile));
        let context = if let Some(state) = tile_state {
            context.with_tile_override(tile, state)
        } else {
            context
        };
        let requirement = SimulationRequirementContext::extra_requirement(extra_name);
        Ok(context.build_extra_requirements_met(extra_name, tile, &requirement)?)
    }

    /// An Army can ride a ship. No unit can become its own ancestor.
    pub(crate) fn transport_would_create_cycle(
        &self,
        passenger_id: UnitId,
        carrier_id: UnitId,
    ) -> bool {
        let mut current = Some(carrier_id);
        let mut remaining = self.units.len().saturating_add(1);
        while let Some(id) = current {
            if id == passenger_id || remaining == 0 {
                return true;
            }
            remaining -= 1;
            current = self.unit_by_id(id).and_then(|unit| unit.transport);
        }
        false
    }

    pub(crate) fn can_embark_in_field(&self, passenger: UnitKind, carrier: UnitKind) -> bool {
        passenger
            .conquests_rule()
            .has_capability(Capability::Embark)
            && crate::sim::native_unit_rules::can_carry(carrier, passenger)
    }

    pub(crate) fn can_disembark_in_field(&self, passenger: UnitKind, carrier: UnitKind) -> bool {
        carrier
            .conquests_rule()
            .has_capability(Capability::Disembark)
            && crate::sim::native_unit_rules::can_carry(carrier, passenger)
    }

    pub(crate) fn work_action_available_fail_closed(
        &self,
        actor_id: UnitId,
        kind: WorkKind,
        target_xy: (i32, i32),
    ) -> bool {
        match self.work_action_available(actor_id, kind, target_xy) {
            Ok(available) => available,
            Err(error) => {
                Self::report_action_evaluation_error(Self::action_for_work(kind), &error);
                false
            }
        }
    }

    pub(crate) fn work_action_available_for_unit_fail_closed(
        &self,
        actor: &Unit,
        kind: WorkKind,
        target_xy: (i32, i32),
    ) -> bool {
        match self.work_action_available_for_unit(actor, kind, target_xy) {
            Ok(available) => available,
            Err(error) => {
                Self::report_action_evaluation_error(Self::action_for_work(kind), &error);
                false
            }
        }
    }

    /// Consumable installations have a one-point TFRM record. Keep the
    /// half-turn component until the actual worker rate is applied.
    pub(in crate::sim) fn installation_points(kind: WorkKind, terrain: Terrain) -> Option<i32> {
        matches!(
            kind,
            WorkKind::BuildBase(Base::Airfield | Base::RadarTower | Base::Outpost)
        )
        .then(|| terrain.movement_cost())
    }

    /// Baseline turns for a native Worker producing two points per turn.
    /// A zero terrain time means this job is unavailable.
    pub(crate) fn work_activity_time(
        &self,
        kind: WorkKind,
        terrain: Terrain,
    ) -> Result<i32, ActionEvaluationError> {
        // Work points from conquests.biq TFRM. Unsupported terrain and
        // invalid jobs must not acquire a positive land work estimate.
        let spec = || {
            terrain.engine_spec().ok_or_else(|| {
                SimulationRequirementContext::unsupported(
                    &SimulationRequirementContext::extra_requirement(kind.name()),
                )
            })
        };
        let points = match kind {
            WorkKind::Colony => return Ok(0),
            WorkKind::Pillage(_) => return Ok(spec()?.pillage_time()),
            WorkKind::Road => 6,
            WorkKind::Railroad => 12,
            WorkKind::BuildBase(Base::Barricade | Base::Fortress) => 16,
            WorkKind::BuildBase(_) => 1,
            WorkKind::Clean(_) => {
                if spec()?.is_inaccessible() {
                    0
                } else {
                    24
                }
            }
            WorkKind::Irrigation => {
                if spec()?.irrigation_time == 0 || terrain.irrigation_bonus() == 0 {
                    return Ok(0);
                }
                8
            }
            WorkKind::Mine => {
                if terrain.is_water() {
                    return Ok(spec()?.mining_time);
                }
                if spec()?.is_inaccessible() || terrain.mine_bonus() == 0 {
                    return Ok(0);
                }
                12
            }
            WorkKind::Cultivate => match terrain {
                Terrain::Forest => 4,
                Terrain::Jungle | Terrain::Marsh => 16,
                _ => return Ok(0),
            },
            WorkKind::Plant => match terrain {
                Terrain::Grassland | Terrain::GrasslandShield | Terrain::Plains => 18,
                _ => return Ok(0),
            },
        };
        if terrain.is_water() {
            return Ok(points);
        }
        Ok((points * terrain.movement_cost() + 1) / 2)
    }

    pub(crate) fn work_activity_time_fail_closed(&self, kind: WorkKind, terrain: Terrain) -> i32 {
        match self.work_activity_time(kind, terrain) {
            Ok(time) => time,
            Err(error) => {
                Self::report_action_evaluation_error(Self::action_for_work(kind), &error);
                0
            }
        }
    }

    fn action_target_unit(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
    ) -> Option<&Unit> {
        match action {
            ActionId::TransportEmbark | ActionId::TransportBoard => self
                .units
                .iter()
                .find(|unit| (unit.x, unit.y) == target_xy && self.can_board_ship(actor, unit)),
            ActionId::TransportDeboard => {
                actor.transport.and_then(|carrier| self.unit_by_id(carrier))
            }
            ActionId::TransportUnload => self
                .units
                .iter()
                .find(|unit| (unit.x, unit.y) == target_xy && unit.transport == Some(actor.id)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Tech;
    use crate::sim::{PillageTarget, UnitState};
    use crate::world::Terrain;

    #[test]
    fn road_requires_worker_and_buildable_target() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        let warrior = game.spawn_unit(crate::sim::HUMAN, UnitKind::Warrior, x, y);

        assert!(
            game.action_available(worker, ActionId::BuildRoad, (x, y))
                .unwrap()
        );
        assert!(
            !game
                .action_available(warrior, ActionId::BuildRoad, (x, y))
                .unwrap()
        );

        game.tile_mut(x, y).terrain = Terrain::Lake;
        assert!(
            !game
                .action_available(worker, ActionId::BuildRoad, (x, y))
                .unwrap()
        );
    }

    #[test]
    fn planting_forest_needs_engineering() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        let may = |game: &Simulation| {
            game.action_available(worker, ActionId::Plant, (x, y))
                .unwrap()
        };
        assert!(!may(&game));
        game.players[crate::sim::HUMAN]
            .known
            .push(Tech::ENGINEERING);
        assert!(may(&game));
    }

    #[test]
    fn irrigation_draws_from_fresh_water_only() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let beside = game.map_wrap.eight_way_neighbor(x, y, 0).unwrap();
        let water = |game: &Simulation| game.has_water_source((x, y), game.tile(x, y));
        assert!(!water(&game));
        // A neighbour's river alone does not count, nor does salt water.
        game.tile_mut(beside.0, beside.1).river = true;
        assert!(!water(&game));
        game.tile_mut(beside.0, beside.1).terrain = Terrain::Sea;
        assert!(!water(&game));
        // A city beside us that stands on a river passes it on.
        game.tile_mut(beside.0, beside.1).terrain = Terrain::Grassland;
        game.create_city(crate::sim::HUMAN, beside.0, beside.1);
        assert!(water(&game));
    }

    #[test]
    fn irrigation_needs_water_or_electricity() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        game.players[crate::sim::HUMAN]
            .known
            .push(Tech::ELECTRICITY);
        assert!(
            game.action_available(worker, ActionId::BuildIrrigation, (x, y))
                .unwrap()
        );

        game.players[crate::sim::HUMAN]
            .known
            .retain(|tech| *tech != Tech::ELECTRICITY);
        let water = game.map_wrap.eight_way_neighbor(x, y, 0).unwrap();
        game.tile_mut(water.0, water.1).terrain = Terrain::Lake;
        assert!(
            game.action_available(worker, ActionId::BuildIrrigation, (x, y))
                .unwrap()
        );

        game.tile_mut(water.0, water.1).terrain = Terrain::Grassland;
        assert!(
            !game
                .action_available(worker, ActionId::BuildIrrigation, (x, y))
                .unwrap()
        );
    }

    #[test]
    fn fortify_checks_capability_activity_and_footing() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let warrior = game.spawn_unit(crate::sim::HUMAN, UnitKind::Warrior, x, y);
        assert!(
            game.action_available(warrior, ActionId::Fortify, (x, y))
                .unwrap()
        );

        game.units[0].state = UnitState::Fortified;
        assert!(
            !game
                .action_available(warrior, ActionId::Fortify, (x, y))
                .unwrap()
        );
        game.units[0].state = UnitState::Idle;
        game.tile_mut(x, y).terrain = Terrain::Sea;
        assert!(
            !game
                .action_available(warrior, ActionId::Fortify, (x, y))
                .unwrap()
        );
    }

    #[test]
    fn regular_movement_requires_a_fragment_and_a_valid_carrier_link() {
        use crate::sim::{HUMAN, MoveResult};
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let id = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
        game.units[0].moves_left = 0;
        assert_eq!(game.try_move_unit(id, 2), MoveResult::Blocked);
        game.units[0].moves_left = 1;
        game.units[0].transport = Some(UnitId::new(999));
        assert_eq!(game.try_move_unit(id, 2), MoveResult::Blocked);
        game.units[0].transport = None;
        assert_eq!(game.try_move_unit(id, 2), MoveResult::Moved);
        assert_eq!(game.unit_by_id(id).unwrap().moves_left, 0);
    }

    #[test]
    fn boarding_requires_a_carrier_and_landing_checks_footing() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let cargo = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        assert!(
            !game
                .action_available(cargo, ActionId::TransportEmbark, (x + 1, y))
                .unwrap()
        );
        assert!(
            !game
                .action_available(cargo, ActionId::TransportBoard, (x, y))
                .unwrap()
        );
        let ship = game.spawn_unit(crate::sim::HUMAN, UnitKind::Transport, x + 1, y);
        game.units[0].moves_left = 1;

        assert!(
            game.action_available(cargo, ActionId::TransportEmbark, (x + 1, y))
                .unwrap()
        );

        game.units[0].transport = Some(ship);
        assert!(
            game.action_available(cargo, ActionId::TransportDeboard, (x, y))
                .unwrap()
        );
        game.tile_mut(x, y).terrain = Terrain::Sea;
        assert!(
            !game
                .action_available(cargo, ActionId::TransportDeboard, (x, y))
                .unwrap()
        );
    }

    #[test]
    fn landing_requires_real_footing_and_movement() {
        use crate::sim::{HUMAN, MoveResult};
        let mut game = Simulation::flat_world(Terrain::Sea);
        let (x, y) = (10, 20);
        let at = game.map_wrap.eight_way_neighbor(x, y, 2).unwrap();
        let ship = game.spawn_unit(HUMAN, UnitKind::Transport, x, y);
        let cargo = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        game.units
            .iter_mut()
            .find(|u| u.id == cargo)
            .unwrap()
            .transport = Some(ship);
        assert_eq!(game.try_move_unit(cargo, 2), MoveResult::Blocked);
        game.tile_mut(at.0, at.1).terrain = Terrain::Grassland;
        game.units
            .iter_mut()
            .find(|u| u.id == cargo)
            .unwrap()
            .moves_left = 0;
        assert_eq!(game.try_move_unit(cargo, 2), MoveResult::Blocked);
        game.units
            .iter_mut()
            .find(|u| u.id == cargo)
            .unwrap()
            .moves_left = 1;
        assert_eq!(game.try_move_unit(cargo, 2), MoveResult::Moved);
        let worker = game.unit_by_id(cargo).unwrap();
        assert_eq!((worker.x, worker.y), at);
        assert_eq!(worker.transport, None);
    }

    #[test]
    fn remote_irrigation_uses_the_projected_work_site() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let id = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, 10, 20);
        game.tile_mut(10, 20).river = true;
        let actor = game.unit_by_id(id).unwrap();
        let mut site = game.tile(16, 20).clone();
        let may = |tile: &Tile| {
            game.work_action_available_for_unit_with_tile(
                actor,
                WorkKind::Irrigation,
                (16, 20),
                Some(tile),
            )
            .unwrap()
        };
        assert!(!may(&site));
        site.river = true;
        assert!(may(&site));
        site.irrigation = true;
        assert!(!may(&site));
    }

    #[test]
    fn rivers_allow_roads_before_and_after_engineering() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        game.tile_mut(x, y).river = true;

        assert!(
            game.work_action_available(worker, WorkKind::Road, (x, y))
                .unwrap()
        );
        game.players[crate::sim::HUMAN]
            .known
            .push(Tech::ENGINEERING);
        assert!(
            game.work_action_available(worker, WorkKind::Road, (x, y))
                .unwrap()
        );
        game.players[crate::sim::HUMAN]
            .known
            .retain(|tech| *tech != Tech::ENGINEERING);
        assert!(
            game.work_action_available(worker, WorkKind::Road, (x, y))
                .unwrap()
        );

        game.tile_mut(x, y).river = false;
        game.tile_mut(x, y).mine = true;
        game.players[crate::sim::HUMAN]
            .known
            .push(Tech::ELECTRICITY);
        assert!(
            game.work_action_available(worker, WorkKind::Irrigation, (x, y))
                .unwrap()
        );
        let mut projected = game.tile(x, y).clone();
        assert!(apply_work_extra(&mut projected, WorkKind::Irrigation));
        assert!(projected.irrigation);
        assert!(!projected.mine);
        assert!(apply_work_extra(&mut projected, WorkKind::Mine));
        assert!(projected.mine && !projected.irrigation);
        assert!(game.tile(x, y).mine && !game.tile(x, y).irrigation);
    }

    #[test]
    fn projected_railroad_needs_road_steam_power_iron_and_coal() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let position = (10, 20);
        let worker_id =
            game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, position.0, position.1);
        let worker = game.unit_by_id(worker_id).unwrap().clone();
        game.players[crate::sim::HUMAN]
            .known
            .push(Tech::STEAM_POWER);

        assert!(
            !game
                .work_action_available_for_unit(&worker, WorkKind::Railroad, position)
                .unwrap()
        );
        let mut projected_road = game.tile(position.0, position.1).clone();
        projected_road.road = true;
        for (x, good) in [
            (16, crate::sim::Resource::Iron),
            (22, crate::sim::Resource::Coal),
        ] {
            assert!(
                !game
                    .work_action_available_for_unit_with_tile(
                        &worker,
                        WorkKind::Railroad,
                        position,
                        Some(&projected_road)
                    )
                    .unwrap()
            );
            game.tile_mut(x, 20).terrain = Terrain::Hills;
            game.tile_mut(x, 20).resource = Some(good);
            game.create_city(crate::sim::HUMAN, x, 20);
        }
        assert!(
            game.work_action_available_for_unit_with_tile(
                &worker,
                WorkKind::Railroad,
                position,
                Some(&projected_road),
            )
            .unwrap()
        );

        game.players[crate::sim::HUMAN]
            .known
            .retain(|tech| *tech != Tech::STEAM_POWER);
        assert!(
            !game
                .work_action_available_for_unit_with_tile(
                    &worker,
                    WorkKind::Railroad,
                    position,
                    Some(&projected_road),
                )
                .unwrap()
        );
    }

    #[test]
    fn transport_capacity_and_restrictions_come_from_native_prto() {
        assert_eq!(UnitKind::Transport.transport_capacity(), 6);
        assert_eq!(UnitKind::NuclearSubmarine.transport_capacity(), 1);
        assert!(UnitKind::NuclearSubmarine.can_carry(UnitKind::TacticalNuke));
        assert!(!UnitKind::NuclearSubmarine.can_carry(UnitKind::CruiseMissile));
        assert!(!UnitKind::Helicopter.can_carry(UnitKind::Tank));
        assert!(UnitKind::Helicopter.can_carry(UnitKind::Marine));
        for kind in [UnitKind::Army, UnitKind::Dromon, UnitKind::Carrack] {
            assert!(kind.can_carry(UnitKind::Warrior));
        }
        // The stock roster never needed the old reciprocal type exclusion.
        for carrier in UnitKind::all() {
            for passenger in UnitKind::all() {
                assert!(
                    !(carrier.can_carry(passenger) && passenger.can_carry(carrier)),
                    "{carrier:?} {passenger:?}"
                );
            }
        }
    }

    #[test]
    fn transport_cycle_detection_checks_the_existing_parent_chain() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let passenger = game.spawn_unit(crate::sim::HUMAN, UnitKind::Transport, 10, 20);
        let carrier = game.spawn_unit(crate::sim::HUMAN, UnitKind::Transport, 10, 20);
        game.units
            .iter_mut()
            .find(|unit| unit.id == carrier)
            .unwrap()
            .transport = Some(passenger);

        assert!(game.transport_would_create_cycle(passenger, carrier));
        assert!(!game.transport_would_create_cycle(carrier, passenger));
    }

    #[test]
    fn standard_worker_turns_follow_job_points_and_terrain() {
        let game = Simulation::flat_world(Terrain::Grassland);
        for (job, terrain, turns) in [
            (WorkKind::Road, Terrain::Forest, 6),
            (WorkKind::Railroad, Terrain::Hills, 12),
            (WorkKind::Mine, Terrain::Hills, 12),
            (WorkKind::Irrigation, Terrain::Grassland, 4),
            (WorkKind::BuildBase(Base::Barricade), Terrain::Grassland, 8),
            (WorkKind::Plant, Terrain::Plains, 9),
            (WorkKind::Plant, Terrain::GrasslandShield, 9),
            (WorkKind::Plant, Terrain::Tundra, 0),
            (WorkKind::Cultivate, Terrain::Forest, 4),
            (WorkKind::Cultivate, Terrain::Jungle, 24),
        ] {
            assert_eq!(
                game.work_activity_time(job, terrain).unwrap(),
                turns,
                "{job:?} on {terrain:?}"
            );
        }
    }

    #[test]
    fn clean_damage_uses_conquests_time_and_pillage_keeps_its_own_time() {
        let game = Simulation::flat_world(Terrain::Grassland);
        assert_eq!(
            game.work_activity_time(WorkKind::Clean(Contamination::Pollution), Terrain::Desert)
                .unwrap(),
            12
        );
        assert_eq!(
            game.work_activity_time(WorkKind::Pillage(PillageTarget::Road), Terrain::Grassland,)
                .unwrap(),
            1
        );
        assert_eq!(
            game.work_activity_time(WorkKind::Clean(Contamination::Craters), Terrain::Grassland)
                .unwrap(),
            12
        );
    }

    #[test]
    fn clear_damage_removes_pollution_before_craters() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, 10, 20);
        game.tile_mut(10, 20).craters = true;

        let kind = WorkKind::Clean(Contamination::Craters);
        assert!(game.work_action_available_fail_closed(worker, kind, (10, 20)));
        game.tile_mut(10, 20).pollution = true;
        assert!(!game.work_action_available_fail_closed(worker, kind, (10, 20)));
    }
}
