//! Paratrooper launch and landing rules.

use super::{City, Simulation, Unit, UnitKind, UnitState, military_observation};
use crate::rules::engine_rules::ActionId;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{Base, EIGHT_WAY_DIRS, EffectKind, Tile};

fn selected_paratroopers_range(kind: UnitKind) -> Option<i32> {
    crate::sim::action_rules::unit_paratroopers_range(kind)
}

impl Simulation {
    fn paradrop_tile_is_native(&self, kind: UnitKind, tile: &Tile) -> bool {
        self.pf_native_tile_data(kind, tile)
    }

    fn selected_paradrop_action(
        &self,
        unit: &Unit,
        target: (i32, i32),
        target_state: &Tile,
    ) -> Option<ActionId> {
        [
            ActionId::ParadropUnitEnter,
            ActionId::ParadropUnitEnterConquer,
        ]
        .into_iter()
        .find(|&action| {
            self.action_available_for_unit_with_target_state_fail_closed(
                unit,
                action,
                target,
                target_state,
            )
        })
    }

    fn airlift_capacity(&self, city: &City) -> Option<i64> {
        let context = crate::sim::action_rules::SimulationRequirementContext::for_city_at(
            self,
            city,
            Some((city.x, city.y)),
        );
        crate::rules::engine_rules::effect_value(
            &crate::rules::engine_rules::RulesetData::campaign_default().effects,
            EffectKind::Airlift,
            &context,
        )
        .ok()
    }

    /// Whether the city has an Airport. Both ends of an airlift need one
    /// (`0x5d3c40`, `0x536644`), and so does the city a drop starts from.
    fn has_airlift_building(&self, city: &City) -> bool {
        self.airlift_capacity(city).is_some_and(|value| value > 0)
    }

    /// Whether `unit` may leave by air for `destination` from where it stands:
    /// its own city's Airport or its nation's Airfield, unless that has sent
    /// its one airlift this turn (`0x5d3c40`).
    fn can_depart_by_airlift(&self, unit: &Unit, destination: (i32, i32)) -> bool {
        // Airlifts have no range limit (`airlift_max_range = "unlimited"`).
        let at = (unit.x, unit.y);
        at != destination
            && unit.transport.is_none()
            && self.pf_native_tile(unit.kind, destination.0, destination.1)
            && self.action_available_for_unit_fail_closed(unit, ActionId::AirliftUnit, destination)
            && match self.city_at(at.0, at.1) {
                Some(city) => {
                    city.owner == unit.owner
                        && !city.airlift_used
                        && self.has_airlift_building(city)
                }
                None => {
                    self.owns_airfield(unit.owner, at.0, at.1) && !self.airfields_used.contains(&at)
                }
            }
    }

    fn owns_airfield(&self, owner: usize, x: i32, y: i32) -> bool {
        self.tile(x, y).base == Some(Base::Airfield) && self.structure_owner(x, y) == Some(owner)
    }

    pub fn can_airlift(&self, unit: &Unit, destination: &City) -> bool {
        destination.owner == unit.owner
            && self.has_airlift_building(destination)
            && self.can_depart_by_airlift(unit, (destination.x, destination.y))
    }

    /// Whether `unit` may be airlifted to its nation's Airfield on (x, y)
    /// (`0x5d20cc`).
    pub fn can_airlift_to_airfield(&self, unit: &Unit, (x, y): (i32, i32)) -> bool {
        self.map_wrap.normalize(x, y) == Some((x, y))
            && self.owns_airfield(unit.owner, x, y)
            && self
                .tile_units_ordered(x, y)
                .all(|other| other.owner == unit.owner)
            && self.can_depart_by_airlift(unit, (x, y))
    }

    /// Its nation's Airfields `unit` may be airlifted to now.
    pub fn airlift_airfields(&self, unit: &Unit) -> Vec<(i32, i32)> {
        self.structures
            .keys()
            .copied()
            .filter(|&at| self.can_airlift_to_airfield(unit, at))
            .collect()
    }

