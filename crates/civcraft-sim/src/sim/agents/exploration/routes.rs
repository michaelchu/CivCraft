//! 0x58d270 retains both the visited map and the open queue across goal
//! queries. An open tile keeps its old estimate until a cheaper route arrives.
use super::{BARBARIANS, EIGHT_WAY_DIRS, Simulation, Unit, campaign_move_fragments};
use crate::sim::Terrain;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Explore,
    Attack,
    Camp,
    Resume,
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
            if let Some(owner) = sim.explorer_occupier(&actor, actor.x, actor.y)
                && owner != actor.owner
                && (self.mode == Mode::Explore
                    || !sim.explorer_enemy(unit, owner, false)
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
                let Some(step) = sim.explorer_edge(&actor, (x, y), self.mode, unit.moves_left)
                else {
                    continue;
                };
                let tile = &sim.tiles[index];
                let territory = sim.route_territory_cost(actor.owner, tile.owner);
                let mut cost = spent + ((step as u32) << 16) + territory;
                if cost >= old.cost {
                    continue;
                }
                if sim.is_classic(actor.owner) {
                    cost += sim.route_defense_cost(
                        &actor,
                        (x, y),
                        (index == target).then_some(((actor.x, actor.y), direction)),
                    );
                }
                if cost >= old.cost {
                    continue;
                }
                let distance = sim.map_distance(x, y, goal.0, goal.1) as u32;
                let estimate = if actor.kind.is_naval()
                    && !crate::sim::native_unit_rules::get(actor.kind).ignores_terrain
                {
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
        self.explorer_cover(Some(viewer), x, y)
    }

    fn explorer_cover(&self, viewer: Option<usize>, x: i32, y: i32) -> bool {
        let water = self.tile(x, y).terrain.is_water();
        self.any_unit_at(x, y, |other| {
            other.kind.is_naval() == water
                && !other.kind.is_aircraft()
                && self.unit_defense_strength(other) > 0
                && viewer.is_none_or(|owner| self.explorer_detects(owner, other))
        })
    }

    pub(in crate::sim) fn route_territory_cost(
        &self,
        owner: usize,
        territory: Option<usize>,
    ) -> u32 {
        match territory {
            Some(host) if host == owner => 1,
            Some(host) if host != BARBARIANS && self.roads_closed_to(owner, host) => 3,
            _ => 2,
        }
    }

    /// Steam 0x58d917..0x58da31. This contributes low bits, not moves.
    pub(in crate::sim) fn route_defense_cost(
        &self,
        unit: &Unit,
        (x, y): (i32, i32),
        final_step: Option<((i32, i32), usize)>,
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
        let river = if let Some(((sx, sy), direction)) = final_step
            && Self::step_crosses_river(self.tile(sx, sy), dest, || Some(direction))
        {
            crate::rules::engine_rules::RIVER_DEFENSE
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
    /// including barbarians. Here viewer −1 counts any defender.
    fn exposed_explorer_step(&self, actor: &Unit, at: (i32, i32)) -> bool {
        if self.unit_defense_strength(actor) > 0 {
            return false;
        }
        let water = self.tile(at.0, at.1).terrain.is_water();
        if self.explorer_cover(None, at.0, at.1) {
            return false;
        }
        let count = if actor.kind.has_ai_strategy(Role::Terraform) {
            49
        } else {
            9
        };
        // Adjacent same-domain tiles already share a region.
        let region = (count > 9).then(|| {
            if water {
                self.ocean_labels()
            } else {
                self.continent_labels()
            }
        });
        let center = self.map_wrap.index(at.0, at.1);
        let any_foreign =
            actor.kind.hides_nationality() || actor.kind.has_ai_strategy(Role::Settle);
        self.tiles_round(at, count).skip(1).any(|(_, i)| {
            self.tiles[i].terrain.is_water() == water
                && region
                    .as_ref()
                    .is_none_or(|labels| labels[i] == labels[center])
                && self
                    .explorer_threat_owner(actor.owner, i)
                    .is_some_and(|owner| {
                        owner != actor.owner
                            && (any_foreign
                                || owner == BARBARIANS
                                || self.diplomatic_at_war(actor.owner, owner))
                    })
        })
    }

    /// 5DBB50 with the final flag clear. No transport transfers during a search.
    fn explorer_terrain_allows(&self, actor: &Unit, x: i32, y: i32) -> bool {
        if actor.kind.is_aircraft()
            || self
                .city_at_cached(x, y)
                .is_some_and(|city| city.owner == actor.owner)
        {
            return true;
        }
        let dest = self.tile(x, y);
        if actor.kind.is_naval() {
            return dest.terrain.is_water()
                && !self.corner_stops_ship(actor.kind, (actor.x, actor.y), (x, y), |a, b| {
                    Some(self.tile(a, b).terrain.is_water())
                });
        }
        let source = self.tile(actor.x, actor.y);
        let wheeled = |kind| self.wheels_need_road(actor.owner, kind, source, (x, y), dest);
        !dest.terrain.is_water()
            && (dest.terrain != Terrain::Glacier
                || ((source.road || source.railroad) && (dest.road || dest.railroad)))
            && !wheeled(actor.kind)
            && !self.explorer_army_kind(actor).is_some_and(wheeled)
    }

    /// 0x58c080. Land exploration uses 21h, ships 01h, attack 81h,
    /// camps A1h. Bit 20h prevents entering restricted territory.
    pub(super) fn explorer_edge(
        &self,
        actor: &Unit,
        (x, y): (i32, i32),
        mode: Mode,
        start_remaining: i32,
    ) -> Option<i32> {
        let from = self.tile(actor.x, actor.y);
        let to = self.tile(x, y);
        if mode != Mode::Resume
            && !self.is_classic(actor.owner)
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
        if matches!(mode, Mode::Explore | Mode::Camp)
            && actor.kind.unit_class().is_ground()
            && !restricted(from.owner)
            && restricted(to.owner)
        {
            return None;
        }
        if let Some(other) = self.explorer_occupier(actor, x, y)
            && other != actor.owner
            && (matches!(mode, Mode::Explore | Mode::Resume)
                || self.unit_attack_strength(actor) == 0
                || !self.explorer_enemy(actor, other, true))
        {
            return None;
        }
        if !self.explorer_terrain_allows(actor, x, y)
            || (mode != Mode::Resume && self.exposed_explorer_step(actor, (x, y)))
        {
            return None;
        }
        // 58D0BC uses the unit's actual unspent movement, even on a
        // later turn where the search node has a different allowance.
        let cost = if self.barricade_ends_move(actor.owner, actor.kind, to) {
            // A stock road step occupies two campaign fragments.
            let road = crate::rules::engine_rules::ROAD_STEP;
            let rate = campaign_move_fragments() / road;
            start_remaining.clamp(0, 9999 * road) * rate
        } else if actor.kind.is_aircraft() || (actor.kind.is_naval() && !to.terrain.is_water()) {
            campaign_move_fragments()
        } else {
            self.raw_move_cost_for(actor, x, y)
        };
        if mode == Mode::Resume {
            return Some(cost);
        }
        if actor.kind.is_naval()
            && self.water_unsafe_for(actor.owner, actor.kind, to.terrain)
            && cost >= actor.moves_left
        {
            return None;
        }
        Some(cost.min(actor.moves_left))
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
        let penalty = |g: &Simulation| g.route_defense_cost(&actor, (11, 20), None);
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
