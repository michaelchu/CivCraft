//! Fresh water at a tile (`0x603850`): what stands in for an Aqueduct.

use super::topology::{MapWrap, RiverEdgeTile};

/// The largest body of water that counts as a lake (`0x603750`).
pub const LAKE_TILES: usize = 20;

/// The waters of one tile.
#[derive(Clone, Copy)]
pub struct TileWaters {
    water: bool,
    river: bool,
    river_edges: u8,
}

impl<T: RiverEdgeTile> From<&T> for TileWaters {
    fn from(tile: &T) -> Self {
        Self {
            water: tile.is_water(),
            river: tile.has_river(),
            river_edges: tile.river_edges(),
        }
    }
}

/// Whether a city at (`x`, `y`) has fresh water: a river along one of the
/// tile's edges or through one of its corners, or a lake on the tile or one of
/// its eight neighbours. A river that only ends at a corner does not count.
///
/// `tile` returns `None` for a tile the caller does not know. A body of water
/// that reaches one is not known to be a lake.
pub fn has_fresh_water(
    wrap: MapWrap,
    (x, y): (i32, i32),
    tile: impl Fn(i32, i32) -> Option<TileWaters>,
) -> bool {
    if tile(x, y).is_some_and(|tile| tile.river) {
        return true;
    }
    let edge = |toward: usize, side: usize| {
        wrap.eight_way_neighbor(x, y, toward % 8)
            .and_then(|(x, y)| tile(x, y))
            .is_some_and(|tile| tile.river_edges & (1 << (side % 8)) != 0)
    };
    // Around the corner towards `d` lie the tiles `d - 1`, `d` and `d + 1`. The
    // river passes through it along both edges of the tile `d`.
    if (0..8)
        .step_by(2)
        .any(|d| edge(d + 7, d + 1) && edge(d + 1, d + 7))
    {
        return true;
    }
    let mut seen: Vec<(i32, i32)> = Vec::new();
    std::iter::once((x, y))
        .chain(wrap.eight_way_neighbors(x, y))
        .any(|start| {
            if seen.contains(&start) || !tile(start.0, start.1).is_some_and(|tile| tile.water) {
                return false;
            }
            let first = seen.len();
            seen.push(start);
            let mut next = first;
            while next < seen.len() {
                let (x, y) = seen[next];
                next += 1;
                // Waters join across an edge, not at a corner: so the
                // continent numbers of the Conquests scenario maps show.
                for direction in [1, 3, 5, 7] {
                    let Some(at) = wrap.eight_way_neighbor(x, y, direction) else {
                        continue;
                    };
                    match tile(at.0, at.1) {
                        Some(tile) if !tile.water => {}
                        Some(_) if seen.contains(&at) => {}
                        Some(_) if seen.len() - first < LAKE_TILES => seen.push(at),
                        _ => return false,
                    }
                }
            }
            true
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{GeneratedTile, Terrain, TerrainBase};

    const WRAP: MapWrap = MapWrap::X;
    const CITY: (i32, i32) = (10, 20);

    fn land() -> Vec<GeneratedTile> {
        let tile = GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: TerrainBase::Grassland,
            altitude: 0,
            hut: false,
            river: false,
            river_edges: 0,
            resource: None,
        };
        vec![tile; WRAP.tile_count()]
    }

    fn fresh(tiles: &[GeneratedTile]) -> bool {
        has_fresh_water(WRAP, CITY, |x, y| Some((&tiles[WRAP.index(x, y)]).into()))
    }

    /// A river on the edge of (`x`, `y`) towards `direction`, as the generator
    /// stores it.
    fn river(tiles: &mut [GeneratedTile], (x, y): (i32, i32), direction: usize) {
        let (nx, ny) = WRAP.eight_way_neighbor(x, y, direction).unwrap();
        for (at, side) in [((x, y), direction), ((nx, ny), (direction + 4) % 8)] {
            let tile = &mut tiles[WRAP.index(at.0, at.1)];
            tile.river = true;
            tile.river_edges |= 1 << side;
        }
    }

    /// `count` connected water tiles in a row that starts beside the city.
    fn lake(count: usize) -> Vec<GeneratedTile> {
        let mut tiles = land();
        let mut at = CITY;
        for _ in 0..count {
            at = WRAP.eight_way_neighbor(at.0, at.1, 3).unwrap();
            tiles[WRAP.index(at.0, at.1)].terrain = Terrain::Coast;
        }
        tiles
    }

    #[test]
    fn a_river_counts_on_an_edge_or_through_a_corner() {
        assert!(!fresh(&land()));
        for direction in [1, 3, 5, 7] {
            let mut tiles = land();
            river(&mut tiles, CITY, direction);
            assert!(fresh(&tiles), "edge {direction}");
        }
        for corner in [0, 2, 4, 6] {
            let beyond = WRAP.eight_way_neighbor(CITY.0, CITY.1, corner).unwrap();
            let sides = [(corner + 3) % 8, (corner + 5) % 8];
            for side in sides {
                let mut tiles = land();
                river(&mut tiles, beyond, side);
                assert!(!fresh(&tiles), "a river ends at corner {corner}");
            }
            let mut tiles = land();
            river(&mut tiles, beyond, sides[0]);
            river(&mut tiles, beyond, sides[1]);
            assert!(fresh(&tiles), "a river passes corner {corner}");
        }
    }

    #[test]
    fn a_river_one_tile_away_does_not_count() {
        for direction in [1, 3, 5, 7] {
            let mut tiles = land();
            let next = WRAP.eight_way_neighbor(CITY.0, CITY.1, direction).unwrap();
            river(&mut tiles, next, direction);
            assert!(!fresh(&tiles), "{direction}");
        }
    }

    #[test]
    fn a_lake_has_at_most_twenty_tiles() {
        assert!(fresh(&lake(1)));
        assert!(fresh(&lake(20)));
        assert!(!fresh(&lake(21)));
    }

    /// Waters that touch only at a corner are two lakes.
    #[test]
    fn waters_do_not_join_at_a_corner() {
        let mut tiles = lake(20);
        let first = WRAP.eight_way_neighbor(CITY.0, CITY.1, 3).unwrap();
        let corner = WRAP.eight_way_neighbor(first.0, first.1, 6).unwrap();
        tiles[WRAP.index(corner.0, corner.1)].terrain = Terrain::Coast;
        assert!(fresh(&tiles));
    }

    #[test]
    fn water_that_leaves_the_known_map_is_no_lake() {
        let tiles = lake(2);
        let hidden = WRAP.eight_way_neighbor(CITY.0, CITY.1, 2).unwrap();
        assert!(!has_fresh_water(WRAP, CITY, |x, y| {
            ((x, y) != hidden).then(|| (&tiles[WRAP.index(x, y)]).into())
        }));
    }
}
