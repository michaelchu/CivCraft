//! Unit action, selection, and context projections.

use super::super::{City, CityId, Simulation, Unit, UnitId, UnitOrder};
use super::{
    Base, Contamination, PillageTarget, RenderedUnitView, TransportAction, UnitKind, UnitState,
    WorkKind,
};
use crate::rules::engine_rules::ActionId;

/// A unit whose art differs from the usual one for its kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnitLook {
    #[default]
    Plain,
    /// A Worker serving a civilization other than its own.
    Enslaved,
    /// A Scientific Great Leader.
    Scientist,
}

/// What picks a unit's art and sounds, besides its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitDress {
    pub era: usize,
    pub look: UnitLook,
}

/// The values needed to draw the selected unit's context card, without
/// exposing player, tile, transport, or movement-rule lookups to that view.
#[derive(Clone)]
pub struct UnitContextView {
    pub kind: UnitKind,
    /// The type's name, or a Great Leader's own.
    pub name: &'static str,
    pub owner: usize,
    pub dress: UnitDress,
    pub hp: i32,
    pub max_hp: i32,
    pub terrain_name: &'static str,
    pub activity: UnitActivity,
    /// Range or fuel, for aircraft only.
    pub air: Option<AirStatus>,
    pub moves_left: i32,
    pub rank: &'static str,
    pub attack: i32,
    pub defense: i32,
    /// Movement as the info box shows it: points left and a full turn's.
    pub moves: MovePoints,
    /// Free to join a stack move.
    pub can_march: bool,
    /// Fortifying, fortified or on sentry duty.
    pub resting: bool,
}

/// What a unit is doing, as its context card describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitActivity {
    /// Building a terrain improvement; `work` is `None` when it is unknown.
    Working {
        work: Option<WorkKind>,
        turns_left: i32,
    },
    /// Carried by a transport; `carrier` is `None` when it cannot be seen.
    Aboard {
        carrier: Option<UnitKind>,
    },
    /// A transport with its cargo count and capacity.
    Carrying {
        cargo: usize,
        capacity: usize,
    },
    Automated,
    /// Not otherwise busy: idle, fortifying, fortified or on sentry.
    Standing(UnitState),
}

/// An aircraft's reach, shown beside its activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirStatus {
    /// A fixed-wing aircraft's operational range, and whether it is flying
    /// an air-superiority patrol.
    Range { range: i32, air_superiority: bool },
    /// A helicopter or missile's fuel left and capacity.
    Fuel { left: u8, capacity: u8 },
}

/// Movement points left in a turn, counted in road fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovePoints {
    /// Fragments left this turn, never negative.
    pub left: i32,
    /// Fragments in one whole movement point.
    pub fragments: i32,
    /// Whole points in a full turn.
    pub full: i32,
}

#[derive(Clone)]
pub struct UnitActionView {
    pub unit_kind: UnitKind,
    /// A Great Leader's own name, if he has one.
    pub leader_name: Option<&'static str>,
    /// A Leader that rushes Great Wonders instead of fighting.
    pub scientific: bool,
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    pub work_left: i32,
    pub upgrade: Option<(UnitKind, i32, bool)>,
    pub paradrop: bool,
    pub bombard: bool,
    pub precision_bombard: bool,
    pub air_superiority: bool,
    pub rebase: bool,
    pub recon: bool,
    pub has_order: bool,
    pub capture_units: bool,
    pub form_army: bool,
    pub start_age_of_science: bool,
    pub cities: Vec<UnitCityActionView>,
    pub nuclear_weapon: bool,
    pub nuclear_strike: bool,
    pub transport_action: Option<TransportAction>,
    pub unload_all: bool,
    pub can_connect: bool,
    pub can_patrol: bool,
    pub found_city: Option<bool>,
    /// Offered with `road_work`; `true` when it can start now.
    pub road_action: Option<bool>,
    pub road_work: WorkKind,
    /// Offered with `irrigation_work`; `true` when it can start now.
    pub irrigation_action: Option<bool>,
    pub irrigation_work: WorkKind,
    /// Offered with `mine_work`; `true` when it can start now.
    pub mine_action: Option<bool>,
    pub mine_work: WorkKind,
    /// Offered on a resource a colony could stand on; `true` when it can
    /// start now.
    pub colony_action: Option<bool>,
    pub terrain_work: Vec<WorkKind>,
    pub clean_targets: Vec<Contamination>,
    pub base_work: Vec<Base>,
    pub pillage_targets: Vec<PillageTarget>,
    pub fortify: bool,
    pub set_home_city: bool,
    pub automate: bool,
    /// Automation explores rather than improving terrain.
    pub automate_explores: bool,
    /// Airfields it may be airlifted to, each with the name of the nearest city.
    pub airlift_airfields: Vec<((i32, i32), String)>,
    pub can_disband: bool,
    pub disband_cities: Vec<(CityId, String)>,
}

