//! Genesis balance heuristics, separate from the Conquests appearance ratios.
//! Move redundant copies after starts settle. No rerolls, extra deposits or
//! changes to terrain, city sites or campaign randomness.
use super::{GeneratedTile, Generator, RATIOS, reserve};
use crate::world::Resource;

// Eight is the expansion horizon used by starts::room. A trip longer
// than 18 steps falls outside the typical early settlement region.
// A 240-tile landmass has room for several full city radii.
const SUBSTANTIAL: usize = 240;
const LOCAL: usize = 8;
const FAR: usize = 18;
const OVERSEAS: usize = usize::MAX;

struct Reach {
    distance: Vec<usize>,
    land: Vec<usize>,
}

impl Reach {
    fn new(g: &Generator, tiles: &[GeneratedTile], origin: usize) -> Self {
        let mut distance = vec![OVERSEAS; tiles.len()];
        distance[origin] = 0;
        let mut land = vec![origin];
        let mut cursor = 0;
        while cursor < land.len() {
            let i = land[cursor];
            cursor += 1;
            for j in g.neighbors(i) {
                if distance[j] == OVERSEAS && !tiles[j].terrain.is_water() {
                    distance[j] = distance[i] + 1;
                    land.push(j);
                }
            }
        }
        Self { distance, land }
    }

    fn within(&self, limit: usize) -> impl Iterator<Item = usize> {
        self.land
            .iter()
            .copied()
            .take_while(move |&i| self.distance[i] <= limit)
    }

    fn copies(&self, tiles: &[GeneratedTile], r: Resource) -> usize {
        self.within(LOCAL)
            .filter(|&j| tiles[j].resource == Some(r))
            .count()
    }

    fn nearest(&self, sites: &[usize]) -> usize {
        sites
            .iter()
            .map(|&i| self.distance[i])
            .min()
            .unwrap_or(OVERSEAS)
    }
}

pub(in crate::mapgen::genesis) fn balance(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    starts: &[(i32, i32)],
) {
    let routes: Vec<_> = starts
        .iter()
        .map(|&(x, y)| Reach::new(g, tiles, g.wrap.index(x, y)))
        .collect();
    // Protect the opening city radii, including across narrow straits.
    let mut protected = vec![false; tiles.len()];
    for &(x, y) in starts {
        for (_, _, a, b) in g.wrap.city_radius(x, y) {
            protected[g.wrap.index(a, b)] = true;
        }
    }
    let mut deposits = RATIOS.map(|(r, _)| (r, sites_for(tiles, r)));
    let mut early = deposits
        .iter_mut()
        .filter(|(r, _)| matches!(r, Resource::Horses | Resource::Iron | Resource::Saltpeter))
        .collect::<Vec<_>>();
    early.sort_by_key(|(_, sites)| sites.len());
    for route in &routes {
        // Give the most constrained early types first choice. Stop once a
        // single nearby option exists, even on a small island.
        if early.iter().all(|(_, sites)| route.nearest(sites) > LOCAL) {
            for stock in &mut early {
                if relocate(g, tiles, &routes, &protected, route, stock, LOCAL) {
                    break;
                }
            }
        }
    }
    for stock in &mut deposits {
        for route in &routes {
            let distance = route.nearest(&stock.1);
            // Keep island scarcity. Only intervene for missing types on
            // substantial landmasses, or for extreme overland journeys.
            if distance > FAR && (distance != OVERSEAS || route.land.len() >= SUBSTANTIAL) {
                relocate(g, tiles, &routes, &protected, route, stock, FAR);
            }
        }
    }
    thin_luxuries(g, tiles, &routes, &protected);
}

fn sites_for(tiles: &[GeneratedTile], resource: Resource) -> Vec<usize> {
    tiles
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (t.resource == Some(resource)).then_some(i))
        .collect()
}

fn open(g: &Generator, tiles: &[GeneratedTile], i: usize, r: Resource) -> bool {
    !tiles[i].hut
        && tiles[i].resource.is_none()
        && tiles[i].terrain.resource_options().contains(&r)
        && g.neighbors(i).all(|j| tiles[j].resource.is_none())
}

fn relocate(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    routes: &[Reach],
    protected: &[bool],
    route: &Reach,
    (r, sites): &mut (Resource, Vec<usize>),
    limit: usize,
) -> bool {
    let r = *r;
    // A donor cannot be any civilization's sole nearest copy. Ties are
    // safe because distances are recomputed after every move.
    let mut donors = vec![true; sites.len()];
    for other in routes {
        let d = other.nearest(sites);
        if d == OVERSEAS {
            continue;
        }
        let nearest = sites.iter().position(|&j| other.distance[j] == d).unwrap();
        if !sites[nearest + 1..].iter().any(|&j| other.distance[j] == d) {
            donors[nearest] = false;
        }
    }
    let Some(source) = (0..sites.len())
        .filter(|&k| donors[k] && !protected[sites[k]])
        .min_by_key(|&k| {
            sites
                .iter()
                .filter(|&&i| i != sites[k])
                .map(|&i| g.distance(i, sites[k]))
                .min()
        })
    else {
        return false;
    };
    let legal = |i: usize| {
        !protected[i] && !tiles[i].hut && tiles[i].terrain.resource_options().contains(&r)
    };
    let mut choices = route
        .within(limit)
        .filter(|&i| legal(i))
        .collect::<Vec<_>>();
    // Prefer unused space in the expansion belt, leaving some variation
    // in distance according to the deposit being moved.
    let preferred = 4 + g.distance(sites[source], route.land[0]) as usize % 5;
    choices.sort_by_cached_key(|&i| (!open(g, tiles, i, r), route.distance[i].abs_diff(preferred)));
    // Respect opening city radii on both ends of a bonus relocation.
    let Some(dest) = choices.into_iter().find(|&i| {
        reserve(g, tiles, i, r, |j| {
            !protected[j] && route.distance[j] != OVERSEAS
        })
    }) else {
        return false;
    };
    tiles[sites[source]].resource = None;
    sites[source] = dest;
    true
}

