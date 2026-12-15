//! Refine the post-erosion shoreline before routing rivers.
use super::{Generator, Terrain, WorldSettings, erosion::Surface, geology};

fn edge_neighbors(g: &Generator, i: usize) -> impl Iterator<Item = usize> + '_ {
    g.neighbors(i).skip(1).step_by(2)
}

/// Move a bank only where both sides are connected around it. Reject
/// narrow isthmuses, straits and contacts through a single corner.
fn bank(g: &Generator, land: &[bool], i: usize) -> bool {
    if g.is_polar_cap_tile(i) {
        return false;
    }
    let mut ring = g.neighbors(i).map(|j| land[j]);
    let first = ring.next().unwrap();
    let mut last = first;
    let mut transitions = 0;
    for next in ring.chain([first]) {
        transitions += usize::from(next != last);
        last = next;
    }
    let edges = edge_neighbors(g, i).filter(|&j| land[j]).count();
    transitions == 2 && (1..4).contains(&edges)
}

/// A straight bank has parallel land and water runs. Prefer cutting a
/// small inlet in the middle, away from either end.
fn straight(g: &Generator, land: &[bool], i: usize) -> bool {
    straight_flanks(g, land, i).is_some()
}

// Return the two shallow-side endpoints of a five-edge window.
fn straight_flanks(g: &Generator, land: &[bool], i: usize) -> Option<[usize; 2]> {
    let step = |j, dir| {
        let (x, y) = g.wrap.position(j);
        g.wrap
            .eight_way_neighbor(x, y, dir)
            .map(|(a, b)| g.wrap.index(a, b))
    };
    [1, 3, 5, 7].into_iter().find_map(|dir| {
        let w = step(i, dir)?;
        if land[w] {
            return None;
        }
        let flank = |along| {
            let (mut a, mut b) = (i, w);
            for _ in 0..2 {
                a = step(a, along)?;
                b = step(b, along)?;
                if !land[a] || land[b] {
                    return None;
                }
            }
            Some(b)
        };
        Some([flank((dir + 2) % 8)?, flank((dir + 6) % 8)?])
    })
}

// Filling the shelf for ponds and inlets can straighten a different bank.
// Move sediment locally from a low bank to its shallower flank. These
// two sites are outside each other's neighbor ring on the same coastline.
fn bend_banks(g: &Generator, land: &mut [bool], z: &[f32]) {
    let mut candidates: Vec<_> = (0..land.len())
        .filter(|&i| land[i] && bank(g, land, i) && straight(g, land, i))
        .collect();
    candidates.sort_by(|&a, &b| z[a].total_cmp(&z[b]));
    for i in candidates {
        let Some(flanks) = straight_flanks(g, land, i) else {
            continue;
        };
        if !bank(g, land, i) {
            continue;
        }
        if let Some(j) = flanks
            .into_iter()
            .filter(|&j| bank(g, land, j))
            .max_by(|&a, &b| z[a].total_cmp(&z[b]))
        {
            land.swap(i, j);
        }
    }
}

