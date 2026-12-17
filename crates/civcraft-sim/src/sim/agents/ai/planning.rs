//! Derived data with an AI player-planning lifetime, separate from saved AI memory.

use crate::sim::{City, Simulation, Tile, UnitKind, advisors::GuardDangerCache};
use crate::world::topology::MapWrap;
use std::{
    borrow::Cow,
    cell::{OnceCell, RefCell},
    sync::Arc,
};

/// Water mask and the continent labels computed from it.
type ContinentMemo = Option<(Vec<bool>, Arc<[usize]>)>;
/// Water mask and the straits found on it.
type StraitMemo = Option<(Vec<bool>, Arc<[bool]>)>;

#[derive(Clone, Default)]
pub(in crate::sim) struct PlanningCaches {
    spatial: Option<SpatialCaches>,
    guard_danger: GuardDangerCache,
    /// Continent labels used outside a planning pass (budgets, trade routes).
    /// Survives `finish`; reused only while the land/water mask is identical.
    continent_memo: RefCell<ContinentMemo>,
    /// Pure water-region labels (`terrain.is_water()` only, ignoring cities).
    /// Survives `finish`; reused only while the land/water mask is identical.
    ocean_memo: RefCell<ContinentMemo>,
    /// Which water tiles are straits, for as long as the mask is identical.
    strait_memo: RefCell<StraitMemo>,
}

#[derive(Clone, Default)]
struct SpatialCaches {
    airfields: OnceCell<Vec<(i32, i32)>>,
    continents: OnceCell<Arc<[usize]>>,
    oceans: OnceCell<Arc<[usize]>>,
    sea_regions: RefCell<Option<(usize, Arc<[usize]>)>>,
}

impl PlanningCaches {
    fn begin(&mut self) {
        self.spatial = Some(SpatialCaches::default());
        self.guard_danger.clear();
    }

    /// Freeze enemy danger only for unit movement; garrison defense stays live.
    pub(super) fn begin_units(&mut self) {
        self.guard_danger.begin();
    }

    fn finish(&mut self) {
        let continent_memo = std::mem::take(&mut self.continent_memo);
        let ocean_memo = std::mem::take(&mut self.ocean_memo);
        let strait_memo = std::mem::take(&mut self.strait_memo);
        *self = Self::default();
        self.continent_memo = continent_memo;
        self.ocean_memo = ocean_memo;
        self.strait_memo = strait_memo;
    }

