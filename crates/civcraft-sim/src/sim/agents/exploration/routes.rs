//! 0x58d270 retains both the visited map and the open queue across goal
//! queries. An open tile keeps its old estimate until a cheaper route arrives.
use super::{BARBARIANS, EIGHT_WAY_DIRS, Simulation, Unit, campaign_move_fragments};
use crate::sim::movement::StepMovementProfile;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Explore,
    Attack,
    Camp,
}

#[derive(Clone, Copy)]
struct Node {
    cost: u32,
    remaining: i32,
    via: u8,
    closed: bool,
}

pub(super) struct Routes {
    mode: Mode,
    nodes: Vec<Node>,
    // Equal estimated costs leave the queue in insertion order.
    open: BinaryHeap<Reverse<(u32, usize, usize, u32)>>,
    serial: usize,
    profile: StepMovementProfile,
    rate: i32,
}

impl Routes {
    pub(super) fn new(sim: &Simulation, unit: &Unit, mode: Mode) -> Self {
        let start = sim.map_wrap.index(unit.x, unit.y);
        let rate = sim.unit_move_rate(unit).max(1);
        let mut nodes = vec![
            Node {
                cost: u32::MAX,
                remaining: 0,
                via: 0,
                closed: false
            };
            sim.tiles.len()
        ];
        nodes[start].cost = 0;
        nodes[start].remaining = if unit.moves_left > 0 {
            unit.moves_left
        } else {
            rate
        };
        sim.trace.count_operation("exploration.searches", 1);
        Self {
            mode,
            nodes,
            open: BinaryHeap::from([Reverse((0, 0, start, 0))]),
            serial: 0,
            profile: sim.step_movement_profile(unit.kind),
            rate,
        }
    }

    /// Only movement is returned to the target comparison (0x58deab).
    pub(super) fn cost(&mut self, sim: &Simulation, unit: &Unit, goal: (i32, i32)) -> Option<i32> {
        let target = sim.map_wrap.index(goal.0, goal.1);
        if (unit.x, unit.y) == goal
            || (unit.kind.is_naval() && !sim.ship_safe_at(unit.owner, unit.kind, goal.0, goal.1))
        {
            return None;
        }
        let mut actor = unit.clone();
        while !self.nodes[target].closed {
            let Reverse((_, _, current, spent)) = self.open.pop()?;
            let node = self.nodes[current];
            if node.closed || node.cost != spent {
                continue;
            }
            self.nodes[current].closed = true;
            sim.trace
                .count_operation("exploration.search_expansions", 1);
            (actor.x, actor.y) = sim.map_wrap.position(current);
            actor.moves_left = node.remaining;
            // 0x58c349: an attack may end on a defended tile, but may
            // only continue through an undefended enemy position.
            if self.mode != Mode::Explore
                && let Some(owner) = sim.occupier(actor.x, actor.y)
                && owner != actor.owner
                && (!sim.explorer_enemy(unit, owner, false)
                    || sim.unit_attack_strength(unit) == 0
                    || sim.explorer_defended(unit.owner, actor.x, actor.y))
            {
                continue;
            }
            // PE 0x68d620. Native directions 1..8 start NE and end N.
            for via in [1u8, 3, 5, 7, 2, 4, 6, 8] {
                let direction = usize::from(via % 8);
                let Some((x, y)) = sim.map_wrap.eight_way_neighbor(actor.x, actor.y, direction)
                else {
                    continue;
                };
                let index = sim.map_wrap.index(x, y);
                let old = self.nodes[index];
                if old.closed || old.cost <= spent {
                    continue;
                }
                let Some(step) = sim.explorer_edge(&actor, (x, y), self.mode, &self.profile) else {
                    continue;
                };
                let tile = &sim.tiles[index];
                let territory = match tile.owner {
                    Some(owner) if owner == actor.owner => 1,
                    Some(owner)
                        if owner != BARBARIANS && sim.roads_closed_to(actor.owner, owner) =>
                    {
                        3
                    }
                    _ => 2,
                };
                let mut cost = spent + ((step as u32) << 16) + territory;
                if cost >= old.cost {
                    continue;
                }
                if sim.is_classic(actor.owner) {
                    cost += sim.explorer_penalty(&actor, (x, y), direction, index == target);
                }
                if cost >= old.cost {
                    continue;
                }
                let distance = sim.map_distance(x, y, goal.0, goal.1) as u32;
                let estimate = if actor.kind.is_naval() {
                    (distance * campaign_move_fragments() as u32) << 16
                } else if tile.railroad && territory != 3 {
                    distance
                } else {
                    distance << 16
                };
                self.nodes[index] = Node {
                    cost,
                    remaining: if step == node.remaining {
                        self.rate
                    } else {
                        node.remaining - step
                    },
                    via,
                    closed: false,
                };
                self.serial += 1;
                self.open
                    .push(Reverse((cost + estimate, self.serial, index, cost)));
            }
        }
        Some((self.nodes[target].cost >> 16) as i32)
    }

