//! AI routes for surface units. Each search keeps its open frontier across
//! destination queries. Fuel and interactive routes have separate planners.
use super::pf_actions::PfAction;
use std::{cmp::Reverse, collections::BinaryHeap};

// Keep old heap entries on improvement. Their saved cost lets us discard
// them lazily, including when a reachability heuristic ignores path cost.
#[derive(Clone, Default)]
struct Frontier {
    open: BinaryHeap<Reverse<(i64, usize, usize, i64)>>,
    serial: usize,
}
impl Frontier {
    fn clear(&mut self) {
        self.open.clear();
        self.serial = 0;
    }
    fn offer(&mut self, estimate: i64, tile: usize, cost: i64) {
        self.open.push(Reverse((estimate, self.serial, tile, cost)));
        self.serial += 1;
    }
}

use crate::sim::UnitId;
use crate::sim::movement_rules::MovementRules;
use crate::sim::{BARBARIANS, EIGHT_WAY_DIRS, MapWrap, MoveResult, Simulation, Unit, UnitState};

/// How a surface order gets onto a tile. Boarding ends the order:
/// further travel depends on the carrier's actual location next turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Blocked,
    Terrain,
    City,
    Board,
}

const TURN_FACTOR: i32 = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum GotoTask {
    None,
    Attack,
    Escort,
}
#[derive(Clone, Copy, Debug)]
pub(in crate::sim) struct AiGotoResult {
    pub(in crate::sim) alive: bool,
    pub(in crate::sim) moved: bool,
    pub(in crate::sim) at_goal: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Default,
    Attack,
    Overlap,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TilePolicy {
    Default,
    NoFights,
    NoIntermediateFights,
}

/// Legality of entering and continuing past a non-origin tile during surface
/// route search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileAccess {
    /// Impassable or forbidden by borders or policy.
    Blocked,
    /// Unexplored tile: traversable using the campaign's unknown-tile estimate.
    Unknown,
    /// Known traversable tile: unit may enter and continue onward.
    PassThrough { entry: Entry },
    /// Known terminal tile: unit may enter or act here, but route search stops
    /// at this tile (boarding a transport, combat/action, or ferry overlap).
    Terminal { entry: Entry, action: PfAction },
}

#[derive(Clone, Copy, Default)]
struct Cell {
    access: Option<TileAccess>,
    settled: bool,
    /// Best known `(raw_cost, tie_break_score)` from the search origin.
    best: Option<(i32, u32)>,
    // Predecessor step index into `EIGHT_WAY_DIRS`.
    from_dir: Option<u8>,
}

struct NormalPathsScratch {
    cells: Vec<Cell>,
    queue: Frontier,
    touched: Vec<usize>,
}

thread_local! {
    static NORMAL_PATHS_POOL: std::cell::RefCell<Vec<NormalPathsScratch>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn acquire_normal_paths_scratch(tile_count: usize) -> NormalPathsScratch {
    NORMAL_PATHS_POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        if let Some(position) = pool
            .iter()
            .position(|scratch| scratch.cells.len() == tile_count)
        {
            return pool.swap_remove(position);
        }
        NormalPathsScratch {
            cells: vec![Cell::default(); tile_count],
            queue: Frontier::default(),
            touched: Vec::with_capacity(64),
        }
    })
}

#[derive(Clone)]
pub(in crate::sim) struct NormalPaths {
    map_wrap: MapWrap,
    actor: Unit,
    rate: i32,
    start: usize,
    current: usize,
    style: Style,
    policy: TilePolicy,
    movement_class: crate::sim::unit_catalog::UnitClass,
    ignores_terrain: bool,

    class_can_occupy_city: bool,
    unknown_move_cost: i32,
    omniscient: bool,
    main_sight: Option<std::sync::Arc<[bool]>>,
    allied_mask: u64,
    closed_roads: u64,
    peace_mask: u64,
    score_routes: bool,
    cells: Vec<Cell>,
    queue: Frontier,
    touched: Vec<usize>,
    heuristic_goal: Option<usize>,
    /// Order the frontier by distance to `heuristic_goal` alone. Only valid
    /// when the caller needs reachability, not a cost or a path.
    reachability_only: bool,
    expanded: u64,
}