    pub(in crate::sim) fn airlift(&mut self, id: UnitId, destination: CityId) -> bool {
        let (Some(unit), Some(city)) = (self.unit_by_id(id), self.city_by_id(destination)) else {
            return false;
        };
        if !self.can_airlift(unit, city) {
            return false;
        }
        let (to, name) = ((city.x, city.y), city.name.clone());
        self.finish_airlift(id, to, &name);
        true
    }

    pub(in crate::sim) fn airlift_to_airfield(&mut self, id: UnitId, to: (i32, i32)) -> bool {
        if self
            .unit_by_id(id)
            .is_none_or(|unit| !self.can_airlift_to_airfield(unit, to))
        {
            return false;
        }
        self.finish_airlift(id, to, "an Airfield");
        true
    }

    fn finish_airlift(&mut self, id: UnitId, (x, y): (i32, i32), name: &str) {
        let Some(index) = self.unit_index_by_id(id) else {
            return;
        };
        let unit = &mut self.units[index];
        let owner = unit.owner;
        let from = (unit.x, unit.y);
        (unit.x, unit.y) = (x, y);
        unit.transport = None;
        unit.moves_left = 0;
        unit.moved = true;
        unit.state = UnitState::Idle;
        unit.clear_work();
        self.list_order.unit(unit);
        self.record_transport_change(id, None);
        // One departure a turn for each Airport or Airfield; arrivals are free.
        if let Some(city) = self.cities.iter_mut().find(|c| (c.x, c.y) == from) {
            city.airlift_used = true;
        } else {
            self.airfields_used.insert(from);
        }
        self.refresh_diplomatic_contact_at(owner, x, y);
        self.refresh_visibility();
        if self.is_viewer(owner) {
            self.add_event(format!("A unit was airlifted to {name}."));
        }
    }

    /// Whether `unit` may drop from where it stands (`0x5d0040`): it has not
    /// moved this turn, and the city has an Airport or the tile an Airfield.
    pub(crate) fn can_begin_paradrop(&self, unit: &Unit) -> bool {
        !unit.paradropped
            && unit.moves_left >= self.unit_move_rate(unit)
            && self
                .city_at(unit.x, unit.y)
                .is_none_or(|city| self.has_airlift_building(city))
            && unit.work_left == 0
            && unit.transport.is_none()
            && (self.action_available_for_unit_fail_closed(
                unit,
                ActionId::ParadropUnitEnter,
                (unit.x, unit.y),
            ) || self.action_available_for_unit_fail_closed(
                unit,
                ActionId::ParadropUnitEnterConquer,
                (unit.x, unit.y),
            ))
    }

    fn paradrop_tile_legal(&self, unit: &Unit, x: i32, y: i32) -> bool {
        let Some(range) = selected_paratroopers_range(unit.kind) else {
            return false;
        };
        let distance = self.map_distance(unit.x, unit.y, x, y);
        if !(0..self.map_wrap.height()).contains(&y) || distance < 1 || distance > range {
            return false;
        }
        let Some(target_state) = self.known_tile_for(unit.owner, x, y) else {
            return false;
        };
        // A foreign unit in sight closes the tile; an unseen one is fatal.
        if self.units.iter().any(|other| {
            (other.x, other.y) == (x, y)
                && other.owner != unit.owner
                && self.unit_visible_to(unit.owner, other)
        }) {
            return false;
        }
        (self.observed_city_owner(unit.owner, x, y).is_some()
            || self.paradrop_tile_is_native(unit.kind, target_state))
            && self
                .selected_paradrop_action(unit, (x, y), target_state)
                .is_some()
    }