    /// 0x58dfbc pushes the tail first. The first direction is returned
    /// separately by the executable, so up to 257 steps may be consumed.
    pub(super) fn path(&self, sim: &Simulation, goal: (i32, i32)) -> Vec<u8> {
        let mut at = goal;
        direction_stack(std::iter::from_fn(|| {
            let via = self.nodes[sim.map_wrap.index(at.0, at.1)].via;
            if via == 0 {
                return None;
            }
            let (dx, dy) = EIGHT_WAY_DIRS[usize::from(via % 8)];
            at = sim
                .map_wrap
                .eight_way_offset(at.0, at.1, -dx, -dy)
                .expect("valid predecessor");
            Some(via)
        }))
    }
}

// 58DFDB compares the old count after pushing. If the 257th predecessor
// is not the start, 5C1BA8 drops the oldest byte. The direct result at
// 58DFF8 is the same direction as the new top of the stored stack.
fn direction_stack(mut backwards: impl Iterator<Item = u8>) -> Vec<u8> {
    let mut stack: Vec<_> = backwards.by_ref().take(257).collect();
    if backwards.next().is_some() {
        stack.remove(0);
        stack.push(stack[255]);
    }
    stack
}

impl Simulation {
    /// 0x5b4350 case 6 tests defense in the tile's domain.
    pub(super) fn explorer_defended(&self, viewer: usize, x: i32, y: i32) -> bool {
        let water = self.tile(x, y).terrain.is_water();
        self.any_unit_at(x, y, |other| {
            other.kind.is_naval() == water
                && !other.kind.is_aircraft()
                && self.unit_defense_strength(other) > 0
                && (!other.kind.is_invisible() || self.seat_detects_stealth_at(viewer, x, y))
        })
    }

    fn explorer_penalty(
        &self,
        unit: &Unit,
        (x, y): (i32, i32),
        direction: usize,
        final_edge: bool,
    ) -> u32 {
        let dest = self.tile(x, y);
        let city = self.city_at_cached(x, y);
        let site = if city.is_some() || dest.base.is_some() {
            self.defend_bonus_against_city(unit.owner, unit.kind, x, y, None, city)
        } else {
            0
        };
        // 579989 reads the moving civilization’s radar coverage bit.
        let site = site + self.radar_tower_bonus(unit.owner, x, y, None);
        let river = if final_edge
            && Self::step_crosses_river(self.tile(unit.x, unit.y), dest, || Some(direction))
        {
            crate::rules::engine_rules::extra_by_name("River")
                .expect("campaign river")
                .defense_bonus
        } else {
            0
        };
        let crowd = if unit.kind.has_ai_strategy(Role::Offense) {
            self.tile_units_ordered(x, y)
                .filter(|other| other.kind == unit.kind)
                .count() as u32
                / 4
        } else {
            0
        };
        crowd + ((100 + river - dest.terrain.defense_bonus() - site) / 5).clamp(0, 40) as u32
    }