impl Drop for NormalPaths {
    fn drop(&mut self) {
        if self.cells.is_empty() {
            return;
        }
        for idx in self.touched.drain(..) {
            self.cells[idx] = Cell::default();
        }
        self.queue.clear();
        let scratch = NormalPathsScratch {
            cells: std::mem::take(&mut self.cells),
            queue: std::mem::take(&mut self.queue),
            touched: std::mem::take(&mut self.touched),
        };
        NORMAL_PATHS_POOL.with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < 6 {
                pool.push(scratch);
            }
        });
    }
}

impl NormalPaths {
    pub(in crate::sim) fn attack_map(sim: &Simulation, unit: &Unit) -> Self {
        Self::new(sim, unit, Style::Attack, TilePolicy::Default, true, false)
    }
    pub(in crate::sim) fn goto_sanity_map(sim: &Simulation, unit: &Unit) -> Self {
        Self::new(sim, unit, Style::Attack, TilePolicy::Default, false, false)
    }
    pub(in crate::sim) fn goto_map(sim: &Simulation, unit: &Unit, task: GotoTask) -> Self {
        let (style, policy, score_routes, _) = sim.source_goto_profile(unit, task);
        Self::new(sim, unit, style, policy, true, score_routes)
    }
    fn new(
        sim: &Simulation,
        unit: &Unit,
        style: Style,
        policy: TilePolicy,
        omniscient: bool,
        score_routes: bool,
    ) -> Self {
        let start = sim.map_wrap.index(unit.x, unit.y);
        let movement_class = unit.kind.unit_class();
        let caps = crate::sim::native_unit_rules::get(unit.kind);
        let ignores_terrain = caps.ignores_terrain;
        let (allied_mask, _, peace_mask) = sim.pact_masks(unit.owner);
        // A computer's ships sail through the waters of a nation at peace: their
        // searches lack flag 0x20, which alone forbids it (`0x58caf3`).
        let free_waters = unit.kind.is_naval() && sim.is_classic(unit.owner);
        let planned = (0..sim.players.len().min(64))
            .filter(|&other| sim.opens_war_on(unit.owner, unit.kind, other))
            .fold(0_u64, |mask, other| mask | 1 << other);
        let peace_mask = if free_waters {
            0
        } else {
            peace_mask & !planned
        };
        let rate = sim.unit_move_rate(unit);
        let unknown_move_cost = MovementRules::campaign().unknown_tile_move_cost();
        let scratch = acquire_normal_paths_scratch(sim.tiles.len());
        let mut map = Self {
            map_wrap: sim.map_wrap,
            actor: unit.clone(),
            rate,
            start,
            current: start,
            style,
            policy,
            movement_class,
            ignores_terrain,

            class_can_occupy_city: unit.kind.can_occupy_city(),
            unknown_move_cost,
            omniscient,
            main_sight: (!omniscient).then(|| sim.observer_sight_layers(unit.owner).0),
            allied_mask,
            closed_roads: sim.closed_road_mask(unit.owner),
            peace_mask,
            score_routes,
            cells: scratch.cells,
            queue: scratch.queue,
            touched: scratch.touched,
            heuristic_goal: None,
            reachability_only: false,
            expanded: 0,
        };
        map.seed_origin(sim, unit, start);
        map
    }

    fn seed_origin(&mut self, sim: &Simulation, unit: &Unit, start: usize) {
        self.touched.push(start);
        let (origin_entry, can_depart) =
            if let Some(ship) = unit.transport.and_then(|id| sim.unit_by_id(id)) {
                let depart = sim.can_leave_transport(unit) && !ship.kind.is_air_domain();
                (Entry::Board, depart)
            } else {
                let entry = self.entry(sim, unit.x, unit.y);
                (entry, entry != Entry::Blocked)
            };
        let has_movement = self.rate > 0 || unit.moves_left > 0;
        let origin_access = if can_depart && has_movement {
            TileAccess::PassThrough {
                entry: origin_entry,
            }
        } else {
            TileAccess::Terminal {
                entry: origin_entry,
                action: PfAction::None,
            }
        };
        self.cells[start] = Cell {
            access: Some(origin_access),
            settled: true,
            best: Some((self.rate.wrapping_sub(unit.moves_left), 0)),
            from_dir: None,
        };
    }