#[derive(Clone)]
pub struct UnitCityActionView {
    pub id: CityId,
    pub name: String,
    pub can_airlift: bool,
    pub can_join: bool,
    pub can_complete_production: bool,
}

pub struct SelectableUnitView {
    pub id: UnitId,
    pub transported: bool,
}

pub struct UnitFidgetView {
    pub id: UnitId,
    pub kind: UnitKind,
    pub dress: UnitDress,
    pub state: UnitState,
    pub working: bool,
}

impl Simulation {
    pub fn unit_action_view(&self, unit_id: UnitId) -> Option<UnitActionView> {
        let unit = self.unit(unit_id)?;
        let id = unit.id;
        let owner_gold = self.players[unit.owner].gold;
        let stats = unit.kind.stats();
        let tile = self.tile(unit.x, unit.y);
        let work_target = (unit.x, unit.y);
        let work_left = unit.work_left;
        let cities = self
            .cities
            .iter()
            .map(|city| UnitCityActionView {
                id: city.city_id(),
                name: city.name.clone(),
                can_airlift: self.can_airlift(unit, city),
                can_join: self.can_join_city(unit, city),
                can_complete_production: self.can_complete_production(unit, city)
                    && self.viewer_sees_at(city.x, city.y),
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
        let irrigation_work = WorkKind::Irrigation;
        let irrigation_available =
            self.work_action_available_fail_closed(id, irrigation_work, work_target);
        let irrigation_action =
            if unit.transport.is_none() && (irrigation_available || stats.can_work) {
                Some(irrigation_available && work_left == 0)
            } else {
                None
            };
        let mine_work = WorkKind::Mine;
        let mine_available = self.work_action_available_fail_closed(id, mine_work, work_target);
        let mine_action = if mine_available || stats.can_work {
            Some(mine_available && work_left == 0)
        } else {
            None
        };
        let colony_action = self
            .colony_resource(unit)
            .map(|_| work_left == 0 && unit.moves_left > 0);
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
        let base_work = Base::ALL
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
        let airlift_airfields = self
            .airlift_airfields(unit)
            .into_iter()
            .map(|(x, y)| {
                let near = self
                    .cities_owned_by(unit.owner)
                    .min_by_key(|city| (self.map_distance(x, y, city.x, city.y), city.id))
                    .map_or_else(String::new, |city| format!(" near {}", city.name));
                ((x, y), format!("Airfield{near}"))
            })
            .collect();
        let disband_cities = self
            .cities
            .iter()
            .filter(|city| self.can_disband(unit, Some(city)))
            .map(|city| (city.city_id(), city.name.clone()))
            .collect();
        Some(UnitActionView {
            unit_kind: unit.kind,
            leader_name: unit.leader_name,
            scientific: unit.scientific,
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
            start_age_of_science: self.can_start_age_of_science(unit),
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
            colony_action,
            terrain_work,
            clean_targets,
            base_work,
            pillage_targets,
            fortify: unit.transport.is_none()
                && self.action_available_fail_closed(id, ActionId::Fortify, work_target),
            set_home_city: self.home_city_target(unit).is_some(),
            automate: unit.automated || unit.kind.can_automate(),
            automate_explores: !unit.kind.is_worker(),
            airlift_airfields,
            can_disband: self.can_disband(unit, None),
            disband_cities,
        })
    }

    pub fn human_city_at_view(&self, x: i32, y: i32) -> Option<CityId> {
        self.cities
            .iter()
            .find(|city| self.is_viewer(city.owner) && (city.x, city.y) == (x, y))
            .map(City::city_id)
    }

    pub fn human_units_at_view(&self, x: i32, y: i32) -> Vec<SelectableUnitView> {
        let mut units = self
            .units
            .iter()
            .rev()
            .filter(|unit| self.is_viewer(unit.owner) && (unit.x, unit.y) == (x, y))
            .map(|unit| SelectableUnitView {
                id: unit.unit_id(),
                transported: unit.transport.is_some(),
            })
            .collect::<Vec<_>>();
        units.sort_by_key(|unit| unit.transported);
        units
    }

    pub fn visible_unit_ids_at_view(&self, x: i32, y: i32) -> Vec<UnitId> {
        let foreign_city = self
            .observed_city_owner(self.viewer(), x, y)
            .is_some_and(|owner| !self.is_viewer(owner));
        if foreign_city {
            return Vec::new();
        }
        let mut units = self
            .units
            .iter()
            .rev()
            .filter(|unit| (unit.x, unit.y) == (x, y) && self.unit_visible_to_viewer(unit))
            .map(|unit| (unit.unit_id(), unit.transport.is_some()))
            .collect::<Vec<_>>();
        units.sort_by_key(|&(_, transported)| transported);
        units.into_iter().map(|(id, _)| id).collect()
    }

    fn selectable_units(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|unit| {
            self.is_viewer(unit.owner)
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

    pub fn selectable_unit_ids_view(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.selectable_units().map(Unit::unit_id)
    }

    #[cfg(test)]
    pub(crate) fn selectable_units_view(&self) -> Vec<SelectableUnitView> {
        self.selectable_units()
            .map(|unit| SelectableUnitView {
                id: unit.unit_id(),
                transported: unit.transport.is_some(),
            })
            .collect()
    }

    pub fn unit_position_view(&self, id: UnitId) -> Option<(i32, i32)> {
        self.unit(id).map(|unit| (unit.x, unit.y))
    }

    pub fn newest_city_id_view(&self) -> Option<CityId> {
        self.cities.last().map(City::city_id)
    }

    pub fn unit_fidget_view(&self, id: UnitId) -> Option<UnitFidgetView> {
        let unit = self.unit(id)?;
        Some(UnitFidgetView {
            id: unit.unit_id(),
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
            name: unit.display_name(),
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
            defense: if unit.kind == UnitKind::Army {
                self.army_defense_value(unit)
                    .unwrap_or(unit.kind.stats().defense)
            } else {
                unit.kind.stats().defense
            },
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

    pub fn unit_context_view_by_id(&self, id: UnitId) -> Option<UnitContextView> {
        self.unit(id).map(|unit| self.unit_context_view(unit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_unit_ids_at_view_lists_open_enemy_stacks_but_not_foreign_city_garrisons() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (hx, hy) = (10, 20);
        game.tile_mut(hx, hy).terrain = crate::sim::Terrain::Grassland;
        game.create_city(crate::sim::HUMAN, hx, hy);
        let (tx, ty) = game.map_wrap.offset(hx, hy, 1, 0).unwrap();
        let (fx, fy) = game.map_wrap.offset(hx, hy, 1, 1).unwrap();
        game.tile_mut(tx, ty).terrain = crate::sim::Terrain::Grassland;
        game.tile_mut(fx, fy).terrain = crate::sim::Terrain::Grassland;

        let e1 = game.spawn_unit(1, UnitKind::Warrior, tx, ty);
        let e2 = game.spawn_unit(1, UnitKind::Spearman, tx, ty);
        game.refresh_visibility();
        let visible = game.visible_unit_ids_at_view(tx, ty);
        assert_eq!(visible.len(), 2);
        assert!(visible.contains(&e1));
        assert!(visible.contains(&e2));

        game.create_city(1, fx, fy);
        game.spawn_unit(1, UnitKind::Spearman, fx, fy);
        game.refresh_visibility();
        assert!(game.visible_unit_ids_at_view(fx, fy).is_empty());
    }
}