    pub(in crate::sim) fn run_ai_paratrooper(&mut self, unit: &Unit) -> bool {
        // daiparadrop.c first clears immediate threats and opportunistic
        // attacks before considering a jump.
        if !self.ai_military_rampage(unit.id, 1, 99999) {
            return true;
        }
        let Some(unit) = self.unit_by_id(unit.id).cloned() else {
            return true;
        };
        if !self.can_begin_paradrop(&unit) || unit.hp * 2 < unit.max_hit_points() {
            return false;
        }
        let owner = unit.owner;
        if self
            .cities
            .iter()
            .any(|city| city.owner == owner && (city.x, city.y) == (unit.x, unit.y))
            && !self.units.iter().any(|guard| {
                guard.id != unit.id
                    && guard.owner == owner
                    && guard.kind.is_military()
                    && guard.transport.is_none()
                    && (guard.x, guard.y) == (unit.x, unit.y)
            })
        {
            return false;
        }

        let empty = |x, y| self.units.iter().all(|other| (other.x, other.y) != (x, y));
        let cities = self.cities.iter().filter(|city| {
            self.paradrop_tile_legal(&unit, city.x, city.y) && empty(city.x, city.y)
        });
        let threatened = cities
            .clone()
            .filter(|city| city.owner == owner)
            .filter_map(|city| {
                let danger = self
                    .city_threats(city)
                    .map(|(_, danger)| danger)
                    .sum::<i32>();
                (danger > 0).then_some((city.size * danger, city))
            })
            .max_by_key(|&(score, city)| (score, std::cmp::Reverse(city.id)));
        if let Some((_, city)) = threatened {
            return self.paradrop(unit.id, city.x, city.y);
        }

        let mut best = None;
        let mut best_value = 0.0;
        let range = selected_paratroopers_range(unit.kind).unwrap_or(0);
        let mut candidates = self.map_wrap.tiles_within_steps(unit.x, unit.y, range);
        candidates.sort_unstable_by_key(|&(x, y, _)| self.map_wrap.index(x, y));
        for (x, y, _) in candidates {
            if !empty(x, y)
                || !self.paradrop_tile_legal(&unit, x, y)
                || self
                    .cities
                    .iter()
                    .any(|city| (city.x, city.y) == (x, y) && owner != city.owner)
            {
                continue;
            }
            let mut staged = unit.clone();
            (staged.x, staged.y) = (x, y);
            for (dx, dy) in EIGHT_WAY_DIRS {
                let Some((tx, ty)) = self.map_wrap.eight_way_offset(x, y, dx, dy) else {
                    continue;
                };
                if !self.tile(tx, ty).known_by[owner]
                    || self.tile(tx, ty).terrain.is_water()
                    || self.treaty_blocks_move(&staged, tx, ty)
                {
                    continue;
                }
                let Some(defender) = self
                    .attack_target_id(&staged, tx, ty)
                    .and_then(|id| self.unit_by_id(id))
                else {
                    continue;
                };
                let chance = self.fight_forecast(&staged, defender, tx, ty).win;
                let threatened_hp: i32 = self
                    .combat_stack_losses(defender, &staged)
                    .filter(|unit| unit.transport.is_none())
                    .map(|unit| unit.hp)
                    .sum();
                let value = chance * f64::from(threatened_hp * 100) - f64::from(staged.hp * 100)
                    + f64::from(self.tile(x, y).terrain.defense_bonus() / 10);
                if value > best_value {
                    best_value = value;
                    best = Some((x, y));
                }
            }
        }
        best.is_some_and(|(x, y)| self.paradrop(unit.id, x, y))
    }

    /// Rival paratroopers landing where we can see them: `MADEAIRDROP`.
    pub(in crate::sim) fn report_airdrop(&mut self, owner: usize, x: i32, y: i32) {
        if self.is_viewer(owner) || !self.viewer_sees_at(x, y) {
            return;
        }
        let adjective = self.civilization_adjective(owner);
        self.add_event(format!("{adjective} Paratroopers have landed!"));
        self.in_script_words("MADEAIRDROP", &[("$CIVADJ0", adjective)]);
        self.caption_last_notice_at(x, y);
    }