    fn entry(&self, sim: &Simulation, x: i32, y: i32) -> Entry {
        let actor = &self.actor;
        let ship = actor.kind.is_naval();
        if sim.pf_movement_native_to_class(self.movement_class, x, y)
            && (!ship || sim.ship_safe_at(actor.owner, actor.kind, x, y))
        {
            return Entry::Terrain;
        }
        if let Some(city) = sim.city_at_cached(x, y)
            && (city.owner == actor.owner || self.class_can_occupy_city)
            && (!ship || sim.is_port(city))
        {
            return Entry::City;
        }
        if actor.transport.is_none()
            && sim.tile_units_ordered(x, y).any(|carrier| {
                carrier.kind.is_naval()
                    && sim.can_embark_in_field(actor.kind, carrier.kind)
                    && sim.can_board_ship(actor, carrier)
            })
        {
            return Entry::Board;
        }
        Entry::Blocked
    }

    fn foreign_at(&self, sim: &Simulation, x: i32, y: i32) -> bool {
        let allied_mask = self.allied_mask;
        sim.any_unit_at(x, y, |unit| {
            (unit.owner >= 64 || ((allied_mask >> unit.owner) & 1) == 0)
                && sim.spots(self.actor.owner, unit)
        }) || sim
            .city_at_cached(x, y)
            .is_some_and(|city| city.owner >= 64 || ((allied_mask >> city.owner) & 1) == 0)
    }

    fn classify(&mut self, sim: &Simulation, index: usize) -> TileAccess {
        if let Some(access) = self.cells[index].access {
            return access;
        }
        sim.trace
            .count_operation("normal_paths.tiles_initialized", 1);
        sim.trace.count_operation(
            match self.style {
                Style::Default => "normal_paths.default.tiles_initialized",
                Style::Attack => "normal_paths.attack.tiles_initialized",
                Style::Overlap => "normal_paths.overlap.tiles_initialized",
            },
            1,
        );
        self.touched.push(index);
        let access = self.evaluate_tile(sim, index);
        self.cells[index].access = Some(access);
        access
    }

    fn evaluate_tile(&self, sim: &Simulation, index: usize) -> TileAccess {
        let (x, y) = self.map_wrap.position(index);
        let known = self.omniscient || sim.tile(x, y).known_by[self.actor.owner];
        if !known {
            return if self.foreign_at(sim, x, y) {
                match self.policy {
                    TilePolicy::NoFights => TileAccess::Blocked,
                    TilePolicy::NoIntermediateFights => TileAccess::Terminal {
                        entry: Entry::Terrain,
                        action: PfAction::None,
                    },
                    TilePolicy::Default => TileAccess::Unknown,
                }
            } else {
                TileAccess::Unknown
            };
        }
        if !self.actor.kind.is_civilian()
            && sim
                .tile(x, y)
                .owner
                .is_some_and(|owner| owner < 64 && ((self.peace_mask >> owner) & 1) != 0)
        {
            return TileAccess::Blocked;
        }
        let foreign = self.foreign_at(sim, x, y);
        if foreign {
            if self.policy == TilePolicy::NoFights {
                return TileAccess::Blocked;
            }
            if self.style != Style::Overlap {
                let sees =
                    self.omniscient || self.main_sight.as_ref().is_some_and(|sight| sight[index]);
                let action = sim.pf_default_action(
                    self.actor.kind,
                    self.actor.owner,
                    (x, y),
                    true,
                    sees,
                    self.style == Style::Default,
                );
                if action == PfAction::Impossible {
                    return TileAccess::Blocked;
                }
                if action != PfAction::None {
                    return TileAccess::Terminal {
                        entry: self.entry(sim, x, y),
                        action,
                    };
                }
            }
        }
        let entry = self.entry(sim, x, y);
        match entry {
            Entry::Blocked => {
                if self.style == Style::Overlap {
                    TileAccess::Terminal {
                        entry: Entry::Blocked,
                        action: PfAction::None,
                    }
                } else {
                    TileAccess::Blocked
                }
            }
            Entry::Board => TileAccess::Terminal {
                entry: Entry::Board,
                action: PfAction::None,
            },
            Entry::Terrain | Entry::City => {
                if foreign && self.policy == TilePolicy::NoIntermediateFights {
                    TileAccess::Terminal {
                        entry,
                        action: PfAction::None,
                    }
                } else {
                    TileAccess::PassThrough { entry }
                }
            }
        }
    }

    fn total(&self, cost: i32, extra: u32) -> i64 {
        (i64::from(cost) << 16) + i64::from(extra)
    }