pub(super) fn refine(g: &Generator, settings: WorldSettings, land: &[bool], surface: &mut Surface) {
    let z = &mut surface.elevation;
    let mut proposed = land.to_vec();
    let mut bowls = Vec::new();
    let mut shelf = Vec::new();
    let mut inlets = Vec::new();
    let mut ponds = Vec::new();
    for i in 0..land.len() {
        if g.is_polar_cap_tile(i) {
            continue;
        }
        if land[i] {
            if surface.depth[i] > 0.055 && g.neighbors(i).all(|j| land[j]) {
                bowls.push(i);
            } else if bank(g, land, i) && straight(g, land, i) {
                inlets.push(i);
            }
        } else if g.neighbors(i).all(|j| land[j]) {
            ponds.push(i);
        } else if bank(g, land, i) {
            shelf.push(i);
        }
    }
    bowls.sort_by(|&a, &b| surface.depth[b].total_cmp(&surface.depth[a]));
    inlets.sort_by(|&a, &b| z[a].total_cmp(&z[b]));
    shelf.sort_by(|&a, &b| z[b].total_cmp(&z[a]));
    ponds.sort_by(|&a, &b| z[b].total_cmp(&z[a]));
    // Use edge-connected pairs in enclosed depressions. Favor another
    // low bank below the spill level instead of flooding a neighboring ridge.
    let mut budget = land.len() / 500;
    let mut coast = shelf.into_iter();
    for i in bowls {
        if budget < 2 {
            break;
        }
        if !proposed[i] {
            continue;
        }
        let Some(j) = edge_neighbors(g, i)
            .filter(|&j| {
                proposed[j] && z[j] < z[i] + surface.depth[i] && g.neighbors(j).all(|k| land[k])
            })
            .min_by(|&a, &b| z[a].total_cmp(&z[b]))
        else {
            continue;
        };
        let Some(a) = coast.find(|&k| bank(g, &proposed, k)) else {
            break;
        };
        proposed[a] = true;
        let Some(b) = coast.find(|&k| bank(g, &proposed, k)) else {
            proposed[a] = false;
            break;
        };
        proposed[b] = true;
        proposed[i] = false;
        proposed[j] = false;
        budget -= 2;
    }
    let mut fill = ponds.into_iter().chain(coast);
    for i in inlets {
        if !bank(g, &proposed, i) || !straight(g, &proposed, i) {
            continue;
        }
        proposed[i] = false;
        let Some(j) = fill.find(|&k| g.neighbors(k).all(|n| proposed[n]) || bank(g, &proposed, k))
        else {
            proposed[i] = true;
            break;
        };
        proposed[j] = true;
    }
    bend_banks(g, &mut proposed, z);
    if geology::shape_error(g, settings, &proposed) != 0 {
        // A distant shelf fill can violate the landform quota. Retry only
        // the local swaps, which keep sediment on the same landmass.
        proposed.copy_from_slice(land);
        bend_banks(g, &mut proposed, z);
        if geology::shape_error(g, settings, &proposed) != 0 {
            return;
        }
    }
    for i in 0..land.len() {
        if proposed[i] != land[i] {
            z[i] = if proposed[i] { 0.015 } else { -0.015 };
        }
    }
}

// Extend the Sea buffer before promoting a tile to Coast. Reject the
// whole bend if the buffer would seal a deep channel or join two seas.
fn sea_buffer(g: &Generator, terrain: &mut [Terrain], ocean: &mut [bool], i: usize) -> bool {
    let mut changed = Vec::new();
    for j in g.neighbors(i) {
        if ocean[j] {
            if !bank(g, ocean, j) {
                for k in changed {
                    ocean[k] = true;
                }
                return false;
            }
            ocean[j] = false;
            changed.push(j);
        }
    }
    for j in changed {
        terrain[j] = Terrain::Sea;
    }
    true
}

