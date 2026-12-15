use super::*;
use crate::MapSize;

#[test]
fn long_boundary_is_broken_across_wrap_but_rivers_and_relief_survive() {
    let g = Generator {
        wrap: MapSize::Tiny.topology().unwrap(),
        civilization_count: 4,
    };
    let n = g.wrap.tile_count();
    let weather = Weather {
        temperature: vec![600; n],
        rain: vec![0.8; n],
        polar: vec![false; n],
    };
    let mut tiles = vec![
        GeneratedTile {
            terrain: Plains,
            base_terrain: TerrainBase::Plains,
            altitude: 200,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None
        };
        n
    ];
    let at = |x: i32, y| g.wrap.index(x.rem_euclid(g.wrap.width()), y);
    for x in -5..5 {
        for y in 20..24 {
            tiles[at(x, y)].terrain = Forest;
        }
    }
    tiles[at(0, 20)].river = true;
    tiles[at(0, 19)].terrain = Mountains;
    tiles[at(-1, 19)].terrain = FloodPlains;
    tiles[at(-1, 19)].base_terrain = TerrainBase::Desert;
    tiles[at(-1, 19)].river = true;
    refine(&g, &mut tiles, &weather, 81);
    assert_eq!(tiles[at(0, 20)].terrain, Forest);
    assert_eq!(tiles[at(0, 19)].terrain, Mountains);
    assert_eq!(tiles[at(-1, 19)].terrain, FloodPlains);
    assert!(
        (-5..5).any(|x| tiles[at(x, 20)].terrain != Forest || tiles[at(x, 19)].terrain == Forest)
    );
}

#[test]
fn a_short_woodland_is_left_alone() {
    let g = Generator {
        wrap: MapSize::Tiny.topology().unwrap(),
        civilization_count: 4,
    };
    let n = g.wrap.tile_count();
    let weather = Weather {
        temperature: vec![600; n],
        rain: vec![0.75; n],
        polar: vec![false; n],
    };
    let mut tiles = vec![
        GeneratedTile {
            terrain: Grassland,
            base_terrain: TerrainBase::Grassland,
            altitude: 200,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None
        };
        n
    ];
    for x in 8..12 {
        tiles[g.wrap.index(x, 20)].terrain = Forest;
    }
    let before: Vec<_> = tiles.iter().map(|t| t.terrain).collect();
    refine(&g, &mut tiles, &weather, 123);
    assert!(tiles.iter().map(|t| t.terrain).eq(before));
}