    fn queue_priority(&self, tile: usize, cost: i32, extra: u32) -> i64 {
        let total = self.total(cost, extra);
        let Some(goal) = self.heuristic_goal else {
            return total;
        };
        let (x, y) = self.map_wrap.position(tile);
        let (goal_x, goal_y) = self.map_wrap.position(goal);
        let distance = self.map_wrap.step_distance(x, y, goal_x, goal_y);
        let heuristic = i64::from(distance) * i64::from(TURN_FACTOR);
        if self.reachability_only {
            heuristic
        } else {
            total + heuristic
        }
    }
    fn moves_left(&self, cost: i32) -> i32 {
        if cost <= 0 {
            self.rate.wrapping_sub(cost)
        } else if self.rate <= 0 {
            0
        } else {
            self.rate - cost % self.rate
        }
    }

    /// The cost of an ordinary step, before it is cut to the moves left. A
    /// Barricade or a landing takes them all.
    fn step_cost(&self, sim: &Simulation, from: usize, to: usize, direction: usize) -> i32 {
        let (owner, kind) = (self.actor.owner, self.actor.kind);
        if sim.step_ends_moves(owner, kind, &sim.tiles[from], &sim.tiles[to]) {
            return i32::MAX;
        }
        let unbridged =
            sim.unbridged_crossing(self.actor.owner, &sim.tiles[from], &sim.tiles[to], || {
                Some(direction)
            });
        let cost = sim.raw_move_cost_for_step(
            from,
            to,
            (self.closed_roads, unbridged),
            self.movement_class,
            self.ignores_terrain,
        );
        crate::sim::movement_rules::easy_terrain_cost(kind, sim.tiles[to].terrain, cost)
    }

    fn iterate(&mut self, sim: &Simulation, goal: Option<usize>) -> bool {
        sim.trace.count_operation("normal_paths.expansions", 1);
        self.expanded += 1;
        let (expansion_counter, neighbor_counter) = match self.style {
            Style::Default => (
                "normal_paths.default.expansions",
                "normal_paths.default.neighbor_checks",
            ),
            Style::Attack => (
                "normal_paths.attack.expansions",
                "normal_paths.attack.neighbor_checks",
            ),
            Style::Overlap => (
                "normal_paths.overlap.expansions",
                "normal_paths.overlap.neighbor_checks",
            ),
        };
        sim.trace.count_operation(expansion_counter, 1);
        let current = self.current;
        let cell = self.cells[current];
        let from_entry = match cell.access {
            Some(TileAccess::PassThrough { entry }) => Some(entry),
            Some(TileAccess::Unknown) => Some(Entry::Terrain),
            _ => None,
        };
        if let (Some(from_entry), Some((from_cost, from_extra))) = (from_entry, cell.best) {
            let (x, y) = self.map_wrap.position(current);
            for direction in [1, 3, 5, 7, 2, 4, 6, 0] {
                let (dx, dy) = EIGHT_WAY_DIRS[direction];
                sim.trace.count_operation("normal_paths.neighbor_checks", 1);
                sim.trace.count_operation(neighbor_counter, 1);
                let Some((nx, ny)) = self.map_wrap.eight_way_offset(x, y, dx, dy) else {
                    continue;
                };
                let next = self.map_wrap.index(nx, ny);
                if self.cells[next].settled {
                    continue;
                }
                let access = self.classify(sim, next);
                if access == TileAccess::Blocked {
                    continue;
                }
                let (dest_known, dest_action) = match access {
                    TileAccess::Unknown => (false, PfAction::None),
                    TileAccess::PassThrough { .. } => (true, PfAction::None),
                    TileAccess::Terminal { action, .. } => (true, action),
                    TileAccess::Blocked => unreachable!(),
                };
                if dest_known
                    && dest_action == PfAction::None
                    && sim.unit_wheels_need_road(
                        &self.actor,
                        &sim.tiles[current],
                        (nx, ny),
                        &sim.tiles[next],
                    )
                {
                    continue;
                }
                // A step across an edge never squeezes past a corner.
                if !crate::sim::Simulation::movement_direction_is_cardinal(direction)
                    && sim.corner_stops_ship(self.actor.kind, (x, y), (nx, ny), |x, y| {
                        let tile = sim.tile(x, y);
                        (self.omniscient || tile.known_by[self.actor.owner])
                            .then(|| tile.terrain.is_water())
                    })
                {
                    continue;
                }
                let step = match access {
                    TileAccess::Terminal { action, .. } if action != PfAction::None => {
                        if action == PfAction::Attack && from_entry != Entry::Terrain {
                            let mut actor = self.actor.clone();
                            (actor.x, actor.y) = (x, y);
                            if !sim.pf_action_step_possible(&actor, action) {
                                continue;
                            }
                        }
                        // Combat spends one movement point. A successful advance
                        // may pay extra terrain cost after the fight.
                        crate::sim::movement_rules::campaign_move_fragments()
                    }
                    TileAccess::Unknown => self.unknown_move_cost,
                    TileAccess::Terminal {
                        entry: Entry::Blocked,
                        ..
                    } => self.rate,
                    TileAccess::PassThrough { .. } | TileAccess::Terminal { .. } => {
                        sim.trace
                            .count_operation("normal_paths.raw_move_cost_calls", 1);
                        self.step_cost(sim, current, next, direction)
                    }
                    TileAccess::Blocked => unreachable!(),
                };
                if step < 0 {
                    continue;
                }
                let cost = from_cost.saturating_add(step.min(self.moves_left(from_cost)));
                let mut extra = from_extra;
                if self.score_routes && dest_known {
                    extra += sim.route_territory_cost(self.actor.owner, sim.tiles[next].owner);
                    if sim.is_classic(self.actor.owner) {
                        extra += sim.route_defense_cost(
                            &self.actor,
                            (nx, ny),
                            (Some(next) == goal).then_some(((x, y), direction)),
                        );
                    }
                }
                let new_total = self.total(cost, extra);
                let prev = self.cells[next].best;
                let improved = match prev {
                    None => true,
                    Some((old_cost, old_extra)) => new_total < self.total(old_cost, old_extra),
                };
                if improved {
                    self.cells[next].best = Some((cost, extra));
                    self.cells[next].from_dir = Some(direction as u8);
                    let event = if prev.is_none() {
                        "normal_paths.queue_inserts"
                    } else {
                        "normal_paths.queue_decrease_keys"
                    };
                    sim.trace.count_operation(event, 1);
                    self.queue
                        .offer(self.queue_priority(next, cost, extra), next, new_total);
                }
            }
        }
        while let Some(Reverse((_, _, next, queued))) = self.queue.open.pop() {
            let cell = self.cells[next];
            let Some((cost, extra)) = cell.best else {
                continue;
            };
            if cell.settled || self.total(cost, extra) != queued {
                continue;
            }
            self.current = next;
            self.cells[next].settled = true;
            return true;
        }
        false
    }

