//! Implements assault transports behavior within the ai subsystem.

use super::super::{EIGHT_WAY_DIRS, MoveResult, ferries};
use super::{BARBARIANS, City, GotoTask, Simulation, Unit, UnitKind, diplomacy};

impl Simulation {
    pub(super) fn raider_landing(
        &self,
        boat: &Unit,
        overseas: Option<(&[usize], usize)>,
        troops: Option<&[&Unit]>,
        companions: &[&Unit],
    ) -> Option<(i32, i32, i32, (i32, i32))> {
        let landings: Vec<_> = self
            .cities
            .iter()
            .filter(|city| {
                self.at_war(city.owner, boat.owner)
                    && troops.is_none_or(|troops| self.assault_capture_chance(city, troops) >= 0.5)
                    && overseas.is_none_or(|(labels, origin)| {
                        labels[self.map_wrap.index(city.x, city.y)] != origin
                            && self.tile(city.x, city.y).known_by[boat.owner]
                    })
            })
            .flat_map(|city| {
                EIGHT_WAY_DIRS.into_iter().filter_map(move |(dx, dy)| {
                    self.map_wrap.eight_way_offset(city.x, city.y, dx, dy)
                })
            })
            .filter(|&(x, y)| !self.tile(x, y).terrain.is_water())
            .filter(|&(x, y)| {
                self.units
                    .iter()
                    .all(|unit| (unit.x, unit.y) != (x, y) || unit.owner == boat.owner)
                    && self
                        .cities
                        .iter()
                        .all(|city| (city.x, city.y) != (x, y) || city.owner == boat.owner)
            })
            .flat_map(|(lx, ly)| {
                self.map_wrap
                    .eight_way_neighbors(lx, ly)
                    .filter_map(move |water| {
                        let direction = EIGHT_WAY_DIRS.iter().copied().find(|&(dx, dy)| {
                            self.map_wrap.eight_way_offset(water.0, water.1, dx, dy)
                                == Some((lx, ly))
                        })?;
                        Some((water, direction))
                    })
            })
            .filter(|&((x, y), _)| self.tile(x, y).terrain.is_water())
            .map(|((x, y), direction)| (x, y, direction))
            .collect();
        let destinations: Vec<_> = landings.iter().map(|&(x, y, _)| (x, y)).collect();
        let ships: Vec<_> = std::iter::once(boat)
            .chain(companions.iter().copied())
            .collect();
        let route_costs: Vec<_> = ships
            .iter()
            .map(|ship| self.route_costs_to_many(ship, &destinations))
            .collect();
        landings
            .into_iter()
            .enumerate()
            .filter_map(|(index, (x, y, direction))| {
                let mut distance = 0;
                for (ship, costs) in ships.iter().zip(&route_costs) {
                    let cost = costs[index]?;
                    let allowance = self.unit_move_rate(ship).max(1);
                    let turns = ((cost - ship.moves_left).max(0) + allowance - 1) / allowance;
                    distance = distance.max(turns);
                }
                Some((distance, x, y, direction))
            })
            .min_by_key(|candidate| candidate.0)
    }

    #[cfg(test)]
    pub(crate) fn assault_transport_test_has_orders(&mut self, owner: usize) -> bool {
        let defenders = self.assign_ai_city_defenders(owner);
        !self
            .dispatch_assault_transports(owner, |_| false, |id| defenders.contains(&id))
            .is_empty()
    }

    pub(in crate::sim) fn military_ferry_ready(&self, boat: u32) -> bool {
        if self
            .units
            .iter()
            .find(|unit| unit.id == boat)
            .is_some_and(|unit| {
                unit.hp < unit.max_hit_points()
                    && self
                        .cities
                        .iter()
                        .any(|city| (city.x, city.y) == (unit.x, unit.y))
            })
        {
            return false;
        }
        self.ai
            .memory
            .ferries
            .boats
            .get(&boat)
            .is_none_or(|record| match record.state {
                ferries::FerryState::Available => true,
                ferries::FerryState::Assigned(id) => self.units.iter().any(|unit| {
                    unit.id == id
                        && unit.kind.is_military()
                        && !unit.kind.is_aircraft()
                        && !unit.kind.is_naval()
                        && unit.transport == Some(boat)
                }),
            })
    }

