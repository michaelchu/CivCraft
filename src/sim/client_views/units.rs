//! Unit action, selection, and context projections.

use super::super::{HUMAN, Simulation, Unit, UnitOrder};
use super::{
    Base, Contamination, PillageTarget, RenderedUnitView, SelectableUnitView, UnitActionView,
    UnitCityActionView, UnitContextView, UnitDress, UnitFidgetView, UnitKind, UnitLook, UnitState,
    WorkKind,
};

impl Simulation {
    pub(crate) fn unit_action_view(&self, id: u32) -> Option<UnitActionView> {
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
            Some((
                if road_work == WorkKind::Railroad {
                    "Build railroad [R]".to_owned()
                } else {
                    "Build road [R]".to_owned()
                },
                road_available && work_left == 0,
            ))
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
                Some((
                    if irrigation_work == WorkKind::Farmland {
                        "Build farmland [I]".to_owned()
                    } else {
                        "Irrigate [I]".to_owned()
                    },
                    irrigation_available && work_left == 0,
                ))
            } else {
                None
            };
        let mine_work = [WorkKind::OilPlatform, WorkKind::OilWell, WorkKind::Mine]
            .into_iter()
            .find(|&kind| self.work_action_available_fail_closed(id, kind, work_target))
            .unwrap_or(WorkKind::Mine);
        let mine_available = self.work_action_available_fail_closed(id, mine_work, work_target);
        let mine_action = if mine_available || stats.can_work {
            Some((
                format!("Build {} [M]", mine_work.name()),
                mine_available && work_left == 0,
            ))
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
            .map(|target| (target, target.name().to_owned()))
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
            .map(|base| (base, base.name().to_owned()))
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
            .map(|target| (target, target.name().to_owned()))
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
            transport_action: self.transport_action(unit).map(str::to_owned),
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
            automate_label: if unit.kind.is_worker() {
                "Automate"
            } else {
                "Explore"
            },
            can_disband: self.can_disband(unit, None),
            disband_cities,
        })
    }

    pub(crate) fn human_city_at_view(&self, x: i32, y: i32) -> Option<u32> {
        self.cities
            .iter()
            .find(|city| city.owner == HUMAN && (city.x, city.y) == (x, y))
            .map(|city| city.id)
    }

    pub(crate) fn human_units_at_view(&self, x: i32, y: i32) -> Vec<SelectableUnitView> {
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
                && !self.unit_goto_tiles.contains_key(&unit.id)
                && unit.order.is_none()
                && unit.state != UnitState::Sentry
                && !matches!(unit.state, UnitState::Fortifying | UnitState::Fortified)
        })
    }

    pub(crate) fn selectable_unit_ids_view(&self) -> impl Iterator<Item = u32> + '_ {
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

    pub(crate) fn unit_position_view(&self, id: u32) -> Option<(i32, i32)> {
        self.unit_by_id(id).map(|unit| (unit.x, unit.y))
    }

    pub(crate) fn newest_city_id_view(&self) -> Option<u32> {
        self.cities.last().map(|city| city.id)
    }

    pub(crate) fn unit_fidget_view(&self, id: u32) -> Option<UnitFidgetView> {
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
        let status = if unit.work_left > 0 {
            format!(
                "Building {} - {} turns",
                unit.work_kind
                    .map(|work| work.name())
                    .unwrap_or("improvement"),
                self.project_turns_left(unit)
            )
        } else if let Some(carrier) = unit.transport {
            self.units
                .iter()
                .find(|ship| ship.id == carrier)
                .map_or_else(
                    || "Aboard transport".to_owned(),
                    |ship| format!("Aboard {}", ship.kind.name()),
                )
        } else if unit.kind.transport_capacity() > 0 {
            format!(
                "Cargo {}/{}",
                self.cargo_count(unit.id),
                self.unit_transport_capacity(unit)
            )
        } else if unit.automated {
            "Automated".to_owned()
        } else {
            match unit.state {
                UnitState::Idle => "Ready".to_owned(),
                UnitState::Fortifying => "Fortifying".to_owned(),
                UnitState::Fortified => "Fortified (+50% defense)".to_owned(),
                UnitState::Sentry => "Sentry".to_owned(),
            }
        };
        let status = if unit.kind.is_fixed_wing_aircraft() {
            let patrol = if matches!(unit.order, Some(UnitOrder::AirSuperiority { .. })) {
                "Air Superiority"
            } else {
                status.as_str()
            };
            format!("{patrol} · Range {}", unit.kind.operational_range())
        } else if unit.kind.is_aircraft() {
            format!(
                "{status} · Fuel {}/{}",
                unit.fuel,
                unit.kind.fuel_capacity()
            )
        } else {
            status
        };
        let status = if unit.veteran > 0 {
            format!("{status} · {}", unit.rank_name())
        } else {
            status
        };
        UnitContextView {
            kind: unit.kind,
            owner: unit.owner,
            dress: self.unit_dress(unit),
            hp: unit.hp,
            max_hp: unit.max_hit_points(),
            terrain_name: self.tile(unit.x, unit.y).terrain.name(),
            resting: unit.state != UnitState::Idle,
            status,
            moves_left: unit.moves_left,
            can_march: unit.transport.is_none()
                && unit.work_left == 0
                && !matches!(unit.state, UnitState::Fortifying | UnitState::Fortified),
            rank: unit.rank_name(),
            attack: self.unit_attack_strength(unit),
            defense: unit.kind.stats().defense,
            moves: {
                let fragments = super::super::movement_rules::campaign_move_fragments();
                let full = if unit.kind == UnitKind::Army {
                    self.army_move_rate(unit) / fragments
                } else {
                    unit.kind.stats().moves
                };
                (move_points(unit.moves_left, fragments), full)
            },
        }
    }

    pub(crate) fn unit_context_view_for_rendered(
        &self,
        unit: &RenderedUnitView,
    ) -> Option<UnitContextView> {
        unit.context.clone()
    }

    pub(crate) fn unit_context_view_by_id(&self, id: u32) -> Option<UnitContextView> {
        self.unit_by_id(id).map(|unit| self.unit_context_view(unit))
    }
}

/// Whole points, with the fraction a road leaves over: "2", "1 2/3".
fn move_points(left: i32, fragments: i32) -> String {
    let (whole, part) = (left.max(0) / fragments, left.max(0) % fragments);
    let (mut a, mut b) = (part, fragments);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    match (whole, part) {
        (_, 0) => whole.to_string(),
        (0, _) => format!("{}/{}", part / a, fragments / a),
        _ => format!("{whole} {}/{}", part / a, fragments / a),
    }
}

#[cfg(test)]
mod move_point_tests {
    #[test]
    fn move_points_show_the_fraction_left_by_roads() {
        for (left, shown) in [(12, "2"), (10, "1 2/3"), (3, "1/2"), (0, "0")] {
            assert_eq!(super::move_points(left, 6), shown);
        }
    }
}