    fn reach(&mut self, sim: &Simulation, x: i32, y: i32) -> Option<usize> {
        let goal = self.map_wrap.index(x, y);
        if goal == self.start {
            return Some(goal);
        }
        if self.classify(sim, goal) == TileAccess::Blocked {
            return None;
        }
        while !self.cells[goal].settled {
            if !self.iterate(sim, Some(goal)) {
                return None;
            }
        }
        Some(goal)
    }

    fn reach_within_raw_cost(
        &mut self,
        sim: &Simulation,
        x: i32,
        y: i32,
        max_raw_cost: i32,
    ) -> Option<usize> {
        let goal = self.map_wrap.index(x, y);
        if goal == self.start {
            return self.cells[goal]
                .best
                .is_some_and(|(cost, _)| cost <= max_raw_cost)
                .then_some(goal);
        }
        if self.cells[goal].settled {
            return self.cells[goal]
                .best
                .is_some_and(|(cost, _)| cost <= max_raw_cost)
                .then_some(goal);
        }
        if self.classify(sim, goal) == TileAccess::Blocked {
            return None;
        }
        while !self.cells[goal].settled {
            if self.cells[self.current]
                .best
                .is_some_and(|(cost, _)| cost > max_raw_cost)
            {
                return None;
            }
            if !self.iterate(sim, Some(goal)) {
                return None;
            }
        }
        self.cells[goal]
            .best
            .is_some_and(|(cost, _)| cost <= max_raw_cost)
            .then_some(goal)
    }

    pub(in crate::sim) fn movement_cost(
        &mut self,
        sim: &Simulation,
        x: i32,
        y: i32,
    ) -> Option<i32> {
        let goal = self.reach(sim, x, y)?;
        let (cost, _) = self.cells[goal].best?;
        Some(
            cost.wrapping_sub(self.rate)
                .wrapping_add(self.actor.moves_left),
        )
    }

