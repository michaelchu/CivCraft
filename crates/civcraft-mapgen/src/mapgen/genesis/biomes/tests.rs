use super::super::relief::*;
use super::lowlands::blend_plains_edges;
use super::*;
use crate::mapgen::grid::relief_edges;

fn flat_plain() -> (Generator, Vec<GeneratedTile>) {
    let g = Generator {
        wrap: crate::MapSize::Tiny.topology().unwrap(),
        civilization_count: 4,
    };
    let n = g.wrap.tile_count();
    let tiles: Vec<_> = (0..n)
        .map(|_| GeneratedTile {
            terrain: Terrain::Plains,
            base_terrain: TerrainBase::Plains,
            altitude: 100,
            resource: None,
            hut: false,
            river: false,
            river_edges: 0,
        })
        .collect();
    (g, tiles)
}

#[test]
fn a_high_shoulder_links_two_peaks_but_a_river_pass_stays_open() {
    let (g, mut tiles) = flat_plain();
    let shoulder = g.index(0, 30);
    let ends: Vec<_> = relief_edges(&g, shoulder).collect();
    for i in [ends[0], ends[3]] {
        tiles[i].terrain = Terrain::Mountains;
    }
    tiles[shoulder].terrain = Terrain::Hills;
    tiles[shoulder].river = true;
    link_summits(&g, &mut tiles);
    assert_eq!(tiles[shoulder].terrain, Terrain::Hills);
    tiles[shoulder].river = false;
    link_summits(&g, &mut tiles);
    assert_eq!(tiles[shoulder].terrain, Terrain::Mountains);
}

#[test]
fn relief_adjustment_tapers_to_zero_at_standard_size() {
    let (mut g, _) = flat_plain();
    for (size, expected) in [
        (crate::MapSize::Tiny, 1.0),
        (crate::MapSize::Small, 0.5),
        (crate::MapSize::Standard, 0.0),
    ] {
        g.wrap = size.topology().unwrap();
        assert_eq!(compact_scale(&g), expected);
    }
}

#[test]
fn crowded_foothills_open_across_wrap_without_cutting_a_narrow_crest() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![500; n],
        rain: vec![0.8; n],
        polar: vec![false; n],
    };
    let center = g.index(0, 30);
    for i in g.within(center, 4) {
        tiles[i].terrain = Terrain::Hills;
    }
    let crest = [g.index(g.wrap.width() - 1, 30), center, g.index(1, 30)];
    for i in crest {
        tiles[i].terrain = Terrain::Mountains;
        tiles[i].altitude = 400;
    }
    tiles[center].altitude = 350;
    let channel = g.index(0, 32);
    tiles[channel].river = true;
    tiles[channel].river_edges = 1;
    open_uplands(&g, &mut tiles, &weather, WorldSettings::default());
    assert!(
        crest
            .iter()
            .all(|&i| tiles[i].terrain == Terrain::Mountains)
    );
    assert_ne!(tiles[channel].terrain, Terrain::Hills);
    assert!(tiles[channel].river);
    assert_eq!(tiles[channel].river_edges, 1);
    assert!(
        g.within(center, 4)
            .any(|i| i != channel && tiles[i].terrain != Terrain::Hills && !crest.contains(&i))
    );
}

#[test]
fn smooth_lowlands_absorbs_plains_tips_but_preserves_a_transition_across_wrap() {
    use Terrain::*;
    let (g, mut tiles) = flat_plain();
    let center = g.index(0, 30);
    let west = g.index(g.wrap.width() - 1, 29);
    for tile in &mut tiles {
        tile.terrain = Grassland;
        tile.base_terrain = TerrainBase::Grassland;
    }
    for i in [center, west] {
        tiles[i].terrain = Plains;
        tiles[i].base_terrain = TerrainBase::Plains;
    }
    let mut meadow = tiles.clone();
    smooth_lowlands(&g, &mut meadow);
    for i in [center, west] {
        assert_eq!(meadow[i].terrain, Grassland);
        assert_eq!(meadow[i].base_terrain, TerrainBase::Grassland);
    }

    tiles[west].terrain = FloodPlains;
    tiles[west].base_terrain = TerrainBase::Desert;
    tiles[west].river = true;
    smooth_lowlands(&g, &mut tiles);
    assert_eq!(tiles[center].terrain, Plains);
    assert_eq!(tiles[west].terrain, FloodPlains);
    assert!(tiles[west].river);
}

