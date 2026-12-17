//! Runtime adapters for Freeciv action enablers and shared rule requirements.
//!
//! The action records and enablers come from the selected C2C3 ruleset. Civ III
//! `UnitKind` identities remain authoritative: this module maps their source
//! capabilities and classes into the Freeciv universals needed by the action
//! rules, without creating or substituting Freeciv unit identities.

use crate::rules::engine_rules::{
    ActionEvaluationError, ActionId, RequirementEvaluationError, RequirementValue, RulesetData,
    extra_by_any_name,
};
use crate::rules::unit_capabilities::Capability;
use crate::sim::UnitId;
use crate::sim::{Base, Contamination, Simulation, Tile, Unit, UnitKind, WorkKind};
use crate::world::Terrain;

mod requirements;
mod tile_work;

pub(in crate::sim) use crate::sim::unit_lookups::native_unit_capabilities;
pub(crate) use crate::sim::unit_lookups::{
    unit_can_target_class, unit_class_flag, unit_class_rule_name, unit_has_class_flag,
    unit_has_role, unit_paratroopers_range, unit_transport_defense, unit_type_flag,
};
pub use requirements::SimulationRequirementContext;
pub(crate) use requirements::selected_building_is_obsolete;
pub(crate) use tile_work::apply_work_extra;
use tile_work::{build_extra_for_work, pillage_extra};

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
        // Farmland goes on irrigation, which carries its own water.
        tile.irrigation
            || watered(at, tile)
            || self
                .map_wrap
                .eight_way_neighbors(at.0, at.1)
                .any(|(x, y)| self.city_at(x, y).is_some() && watered((x, y), self.tile(x, y)))
    }

    fn report_action_evaluation_error(action: ActionId, error: &ActionEvaluationError) {
        // Unsupported rule requirements fail closed in release builds. In
        // debug/test runs, surface the exact action and requirement where it
        // was encountered instead of silently treating it as unavailable.
        debug_assert!(false, "could not evaluate C2C3 action {action}: {error:?}");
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

    /// Evaluate an action using the player's remembered tile and city-site
    /// state. Both snapshots are authoritative for target requirements, so
    /// hidden live ownership or city presence cannot affect action selection.
    pub(crate) fn action_available_for_unit_with_known_target_state_fail_closed(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
        target_state: &Tile,
        target_is_city_center: bool,
    ) -> bool {
        match self.action_available_for_unit_with_context(
            actor,
            action,
            target_xy,
            (actor.x, actor.y),
            Some(target_state),
            None,
            None,
            Some((target_xy, target_is_city_center)),
        ) {
            Ok(available) => available,
            Err(error) => {
                Self::report_action_evaluation_error(action, &error);
                false
            }
        }
    }

    /// Evaluate a Freeciv action's ruleset enablers at a target tile. This is
    /// the enabler layer only; movement geometry, target-extra presence,
    /// project conflicts and action-result handlers remain separate checks.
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

    /// Evaluate an action against a specific unit in the target stack. This
    /// keeps the actor and target requirement contexts shared while allowing
    /// callers such as bombardment to check each actual defender.
    pub(crate) fn action_available_for_unit_against_unit(
        &self,
        actor: &Unit,
        action: ActionId,
        target: &Unit,
    ) -> Result<bool, ActionEvaluationError> {
        self.action_available_for_unit_with_context(
            actor,
            action,
            (target.x, target.y),
            (actor.x, actor.y),
            None,
            Some(target),
            None,
            None,
        )
    }

    pub(crate) fn action_available_for_unit_against_unit_fail_closed(
        &self,
        actor: &Unit,
        action: ActionId,
        target: &Unit,
    ) -> bool {
        match self.action_available_for_unit_against_unit(actor, action, target) {
            Ok(available) => available,
            Err(error) => {
                Self::report_action_evaluation_error(action, &error);
                false
            }
        }
    }

    /// Evaluate an action against one specific city target. The target city
    /// supplies the diplomatic owner and city-range requirements even when
    /// the tile ownership cache has not yet been refreshed.
    pub(crate) fn action_available_for_unit_against_city(
        &self,
        actor: &Unit,
        action: ActionId,
        target: &crate::sim::City,
    ) -> Result<bool, ActionEvaluationError> {
        self.action_available_for_unit_with_context(
            actor,
            action,
            (target.x, target.y),
            (actor.x, actor.y),
            None,
            None,
            Some(target),
            None,
        )
    }

    fn action_available_for_unit_with_tile(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
        target_state: Option<&Tile>,
    ) -> Result<bool, ActionEvaluationError> {
        self.action_available_for_unit_with_actor_tile(
            actor,
            action,
            target_xy,
            (actor.x, actor.y),
            target_state,
        )
    }

    fn action_available_for_unit_with_actor_tile(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
        actor_tile_xy: (i32, i32),
        target_state: Option<&Tile>,
    ) -> Result<bool, ActionEvaluationError> {
        self.action_available_for_unit_with_context(
            actor,
            action,
            target_xy,
            actor_tile_xy,
            target_state,
            None,
            None,
            None,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Action evaluation accepts explicit hypothetical actor and target overrides."
    )]
    fn action_available_for_unit_with_context(
        &self,
        actor: &Unit,
        action: ActionId,
        target_xy: (i32, i32),
        actor_tile_xy: (i32, i32),
        target_state: Option<&Tile>,
        target_unit_override: Option<&Unit>,
        target_city: Option<&crate::sim::City>,
        city_tile_center_override: Option<((i32, i32), bool)>,
    ) -> Result<bool, ActionEvaluationError> {
        // An empty Army has no attack, so like other units without one it
        // neither fights nor takes cities (owner decision, AGENTS.md).
        if actor.kind == UnitKind::Army
            && matches!(
                action,
                ActionId::Attack
                    | ActionId::CaptureUnits
                    | ActionId::ConquerCityShrink
                    | ActionId::ConquerCityShrink2
                    | ActionId::ConquerCityShrink3
            )
            && self.unit_attack_strength(actor) <= 0
        {
            return Ok(false);
        }
        if target_unit_override.is_some_and(|unit| (unit.x, unit.y) != target_xy) {
            return Ok(false);
        }
        let target_unit =
            target_unit_override.or_else(|| self.action_target_unit(actor, action, target_xy));
        let target_city = target_city.filter(|city| (city.x, city.y) == target_xy);
        let target_owner = target_unit
            .map(|unit| unit.owner)
            .or_else(|| target_city.map(|city| city.owner))
            .or_else(|| {
                target_state.map_or_else(
                    || self.tile(target_xy.0, target_xy.1).owner,
                    |state| state.owner,
                )
            });
        let mut actor_context =
            SimulationRequirementContext::for_unit_at(self, actor, actor_tile_xy)
                .with_relation_target(Some(target_owner.unwrap_or(actor.owner)))
                .with_fights_target(
                    target_unit.is_some_and(|unit| self.may_fight((actor.owner, actor.kind), unit)),
                )
                .with_action(action);
        if let Some(state) = target_state
            && actor_tile_xy == target_xy
        {
            actor_context = actor_context.with_tile_override(target_xy, state);
        }
        if let Some((position, is_city_center)) = city_tile_center_override
            && actor_tile_xy == position
        {
            actor_context = actor_context.with_city_tile_center_override(position, is_city_center);
        }
        let target_context = if let Some(unit) = target_unit {
            SimulationRequirementContext::for_unit_at(self, unit, target_xy)
        } else if let Some(city) = target_city {
            SimulationRequirementContext::for_city_at(self, city, Some(target_xy))
        } else {
            SimulationRequirementContext::for_player_at(
                self,
                target_owner.unwrap_or(actor.owner),
                Some(target_xy),
            )
        }
        .with_relation_target(Some(actor.owner))
        .with_action(action);
        let target_context = if let Some(state) = target_state {
            target_context.with_tile_override(target_xy, state)
        } else {
            target_context
        };
        let target_context = if let Some((position, is_city_center)) = city_tile_center_override {
            target_context.with_city_tile_center_override(position, is_city_center)
        } else {
            target_context
        };
        RulesetData::campaign_default().action_enabled(action, &actor_context, &target_context)
    }

    /// Select the C2C3 disembark enabler for movement. The cargo and carrier
    /// have already moved together to the destination by the time Freeciv
    /// evaluates the disembark action, so actor-local requirements use that
    /// destination tile rather than the cargo's pre-move source tile.
    pub(crate) fn transport_disembark_action_for_unit(
        &self,
        actor: &Unit,
        destination_xy: (i32, i32),
    ) -> Result<Option<ActionId>, ActionEvaluationError> {
        for action in [ActionId::TransportDisembark, ActionId::TransportDisembark2] {
            if self.action_available_for_unit_with_actor_tile(
                actor,
                action,
                destination_xy,
                destination_xy,
                None,
            )? {
                return Ok(Some(action));
            }
        }
        Ok(None)
    }

    pub(crate) fn transport_disembark_action_for_unit_fail_closed(
        &self,
        actor: &Unit,
        destination_xy: (i32, i32),
    ) -> Option<ActionId> {
        match self.transport_disembark_action_for_unit(actor, destination_xy) {
            Ok(action) => action,
            Err(error) => {
                Self::report_action_evaluation_error(ActionId::TransportDisembark, &error);
                None
            }
        }
    }

    /// Freeciv action name associated with a CivCraft worker-order identity.
    /// C2C3 uses `Build Road` for both road classes, `Build Irrigation` for the
    /// irrigation/farmland activity family, and `Build Mine` for mine/oil
    /// activity variants.
    pub(crate) fn action_for_work(kind: WorkKind) -> ActionId {
        match kind {
            WorkKind::Road | WorkKind::Railroad => ActionId::BuildRoad,
            WorkKind::Irrigation | WorkKind::Farmland => ActionId::BuildIrrigation,
            WorkKind::Mine | WorkKind::OilWell | WorkKind::OilPlatform => ActionId::BuildMine,
            WorkKind::Cultivate => ActionId::Cultivate,
            WorkKind::Plant => ActionId::Plant,
            // A colony is checked by `colony_resource`, not by an enabler.
            WorkKind::BuildBase(_) | WorkKind::Colony => ActionId::BuildBase,
            WorkKind::Pillage(_) => ActionId::Pillage,
            WorkKind::Clean(_) => ActionId::Clean,
        }
    }

    /// Evaluate action enablers and the selected build extra's own ruleset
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
        if kind == WorkKind::Clean(Contamination::Craters) {
            let tile = target_state.unwrap_or_else(|| self.tile(target_xy.0, target_xy.1));
            if !tile.craters || tile.pollution || tile.fallout {
                return Ok(false);
            }
            // Clear Damage has one worker enabler for both kinds of damage.
            let mut damaged = tile.clone();
            damaged.pollution = true;
            return self.work_action_available_for_unit_with_tile(
                actor,
                WorkKind::Clean(Contamination::Pollution),
                target_xy,
                Some(&damaged),
            );
        }
        let action = Self::action_for_work(kind);
        if !self.action_available_for_unit_with_tile(actor, action, target_xy, target_state)? {
            return Ok(false);
        }
        // Last of the cheap checks: it walks each city's trade network.
        if kind == WorkKind::Railroad {
            let supplied = match self.ai.rails {
                Some((owner, supplied)) if owner == actor.owner => supplied,
                _ => self.can_supply_rails(actor.owner),
            };
            if !supplied {
                return Ok(false);
            }
        }
        let Some(extra_name) = build_extra_for_work(kind) else {
            return Ok(true);
        };
        if let WorkKind::BuildBase(base) = kind {
            let tile = target_state.unwrap_or_else(|| self.tile(target_xy.0, target_xy.1));
            if !base_site_allowed(base, actor.owner, tile)
                || (matches!(base, Base::Airfield | Base::Outpost)
                    && self.has_colony_at(target_xy.0, target_xy.1))
            {
                return Ok(false);
            }
        }
        let context = SimulationRequirementContext::for_unit_at(self, actor, target_xy);
        let context = if let Some(state) = target_state {
            context.with_tile_override(target_xy, state)
        } else {
            context
        };
        let requirement = SimulationRequirementContext::extra_requirement(extra_name);
        Ok(context.build_extra_requirements_met(extra_name, target_xy, &requirement)?)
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

    /// Native carrier compatibility. Unbound passenger identities use the
    /// explicit native ledger default (false), never Civ III cargo metadata.
    pub(crate) fn ruleset_transport_accepts(
        &self,
        carrier: UnitKind,
        passenger: UnitKind,
    ) -> Result<bool, ActionEvaluationError> {
        Ok(crate::sim::native_unit_rules::can_carry(carrier, passenger))
    }

    /// Freeciv's transport type-pair check rejects reciprocal cargo links:
    /// the cargo type must not itself transport the carrier's class.
    pub(crate) fn ruleset_transport_pair_allowed(
        &self,
        carrier: UnitKind,
        passenger: UnitKind,
    ) -> Result<bool, ActionEvaluationError> {
        if !self.ruleset_transport_accepts(carrier, passenger)? {
            return Ok(false);
        }
        Ok(!self.ruleset_transport_accepts(passenger, carrier)?)
    }

    /// Reject a load that would make a carrier chain contain the cargo unit.
    /// CivCraft stores one parent id per unit and can check this cycle shape;
    /// Freeciv's broader type-level recursion is handled separately above.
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

    pub(crate) fn ruleset_transport_capacity(
        &self,
        carrier: UnitKind,
    ) -> Result<usize, ActionEvaluationError> {
        Ok(carrier.conquests_rule().capacity)
    }

    /// Ruleset field-load exception for a passenger type. The named class is
    /// the carrier's C2C3 class; an unbound passenger uses an explicit empty
    /// `embarks`/`disembarks` default recorded by the no-type-record ledger.
    pub(crate) fn ruleset_unit_can_embark(
        &self,
        passenger: UnitKind,
        carrier: UnitKind,
    ) -> Result<bool, ActionEvaluationError> {
        self.ruleset_unit_allows_transport_class(passenger, carrier, "embarks")
    }

    pub(crate) fn ruleset_unit_can_disembark(
        &self,
        passenger: UnitKind,
        carrier: UnitKind,
    ) -> Result<bool, ActionEvaluationError> {
        self.ruleset_unit_allows_transport_class(passenger, carrier, "disembarks")
    }

    pub(crate) fn ruleset_unit_can_embark_fail_closed(
        &self,
        passenger: UnitKind,
        carrier: UnitKind,
    ) -> bool {
        match self.ruleset_unit_can_embark(passenger, carrier) {
            Ok(allows) => allows,
            Err(error) => {
                Self::report_unexpected_transport_error("Transport Embark", &error);
                false
            }
        }
    }

    pub(crate) fn ruleset_unit_can_disembark_fail_closed(
        &self,
        passenger: UnitKind,
        carrier: UnitKind,
    ) -> bool {
        match self.ruleset_unit_can_disembark(passenger, carrier) {
            Ok(allows) => allows,
            Err(error) => {
                Self::report_unexpected_transport_error("Transport Disembark", &error);
                false
            }
        }
    }

    fn ruleset_unit_allows_transport_class(
        &self,
        passenger: UnitKind,
        carrier: UnitKind,
        field: &str,
    ) -> Result<bool, ActionEvaluationError> {
        let allowed = match field {
            "embarks" => passenger
                .conquests_rule()
                .has_capability(Capability::Embark),
            "disembarks" => carrier
                .conquests_rule()
                .has_capability(Capability::Disembark),
            _ => return Err(Self::unsupported_transport_field(passenger, field)),
        };
        Ok(allowed && self.ruleset_transport_accepts(carrier, passenger)?)
    }

    fn unsupported_transport_field(unit: UnitKind, field: &str) -> ActionEvaluationError {
        ActionEvaluationError::Requirement(RequirementEvaluationError::Unsupported {
            kind: format!("Transport unit field {field}"),
            name: RequirementValue::String(unit.conquests_id().unwrap_or(unit.name()).to_owned()),
        })
    }

    fn report_unexpected_transport_error(context: &str, error: &ActionEvaluationError) {
        // Transport-pair checks are not one action; name what was checked.
        debug_assert!(false, "could not evaluate C2C3 {context}: {error:?}");
    }

    pub(crate) fn ruleset_transport_pair_allowed_fail_closed(
        &self,
        carrier: UnitKind,
        passenger: UnitKind,
    ) -> bool {
        match self.ruleset_transport_pair_allowed(carrier, passenger) {
            Ok(allowed) => allowed,
            Err(error) => {
                Self::report_unexpected_transport_error("Transport", &error);
                false
            }
        }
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

    /// Baseline turns for a native Worker producing two points per turn.
    /// Preserve the action adapter's unavailable jobs and non-Conquests extras.
    pub(crate) fn work_activity_time(
        &self,
        kind: WorkKind,
        terrain: Terrain,
    ) -> Result<i32, ActionEvaluationError> {
        let fallback = self.extra_activity_time(kind, terrain)?;
        if fallback <= 0 || terrain.is_water() {
            return Ok(fallback);
        }
        // Conquests TFRM points multiplied by the current TERR movement cost.
        let points = match kind {
            WorkKind::Mine | WorkKind::Railroad => 12,
            WorkKind::Irrigation => 8,
            WorkKind::BuildBase(Base::Fortress | Base::Barricade) => 16,
            WorkKind::Road => 6,
            WorkKind::Plant
                if matches!(
                    terrain,
                    Terrain::Grassland | Terrain::Plains | Terrain::Tundra
                ) =>
            {
                18
            }
            WorkKind::Cultivate if terrain == Terrain::Forest => 4,
            WorkKind::Cultivate if matches!(terrain, Terrain::Jungle | Terrain::Marsh) => 16,
            WorkKind::Clean(_) => 24,
            _ => return Ok(fallback),
        };
        Ok(points * terrain.movement_cost() / 2)
    }

    /// Freeciv's `terrain_extra_build_time()` uses an extra's positive
    /// `build_time` when present; otherwise it multiplies the terrain's
    /// activity time by the extra's `build_time_factor`.
    fn extra_activity_time(
        &self,
        kind: WorkKind,
        terrain: Terrain,
    ) -> Result<i32, ActionEvaluationError> {
        if let WorkKind::Clean(target) = kind {
            let extra_name = match target {
                Contamination::Pollution => "Pollution",
                Contamination::Fallout => "Fallout",
                Contamination::Craters => "Pollution",
            };
            return super::movement_rules::MovementRules::campaign()
                .terrain_extra_removal_time(terrain, extra_name)
                .map_err(|_| {
                    SimulationRequirementContext::unsupported(
                        &SimulationRequirementContext::extra_requirement(extra_name),
                    )
                    .into()
                });
        }
        if let WorkKind::Pillage(target) = kind {
            return super::movement_rules::MovementRules::campaign()
                .terrain_pillage_time(terrain, pillage_extra(target))
                .map_err(|_| {
                    SimulationRequirementContext::unsupported(
                        &SimulationRequirementContext::extra_requirement(pillage_extra(target)),
                    )
                    .into()
                });
        }
        if matches!(kind, WorkKind::Cultivate | WorkKind::Plant) {
            let times = super::movement_rules::MovementRules::campaign()
                .terrain_activity_times(terrain)
                .map_err(|_| {
                    SimulationRequirementContext::unsupported(
                        &SimulationRequirementContext::extra_requirement(kind.name()),
                    )
                })?;
            return Ok(if kind == WorkKind::Cultivate {
                times.cultivate
            } else {
                times.plant
            });
        }
        if kind == WorkKind::Colony {
            return Ok(0);
        }
        let Some(extra_name) = build_extra_for_work(kind) else {
            let requirement = SimulationRequirementContext::extra_requirement(kind.name());
            return Err(SimulationRequirementContext::unsupported(&requirement).into());
        };
        let requirement = SimulationRequirementContext::extra_requirement(extra_name);
        let extra = extra_by_any_name(extra_name)
            .ok_or_else(|| SimulationRequirementContext::unsupported(&requirement))?;
        if extra.build_time > 0 {
            return Ok(extra.build_time);
        }
        let factor = i64::from(extra.build_time_factor);
        if factor <= 0 {
            return Err(SimulationRequirementContext::unsupported(&requirement).into());
        }
        let times = super::movement_rules::MovementRules::campaign()
            .terrain_activity_times(terrain)
            .map_err(|_| SimulationRequirementContext::unsupported(&requirement))?;
        let terrain_time = match kind {
            WorkKind::Road | WorkKind::Railroad => times.road,
            WorkKind::Irrigation | WorkKind::Farmland => times.irrigation,
            WorkKind::Mine | WorkKind::OilWell | WorkKind::OilPlatform => times.mining,
            WorkKind::BuildBase(_) => times.base,
            WorkKind::Cultivate => times.cultivate,
            WorkKind::Plant => times.plant,
            WorkKind::Colony | WorkKind::Pillage(_) | WorkKind::Clean(_) => {
                unreachable!("handled above")
            }
        };
        let result = i64::from(terrain_time) * factor;
        i32::try_from(result)
            .map_err(|_| SimulationRequirementContext::unsupported(&requirement).into())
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
            ActionId::TransportDisembark
            | ActionId::TransportDisembark2
            | ActionId::TransportDeboard => {
                actor.transport.and_then(|carrier| self.unit_by_id(carrier))
            }
            ActionId::TransportUnload => self
                .units
                .iter()
                .find(|unit| (unit.x, unit.y) == target_xy && unit.transport == Some(actor.id)),
            ActionId::UnitMove => self
                .units
                .iter()
                .find(|unit| unit.id != actor.id && (unit.x, unit.y) == target_xy),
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
    fn action_enabler_requires_both_worker_actor_and_buildable_target() {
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
    fn irrigation_enablers_are_alternatives_but_keep_each_branch_conjunctive() {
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
    fn fortify_enabler_checks_class_flag_type_flag_activity_and_tile_flag() {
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
    fn movement_enabler_checks_move_fragments_and_transport_state() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        game.units[0].moves_left = 1;
        assert!(
            game.action_available(worker, ActionId::UnitMove, (x + 1, y))
                .unwrap()
        );
        game.units[0].moves_left = 0;
        assert!(
            !game
                .action_available(worker, ActionId::UnitMove, (x + 1, y))
                .unwrap()
        );
        game.units[0].moves_left = 1;
        game.units[0].transport = Some(UnitId::new(999));
        assert!(
            !game
                .action_available(worker, ActionId::UnitMove, (x + 1, y))
                .unwrap()
        );
    }

    #[test]
    fn transport_enablers_use_target_relationship_and_destination_nativity() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let cargo = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        let ship = game.spawn_unit(crate::sim::HUMAN, UnitKind::Transport, x + 1, y);
        game.units[0].moves_left = 1;

        assert!(
            game.action_available(cargo, ActionId::TransportEmbark, (x + 1, y))
                .unwrap()
        );

        game.units[0].transport = Some(ship);
        assert!(
            game.action_available(cargo, ActionId::TransportDisembark, (x, y))
                .unwrap()
        );
        game.tile_mut(x, y).terrain = Terrain::Sea;
        assert!(
            !game
                .action_available(cargo, ActionId::TransportDisembark, (x, y))
                .unwrap()
        );
    }

    #[test]
    fn disembark_movement_selects_local_variant_at_destination_tile() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Sea;
        game.tile_mut(x + 1, y).terrain = Terrain::Grassland;
        let cargo = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        let ship = game.spawn_unit(crate::sim::HUMAN, UnitKind::Transport, x, y);
        game.units[0].moves_left = 1;
        game.units[0].transport = Some(ship);

        let cargo_unit = game.unit_by_id(cargo).unwrap().clone();
        // The generic action API evaluates Local against the unit's current
        // tile. Movement's disembark path instead evaluates both alternatives
        // after the carrier and cargo have arrived at the destination.
        assert!(
            !game
                .action_available(cargo, ActionId::TransportDisembark, (x + 1, y))
                .unwrap()
        );
        assert_eq!(
            game.transport_disembark_action_for_unit(&cargo_unit, (x + 1, y))
                .unwrap(),
            Some(ActionId::TransportDisembark)
        );

        game.tile_mut(x + 1, y).terrain = Terrain::Sea;
        assert_eq!(
            game.transport_disembark_action_for_unit(&cargo_unit, (x + 1, y))
                .unwrap(),
            Some(ActionId::TransportDisembark2)
        );
    }

    #[test]
    fn work_order_uses_extra_requirements_after_action_enabler() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        game.tile_mut(x, y).irrigation = true;
        game.players[crate::sim::HUMAN].known.push(Tech::SANITATION);
        assert!(
            game.work_action_available(worker, WorkKind::Farmland, (x, y))
                .unwrap()
        );

        game.players[crate::sim::HUMAN]
            .known
            .retain(|tech| *tech != Tech::SANITATION);
        assert!(
            !game
                .work_action_available(worker, WorkKind::Farmland, (x, y))
                .unwrap()
        );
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
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn oil_platform_uses_ruleset_enabler_without_a_native_resource_gate() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Ocean;
        game.tile_mut(x, y).resource = None;
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);
        game.players[crate::sim::HUMAN]
            .known
            .push(Tech::MINIATURIZATION);

        assert!(
            game.work_action_available(worker, WorkKind::OilPlatform, (x, y))
                .unwrap()
        );
        assert_eq!(
            game.work_activity_time(WorkKind::OilPlatform, Terrain::Ocean)
                .unwrap(),
            10
        );
    }

    #[test]
    fn projected_railroad_checks_the_ruleset_extra_requirement() {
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
        let game = Simulation::flat_world(Terrain::Grassland);
        for kind in UnitKind::all() {
            assert_eq!(
                game.ruleset_transport_capacity(kind).unwrap(),
                kind.transport_capacity()
            );
        }
        assert_eq!(
            game.ruleset_transport_capacity(UnitKind::Transport)
                .unwrap(),
            6
        );
        assert_eq!(
            game.ruleset_transport_capacity(UnitKind::NuclearSubmarine)
                .unwrap(),
            1
        );
        assert!(
            game.ruleset_transport_accepts(UnitKind::NuclearSubmarine, UnitKind::TacticalNuke)
                .unwrap()
        );
        assert!(
            !game
                .ruleset_transport_accepts(UnitKind::NuclearSubmarine, UnitKind::CruiseMissile)
                .unwrap()
        );
        assert!(
            !game
                .ruleset_transport_accepts(UnitKind::Helicopter, UnitKind::Tank)
                .unwrap()
        );
        assert!(
            game.ruleset_transport_accepts(UnitKind::Helicopter, UnitKind::Marine)
                .unwrap()
        );
        for kind in [UnitKind::Army, UnitKind::Dromon, UnitKind::Carrack] {
            assert!(
                game.ruleset_transport_accepts(kind, UnitKind::Warrior)
                    .unwrap()
            );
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