    pub(in crate::sim) fn movement_cost_within(
        &mut self,
        sim: &Simulation,
        x: i32,
        y: i32,
        max_cost: i32,
    ) -> Option<i32> {
        let max_raw_cost = max_cost
            .saturating_add(self.rate)
            .saturating_sub(self.actor.moves_left);
        let goal = self.reach_within_raw_cost(sim, x, y, max_raw_cost)?;
        let (cost, _) = self.cells[goal].best?;
        Some(
            cost.wrapping_sub(self.rate)
                .wrapping_add(self.actor.moves_left),
        )
    }
    pub(in crate::sim) fn reachable_within<'a>(
        &'a mut self,
        sim: &'a Simulation,
        limit: i32,
    ) -> impl Iterator<Item = (i32, i32, i32)> + 'a {
        std::iter::from_fn(move || {
            if !self.iterate(sim, None) {
                return None;
            }
            let (raw_cost, _) = self.cells[self.current].best?;
            let cost = raw_cost
                .wrapping_sub(self.rate)
                .wrapping_add(self.actor.moves_left);
            let (x, y) = self.map_wrap.position(self.current);
            Some((x, y, cost))
        })
        .take_while(move |&(_, _, cost)| cost <= limit)
    }
    pub(in crate::sim) fn path(
        &mut self,
        sim: &Simulation,
        x: i32,
        y: i32,
    ) -> Option<(Vec<(i32, i32)>, i32)> {
        let mut cursor = self.reach(sim, x, y)?;
        let (raw_cost, _) = self.cells[cursor].best?;
        let cost = raw_cost
            .wrapping_sub(self.rate)
            .wrapping_add(self.actor.moves_left);
        let mut path = Vec::new();
        while cursor != self.start {
            let direction = self.cells[cursor].from_dir?;
            let (dx, dy) = EIGHT_WAY_DIRS[usize::from(direction)];
            path.push((dx, dy));
            let (x, y) = self.map_wrap.position(cursor);
            let (x, y) = self.map_wrap.eight_way_offset(x, y, -dx, -dy)?;
            cursor = self.map_wrap.index(x, y);
        }
        path.reverse();
        Some((path, cost))
    }
}

impl Simulation {
    fn source_goto_profile(&self, unit: &Unit, task: GotoTask) -> (Style, TilePolicy, bool, bool) {
        let ferry = Self::is_ai_ferry(unit.kind);
        let style = if ferry {
            Style::Overlap
        } else if unit.kind.attack_strength() > 0
            && matches!(task, GotoTask::Attack | GotoTask::Escort)
        {
            Style::Attack
        } else {
            Style::Default
        };
        let policy = if unit.kind.stats().can_work || unit.kind.stats().can_found || ferry {
            TilePolicy::NoFights
        } else {
            match task {
                GotoTask::Attack | GotoTask::Escort => TilePolicy::NoIntermediateFights,
                GotoTask::None => TilePolicy::Default,
            }
        };
        let score_routes = unit.owner != BARBARIANS && !unit.kind.is_air_domain();
        (style, policy, score_routes, ferry)
    }

    // A ferry's overlap search may end on land. A guard may wait for a
    // blocked rendezvous. Only those cases need a separate feasibility
    // check before the actual route search.
    fn needs_destination_check(&self, unit: &Unit, task: GotoTask) -> bool {
        task == GotoTask::Escort || Self::is_ai_ferry(unit.kind)
    }

    pub(in crate::sim) fn ai_goto_is_sane(&self, unit: &Unit, goal: (i32, i32)) -> bool {
        let _profile = self.trace.profiler().scope("ai.goto.sanity");
        self.trace.count_operation("ai.goto.sanity_checks", 1);
        if unit.kind.is_air_domain() {
            return false;
        }
        let _normal = self.trace.profiler().scope("ai.goto.sanity.normal");
        // Only reachability matters here, so steer the search toward the goal.
        // Any complete search order answers the same question, and A* stops
        // as soon as the goal is settled instead of flooding the reachable map.
        let mut map = NormalPaths::goto_sanity_map(self, unit);
        map.heuristic_goal = Some(self.map_wrap.index(goal.0, goal.1));
        // Edge legality does not depend on accumulated cost while the unit can
        // move, so a goal-directed order reaches the same yes/no answer.
        map.reachability_only = map.rate > 0;
        map.movement_cost(self, goal.0, goal.1).is_some()
    }