#[test]
fn smooth_lowlands_keeps_desert_rivers_and_adds_a_plains_margin() {
    use Terrain::*;
    let (g, mut tiles) = flat_plain();
    for tile in &mut tiles {
        tile.terrain = Desert;
        tile.base_terrain = TerrainBase::Desert;
    }
    let inland = g.index(8, 20);
    let river = g.index(12, 20);
    for i in [inland, river] {
        tiles[i].terrain = Plains;
        tiles[i].base_terrain = TerrainBase::Plains;
    }
    tiles[river].river = true;
    let edge = g.index(0, 30);
    for j in relief_edges(&g, edge).take(2) {
        tiles[j].terrain = Grassland;
        tiles[j].base_terrain = TerrainBase::Grassland;
    }
    smooth_lowlands(&g, &mut tiles);
    assert_eq!(tiles[inland].terrain, Desert);
    assert_eq!(tiles[inland].base_terrain, TerrainBase::Desert);
    assert_eq!(tiles[river].terrain, Plains);
    assert_eq!(tiles[edge].terrain, Plains);
    assert_eq!(tiles[edge].base_terrain, TerrainBase::Plains);
}

#[test]
fn descending_meadow_wraps_and_leaves_river_crossings_open() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![500; n],
        rain: vec![0.65; n],
        polar: vec![false; n],
    };
    let x = g.wrap.width() - 1;
    let peak = g.wrap.index(0, 20);
    let slope = g.wrap.index(x, 21);
    let meadow = g.wrap.index(x, 22);
    let plain = g.wrap.index(x - 1, 23);
    let river = g.wrap.index(0, 21);
    tiles[peak].terrain = Terrain::Mountains;
    tiles[peak].altitude = 800;
    tiles[slope].altitude = 500;
    tiles[river].altitude = 600;
    tiles[river].river = true;
    tiles[river].river_edges = 2;
    let mut crowded = tiles.clone();
    for j in g.within(slope, 3).filter(|&j| g.distance(slope, j) > 1) {
        if j != meadow && j != plain {
            crowded[j].terrain = Terrain::Hills;
        }
    }
    blend_foothills(&g, &mut crowded, &weather, 5, WorldSettings::default());
    assert_ne!(crowded[slope].terrain, Terrain::Hills);
    blend_foothills(&g, &mut tiles, &weather, 5, WorldSettings::default());
    assert_eq!(
        [peak, slope, meadow, plain].map(|j| tiles[j].terrain),
        [
            Terrain::Mountains,
            Terrain::Hills,
            Terrain::Grassland,
            Terrain::Plains
        ]
    );
    assert!(
        [peak, slope, meadow]
            .iter()
            .all(|&j| tiles[j].base_terrain == TerrainBase::Grassland)
    );
    assert_eq!(tiles[river].river_edges, 2);
    assert_eq!(tiles[river].terrain, Terrain::Grassland);
}

#[test]
fn plains_follow_moisture_and_new_woods_share_an_edge() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let mut weather = Weather {
        temperature: vec![500; n],
        rain: vec![0.25; n],
        polar: vec![false; n],
    };
    vary_plains(&g, &mut tiles, &weather, 42);
    assert!(tiles.iter().all(|t| t.terrain == Terrain::Plains));
    weather.rain.fill(0.75);
    let river = g.wrap.index(0, 22);
    tiles[river].terrain = Terrain::FloodPlains;
    tiles[river].base_terrain = TerrainBase::Desert;
    tiles[river].river = true;
    let peak = g.wrap.index(0, 24);
    tiles[peak].terrain = Terrain::Mountains;
    vary_plains(&g, &mut tiles, &weather, 42);
    assert_eq!(tiles[river].terrain, Terrain::FloodPlains);
    assert_eq!(tiles[peak].terrain, Terrain::Mountains);
    assert!(tiles.iter().any(|t| t.terrain == Terrain::Grassland));
    assert!(tiles.iter().any(|t| t.terrain == Terrain::Forest));
    assert!(tiles.iter().any(|t| t.terrain == Terrain::Plains));
    for (i, t) in tiles.iter().enumerate() {
        if t.terrain == Terrain::Forest {
            assert_eq!(t.base_terrain, TerrainBase::Plains);
            assert!(relief_edges(&g, i).any(|j| tiles[j].terrain == Terrain::Forest));
        }
    }
}