    pub(in crate::sim) fn airfields(
        &self,
        tiles: &[Tile],
        map_wrap: MapWrap,
    ) -> Cow<'_, [(i32, i32)]> {
        let build = || {
            tiles
                .iter()
                .enumerate()
                // Every tile whose base carries the ruleset `Refuel` flag for
                // some class; callers filter by the unit through `refuel_site`.
                .filter(|(_, tile)| {
                    tile.base.is_some_and(
                        crate::sim::movement_rules::MovementRules::campaign_base_is_refuel_extra,
                    )
                })
                .map(|(i, _)| map_wrap.position(i))
                .collect()
        };
        match &self.spatial {
            Some(spatial) => Cow::Borrowed(spatial.airfields.get_or_init(build)),
            None => Cow::Owned(build()),
        }
    }

    pub(in crate::sim) fn continents(&self, tiles: &[Tile], map_wrap: MapWrap) -> Arc<[usize]> {
        let build = || build_continent_labels(tiles, map_wrap);
        match &self.spatial {
            Some(spatial) => spatial.continents.get_or_init(build).clone(),
            None => {
                // Labels depend only on the land/water mask, so an equal mask
                // yields identical labels. Comparing the mask is far cheaper
                // than the flood fill it replaces.
                if let Some((mask, labels)) = self.continent_memo.borrow().as_ref()
                    && mask.len() == tiles.len()
                    && mask
                        .iter()
                        .zip(tiles)
                        .all(|(&water, tile)| water == tile.terrain.is_water())
                {
                    return labels.clone();
                }
                let labels = build();
                let mask = tiles.iter().map(|tile| tile.terrain.is_water()).collect();
                *self.continent_memo.borrow_mut() = Some((mask, labels.clone()));
                labels
            }
        }
    }

    pub(in crate::sim) fn oceans(&self, tiles: &[Tile], map_wrap: MapWrap) -> Arc<[usize]> {
        let build = || build_ocean_labels(tiles, map_wrap);
        match &self.spatial {
            Some(spatial) => spatial.oceans.get_or_init(build).clone(),
            None => {
                if let Some((mask, labels)) = self.ocean_memo.borrow().as_ref()
                    && mask.len() == tiles.len()
                    && mask
                        .iter()
                        .zip(tiles)
                        .all(|(&water, tile)| water == tile.terrain.is_water())
                {
                    return labels.clone();
                }
                let labels = build();
                let mask = tiles.iter().map(|tile| tile.terrain.is_water()).collect();
                *self.ocean_memo.borrow_mut() = Some((mask, labels.clone()));
                labels
            }
        }
    }

    /// The water tiles a warship holds to close a passage.
    pub(in crate::sim) fn straits(&self, tiles: &[Tile], map_wrap: MapWrap) -> Arc<[bool]> {
        let mask: Vec<bool> = tiles.iter().map(|tile| tile.terrain.is_water()).collect();
        if let Some((known, straits)) = self.strait_memo.borrow().as_ref()
            && *known == mask
        {
            return straits.clone();
        }
        let straits = build_straits(&mask, map_wrap);
        *self.strait_memo.borrow_mut() = Some((mask, straits.clone()));
        straits
    }

    pub(in crate::sim) fn sea_regions(
        &self,
        tiles: &[Tile],
        cities: &[City],
        map_wrap: MapWrap,
    ) -> Arc<[usize]> {
        let build = || build_sea_region_labels(tiles, cities, map_wrap);
        match &self.spatial {
            Some(spatial) => {
                if let Some((cached_cities, labels)) = spatial.sea_regions.borrow().as_ref()
                    && *cached_cities == cities.len()
                {
                    return labels.clone();
                }
                let labels = build();
                *spatial.sea_regions.borrow_mut() = Some((cities.len(), labels.clone()));
                labels
            }
            None => build(),
        }
    }

    pub(in crate::sim) fn guard_danger(&self) -> &GuardDangerCache {
        &self.guard_danger
    }
}

fn build_continent_labels(tiles: &[Tile], map_wrap: MapWrap) -> Arc<[usize]> {
    let mut labels = vec![0; tiles.len()];
    let mut continent = 0;
    for index in 0..tiles.len() {
        if labels[index] != 0 || tiles[index].terrain.is_water() {
            continue;
        }
        continent += 1;
        labels[index] = continent;
        let mut pending = vec![map_wrap.position(index)];
        while let Some((x, y)) = pending.pop() {
            for (nx, ny) in map_wrap.eight_way_neighbors(x, y) {
                let index = map_wrap.index(nx, ny);
                if labels[index] == 0 && !tiles[index].terrain.is_water() {
                    labels[index] = continent;
                    pending.push((nx, ny));
                }
            }
        }
    }
    labels.into()
}

fn build_ocean_labels(tiles: &[Tile], map_wrap: MapWrap) -> Arc<[usize]> {
    let mut labels = vec![0; tiles.len()];
    let mut ocean = 0;
    for index in 0..tiles.len() {
        if labels[index] != 0 || !tiles[index].terrain.is_water() {
            continue;
        }
        ocean += 1;
        labels[index] = ocean;
        let mut pending = vec![map_wrap.position(index)];
        while let Some((x, y)) = pending.pop() {
            for (nx, ny) in map_wrap.eight_way_neighbors(x, y) {
                let next = map_wrap.index(nx, ny);
                if labels[next] == 0 && tiles[next].terrain.is_water() {
                    labels[next] = ocean;
                    pending.push((nx, ny));
                }
            }
        }
    }
    labels.into()
}

/// A strait is a water tile closed on two sides or more that are apart, with
/// more than this many tiles of its sea on either hand (`0x5e2420`).
const STRAIT_WATERS: usize = 25;