    pub(in crate::sim) fn ai_goto_path(
        &self,
        unit: &Unit,
        goal: (i32, i32),
        task: GotoTask,
    ) -> Option<(Vec<(i32, i32)>, i32)> {
        if self.needs_destination_check(unit, task) && !self.ai_goto_is_sane(unit, goal) {
            return None;
        }
        self.ai_goto_path_after_sanity(unit, goal, task)
    }

    fn ai_goto_path_after_sanity(
        &self,
        unit: &Unit,
        goal: (i32, i32),
        task: GotoTask,
    ) -> Option<(Vec<(i32, i32)>, i32)> {
        let _profile = self.trace.profiler().scope("ai.goto.route_build");
        self.trace.count_operation("ai.goto.routes_built", 1);
        if unit.kind.is_air_domain() {
            return None;
        }
        NormalPaths::goto_map(self, unit, task).path(self, goal.0, goal.1)
    }

    pub(in crate::sim) fn ai_goto_unit(
        &mut self,
        id: UnitId,
        goal: (i32, i32),
        task: GotoTask,
    ) -> AiGotoResult {
        self.ai_goto_unit_checked(id, goal, task, false)
    }

    /// `sanity_checked` lets a caller that has just run `ai_goto_is_sane` for
    /// this unit and goal avoid repeating the identical search.
    pub(in crate::sim) fn ai_goto_unit_checked(
        &mut self,
        id: UnitId,
        goal: (i32, i32),
        task: GotoTask,
        sanity_checked: bool,
    ) -> AiGotoResult {
        let Some(unit) = self.unit_by_id(id).cloned() else {
            return AiGotoResult {
                alive: false,
                moved: false,
                at_goal: false,
            };
        };
        let ferry = self.source_goto_profile(&unit, task).3;
        if ferry {
            self.goto_orders.set(id, goal);
        }
        if (unit.x, unit.y) != goal
            && !sanity_checked
            && self.needs_destination_check(&unit, task)
            && !self.ai_goto_is_sane(&unit, goal)
        {
            if let Some(actor) = self.units.iter_mut().find(|actor| actor.id == id) {
                actor.state = UnitState::Idle;
            }
            return AiGotoResult {
                alive: true,
                moved: false,
                at_goal: false,
            };
        }
        let mut progressed = false;
        if (unit.x, unit.y) != goal
            && unit.moves_left > 0
            && let Some((path, _)) = self.ai_goto_path_after_sanity(&unit, goal, task)
        {
            progressed = self.follow_source_ai_path(id, path).moved;
        }
        let live = self.unit_by_id(id);
        AiGotoResult {
            alive: live.is_some(),
            moved: progressed,
            at_goal: live.is_some_and(|actor| (actor.x, actor.y) == goal),
        }
    }