#[test]
fn intermediate_soil_crosses_the_map_seam_but_stops_at_cliffs() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![500; n],
        rain: vec![0.5; n],
        polar: vec![false; n],
    };
    let sand = g.wrap.index(0, 22);
    let grass = g.wrap.index(g.wrap.width() - 1, 21);
    tiles[sand].terrain = Terrain::Desert;
    tiles[sand].base_terrain = TerrainBase::Desert;
    tiles[grass].terrain = Terrain::Grassland;
    tiles[grass].base_terrain = TerrainBase::Grassland;
    let mut steep = tiles.clone();
    steep[grass].altitude += 100;
    blend_plains_edges(&g, &mut tiles, &weather, 42);
    blend_plains_edges(&g, &mut steep, &weather, 42);
    assert_eq!(tiles[sand].terrain, Terrain::Plains);
    assert_eq!(tiles[sand].base_terrain, TerrainBase::Plains);
    assert_eq!(steep[sand].terrain, Terrain::Desert);
}

#[test]
fn hills_follow_wrapped_slopes_and_only_prominent_remote_chains_survive() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![500; n],
        rain: vec![0.8; n],
        polar: vec![false; n],
    };
    let w = g.wrap.width();
    let peak = g.wrap.index(0, 22);
    tiles[peak].terrain = Terrain::Mountains;
    let slope = [(w - 1, 21), (w - 1, 20), (w - 2, 19)].map(|(x, y)| g.wrap.index(x, y));
    let ridge = [(10, 20), (10, 21), (11, 22)].map(|(x, y)| g.wrap.index(x, y));
    let isolated = g.wrap.index(15, 22);
    for j in slope.into_iter().chain(ridge).chain([isolated]) {
        tiles[j].terrain = Terrain::Hills;
    }
    tiles[isolated].altitude = 300;
    let mut low = tiles.clone();
    tiles[ridge[1]].altitude = 210;
    settle_outlying_hills(&g, &mut tiles, &weather);
    settle_outlying_hills(&g, &mut low, &weather);
    assert_eq!(tiles[peak].terrain, Terrain::Mountains);
    assert!(slope.iter().all(|&j| tiles[j].terrain == Terrain::Hills));
    assert_eq!(tiles[isolated].terrain, Terrain::Plains);
    assert!(ridge.iter().all(|&j| tiles[j].terrain == Terrain::Hills));
    assert!(ridge.iter().all(|&j| low[j].terrain == Terrain::Plains));
}

#[test]
fn bare_summit_uses_an_edge_sharing_shoulder_and_avoids_the_river() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![500; n],
        rain: vec![1.2; n],
        polar: vec![false; n],
    };
    let summit = g.wrap.index(0, 22);
    tiles[summit].terrain = Terrain::Mountains;
    let shoulder = g.wrap.index(g.wrap.width() - 1, 21);
    tiles[shoulder].altitude = 200;
    let bank = g.wrap.index(0, 21);
    tiles[bank].altitude = 300;
    tiles[bank].river = true;
    let corner = g.wrap.index(1, 22);
    tiles[corner].altitude = 400;
    let mut moist = tiles.clone();
    moist[shoulder].terrain = Terrain::Grassland;
    moist[shoulder].base_terrain = TerrainBase::Grassland;
    thin_foothills(&g, &mut moist, &weather, 42);
    assert_eq!(moist[shoulder].terrain, Terrain::Forest);
    thin_foothills(&g, &mut tiles, &weather, 42);
    assert_eq!(tiles[shoulder].terrain, Terrain::Hills);
    assert_eq!(tiles[summit].terrain, Terrain::Mountains);
    assert_eq!(tiles[bank].terrain, Terrain::Plains);
    assert_eq!(tiles[corner].terrain, Terrain::Plains);
}