/// Water spreads over the edges of tiles only.
fn build_straits(water: &[bool], map_wrap: MapWrap) -> Arc<[bool]> {
    const EDGES: [usize; 4] = [1, 3, 5, 7];
    /// Between each edge and the next. At the seam of the map these are not
    /// wrapped, as in the original.
    const CORNERS: [(i32, i32); 4] = [(2, 0), (0, 2), (-2, 0), (0, -2)];
    let edges = |index: usize| {
        let (x, y) = map_wrap.position(index);
        EDGES.map(|direction| {
            map_wrap
                .eight_way_neighbor(x, y, direction)
                .map(|(x, y)| map_wrap.index(x, y))
        })
    };
    let flood = |from: usize, open: &mut dyn FnMut(usize) -> bool| {
        let mut count = 0;
        let mut pending = Vec::new();
        if open(from) {
            pending.push(from);
        }
        while let Some(index) = pending.pop() {
            count += 1;
            pending.extend(
                edges(index)
                    .into_iter()
                    .flatten()
                    .filter(|&next| open(next)),
            );
        }
        count
    };
    let mut seas = vec![0; water.len()];
    let mut sizes = vec![0];
    for index in 0..water.len() {
        if water[index] && seas[index] == 0 {
            let sea = sizes.len();
            sizes.push(flood(index, &mut |next| {
                let open = water[next] && seas[next] == 0;
                if open {
                    seas[next] = sea;
                }
                open
            }));
        }
    }
    let mut straits = vec![false; water.len()];
    let mut seen = vec![0; water.len()];
    for index in (0..water.len()).filter(|&index| water[index]) {
        let sea = seas[index];
        let (x, y) = map_wrap.position(index);
        let closed = edges(index).map(|next| next.is_none_or(|next| seas[next] != sea));
        let sides = closed.iter().filter(|&&closed| closed).count();
        let joined = (0..4)
            .filter(|&side| closed[side] && closed[(side + 1) % 4])
            .filter(|&side| {
                let (column, row) = (2 * x + y % 2 + CORNERS[side].0, y + CORNERS[side].1);
                !(0..2 * map_wrap.width()).contains(&column)
                    || !(0..map_wrap.height()).contains(&row)
                    || seas[map_wrap.index(column / 2, row)] != sea
            })
            .count();
        if sides < joined + 2 {
            continue;
        }
        seen[index] = index + 1;
        straits[index] = map_wrap.eight_way_neighbors(x, y).any(|(x, y)| {
            let count = flood(map_wrap.index(x, y), &mut |next| {
                let open = seas[next] == sea && seen[next] != index + 1;
                if open {
                    seen[next] = index + 1;
                }
                open
            });
            count > STRAIT_WATERS && count + STRAIT_WATERS < sizes[sea]
        });
    }
    straits.into()
}

fn build_sea_region_labels(tiles: &[Tile], cities: &[City], map_wrap: MapWrap) -> Arc<[usize]> {
    let mut passable = vec![false; tiles.len()];
    for (index, tile) in tiles.iter().enumerate() {
        passable[index] = tile.terrain.is_water();
    }
    for city in cities {
        passable[map_wrap.index(city.x, city.y)] = true;
    }
    let mut labels = vec![0; tiles.len()];
    let mut region = 0;
    for index in 0..tiles.len() {
        if labels[index] != 0 || !passable[index] {
            continue;
        }
        region += 1;
        labels[index] = region;
        let mut pending = vec![map_wrap.position(index)];
        while let Some((x, y)) = pending.pop() {
            for (nx, ny) in map_wrap.eight_way_neighbors(x, y) {
                let next = map_wrap.index(nx, ny);
                if labels[next] == 0 && passable[next] {
                    labels[next] = region;
                    pending.push((nx, ny));
                }
            }
        }
    }
    labels.into()
}

/// O(1) landmass and sea-region reachability oracle.
///
/// Never returns `false` for a tile that `NormalPaths` can directly reach:
/// land components merge any continents bridged by a cluster of allied
/// transports on water, and sea components treat every city as a canal tile.
pub(in crate::sim) struct MovementConnectivity {
    continents: Arc<[usize]>,
    sea_regions: Arc<[usize]>,
    land_parent: Vec<usize>,
}

impl MovementConnectivity {
    fn land_root(&self, mut label: usize) -> usize {
        while label < self.land_parent.len() && self.land_parent[label] != label {
            label = self.land_parent[label];
        }
        label
    }

