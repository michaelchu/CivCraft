//! Unit action, selection, and context projections.

use super::super::{HUMAN, Simulation, Unit, UnitOrder};
use super::{
    AirStatus, Base, Contamination, MovePoints, PillageTarget, RenderedUnitView,
    SelectableUnitView, UnitActionView, UnitActivity, UnitCityActionView, UnitContextView,
    UnitDress, UnitFidgetView, UnitKind, UnitLook, UnitState, WorkKind,
};

impl Simulation {
    pub fn unit_action_view(&self, id: u32) -> Option<UnitActionView> {
        let unit = self.unit_by_id(id)?;
        let owner_gold = self.players[unit.owner].gold;
        let stats = unit.kind.stats();
        let tile = self.tile(unit.x, unit.y);
        let work_target = (unit.x, unit.y);
        let work_left = unit.work_left;
        let cities = self
            .cities
            .iter()
            .map(|city| UnitCityActionView {
                id: city.id,
                name: city.name.clone(),
                can_airlift: self.can_airlift(unit, city),
                can_join: self.can_join_city(unit, city),
                can_complete_production: self.can_complete_production(unit, city)
                    && self.tile(city.x, city.y).visible,
            })
            .collect();
        let upgrade = self
            .paid_upgrade(unit)
            .map(|(target, price)| (target, price, owner_gold >= price));
        let road_work = if tile.road {
            WorkKind::Railroad
        } else {
            WorkKind::Road
        };
        let road_available = self.work_action_available_fail_closed(id, road_work, work_target);
        let road_action = if unit.transport.is_none() && (road_available || stats.can_work) {
            Some(road_available && work_left == 0)
        } else {
            None
        };
        let irrigation_work = if tile.irrigation {
            WorkKind::Farmland
        } else {
            WorkKind::Irrigation
        };
        let irrigation_available =
            self.work_action_available_fail_closed(id, irrigation_work, work_target);
        let irrigation_action =
            if unit.transport.is_none() && (irrigation_available || stats.can_work) {
                Some(irrigation_available && work_left == 0)
            } else {
                None
            };
        let mine_work = [WorkKind::OilPlatform, WorkKind::OilWell, WorkKind::Mine]
            .into_iter()
            .find(|&kind| self.work_action_available_fail_closed(id, kind, work_target))
            .unwrap_or(WorkKind::Mine);
        let mine_available = self.work_action_available_fail_closed(id, mine_work, work_target);
        let mine_action = if mine_available || stats.can_work {
            Some(mine_available && work_left == 0)
        } else {
            None
        };
        let terrain_work = [WorkKind::Cultivate, WorkKind::Plant]
            .into_iter()
            .filter(|&kind| {
                self.terrain_work(unit, kind).is_some()
                    && self.work_action_available_fail_closed(id, kind, work_target)
            })
            .collect();
        let clean_targets = if unit.transport.is_none() {
            [
                Contamination::Pollution,
                Contamination::Fallout,
                Contamination::Craters,
            ]
            .into_iter()
            .filter(|&target| {
                tile.has_contamination(target)
                    && self.work_action_available_fail_closed(
                        id,
                        WorkKind::Clean(target),
                        work_target,
                    )
                    && self
                        .work_activity_time(WorkKind::Clean(target), tile.terrain)
                        .is_ok()
            })
            .collect()
        } else {
            Vec::new()
        };
        let base_work = [Base::Fort, Base::Fortress, Base::Airstrip, Base::Airbase]
            .into_iter()
            .filter(|&base| {
                self.base_work_time(unit, base).is_some()
                    && self.work_action_available_fail_closed(
                        id,
                        WorkKind::BuildBase(base),
                        work_target,
                    )
            })
            .collect();
        let base_target = tile.base.map(PillageTarget::Base);
        let pillage_targets = PillageTarget::ALL
            .into_iter()
            .chain(base_target)
            .filter(|&target| {
                self.can_pillage(unit, target)
                    && self.work_action_available_fail_closed(
                        id,
                        WorkKind::Pillage(target),
                        work_target,
                    )
            })
            .collect();
        let disband_cities = self
            .cities
            .iter()
            .filter(|city| self.can_disband(unit, Some(city)))
            .map(|city| (city.id, city.name.clone()))
            .collect();
        Some(UnitActionView {
            unit_name: if unit.scientific {
                "Scientific Leader"
            } else {
                unit.kind.name()
            },
            owner: unit.owner,
            x: unit.x,
            y: unit.y,
            work_left,
            upgrade,
            paradrop: self.can_begin_paradrop(unit),
            bombard: self.can_begin_bombard(unit),
            precision_bombard: self.can_precision_bomb(unit),
            air_superiority: self.can_set_air_superiority(unit)
                && !matches!(unit.order, Some(UnitOrder::AirSuperiority { .. })),
            rebase: self.can_begin_rebase(unit),
            recon: self.can_begin_recon(unit),
            has_order: unit.order.is_some(),
            capture_units: self.can_begin_capture_units(unit),
            form_army: self.can_form_army(unit),
            cities,
            nuclear_weapon: unit.kind.is_nuclear_weapon(),
            nuclear_strike: self.can_begin_nuclear_strike(unit),
            transport_action: self.transport_action(unit),
            unload_all: self.can_unload_all(unit),
            can_connect: self.can_start_connect(unit),
            can_patrol: self.can_start_patrol(unit),
            found_city: (stats.can_found && unit.transport.is_none())
                .then(|| self.founding_blocker(unit).is_none()),
            road_action,
            road_work,
            irrigation_action,
            irrigation_work,
            mine_action,
            mine_work,
            terrain_work,
            clean_targets,
            base_work,
            pillage_targets,
            fortify: unit.transport.is_none()
                && self.action_available_fail_closed(id, "Fortify", work_target),
            set_home_city: self.home_city_target(unit).is_some(),
            automate: unit.automated || unit.kind.can_automate(),
            automate_explores: !unit.kind.is_worker(),
            can_disband: self.can_disband(unit, None),
            disband_cities,
        })
    }