#[test]
fn foothills_thin_across_the_seam_but_spare_peaks_and_remote_hills() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![600; n],
        rain: vec![1.; n],
        polar: vec![false; n],
    };
    let peak = g.wrap.index(0, 22);
    let volcano = g.wrap.index(0, 24);
    let crest = g.wrap.index(1, 22);
    let isolated = g.wrap.index(0, 18);
    let remote = g.wrap.index(20, 22);
    for center in [peak, remote] {
        for i in g.within(center, 4) {
            tiles[i].terrain = Terrain::Hills;
            tiles[i].altitude = 300 - 25 * g.distance(i, center);
        }
    }
    tiles[peak].terrain = Terrain::Mountains;
    tiles[volcano].terrain = Terrain::Volcano;
    tiles[crest].altitude = 320;
    for j in g.neighbors(isolated) {
        tiles[j].terrain = Terrain::Plains;
    }
    thin_foothills(&g, &mut tiles, &weather, 42);
    assert_eq!(tiles[peak].terrain, Terrain::Mountains);
    assert_eq!(tiles[volcano].terrain, Terrain::Volcano);
    assert_eq!(tiles[crest].terrain, Terrain::Hills);
    assert_eq!(tiles[isolated].terrain, Terrain::Hills);
    assert!(
        g.within(remote, 4)
            .all(|j| tiles[j].terrain == Terrain::Hills)
    );
    assert!(
        g.within(peak, 2)
            .any(|j| g.wrap.position(j).0 > g.wrap.width() / 2
                && tiles[j].terrain == Terrain::Plains
                && g.distance(j, isolated) > 1)
    );
}

#[test]
fn desert_openings_require_moisture_and_keep_floodplains() {
    let (g, mut tiles) = flat_plain();
    for t in &mut tiles {
        t.terrain = Terrain::Desert;
        t.base_terrain = TerrainBase::Desert;
    }
    let n = tiles.len();
    let mut weather = Weather {
        temperature: vec![800; n],
        rain: vec![0.2; n],
        polar: vec![false; n],
    };
    let bank = g.wrap.index(10, 12);
    tiles[bank].terrain = Terrain::FloodPlains;
    tiles[bank].river = true;
    open_valleys(&g, &mut tiles, &weather, 7);
    assert!(!tiles.iter().any(|t| t.terrain == Terrain::Plains));
    weather.rain.fill(0.5);
    open_valleys(&g, &mut tiles, &weather, 7);
    assert_eq!(tiles[bank].terrain, Terrain::FloodPlains);
    assert!(tiles.iter().any(|t| t.terrain == Terrain::Plains));
    assert!(
        tiles
            .iter()
            .filter(|t| t.terrain == Terrain::Plains)
            .all(|t| t.base_terrain == TerrainBase::Plains)
    );
}

#[test]
fn mixed_valley_opens_only_in_a_broad_interior() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![600; n],
        rain: vec![1.; n],
        polar: vec![false; n],
    };
    let center = g.wrap.index(0, 22);
    for (x, y, _) in g.wrap.tiles_within_steps(0, 22, 2) {
        let t = &mut tiles[g.wrap.index(x, y)];
        t.terrain = if y % 2 == 0 {
            Terrain::Jungle
        } else {
            Terrain::Forest
        };
        t.base_terrain = TerrainBase::Grassland;
    }
    tiles[center].terrain = Terrain::Mountains;
    let bank = g.wrap.index(1, 22);
    tiles[bank].terrain = Terrain::Marsh;
    tiles[bank].river = true;
    let mut small = tiles.clone();
    small[g.wrap.index(2, 22)].terrain = Terrain::Grassland;
    open_valleys(&g, &mut small, &weather, 123);
    assert_eq!(
        small
            .iter()
            .filter(|t| t.terrain == Terrain::Grassland)
            .count(),
        1
    );
    open_valleys(&g, &mut tiles, &weather, 123);
    assert_eq!(tiles[center].terrain, Terrain::Mountains);
    assert_eq!(tiles[bank].terrain, Terrain::Marsh);
    assert!(
        tiles
            .iter()
            .filter(|t| t.terrain == Terrain::Grassland)
            .count()
            >= 3
    );
}

#[test]
fn straight_forest_boundary_continues_across_seam() {
    let (g, mut tiles) = flat_plain();
    let w = g.wrap.width();
    for x in [w - 2, w - 1, 0, 1, 2] {
        tiles[g.index(x, 22)].terrain = Terrain::Forest;
    }
    assert!(straight_edge(&g, &tiles, g.index(0, 22)));
    tiles[g.index(w - 2, 22)].terrain = Terrain::Grassland;
    assert!(!straight_edge(&g, &tiles, g.index(0, 22)));
}