    pub(super) fn dispatch_assault_transports(
        &mut self,
        owner: usize,
        unavailable: impl Fn(u32) -> bool,
        reserved: impl Fn(u32) -> bool,
    ) -> std::collections::HashSet<u32> {
        let mut assigned = std::collections::HashSet::new();
        if owner == BARBARIANS {
            return assigned;
        }
        let labels = std::cell::OnceCell::new();
        let boats: Vec<_> = self
            .units
            .iter()
            .filter(|boat| {
                boat.owner == owner
                    && matches!(
                        boat.kind,
                        UnitKind::Galley
                            | UnitKind::Caravel
                            | UnitKind::Galleon
                            | UnitKind::Transport
                    )
                    && self.cargo_count(boat.id) == 0
                    && !unavailable(boat.id)
                    && self.military_ferry_ready(boat.id)
            })
            .cloned()
            .collect();
        struct Pickup {
            cost: i32,
            port: u32,
            position: (i32, i32),
            troops: Vec<u32>,
            reinforcement: Option<(i32, i32)>,
        }
        for boat in boats {
            let mut best: Option<Pickup> = None;
            for port in self
                .cities
                .iter()
                .filter(|port| port.owner == owner && self.naval_city_access(port, boat.kind))
            {
                let position = (port.x, port.y);
                let mut troops: Vec<_> = self
                    .units
                    .iter()
                    .filter(|unit| {
                        unit.owner == owner
                            && (unit.x, unit.y) == position
                            && unit.kind.is_military()
                            && !unit.kind.is_aircraft()
                            && !unit.kind.is_naval()
                            && unit.transport.is_none()
                            && !assigned.contains(&unit.id)
                            && !reserved(unit.id)
                    })
                    .collect();
                troops.sort_by_key(|unit| {
                    (
                        std::cmp::Reverse(unit.kind.stats().defense * unit.hp),
                        unit.id,
                    )
                });
                troops.retain(|unit| boat.kind.can_carry(unit.kind));
                troops.truncate(boat.kind.transport_capacity());
                if troops.is_empty() {
                    continue;
                }
                let Some((_, pickup_cost)) =
                    self.search_route(&boat, port.x, port.y, false, i32::MAX)
                else {
                    continue;
                };
                let mut staged = boat.clone();
                (staged.x, staged.y) = position;
                let allowance = self.unit_move_rate(&boat).max(1);
                let pickup_turns =
                    ((pickup_cost - boat.moves_left).max(0) + allowance - 1) / allowance;
                staged.moves_left =
                    (boat.moves_left + pickup_turns * allowance - pickup_cost).max(0);
                let labels = labels.get_or_init(|| self.continent_labels());
                let origin = labels[self.map_wrap.index(port.x, port.y)];
                let reinforcement = self.reinforcement_port(&staged, labels, origin);
                let (distance, destination) = if let Some((position, turns)) = reinforcement {
                    (turns, Some(position))
                } else if let Some((turns, _, _, _)) =
                    self.raider_landing(&staged, Some((labels, origin)), Some(&troops), &[])
                {
                    (turns, None)
                } else {
                    continue;
                };
                let cost = pickup_turns + distance;
                if best.as_ref().is_none_or(|previous| {
                    (destination.is_none(), cost)
                        < (previous.reinforcement.is_none(), previous.cost)
                }) {
                    best = Some(Pickup {
                        cost,
                        port: port.id,
                        position,
                        reinforcement: destination,
                        troops: troops
                            .into_iter()
                            .take(boat.kind.transport_capacity())
                            .map(|unit| unit.id)
                            .collect(),
                    });
                }
            }
            let Some(plan) = best else {
                continue;
            };
            assigned.insert(boat.id);
            assigned.extend(plan.troops.iter().copied());
            self.unit_goto_tiles.insert(boat.id, plan.position);
            self.ai_goto_unit(boat.id, plan.position, GotoTask::None);
            if let Some(staged) = self
                .units
                .iter()
                .find(|unit| unit.id == boat.id && (unit.x, unit.y) == plan.position)
                .cloned()
            {
                for id in plan.troops {
                    if self.board_specific_ship(id, boat.id) {
                        let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
                        if unit.home_city.is_none() {
                            unit.home_city = Some(plan.port);
                        }
                        if let Some(destination) = plan.reinforcement {
                            self.unit_goto_tiles.insert(id, destination);
                            self.unit_goto_tiles.insert(boat.id, destination);
                            self.ai.memory.ground_targets.remove(&id);
                        }
                    }
                }
                self.run_raider_transport(&staged);
            }
        }
        assigned
    }

