//! Route construction and traversal helpers for the parent subsystem.

use super::super::pathfinding::reconstruct_path;
use super::{BinaryHeap, EIGHT_WAY_DIRS, MoveFragments, Reverse, Simulation, Unit};
use crate::sim::Pact;
#[cfg(test)]
use crate::sim::UnitId;
use crate::world::topology::TilePos;

type RouteSearchResult = (
    Vec<(MoveFragments, usize)>,
    Option<Vec<Option<(usize, (i32, i32))>>>,
    u64,
);

impl Simulation {
    #[cfg(test)]
    pub(in crate::sim) fn path_to(&self, unit_id: UnitId, tx: i32, ty: i32) -> Vec<(i32, i32)> {
        let Some(unit) = self.unit_by_id(unit_id) else {
            return Vec::new();
        };
        self.path_for_unit(unit, tx, ty)
    }

    pub(in crate::sim) fn path_for_unit(&self, unit: &Unit, tx: i32, ty: i32) -> Vec<(i32, i32)> {
        self.search_route(unit, tx, ty, None, i32::MAX)
            .map_or_else(Vec::new, |(path, _)| path)
    }

    /// Plans a route over the live map (`observer` None) or over what
    /// `observer` knows and sees, as goto orders do for the viewer.
    pub(in crate::sim) fn plan_route(
        &self,
        unit: &Unit,
        tx: i32,
        ty: i32,
        observer: Option<usize>,
    ) -> Vec<(i32, i32)> {
        self.search_grid_route(unit, tx, ty, observer, i32::MAX)
            .map_or_else(Vec::new, |(path, _)| path)
    }

    /// Searches Civ III's eight-direction grid.
    pub(in crate::sim) fn search_grid_route(
        &self,
        unit: &Unit,
        tx: i32,
        ty: i32,
        observer: Option<usize>,
        limit: i32,
    ) -> Option<(Vec<(i32, i32)>, i32)> {
        self.search_route_graph(
            unit,
            TilePos::new(tx, ty),
            observer,
            Some(MoveFragments::new(limit)),
        )
        .map(|(path, cost)| (path, cost.get()))
    }

    /// Return route costs to several destinations from one shared search.
    ///
    /// Destination-specific terminal rules apply to every requested tile, as
    /// they do when searching for each destination independently.
    pub(in crate::sim) fn route_costs_to_many(
        &self,
        unit: &Unit,
        destinations: &[(i32, i32)],
    ) -> Vec<Option<i32>> {
        self.route_costs_to_many_within(unit, destinations, i32::MAX)
    }