#[test]
fn clearings_spare_river_tiles_and_coastal_marsh() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let weather = Weather {
        temperature: vec![800; n],
        rain: vec![1.5; n],
        polar: vec![false; n],
    };
    for kind in [Terrain::Forest, Terrain::Jungle, Terrain::Marsh] {
        for t in &mut tiles {
            t.terrain = kind;
            t.base_terrain = TerrainBase::Grassland;
            t.river = false;
        }
        let mut opened = tiles.clone();
        refine_vegetation(&g, &mut opened, &weather, 42);
        let i = (0..n)
            .find(|&i| opened[i].terrain == Terrain::Grassland && g.neighbors(i).count() == 8)
            .unwrap();
        tiles[i].river = true;
        let mut river = tiles.clone();
        refine_vegetation(&g, &mut river, &weather, 42);
        assert_eq!(river[i].terrain, kind);
        if kind == Terrain::Marsh {
            tiles[i].river = false;
            tiles[g.neighbors(i).next().unwrap()].terrain = Terrain::Coast;
            refine_vegetation(&g, &mut tiles, &weather, 42);
            assert_eq!(tiles[i].terrain, kind);
        }
    }
}

#[test]
fn valley_fertility_fades_across_wrap_and_stops_at_steep_slopes() {
    let (g, mut tiles) = flat_plain();
    let n = tiles.len();
    let source = g.index(0, 22);
    tiles[source].river = true;
    let rain = vec![1.; n];
    let mut z = vec![0.1; n];
    let first = g.index(g.wrap.width() - 1, 22);
    let second = g.index(g.wrap.width() - 2, 22);
    let water = valley_moisture(&g, &tiles, &z, &rain);
    assert!(water[source] > water[first] && water[first] > water[second] && water[second] > 0.);
    assert_eq!(water[g.index(g.wrap.width() - 3, 22)], 0.);
    z[first] = 0.5;
    assert_eq!(valley_moisture(&g, &tiles, &z, &rain)[first], 0.);
}

#[test]
fn regional_soils_follow_tile_scale_and_wrap_on_wide_maps() {
    let sample = |w, h| {
        let g = Generator {
            wrap: crate::MapSize::Custom(w, h).topology().unwrap(),
            civilization_count: 8,
        };
        let z = vec![0.2; g.wrap.tile_count()];
        let rain = vec![0.95; z.len()];
        (0..w)
            .map(|x| soil_moisture(&g, g.index(x, 48), 42, &z, &rain))
            .collect::<Vec<_>>()
    };
    let row = sample(200, 100);
    assert_eq!(row, sample(200, 400));
    // A flat, uniformly watered transect should still have coherent
    // regions. The two local octaves alone cannot sustain this contrast.
    let means: Vec<_> = row
        .as_chunks::<5>()
        .0
        .iter()
        .map(|c| c.iter().sum::<f32>() / 5.)
        .collect();
    let spread = means.iter().map(|m| (m - 0.95).powi(2)).sum::<f32>() / means.len() as f32;
    assert!(spread.sqrt() > 0.055, "regional RMS {}", spread.sqrt());
    assert!((row[0] - row[199]).abs() < 0.25);
    assert_eq!(sample(40, 100), sample(40, 200));
}

#[test]
fn offshore_rain_cannot_change_land_soil() {
    let g = Generator {
        wrap: crate::MapSize::Tiny.topology().unwrap(),
        civilization_count: 4,
    };
    let i = g.index(0, 22);
    let mut z = vec![-1.; g.wrap.tile_count()];
    z[i] = 0.1;
    let mut rain = vec![0.; z.len()];
    rain[i] = 1.;
    let local = soil_moisture(&g, i, 42, &z, &rain);
    rain.fill(1.);
    assert_eq!(local, soil_moisture(&g, i, 42, &z, &rain));
}

#[test]
fn a_crest_and_a_valley_on_the_same_high_plateau_get_different_terrain() {
    let plateau = relief(0.7, [0.0; 8], false).1;
    assert!((HILL..MOUNTAIN).contains(&plateau));
    let mut slope = [0.0; 8];
    slope[1] = 0.17;
    slope[5] = 0.17;
    assert!(relief(0.7, slope, false).1 > MOUNTAIN);
    assert!(relief(0.7, slope.map(|d| -d), true).1 < HILL);
}