    fn reinforcement_port(
        &self,
        staged: &Unit,
        labels: &[usize],
        origin: usize,
    ) -> Option<((i32, i32), i32)> {
        let mut ports: Vec<_> = self
            .cities_owned_by(staged.owner)
            .filter(|city| {
                let destination = (city.x, city.y);
                labels[self.map_wrap.index(city.x, city.y)] != origin
                    && self.naval_city_access(city, staged.kind)
                    && self.city_records.founder(city.id).is_some_and(|founder| {
                        founder != staged.owner && self.diplomatic_at_war(staged.owner, founder)
                    })
                    && self
                        .units_owned_by(staged.owner)
                        .filter(|unit| {
                            unit.kind.is_military()
                                && !unit.kind.is_naval()
                                && !unit.kind.is_aircraft()
                                && ((unit.transport.is_none() && (unit.x, unit.y) == destination)
                                    || (unit.transport.is_some()
                                        && self.unit_goto_tiles.get(&unit.id)
                                            == Some(&destination)))
                        })
                        .take(2)
                        .count()
                        < 2
            })
            .map(|city| (city.x, city.y))
            .collect();
        ports.sort_unstable();
        let costs = self.route_costs_to_many(staged, &ports);
        let allowance = self.unit_move_rate(staged).max(1);
        ports
            .into_iter()
            .zip(costs)
            .filter_map(|(port, cost)| {
                Some((
                    port,
                    ((cost? - staged.moves_left).max(0) + allowance - 1) / allowance,
                ))
            })
            .min_by_key(|&(port, turns)| (turns, port))
    }

    fn deliver_port_reinforcements(&mut self, boat: &Unit, cargo: &[u32]) -> bool {
        let Some(&destination) = self.unit_goto_tiles.get(&boat.id) else {
            return false;
        };
        let passengers: Vec<_> = cargo
            .iter()
            .copied()
            .filter(|id| {
                self.unit_goto_tiles.get(id) == Some(&destination)
                    && !self.ai.memory.ground_targets.contains_key(id)
                    && self.unit_by_id(*id).is_some_and(|unit| {
                        unit.kind.is_military() && !unit.kind.is_naval() && !unit.kind.is_aircraft()
                    })
            })
            .collect();
        if passengers.is_empty() {
            return false;
        }
        if !self
            .cities_owned_by(boat.owner)
            .any(|city| (city.x, city.y) == destination)
        {
            for id in passengers {
                self.unit_goto_tiles.remove(&id);
            }
            return false;
        }

        self.ai_ferry_goto_waypoint(boat.id, destination, destination);
        if self
            .unit_by_id(boat.id)
            .is_some_and(|ship| (ship.x, ship.y) == destination)
        {
            for id in passengers {
                if self.board_or_deboard(id) {
                    self.unit_goto_tiles.remove(&id);
                }
            }
            if self.cargo_count(boat.id) == 0 {
                self.unit_goto_tiles.remove(&boat.id);
            }
        }
        true
    }

    pub(super) fn passenger_assault_order(&self, boat: &Unit) -> Option<(&Unit, &City)> {
        let passenger = self.unit_by_id(self.ferry_boss(boat.id)?)?;
        let city = self.city_by_id(*self.ai.memory.ground_targets.get(&passenger.id)?)?;
        (passenger.transport == Some(boat.id)
            && self.at_war(boat.owner, city.owner)
            && self.unit_goto_tiles.get(&passenger.id) == Some(&(city.x, city.y)))
        .then_some((passenger, city))
    }

