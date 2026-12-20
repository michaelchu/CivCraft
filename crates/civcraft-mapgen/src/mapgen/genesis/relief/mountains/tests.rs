use super::*;
use crate::mapgen::MapWrap;

fn fixture() -> (Generator, Vec<GeneratedTile>) {
    let wrap = MapWrap::with_dimensions(24, 24).unwrap();
    let tiles = vec![
        GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: TerrainBase::Grassland,
            altitude: 701,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None,
        };
        wrap.tile_count()
    ];
    (
        Generator {
            wrap,
            civilization_count: 4,
        },
        tiles,
    )
}

#[test]
fn lowest_saddle_breaks_a_straight_crest_but_spares_rivers() {
    let (g, mut tiles) = fixture();
    let row = [22, 23, 0, 1, 2, 3, 4].map(|x| g.wrap.index(x, 10));
    for i in row {
        tiles[i].terrain = Terrain::Mountains;
    }
    tiles[row[3]].altitude = 500;
    tiles[row[2]].river = true;
    vary_ridges(&g, &mut tiles, 17);
    assert_eq!(tiles[row[3]].terrain, Terrain::Hills);
    assert_eq!(tiles[row[3]].altitude, 500);
    assert_eq!(tiles[row[2]].terrain, Terrain::Mountains);
    assert_eq!(tiles[row[0]].terrain, Terrain::Mountains);
}

#[test]
fn one_low_pass_crosses_a_wrapped_ridge_and_spares_the_summit() {
    let (g, mut tiles) = fixture();
    let mut range = Vec::new();
    for y in 4..20 {
        for x in [23, 0] {
            let i = g.wrap.index(x, y);
            tiles[i].terrain = Terrain::Mountains;
            tiles[i].altitude = if y == 12 { 780 } else { 900 };
            range.push(i);
        }
    }
    let mut labels = vec![1; tiles.len()];
    for &i in &range {
        labels[i] = 0;
    }
    open_pass(&g, &mut tiles, &range, &labels, 900);
    for i in range {
        let expected = if g.wrap.position(i).1 == 12 {
            Terrain::Hills
        } else {
            Terrain::Mountains
        };
        assert_eq!(tiles[i].terrain, expected);
    }
}

#[test]
fn dense_blocks_gain_foothills_but_thin_ridges_survive() {
    let (g, mut tiles) = fixture();
    let center = g.wrap.index(12, 12);
    let block: Vec<_> = g.within(center, 2).collect();
    for &i in &block {
        tiles[i].terrain = Terrain::Mountains;
        tiles[i].altitude = 800;
    }
    tiles[center].terrain = Terrain::Volcano;
    let top = g.wrap.index(13, 12);
    tiles[top].altitude = 950;
    for x in 1..20 {
        tiles[g.wrap.index(x, 4)].terrain = Terrain::Mountains;
    }
    break_blocks(&g, &mut tiles, &block, 900);
    let hills = block
        .iter()
        .filter(|&&i| tiles[i].terrain == Terrain::Hills)
        .count();
    assert!((1..=block.len() / 6).contains(&hills));
    assert_eq!(tiles[center].terrain, Terrain::Volcano);
    assert_eq!(tiles[top].terrain, Terrain::Mountains);
    refine(&g, &mut tiles);
    assert!((1..20).all(|x| tiles[g.wrap.index(x, 4)].terrain == Terrain::Mountains));
}

#[test]
fn river_valley_exposes_floodplain_without_moving_banks() {
    let (g, mut tiles) = fixture();
    let i = g.wrap.index(10, 10);
    tiles[i].terrain = Terrain::Hills;
    tiles[i].base_terrain = TerrainBase::Desert;
    tiles[i].river = true;
    tiles[i].river_edges = 2;
    for j in g.neighbors(i).take(2) {
        tiles[j].terrain = Terrain::Mountains;
        tiles[j].altitude = 900;
    }
    river_valleys(&g, &mut tiles);
    assert_eq!(tiles[i].terrain, Terrain::FloodPlains);
    assert_eq!((tiles[i].river_edges, tiles[i].altitude), (2, 701));
}

#[test]
fn islands_keep_rocky_outcrops_and_drain_only_high_marsh() {
    let (g, mut tiles) = fixture();
    for t in &mut tiles {
        t.terrain = Terrain::Coast;
    }
    for x in 1..=6 {
        let t = &mut tiles[g.wrap.index(x, 10)];
        t.terrain = Terrain::Marsh;
        t.altitude = 701 + x;
    }
    for x in 12..16 {
        tiles[g.wrap.index(x, 10)].terrain = Terrain::Mountains;
    }
    coastal_access(&g, &mut tiles);
    for x in 1..=6 {
        assert_eq!(
            tiles[g.wrap.index(x, 10)].terrain,
            if x >= 5 {
                Terrain::Grassland
            } else {
                Terrain::Marsh
            }
        );
    }
    assert!((12..16).all(|x| tiles[g.wrap.index(x, 10)].terrain == Terrain::Mountains));
}