// The minimum Coast and Sea rings trace the same straight banks. Let
// shallow parts of each shelf extend seaward independently.
pub(super) fn vary_shelves(g: &Generator, terrain: &mut [Terrain], elevation: &[f32]) {
    use Terrain::{Coast, Ocean, Sea};
    let mut ocean: Vec<_> = terrain.iter().map(|&t| t == Ocean).collect();
    for (inner, outer) in [(Coast, Sea), (Sea, Ocean)] {
        let mut deep: Vec<_> = terrain.iter().map(|&t| t == Ocean || t == outer).collect();
        let mut bends: Vec<_> = (0..terrain.len())
            .filter(|&i| terrain[i] == outer && bank(g, &deep, i) && straight(g, &deep, i))
            .collect();
        bends.sort_by(|&a, &b| elevation[b].total_cmp(&elevation[a]));
        for i in bends {
            if terrain[i] != outer || !straight(g, &deep, i) {
                continue;
            }
            // Follow a gentle slope along the bank, leaving steep drops narrow.
            let shoulders = edge_neighbors(g, i)
                .filter(|&j| {
                    terrain[j] == outer
                        && elevation[j] >= elevation[i] - 0.04
                        && edge_neighbors(g, j).any(|k| terrain[k] == inner)
                })
                .collect::<Vec<_>>();
            for j in std::iter::once(i).chain(shoulders) {
                if !bank(g, &deep, j)
                    || inner == Coast
                        && (g.neighbors(j).any(|k| g.is_polar_cap_tile(k))
                            || !sea_buffer(g, terrain, &mut ocean, j))
                {
                    if j == i {
                        break;
                    }
                    continue;
                }
                deep[j] = false;
                terrain[j] = inner;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Landform, MapSize};

    fn grid() -> Generator {
        Generator {
            wrap: MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        }
    }

    #[test]
    fn shelf_bends_across_wrap_keep_a_sea_buffer_and_leave_land_intact() {
        use Terrain::{Coast, Grassland, Ocean, Sea};
        let g = grid();
        let n = g.wrap.tile_count();
        let mut terrain = vec![Ocean; n];
        // Parallel bands crossing column zero, with the shallowest
        // part of the sea floor at the center of the run.
        let tile = |along: i32, offshore: i32| {
            let x = (along + offshore).div_euclid(2).rem_euclid(g.wrap.width());
            g.index(x, 30 - along + offshore)
        };
        for along in -6..=6 {
            terrain[tile(along, -3)] = Grassland;
            for offset in [-2, -1] {
                terrain[tile(along, offset)] = Coast;
            }
            for offset in [0, 1] {
                terrain[tile(along, offset)] = Sea;
            }
        }
        let mut z = vec![-0.5; n];
        z[tile(0, 0)] = -0.05;
        z[tile(-1, 0)] = -0.07;
        let before = terrain.clone();
        vary_shelves(&g, &mut terrain, &z);
        assert_eq!(terrain[tile(0, 0)], Coast);
        assert_eq!(terrain[tile(-1, 0)], Coast);
        assert_eq!(terrain[tile(0, 2)], Sea);
        for (i, &t) in terrain.iter().enumerate() {
            assert_eq!(t.is_water(), before[i].is_water());
            if g.is_polar_cap_tile(i) {
                assert_eq!(t, Ocean);
            }
            if t == Coast && before[i] == Sea {
                assert!(g.neighbors(i).all(|j| terrain[j] != Ocean));
            }
        }
    }

    #[test]
    fn a_rejected_buffer_leaves_the_deep_channel_intact() {
        let g = grid();
        let mut terrain = vec![Terrain::Sea; g.wrap.tile_count()];
        let center = g.index(0, 30);
        let mut ocean = vec![false; terrain.len()];
        for i in [g.index(0, 28), g.index(0, 26), g.index(0, 32)] {
            terrain[i] = Terrain::Ocean;
            ocean[i] = true;
        }
        let old = (terrain.clone(), ocean.clone());
        assert!(!sea_buffer(&g, &mut terrain, &mut ocean, center));
        assert_eq!((terrain, ocean), old);
    }

    #[test]
    fn a_single_tile_bridge_or_strait_is_not_a_movable_bank() {
        let g = grid();
        let i = g.index(0, 20);
        let mut land = vec![false; g.wrap.tile_count()];
        // Opposite neighbors across the horizontal wrap.
        for d in [7, 3] {
            let (x, y) = g.wrap.eight_way_neighbor(0, 20, d).unwrap();
            land[g.index(x, y)] = true;
        }
        assert!(!bank(&g, &land, i));
        land[i] = true;
        assert!(!bank(&g, &land, i));
        assert!(!bank(&g, &land, g.index(0, 1)));
    }

    #[test]
    fn bend_moves_a_low_bank_to_the_shallow_flank_across_wrap() {
        let g = grid();
        let n = g.wrap.tile_count();
        let mut land = vec![false; n];
        // A five-edge bank running NE through column zero.
        let tile = |along: i32, inland: i32| {
            let x = (along - inland).div_euclid(2).rem_euclid(g.wrap.width());
            g.index(x, 30 - along - inland)
        };
        for along in -2_i32..=2 {
            for inland in 0..=2 - along.abs() {
                land[tile(along, inland)] = true;
            }
        }
        let center = tile(0, 0);
        let shallow = tile(-2, -1);
        let mut z = vec![-0.5; n];
        z[shallow] = -0.01;
        assert!(straight(&g, &land, center));
        let mut expected = land.clone();
        expected.swap(center, shallow);
        bend_banks(&g, &mut land, &z);
        assert_eq!(land, expected);
    }

    #[test]
    fn lakes_follow_the_low_adjacent_bank_and_preserve_water_budget() {
        let g = grid();
        let n = g.wrap.tile_count();
        let land: Vec<_> = (0..n)
            .map(|i| (10..50).contains(&g.wrap.position(i).1))
            .collect();
        let mut surface = Surface {
            depth: vec![0.; n],
            elevation: land.iter().map(|&l| if l { 0.5 } else { -0.1 }).collect(),
        };
        let i = g.index(0, 28);
        let j = edge_neighbors(&g, i).next().unwrap();
        surface.depth[i] = 0.1;
        surface.elevation[i] = 0.04;
        surface.elevation[j] = 0.06;
        refine(
            &g,
            WorldSettings {
                landform: Landform::Pangaea,
                ..Default::default()
            },
            &land,
            &mut surface,
        );
        assert!(surface.elevation[i] < 0. && surface.elevation[j] < 0.);
        assert_eq!(
            surface.elevation.iter().filter(|&&z| z > 0.).count(),
            land.iter().filter(|&&l| l).count()
        );
    }
}