    pub(in crate::sim) fn follow_source_ai_path(
        &mut self,
        id: UnitId,
        path: Vec<(i32, i32)>,
    ) -> AiGotoResult {
        let Some(initial) = self.unit_by_id(id).cloned() else {
            return AiGotoResult {
                alive: false,
                moved: false,
                at_goal: false,
            };
        };
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
            unit.state = UnitState::Idle;
        }
        let mut destination = (initial.x, initial.y);
        for &(dx, dy) in &path {
            if (dx, dy) != (0, 0) {
                destination = self
                    .map_wrap
                    .eight_way_offset(destination.0, destination.1, dx, dy)
                    .expect("planned step is real");
            }
        }
        let old_goal = self.goto_orders.set(id, destination);
        let mut progressed = false;
        let length = path.len();
        for (position, (dx, dy)) in path.into_iter().enumerate() {
            if (dx, dy) == (0, 0) {
                break;
            }
            let Some(actor) = self.unit_by_id(id).cloned() else {
                break;
            };
            let Some((x, y)) = self.map_wrap.eight_way_offset(actor.x, actor.y, dx, dy) else {
                continue;
            };
            let enemy = self.units.iter().any(|other| {
                (other.x, other.y) == (x, y) && self.may_fight((actor.owner, actor.kind), other)
            }) || self.cities.iter().any(|city| {
                (city.x, city.y) == (x, y)
                    && (self.at_war(actor.owner, city.owner)
                        || self.opens_war_on(actor.owner, actor.kind, city.owner))
            });
            if actor.moves_left <= 0
                || (enemy && (position + 1 != length || !self.is_classic(actor.owner)))
            {
                break;
            }
            if actor.owner == BARBARIANS && self.tile(x, y).hut {
                break;
            }
            let cost = self.raw_move_cost_for(&actor, x, y);
            if !enemy
                && actor.moves_left <= cost
                && self.unit_move_rate(&actor) > cost
                && self.explorer_danger_at(&actor, x, y)
                && !self.explorer_danger_at(&actor, actor.x, actor.y)
            {
                break;
            }
            let result = EIGHT_WAY_DIRS
                .iter()
                .position(|&step| step == (dx, dy))
                .map_or(MoveResult::Blocked, |direction| {
                    self.try_move_unit(id, direction)
                });
            if result == MoveResult::Blocked {
                break;
            }
            progressed = true;
        }
        if let Some(actor) = self.units.iter_mut().find(|unit| unit.id == id) {
            actor.state = initial.state;
            if let Some(goal) = old_goal {
                self.goto_orders.set(id, goal);
            } else {
                self.goto_orders.cancel(id);
            }
        }
        let actor = self.unit_by_id(id);
        AiGotoResult {
            alive: actor.is_some(),
            moved: progressed,
            at_goal: actor.is_some_and(|actor| (actor.x, actor.y) == destination),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod selected_rules_tests {
    use super::*;
    use crate::sim::{HUMAN, Terrain, UnitKind};

    #[test]
    fn unknown_path_step_matches_the_unseen_ground_estimate() {
        let mut sim = Simulation::empty_grassland_world();
        let id = sim.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
        let actor = sim.unit_by_id(id).unwrap().clone();
        let target = sim.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
        sim.tile_mut(target.0, target.1).known_by.set(HUMAN, false);

        let expected = MovementRules::campaign().unknown_tile_move_cost();
        let mut map = NormalPaths::new(
            &sim,
            &actor,
            Style::Default,
            TilePolicy::Default,
            false,
            false,
        );
        assert_eq!(map.movement_cost(&sim, target.0, target.1), Some(expected));
    }

    #[test]
    fn land_unit_can_enter_its_city_without_an_adjacent_land_tile() {
        let mut sim = Simulation::empty_grassland_world();
        sim.flatten_terrain(Terrain::Sea);
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let actor = sim.unit_by_id(id).unwrap().clone();
        let target = sim.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
        sim.create_city(HUMAN, target.0, target.1);
        sim.tile_mut(target.0, target.1).road = false;

        assert!(actor.kind.can_occupy_city());

        let map = NormalPaths::new(
            &sim,
            &actor,
            Style::Default,
            TilePolicy::Default,
            true,
            false,
        );
        assert_eq!(map.entry(&sim, target.0, target.1), Entry::City);
    }

    #[test]
    fn aircraft_cannot_use_foreign_city_entry() {
        let mut sim = Simulation::empty_grassland_world();
        let id = sim.spawn_unit(HUMAN, UnitKind::Helicopter, 10, 20);
        let actor = sim.unit_by_id(id).unwrap().clone();
        let target = sim.map_wrap.eight_way_neighbor(10, 20, 2).unwrap();
        sim.create_city(1, target.0, target.1);

        // Aircraft cannot capture a city.
        assert!(!actor.kind.can_occupy_city());

        let map = NormalPaths::new(
            &sim,
            &actor,
            Style::Default,
            TilePolicy::Default,
            true,
            false,
        );
        assert_ne!(map.entry(&sim, target.0, target.1), Entry::City);
    }

    #[test]
    fn ship_safety_depends_on_destination_and_navigation_not_adjacent_land() {
        let mut sim = Simulation::empty_grassland_world();
        sim.flatten_terrain(Terrain::Ocean);
        sim.players[HUMAN].known.clear();
        let edge = sim.map_wrap.width() - 1;
        sim.tile_mut(edge, 21).terrain = Terrain::Grassland;
        assert!(!sim.ship_safe_at(HUMAN, UnitKind::Galley, 0, 20));
        assert!(sim.ship_safe_at(HUMAN, UnitKind::Transport, 0, 20));
        sim.players[HUMAN].known.push(crate::sim::Tech::NAVIGATION);
        assert!(sim.ship_safe_at(HUMAN, UnitKind::Galley, 0, 20));
    }
}
