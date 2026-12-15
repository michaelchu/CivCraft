//! Shared topology operations. Preserve neighbor order for seeded tie breaks.
use super::{EIGHT_WAY_DIRS, Generator, Terrain};

pub(super) fn step(g: &Generator, i: usize, dir: usize) -> Option<usize> {
    let (x, y) = g.wrap.position(i);
    g.wrap
        .eight_way_neighbor(x, y, dir)
        .map(|(a, b)| g.wrap.index(a, b))
}

// Select directions before clipping at polar rows. Coastline tracing needs
// clockwise order, while relief scans north to south, west first.
pub(super) fn edge_neighbors(g: &Generator, i: usize) -> impl Iterator<Item = usize> + '_ {
    [1, 3, 5, 7].into_iter().filter_map(move |d| step(g, i, d))
}

pub(super) fn relief_edges(g: &Generator, i: usize) -> impl Iterator<Item = usize> + '_ {
    [7, 1, 5, 3].into_iter().filter_map(move |d| step(g, i, d))
}

impl Generator {
    #[cfg(test)]
    pub(super) fn index(&self, x: i32, y: i32) -> usize {
        let (x, y) = self.wrap.normalize(x, y).expect("generator tile is real");
        self.wrap.index(x, y)
    }

    pub(super) fn is_polar_cap_tile(&self, tile: usize) -> bool {
        let (_, y) = self.wrap.position(tile);
        y < 2 || y >= self.wrap.height() - 2
    }

    pub(super) fn neighbors(&self, tile: usize) -> impl Iterator<Item = usize> + use<> {
        let wrap = self.wrap;
        let (x, y) = wrap.position(tile);
        (0..EIGHT_WAY_DIRS.len()).filter_map(move |direction| {
            wrap.eight_way_neighbor(x, y, direction)
                .map(|(nx, ny)| wrap.index(nx, ny))
        })
    }

    pub(super) fn within(&self, tile: usize, radius: i32) -> impl Iterator<Item = usize> + use<> {
        let wrap = self.wrap;
        let (x, y) = wrap.position(tile);
        let tiles = wrap.tiles_within_steps_shared(x, y, radius);
        (0..tiles.len()).map(move |index| {
            let (nx, ny, _) = tiles[index];
            wrap.index(nx, ny)
        })
    }

    pub(super) fn distance(&self, a: usize, b: usize) -> i32 {
        let (ax, ay) = self.wrap.position(a);
        let (bx, by) = self.wrap.position(b);
        self.wrap.step_distance(ax, ay, bx, by)
    }
}

impl Generator {
    pub(super) fn components(&self, terrain: &[Terrain], water: bool) -> Vec<Vec<usize>> {
        self.connected_regions(|i| terrain[i].is_water() == water)
    }

    pub(super) fn connected_regions(&self, include: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let mut visited = vec![false; self.wrap.tile_count()];
        let mut groups = Vec::new();
        for tile in 0..self.wrap.tile_count() {
            if visited[tile] || !include(tile) {
                continue;
            }
            let mut group = vec![tile];
            visited[tile] = true;
            let mut cursor = 0;
            while cursor < group.len() {
                for next in self.neighbors(group[cursor]) {
                    if !visited[next] && include(next) {
                        visited[next] = true;
                        group.push(next);
                    }
                }
                cursor += 1;
            }
            groups.push(group);
        }
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_edges_keep_only_shared_sides() {
        let g = Generator {
            wrap: crate::world::topology::MapWrap::X,
            civilization_count: 4,
        };
        for y in [0, 1, 2, g.wrap.height() - 2, g.wrap.height() - 1] {
            let i = g.wrap.index(0, y);
            let mut coast = edge_neighbors(&g, i).collect::<Vec<_>>();
            let mut slopes = relief_edges(&g, i).collect::<Vec<_>>();
            assert_eq!(
                coast.len(),
                if y == 0 || y == g.wrap.height() - 1 {
                    2
                } else {
                    4
                }
            );
            assert!(coast.iter().all(|&j| (g.wrap.position(j).1 - y).abs() == 1));
            coast.sort_unstable();
            slopes.sort_unstable();
            assert_eq!(coast, slopes);
        }
    }
}