fn thin_luxuries(g: &Generator, tiles: &mut [GeneratedTile], routes: &[Reach], protected: &[bool]) {
    // Retain regional trade goods. Move only surplus copies to the outer
    // part of the same region without creating another crowded start.
    const MAX: usize = 6;
    for route in routes {
        for i in route.within(LOCAL) {
            let Some(r) = tiles[i].resource.filter(|r| r.is_luxury()) else {
                continue;
            };
            if protected[i]
                || route.copies(tiles, r) <= MAX
                || routes
                    .iter()
                    .any(|other| other.distance[i] <= LOCAL && other.copies(tiles, r) < 3)
            {
                continue;
            }
            let dest = route
                .within(2 * LOCAL)
                .filter(|&j| {
                    route.distance[j] > LOCAL
                        && !protected[j]
                        && open(g, tiles, j, r)
                        && routes.iter().all(|other| other.distance[j] > LOCAL)
                })
                .min_by_key(|&j| g.distance(j, i));
            if let Some(j) = dest {
                tiles[j].resource = tiles[i].resource.take();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        MapSize,
        world::{Resource::*, Terrain, TerrainBase},
    };

    fn plain() -> (Generator, Vec<GeneratedTile>) {
        let g = Generator {
            wrap: MapSize::Tiny.topology().unwrap(),
            civilization_count: 2,
        };
        let tiles = (0..g.wrap.tile_count())
            .map(|_| GeneratedTile {
                terrain: Terrain::Grassland,
                base_terrain: TerrainBase::Grassland,
                altitude: 100,
                river: false,
                river_edges: 0,
                hut: false,
                resource: None,
            })
            .collect();
        (g, tiles)
    }

    #[test]
    fn island_gets_a_spare_without_taking_the_nearest_or_crossing_water_on_foot() {
        let (g, mut tiles) = plain();
        for y in [28, 29] {
            for x in 0..g.wrap.width() {
                tiles[g.index(x, y)].terrain = Terrain::Ocean;
            }
        }
        let near = g.index(4, 40);
        let spare = g.index(8, 40);
        tiles[near].resource = Some(Horses);
        tiles[spare].resource = Some(Horses);
        let starts = [(0, 20), (0, 40)];
        let north = Reach::new(&g, &tiles, g.index(0, 20));
        assert_eq!(north.distance[g.index(g.wrap.width() - 1, 20)], 1);
        assert_eq!(north.distance[near], OVERSEAS);
        balance(&g, &mut tiles, &starts);
        let sites = sites_for(&tiles, Horses);
        assert_eq!(sites.len(), 2);
        assert!(sites.contains(&near));
        assert!((3..=LOCAL).contains(&north.nearest(&sites)));
        assert!(sites_for(&tiles, Iron).is_empty());
    }

    #[test]
    fn dense_wine_keeps_trade_surplus_and_capital_yields() {
        let (g, mut tiles) = plain();
        for x in [0, 2, 4, 6, 8, 22, 24, 26, 28] {
            tiles[g.index(x, 20)].resource = Some(Wine);
        }
        let route = Reach::new(&g, &tiles, g.index(0, 20));
        assert_eq!(route.copies(&tiles, Wine), 9);
        balance(&g, &mut tiles, &[(0, 20)]);
        assert_eq!(route.copies(&tiles, Wine), 6);
        assert_eq!(sites_for(&tiles, Wine).len(), 9);
        assert_eq!(tiles[g.index(0, 20)].resource, Some(Wine));
    }
}

#[cfg(test)]
#[test]
fn resource_access_across_presets() {
    use crate::{Landform, MapSize, WorldSettings, generate_with_settings};
    use Resource::*;
    let mut total = 0;
    let mut nearby = 0;
    let mut iron = 0;
    let mut iron_target = 0;
    for size in [
        MapSize::Tiny,
        MapSize::Small,
        MapSize::Standard,
        MapSize::Large,
        MapSize::Huge,
    ] {
        for landform in [
            Landform::Continents,
            Landform::Pangaea,
            Landform::Archipelago,
        ] {
            let settings = WorldSettings {
                landform,
                ..Default::default()
            };
            let map = generate_with_settings(1549704063, size, settings);
            let g = Generator {
                wrap: map.map_wrap,
                civilization_count: map.civilization_count,
            };
            for (resource, ratio) in RATIOS {
                let count = sites_for(&map.tiles, resource).len();
                let target = super::appearance_target(
                    g.civilization_count,
                    ratio,
                    super::terrain_weight(resource),
                );
                assert!(
                    (1..=target).contains(&count),
                    "{size:?} {landform:?} {resource:?}"
                );
                if resource == Iron {
                    iron += count;
                    iron_target += target;
                }
            }
            for &(x, y) in &map.starts {
                let route = Reach::new(&g, &map.tiles, g.index(x, y));
                total += 1;
                if route
                    .within(LOCAL)
                    .any(|i| matches!(map.tiles[i].resource, Some(Horses | Iron | Saltpeter)))
                {
                    nearby += 1;
                }
            }
        }
    }
    // Aggregate floors for this fixed sample. Individual islands may
    // lack suitable terrain and still be valid.
    assert!(nearby * 100 >= total * 97, "{nearby} nearby of {total}");
    assert!(
        iron * 100 >= iron_target * 85,
        "{iron} iron placed out of {iron_target} targeted for {total} starts"
    );
}