    /// 0x58c72a–7f8 asks 0x44b760 specifically for armed units,
    /// including barbarians. A friendly defender covers this step.
    fn exposed_explorer_step(&self, actor: &Unit, at: (i32, i32)) -> bool {
        if self.unit_defense_strength(actor) > 0 {
            return false;
        }
        let water = self.tile(at.0, at.1).terrain.is_water();
        if self.explorer_defended(actor.owner, at.0, at.1) {
            return false;
        }
        let count = if actor.kind.has_ai_strategy(Role::Terraform) {
            49
        } else {
            9
        };
        self.tiles_round(at, count).skip(1).any(|(_, i)| {
            let (x, y) = self.map_wrap.position(i);
            if self.tiles[i].terrain.is_water() != water {
                return false;
            }
            let human = !self.is_classic(actor.owner);
            if human && !self.tiles[i].known_by[actor.owner] {
                return false;
            }
            if human && !self.seat_sees(actor.owner, i) {
                return self
                    .city_at_cached(x, y)
                    .is_some_and(|city| self.explorer_enemy(actor, city.owner, false))
                    || self.colonies.iter().any(|colony| {
                        (colony.x, colony.y) == (x, y)
                            && self.explorer_enemy(actor, colony.owner, false)
                    })
                    || self.camps.iter().any(|camp| camp.at == (x, y));
            }
            self.tile_units_ordered(x, y).any(|other| {
                Self::bears_arms(other)
                    && (!other.kind.is_invisible()
                        || self.seat_detects_stealth_at(actor.owner, x, y))
                    && (self.explorer_enemy(actor, other.owner, false)
                        || (other.owner != actor.owner
                            && (other.kind.hides_nationality()
                                || actor.kind.has_ai_strategy(Role::Settle))))
            })
        })
    }

    /// 0x58c080. Land exploration uses 21h, ships 01h, attack 81h,
    /// camps A1h. Bit 20h prevents entering restricted territory.
    pub(super) fn explorer_edge(
        &self,
        actor: &Unit,
        (x, y): (i32, i32),
        mode: Mode,
        profile: &StepMovementProfile,
    ) -> Option<i32> {
        let from = self.tile(actor.x, actor.y);
        let to = self.tile(x, y);
        if !self.is_classic(actor.owner)
            && (!from.known_by[actor.owner] || !to.known_by[actor.owner])
        {
            return None;
        }
        let restricted = |owner: Option<usize>| {
            owner.is_some_and(|other| {
                other != actor.owner
                    && other != BARBARIANS
                    && self.roads_closed_to(actor.owner, other)
            })
        };
        if mode != Mode::Attack
            && actor.kind.unit_class().is_ground()
            && !restricted(from.owner)
            && restricted(to.owner)
        {
            return None;
        }
        if let Some(other) = self.occupier(x, y)
            && other != actor.owner
            && (mode == Mode::Explore || !self.explorer_enemy(actor, other, true))
        {
            return None;
        }
        if self.exposed_explorer_step(actor, (x, y)) {
            return None;
        }
        self.movement_cost_with_profile(actor, x, y, profile)
            .map(|cost| cost.min(actor.moves_left))
    }
}

#[cfg(test)]
mod tests {
    use super::direction_stack;
    use crate::sim::{Base, Simulation, Terrain, UnitKind};

    #[test]
    fn tower_coverage_reduces_route_penalty_once_even_on_open_ground() {
        let mut g = Simulation::flat_world(Terrain::Grassland);
        let id = g.spawn_unit(1, UnitKind::Warrior, 10, 20);
        let actor = g.unit_by_id(id).unwrap().clone();
        let penalty = |g: &Simulation| g.explorer_penalty(&actor, (11, 20), 2, false);
        let base = penalty(&g);
        for at in [(10, 20), (12, 20)] {
            g.tile_mut(at.0, at.1).base = Some(Base::RadarTower);
            g.structures.insert(at, 1);
            assert_eq!(penalty(&g), base - 5);
        }
    }

    #[test]
    fn overlong_routes_drop_the_last_step_and_repeat_the_returned_direction() {
        let tail = std::iter::once(1)
            .chain(std::iter::repeat_n(2, 255))
            .chain([3]);
        let exact = direction_stack(tail.clone());
        assert_eq!(
            (exact.len(), exact[0], exact[255], exact[256]),
            (257, 1, 2, 3)
        );
        let over = direction_stack(tail.chain([4, 5]));
        assert_eq!((over.len(), over[0], over[255], over[256]), (257, 2, 3, 3));
    }
}