    pub(in crate::sim) fn route_costs_to_many_within(
        &self,
        unit: &Unit,
        destinations: &[(i32, i32)],
        limit: i32,
    ) -> Vec<Option<i32>> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("movement.route_costs_to_many");
        self.trace
            .count_operation("movement.route_costs_to_many_calls", 1);
        if destinations.is_empty() {
            return Vec::new();
        }
        let goals = destinations
            .iter()
            .map(|&(x, y)| self.map_wrap.index(x, y))
            .collect::<Vec<_>>();
        self.trace
            .count_operation("movement.route_search_graph_calls", 1);
        self.trace
            .count_operation("movement.route_search_graph_multi_calls", 1);
        let (best, _, expanded) = self.search_route_graph_map(unit, &goals, limit, None, false);
        self.trace
            .count_operation("movement.route_search_graph_expansions", expanded);
        self.trace
            .count_operation("movement.route_search_graph_multi_expansions", expanded);
        goals
            .into_iter()
            .map(|goal| (best[goal].0.get() != i32::MAX).then_some(best[goal].0.get()))
            .collect()
    }

    pub(in crate::sim) fn search_route(
        &self,
        unit: &Unit,
        tx: i32,
        ty: i32,
        observer: Option<usize>,
        limit: i32,
    ) -> Option<(Vec<(i32, i32)>, i32)> {
        self.search_grid_route(unit, tx, ty, observer, limit)
    }

    pub(in crate::sim) fn search_route_graph(
        &self,
        unit: &Unit,
        destination: TilePos,
        observer: Option<usize>,
        limit: Option<MoveFragments>,
    ) -> Option<(Vec<(i32, i32)>, MoveFragments)> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("movement.route_search_graph");
        self.trace
            .count_operation("movement.route_search_graph_calls", 1);
        let start = self.map_wrap.index(unit.x, unit.y);
        let goal = self.map_wrap.index(destination.x, destination.y);
        if start == goal {
            return Some((Vec::new(), MoveFragments::new(0)));
        }
        let (best, previous, expanded) = self.search_route_graph_map(
            unit,
            &[goal],
            limit.map_or(i32::MAX, MoveFragments::get),
            observer,
            true,
        );
        self.trace
            .count_operation("movement.route_search_graph_expansions", expanded);
        let previous = previous.expect("single-destination route search records its path");
        previous[goal]?;
        let path = reconstruct_path(&previous, start, goal)?;
        Some((path, best[goal].0))
    }

    pub(in crate::sim) fn search_route_graph_map(
        &self,
        unit: &Unit,
        goals: &[usize],
        limit: i32,
        observer: Option<usize>,
        capture_path: bool,
    ) -> RouteSearchResult {
        let start = self.map_wrap.index(unit.x, unit.y);
        let mut goal_tiles = vec![false; self.tiles.len()];
        for &goal in goals {
            goal_tiles[goal] = true;
        }
        let goal_count = goal_tiles.iter().filter(|&&goal| goal).count();
        let mut goal_tiles_settled = vec![false; self.tiles.len()];
        let mut terminal_only = vec![false; self.tiles.len()];
        let mut settled_goal_count = 0;
        let single_goal = (goals.len() == 1).then(|| self.map_wrap.position(goals[0]));
        let heuristic = |x: i32, y: i32| -> i32 {
            // Every move spends at least 1 fragment (`cost.min(remaining) >= 1`),
            // so Chebyshev map distance is always a strict lower bound on remaining cost.
            single_goal.map_or(0, |(gx, gy)| self.map_distance(x, y, gx, gy))
        };
        let mut queue = BinaryHeap::from([Reverse((MoveFragments::new(0), 0_usize, 0_u64, start))]);
        let mut best = vec![(MoveFragments::new(i32::MAX), usize::MAX); self.tiles.len()];
        let mut previous = capture_path.then(|| vec![None; self.tiles.len()]);
        let mut sequence = 0_u64;
        let mut step_unit = unit.clone();
        let allowance = self.movement_allowance(unit).max(MoveFragments::new(1));
        let first = MoveFragments::new(unit.moves_left);
        let limit = MoveFragments::new(limit);
        let profile = self.step_movement_profile(unit.kind);
        let (_, war_mask, _) = self.pact_masks(unit.owner);
        best[start] = (MoveFragments::new(0), 0);
        let mut expanded = 0_u64;
        while let Some(Reverse((spent, steps, _, current))) = queue.pop() {
            if best[current] != (spent, steps) {
                continue;
            }
            expanded += 1;
            if goal_tiles[current] && !goal_tiles_settled[current] {
                goal_tiles_settled[current] = true;
                settled_goal_count += 1;
            }
            if settled_goal_count == goal_count {
                break;
            }
            if terminal_only[current] {
                continue;
            }
            let (cx, cy) = self.map_wrap.position(current);
            (step_unit.x, step_unit.y) = (cx, cy);
            let remaining = first.remaining_after(spent, allowance);
            // A river consumes this node's remaining moves, even on later turns.
            step_unit.moves_left = remaining.get();
            for (dx, dy) in EIGHT_WAY_DIRS {
                let Some((nx, ny)) = self.map_wrap.eight_way_offset(cx, cy, dx, dy) else {
                    continue;
                };
                let ni = self.map_wrap.index(nx, ny);
                if best[ni] <= (spent, steps + 1) {
                    continue;
                }
                let remembered = observer.and_then(|seat| self.observed_route_tile(seat, nx, ny));
                let cost = if let Some(seat) = observer {
                    self.observed_move_cost_with_profile(
                        seat, &step_unit, nx, ny, remembered, &profile,
                    )
                } else {
                    self.movement_cost_with_profile(&step_unit, nx, ny, &profile)
                };
                let fallback = (cost.is_none()
                    && goal_tiles[ni]
                    && observer.is_none_or(|seat| self.seat_sees_at(seat, nx, ny)))
                .then(|| self.terminal_boarding_cost(unit, unit, nx, ny, &profile))
                .flatten();
                let terminal_fallback = fallback.is_some();
                let cost = cost.or(fallback);
                let Some(cost) = cost else {
                    continue;
                };
                let step = MoveFragments::new(cost).min(remaining);
                let candidate = (spent + step, steps + 1);
                if candidate.0 > limit || candidate >= best[ni] {
                    continue;
                }
                let h = heuristic(nx, ny);
                if candidate.0.get().saturating_add(h) > limit.get() {
                    continue;
                }
                let enemy_block;
                if let Some(seat) = observer {
                    let mut blocked = !unit.kind.is_civilian()
                        && self
                            .displayed_tile_owner_for(seat, nx, ny)
                            .is_some_and(|owner| self.pact(unit.owner, owner) == Pact::Peace);
                    let mut has_war_rival = false;
                    if !blocked {
                        for owner in self
                            .tile_units_ordered(nx, ny)
                            .filter(|other| self.unit_visible_to_seat(seat, other))
                            .map(|other| other.owner)
                            .chain(remembered.and_then(|tile| tile.city_owner))
                        {
                            let at_war = self.at_war(unit.owner, owner);
                            if !self.diplomacy.military_access(unit.owner, owner)
                                && (!goal_tiles[ni] || !unit.kind.is_military() || !at_war)
                            {
                                blocked = true;
                                break;
                            }
                            has_war_rival |= at_war;
                        }
                    }
                    if blocked {
                        continue;
                    }
                    enemy_block = has_war_rival;
                } else {
                    if self.treaty_blocks_move(unit, nx, ny) {
                        continue;
                    }
                    enemy_block = self.any_unit_at(nx, ny, |other| {
                        other.owner < 64 && ((war_mask >> other.owner) & 1) != 0
                    });
                    if enemy_block && !goal_tiles[ni] {
                        continue;
                    }
                }
                best[ni] = candidate;
                terminal_only[ni] = terminal_fallback || enemy_block;
                if let Some(previous) = &mut previous {
                    previous[ni] = Some((current, (dx, dy)));
                }
                sequence += 1;
                queue.push(Reverse((candidate.0, candidate.1, sequence, ni)));
            }
        }
        (best, previous, expanded)
    }
}