    pub(super) fn run_raider_transport(&mut self, boat: &Unit) {
        self.refresh_ferry_boss(boat.id);
        if !self.military_ferry_ready(boat.id) {
            return;
        }
        let cargo: Vec<_> = self
            .cargo_units_ordered(boat.id)
            .map(|unit| unit.id)
            .collect();
        if cargo.is_empty() {
            if boat.owner == BARBARIANS {
                self.wander_unit(boat.id);
            } else {
                self.run_idle_ai_ferry(boat.id);
            }
            return;
        }

        // A passenger that booked this ferry to attack a city uses the
        // same beachhead calculation that made its target feasible.
        if let Some((passenger, city)) = self.passenger_assault_order(boat) {
            let goal = (city.x, city.y);
            let mut map = super::super::normal_paths::NormalPaths::overlap_map(self, boat);
            if let Some((x, y, beach)) =
                self.offensive_beachhead(&mut map, passenger.kind, boat.owner, goal.0, goal.1)
            {
                self.ai_ferry_goto_waypoint(boat.id, (x, y), goal);
                if self
                    .unit_by_id(boat.id)
                    .is_some_and(|ship| (ship.x, ship.y) == (x, y))
                    && let Some(direction) = EIGHT_WAY_DIRS.iter().position(|&(dx, dy)| {
                        self.map_wrap.eight_way_offset(x, y, dx, dy) == Some(beach)
                    })
                {
                    for id in cargo {
                        self.try_move_unit(id, direction);
                        if self
                            .unit_by_id(id)
                            .is_some_and(|unit| unit.transport.is_none())
                        {
                            self.release_ai_ferry(id);
                        }
                    }
                }
                return;
            }
        }

        if self.deliver_port_reinforcements(boat, &cargo) {
            return;
        }

        if let Some((direction, (dx, dy))) =
            EIGHT_WAY_DIRS
                .into_iter()
                .enumerate()
                .find(|&(_, (dx, dy))| {
                    let location = self.map_wrap.eight_way_offset(boat.x, boat.y, dx, dy);
                    self.cities.iter().any(|city| {
                        Some((city.x, city.y)) == location
                            && self.at_war(city.owner, boat.owner)
                            && (boat.owner == BARBARIANS
                                || cargo.iter().any(|id| {
                                    self.units
                                        .iter()
                                        .find(|unit| {
                                            unit.id == *id && unit.kind.has_marine_attack()
                                        })
                                        .is_some_and(|marine| {
                                            self.assault_capture_chance(city, &[marine]) >= 0.5
                                        })
                                }))
                    })
                })
        {
            for &id in &cargo {
                if self.units.iter().any(|unit| {
                    unit.id == id
                        && unit.kind.has_marine_attack()
                        && (boat.owner == BARBARIANS
                            || self.cities.iter().any(|city| {
                                let target = self.map_wrap.eight_way_offset(boat.x, boat.y, dx, dy);
                                Some((city.x, city.y)) == target
                                    && self.assault_capture_chance(city, &[unit]) >= 0.5
                            }))
                }) && self.try_move_unit(id, direction) != MoveResult::Blocked
                {
                    if self
                        .units
                        .iter()
                        .any(|unit| unit.id == id && unit.transport.is_none())
                    {
                        self.release_ai_ferry(id);
                    }
                    return;
                }
            }
        }

        let labels = self.continent_labels();
        let origin = cargo.iter().find_map(|id| {
            let home = self.unit_by_id(*id)?.home_city?;
            let city = self.city_by_id(home)?;
            Some(labels[self.map_wrap.index(city.x, city.y)])
        });
        let troops: Vec<_> = self
            .units
            .iter()
            .filter(|unit| cargo.contains(&unit.id))
            .collect();
        let landing = self.raider_landing(
            boat,
            origin.map(|region| (labels.as_ref(), region)),
            (boat.owner != BARBARIANS).then_some(troops.as_slice()),
            &[],
        );
        let Some((_, x, y, (dx, dy))) = landing else {
            if boat.owner == BARBARIANS {
                self.wander_unit(boat.id);
            }
            return;
        };
        if (boat.x, boat.y) != (x, y)
            && let Some(target) = self.map_wrap.eight_way_offset(x, y, dx, dy)
        {
            self.ai_ferry_goto_waypoint(boat.id, (x, y), target);
        }
        if self
            .units
            .iter()
            .any(|unit| unit.id == boat.id && (unit.x, unit.y) == (x, y))
        {
            for id in cargo {
                if let Some(direction) = EIGHT_WAY_DIRS.iter().position(|&step| step == (dx, dy)) {
                    self.try_move_unit(id, direction);
                }
                if self
                    .units
                    .iter()
                    .any(|unit| unit.id == id && unit.transport.is_none())
                {
                    self.release_ai_ferry(id);
                }
            }
        }
    }