    pub(in crate::sim) fn can_directly_reach_tile(
        &self,
        sim: &Simulation,
        kind: UnitKind,
        start: (i32, i32),
        target: (i32, i32),
        allow_adjacent_attack: bool,
    ) -> bool {
        if kind.is_aircraft() || kind.fuel_capacity() > 0 {
            return true;
        }
        let si = sim.map_wrap.index(start.0, start.1);
        let ti = sim.map_wrap.index(target.0, target.1);
        if kind.is_naval() {
            let sc = self.sea_regions[si];
            if sc == 0 {
                return true;
            }
            if self.sea_regions[ti] == sc {
                return true;
            }
            if allow_adjacent_attack {
                return sim
                    .map_wrap
                    .eight_way_neighbors(target.0, target.1)
                    .any(|(nx, ny)| self.sea_regions[sim.map_wrap.index(nx, ny)] == sc);
            }
            return false;
        }
        let sc = self.continents[si];
        let tc = self.continents[ti];
        if sc == 0 || tc == 0 {
            return true;
        }
        self.land_root(sc) == self.land_root(tc)
    }
}

impl Simulation {
    pub(in crate::sim) fn ocean_labels(&self) -> Arc<[usize]> {
        self.ai.planning.oceans(&self.tiles, self.map_wrap)
    }

    pub(in crate::sim) fn sea_region_labels(&self) -> Arc<[usize]> {
        self.ai
            .planning
            .sea_regions(&self.tiles, &self.cities, self.map_wrap)
    }

    pub(in crate::sim) fn movement_connectivity(&self, owner: usize) -> MovementConnectivity {
        let continents = self.advisor_continent_labels();
        let sea_regions = self.advisor_sea_regions();
        let max_continent = continents.iter().copied().max().unwrap_or(0);
        let mut land_parent: Vec<usize> = (0..=max_continent).collect();

        // Any connected cluster of allied water-tile transports can act as a
        // land bridge in NormalPaths (via TRANSPORT scope), so merge any
        // continents adjacent to the same transport cluster.
        let water_transports: Vec<usize> = self
            .units
            .iter()
            .filter(|unit| {
                unit.transport.is_none()
                    && unit.kind.transport_capacity() > 0
                    && owner == unit.owner
                    && self.tile(unit.x, unit.y).terrain.is_water()
            })
            .map(|unit| self.map_wrap.index(unit.x, unit.y))
            .collect();
        if !water_transports.is_empty() {
            let mut visited = vec![false; water_transports.len()];
            let find_root = |parent: &mut [usize], mut x: usize| {
                while parent[x] != x {
                    parent[x] = parent[parent[x]];
                    x = parent[x];
                }
                x
            };
            for start_i in 0..water_transports.len() {
                if visited[start_i] {
                    continue;
                }
                visited[start_i] = true;
                let mut stack = vec![water_transports[start_i]];
                let mut cluster_root: Option<usize> = None;
                while let Some(tile_idx) = stack.pop() {
                    let (tx, ty) = self.map_wrap.position(tile_idx);
                    for (nx, ny) in self.map_wrap.eight_way_neighbors(tx, ty) {
                        let ni = self.map_wrap.index(nx, ny);
                        let c = continents[ni];
                        if c != 0 {
                            let rc = find_root(&mut land_parent, c);
                            if let Some(root) = cluster_root {
                                let rr = find_root(&mut land_parent, root);
                                if rc != rr {
                                    land_parent[rc] = rr;
                                }
                            } else {
                                cluster_root = Some(rc);
                            }
                        } else if let Some(pos) = water_transports.iter().position(|&idx| idx == ni)
                            && !visited[pos]
                        {
                            visited[pos] = true;
                            stack.push(ni);
                        }
                    }
                }
            }
            for c in 0..land_parent.len() {
                let root = find_root(&mut land_parent, c);
                land_parent[c] = root;
            }
        }

        MovementConnectivity {
            continents,
            sea_regions,
            land_parent,
        }
    }

    // Keep list membership and derived spatial data on the same planning boundary.
    pub(super) fn begin_ai_planning(&mut self) {
        self.begin_list_order_planning();
        self.ai.planning.begin();
    }

    pub(super) fn end_ai_planning(&mut self) {
        self.ai.planning.finish();
        self.end_list_order_planning();
    }
}

#[cfg(test)]
mod tests;