    pub fn human_city_at_view(&self, x: i32, y: i32) -> Option<u32> {
        self.cities
            .iter()
            .find(|city| city.owner == HUMAN && (city.x, city.y) == (x, y))
            .map(|city| city.id)
    }

    pub fn human_units_at_view(&self, x: i32, y: i32) -> Vec<SelectableUnitView> {
        let mut units = self
            .units
            .iter()
            .rev()
            .filter(|unit| unit.owner == HUMAN && (unit.x, unit.y) == (x, y))
            .map(|unit| SelectableUnitView {
                id: unit.id,
                transported: unit.transport.is_some(),
            })
            .collect::<Vec<_>>();
        units.sort_by_key(|unit| unit.transported);
        units
    }

    fn selectable_units(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|unit| {
            unit.owner == HUMAN
                && !self.is_army_member(unit)
                && unit.moves_left > 0
                && unit.work_left == 0
                && !unit.automated
                && !self.goto_orders.has(unit.id)
                && unit.order.is_none()
                && unit.state != UnitState::Sentry
                && !matches!(unit.state, UnitState::Fortifying | UnitState::Fortified)
        })
    }

    pub fn selectable_unit_ids_view(&self) -> impl Iterator<Item = u32> + '_ {
        self.selectable_units().map(|unit| unit.id)
    }

    #[cfg(test)]
    pub(crate) fn selectable_units_view(&self) -> Vec<SelectableUnitView> {
        self.selectable_units()
            .map(|unit| SelectableUnitView {
                id: unit.id,
                transported: unit.transport.is_some(),
            })
            .collect()
    }

    pub fn unit_position_view(&self, id: u32) -> Option<(i32, i32)> {
        self.unit_by_id(id).map(|unit| (unit.x, unit.y))
    }

    pub fn newest_city_id_view(&self) -> Option<u32> {
        self.cities.last().map(|city| city.id)
    }

    pub fn unit_fidget_view(&self, id: u32) -> Option<UnitFidgetView> {
        let unit = self.unit_by_id(id)?;
        Some(UnitFidgetView {
            id: unit.id,
            kind: unit.kind,
            dress: self.unit_dress(unit),
            state: unit.state,
            working: unit.work_kind.is_some(),
        })
    }

    pub(in crate::sim) fn unit_dress(&self, unit: &Unit) -> UnitDress {
        let look = match unit.kind {
            UnitKind::Worker if unit.nationality != unit.owner => UnitLook::Enslaved,
            UnitKind::Leader if unit.scientific => UnitLook::Scientist,
            _ => UnitLook::Plain,
        };
        UnitDress {
            era: self.research_era(unit.owner).index(),
            look,
        }
    }

    /// Projects a unit and adjacent campaign state for the context card.
    /// `unit` may be the presentation playback snapshot for an active animation.
    pub(crate) fn unit_context_view(&self, unit: &Unit) -> UnitContextView {
        let activity = if unit.work_left > 0 {
            UnitActivity::Working {
                work: unit.work_kind,
                turns_left: self.project_turns_left(unit),
            }
        } else if let Some(carrier) = unit.transport {
            UnitActivity::Aboard {
                carrier: self
                    .units
                    .iter()
                    .find(|ship| ship.id == carrier)
                    .map(|ship| ship.kind),
            }
        } else if unit.kind.transport_capacity() > 0 {
            UnitActivity::Carrying {
                cargo: self.cargo_count(unit.id),
                capacity: self.unit_transport_capacity(unit),
            }
        } else if unit.automated {
            UnitActivity::Automated
        } else {
            UnitActivity::Standing(unit.state)
        };
        let air = if unit.kind.is_fixed_wing_aircraft() {
            Some(AirStatus::Range {
                range: unit.kind.operational_range(),
                air_superiority: matches!(unit.order, Some(UnitOrder::AirSuperiority { .. })),
            })
        } else if unit.kind.is_aircraft() {
            Some(AirStatus::Fuel {
                left: unit.fuel,
                capacity: unit.kind.fuel_capacity(),
            })
        } else {
            None
        };
        UnitContextView {
            kind: unit.kind,
            owner: unit.owner,
            dress: self.unit_dress(unit),
            hp: unit.hp,
            max_hp: unit.max_hit_points(),
            terrain_name: self.tile(unit.x, unit.y).terrain.name(),
            resting: unit.state != UnitState::Idle,
            activity,
            air,
            moves_left: unit.moves_left,
            can_march: unit.transport.is_none()
                && unit.work_left == 0
                && !matches!(unit.state, UnitState::Fortifying | UnitState::Fortified),
            rank: unit.rank_name(),
            attack: self.unit_attack_strength(unit),
            defense: unit.kind.stats().defense,
            moves: {
                let fragments = super::super::movement_rules::campaign_move_fragments();
                MovePoints {
                    left: unit.moves_left.max(0),
                    fragments,
                    full: if unit.kind == UnitKind::Army {
                        self.army_move_rate(unit) / fragments
                    } else {
                        unit.kind.stats().moves
                    },
                }
            },
        }
    }

    pub fn unit_context_view_for_rendered(
        &self,
        unit: &RenderedUnitView,
    ) -> Option<UnitContextView> {
        unit.context.clone()
    }

    pub fn unit_context_view_by_id(&self, id: u32) -> Option<UnitContextView> {
        self.unit_by_id(id).map(|unit| self.unit_context_view(unit))
    }
}