    pub(in crate::sim) fn run_coordinated_naval_transport(
        &mut self,
        boat: &Unit,
        objective: diplomacy::WarObjective,
        muster_guard: Option<u32>,
    ) -> bool {
        if objective.kind != diplomacy::WarObjectiveKind::Naval
            || !Self::is_naval_assault_transport(boat.kind)
            || !self.military_ferry_ready(boat.id)
        {
            return false;
        }
        let Some(city) = self.city_by_id(objective.city).cloned() else {
            return false;
        };
        let Some(muster) = self.city_by_id(objective.muster_city).cloned() else {
            return false;
        };
        let port = (muster.x, muster.y);
        let attacking = self.at_war(boat.owner, city.owner);

        let board_at_port = |sim: &mut Self, boat_id: u32| {
            let Some(current_boat) = sim.unit_by_id(boat_id).cloned() else {
                return;
            };
            if (current_boat.x, current_boat.y) != port {
                return;
            }
            let candidates: Vec<u32> = sim
                .tile_units_ordered(port.0, port.1)
                .filter(|unit| {
                    unit.owner == current_boat.owner
                        && unit.transport.is_none()
                        && Some(unit.id) != muster_guard
                        && (Self::can_join_ground_offensive(unit.kind)
                            || Self::can_join_bombard_support(unit.kind))
                        && current_boat.kind.can_carry(unit.kind)
                })
                .map(|unit| unit.id)
                .collect();
            for troop_id in candidates {
                if sim.cargo_count(boat_id) >= current_boat.kind.transport_capacity() {
                    break;
                }
                if sim.board_specific_ship(troop_id, boat_id) {
                    sim.unit_goto_tiles.remove(&troop_id);
                }
            }
        };

        board_at_port(self, boat.id);
        let mut offensive_cargo: Vec<u32> = self
            .cargo_units_ordered(boat.id)
            .filter(|unit| {
                unit.owner == boat.owner
                    && (Self::can_join_ground_offensive(unit.kind)
                        || Self::can_join_bombard_support(unit.kind))
            })
            .map(|unit| unit.id)
            .collect();

        if !attacking {
            if offensive_cargo.is_empty() && (boat.x, boat.y) != port {
                self.unit_goto_tiles.insert(boat.id, port);
                self.ai_goto_unit(boat.id, port, GotoTask::None);
                board_at_port(self, boat.id);
                offensive_cargo = self
                    .cargo_units_ordered(boat.id)
                    .filter(|unit| {
                        unit.owner == boat.owner
                            && (Self::can_join_ground_offensive(unit.kind)
                                || Self::can_join_bombard_support(unit.kind))
                    })
                    .map(|unit| unit.id)
                    .collect();
            }
            let Some(current_boat) = self.unit_by_id(boat.id).cloned() else {
                return true;
            };
            let full = self.cargo_count(boat.id) >= current_boat.kind.transport_capacity();
            let ready_to_stage = !offensive_cargo.is_empty()
                && (full || offensive_cargo.len() >= 2 || (current_boat.x, current_boat.y) != port);
            if ready_to_stage && (current_boat.x, current_boat.y) != objective.staging {
                self.unit_goto_tiles.insert(boat.id, objective.staging);
                self.ai_goto_unit(boat.id, objective.staging, GotoTask::None);
            }
            return true;
        }

        if offensive_cargo.is_empty() {
            if (boat.x, boat.y) != port {
                self.unit_goto_tiles.insert(boat.id, port);
                self.ai_goto_unit(boat.id, port, GotoTask::None);
                board_at_port(self, boat.id);
                offensive_cargo = self
                    .cargo_units_ordered(boat.id)
                    .filter(|unit| {
                        unit.owner == boat.owner
                            && (Self::can_join_ground_offensive(unit.kind)
                                || Self::can_join_bombard_support(unit.kind))
                    })
                    .map(|unit| unit.id)
                    .collect();
            }
            if offensive_cargo.is_empty() {
                return true;
            }
        }

        let Some(current_boat) = self.unit_by_id(boat.id).cloned() else {
            return true;
        };
        let Some(lead_kind) = self.unit_by_id(offensive_cargo[0]).map(|u| u.kind) else {
            return true;
        };
        let goal = (city.x, city.y);
        let mut map = super::super::normal_paths::NormalPaths::overlap_map(self, &current_boat);
        let Some((x, y, beach)) =
            self.offensive_beachhead(&mut map, lead_kind, current_boat.owner, goal.0, goal.1)
        else {
            return false;
        };
        self.ai_ferry_goto_waypoint(boat.id, (x, y), goal);
        if self
            .unit_by_id(boat.id)
            .is_some_and(|ship| (ship.x, ship.y) == (x, y))
            && let Some(direction) = EIGHT_WAY_DIRS
                .iter()
                .position(|&(dx, dy)| self.map_wrap.eight_way_offset(x, y, dx, dy) == Some(beach))
        {
            for id in offensive_cargo {
                self.try_move_unit(id, direction);
                if self
                    .unit_by_id(id)
                    .is_some_and(|unit| unit.transport.is_none())
                {
                    self.release_ai_ferry(id);
                    if self
                        .unit_by_id(id)
                        .is_some_and(|unit| Self::can_join_ground_offensive(unit.kind))
                    {
                        self.ai.memory.ground_targets.insert(id, objective.city);
                        self.unit_goto_tiles.insert(id, goal);
                    }
                }
            }
        }
        true
    }
}