    pub(in crate::sim) fn paradrop(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if !self.can_begin_paradrop(&unit) {
            return false;
        }
        let x = x.rem_euclid(self.map_wrap.width());
        if !self.paradrop_tile_legal(&unit, x, y) {
            if self.is_viewer(unit.owner) {
                self.add_event("Paratroopers need a known native tile and permission to enter.");
            }
            return false;
        }
        let Some(known_tile) = self.known_tile_for(unit.owner, x, y) else {
            return false;
        };
        let Some(action) = self.selected_paradrop_action(&unit, (x, y), known_tile) else {
            return false;
        };

        // Freeciv first rejects a known non-native player-map tile, then
        // resolves the actual tile. A remembered land tile can have changed
        // to water since it was seen; that attempt is accepted and the unit
        // is lost after the actual-tile check.
        if !self.pf_native_tile(unit.kind, x, y) {
            self.show_map_circle_to_player(unit.owner, x, y, unit.kind);
            if self.is_viewer(unit.owner) {
                self.add_event(format!(
                    "Your {} paradropped into the {} and was lost.",
                    unit.kind.name(),
                    self.tile(x, y).terrain.name()
                ));
                self.in_script_words("AIRDROPFAILED", &[]);
                self.caption_last_notice_at(x, y);
            }
            self.remove_units_with_cargo(vec![id]);
            self.refresh_visibility();
            self.check_game_over_by(&[unit.owner]);
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some((x, y)),
                    succeeded: false,
                    ..military_observation::AirMissionEvent::new(
                        &unit,
                        "paradrop",
                        (unit.x, unit.y),
                    )
                });
            }
            return true;
        }

        let city_owner = self.city_at(x, y).map(|city| city.owner);
        let occupiers: Vec<_> = self
            .units
            .iter()
            .filter(|enemy| (enemy.x, enemy.y) == (x, y) && unit.owner != enemy.owner)
            .cloned()
            .collect();
        let hostile_city = city_owner.is_some_and(|owner| unit.owner != owner);
        // Any foreign city holds its own ground, garrisoned or not
        // (`0x57a1ea`): a drop never takes one.
        if hostile_city || !occupiers.is_empty() {
            self.show_map_circle_to_player(unit.owner, x, y, unit.kind);
            let mut main_victim = None;
            let mut secondary_victim = None;
            if let Some(owner) = city_owner.filter(|&owner| unit.owner != owner) {
                if self.at_war(unit.owner, owner) {
                    secondary_victim = Some(owner);
                } else {
                    main_victim = Some(owner);
                }
            }
            if main_victim.is_none() {
                for enemy in &occupiers {
                    if !self.at_war(unit.owner, enemy.owner) {
                        main_victim = Some(enemy.owner);
                        break;
                    }
                    secondary_victim.get_or_insert(enemy.owner);
                }
            }
            let victim = main_victim.or(secondary_victim);
            self.refresh_diplomatic_contact_at(unit.owner, x, y);
            self.action_caught_casus_belli(&unit, action, victim, (x, y));
            if self.is_viewer(unit.owner) {
                self.add_event("Paratroopers were lost landing on enemy units.");
                self.in_script_words("AIRDROPFAILED", &[]);
                self.caption_last_notice_at(x, y);
            }
            self.remove_units_with_cargo(vec![id]);
            self.refresh_visibility();
            self.check_game_over_by(&[unit.owner]);
            if self.trace.wants::<military_observation::AirMissionEvent>() {
                self.trace_air_mission(military_observation::AirMissionEvent {
                    to: Some((x, y)),
                    target_owner: victim,
                    succeeded: false,
                    ..military_observation::AirMissionEvent::new(
                        &unit,
                        "paradrop",
                        (unit.x, unit.y),
                    )
                });
            }
            return true;
        }

        if let Some(paratroopers) = self.units.iter_mut().find(|unit| unit.id == id) {
            paratroopers.paradropped = true;
        }
        let actual_owner = self.tile(x, y).owner;
        // Landing takes every move (`0x5d0498`).
        let conquest_action = (action == ActionId::ParadropUnitEnterConquer).then_some(action);
        if !self.enter_tile_with_conquest_action(id, x, y, i32::MAX, None, conquest_action) {
            return false;
        }
        self.action_success_casus_belli(&unit, action, actual_owner, (x, y));
        self.refresh_visibility();
        self.report_airdrop(unit.owner, x, y);
        self.check_game_over_by(&[unit.owner]);
        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some((x, y)),
                target_owner: city_owner.or(actual_owner),
                ..military_observation::AirMissionEvent::new(&unit, "paradrop", (unit.x, unit.y))
            });
        }
        true
    }
}
