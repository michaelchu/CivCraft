use super::*;
#[test]
fn hidden_iron_does_not_compensate_for_lost_opening_shields() {
    let wrap = crate::mapgen::MapWrap::with_dimensions(24, 24).unwrap();
    let g = Generator {
        wrap,
        civilization_count: 1,
    };
    let mut tiles = vec![
        GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: crate::mapgen::TerrainBase::Grassland,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None,
            altitude: 710,
        };
        wrap.tile_count()
    ];
    let origin = wrap.index(10, 12);
    let candidate = wrap.index(6, 12);
    tiles[origin].terrain = Terrain::Hills;
    tiles[candidate].terrain = Terrain::Hills;
    tiles[candidate].river = true;
    tiles[wrap.index(11, 12)].terrain = Terrain::GrasslandShield;
    for resource in [None, Some(crate::world::Resource::Iron)] {
        tiles[candidate].resource = resource;
        let mut starts = [origin];
        Survey::new(&g, &tiles).improve_dry_starts(
            &vec![500; tiles.len()],
            &[Terrain::Hills],
            &mut starts,
        );
        assert_eq!(starts, [origin]);
    }
}

#[test]
fn dry_start_can_move_to_a_river_but_cannot_crowd_a_neighbor() {
    let wrap = crate::mapgen::MapWrap::with_dimensions(24, 24).unwrap();
    let g = Generator {
        wrap,
        civilization_count: 2,
    };
    let mut tiles = vec![
        GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: crate::mapgen::TerrainBase::Grassland,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None,
            altitude: 710,
        };
        wrap.tile_count()
    ];
    let mut starts = [wrap.index(10, 12), wrap.index(16, 12)];
    let temperature = vec![500; tiles.len()];
    let starters = [Terrain::Grassland];
    tiles[wrap.index(13, 12)].river = true;
    Survey::new(&g, &tiles).improve_dry_starts(&temperature, &starters, &mut starts);
    assert_eq!(starts, [wrap.index(10, 12), wrap.index(16, 12)]);
    tiles[wrap.index(7, 12)].river = true;
    Survey::new(&g, &tiles).improve_dry_starts(&temperature, &starters, &mut starts);
    // Moving the first start frees the second to move while keeping six steps.
    assert_eq!(starts, [wrap.index(7, 12), wrap.index(13, 12)]);
}

use crate::{MapSize, world::TerrainBase};

#[test]
fn a_strait_changes_spacing_but_does_not_allow_an_island_hop() {
    let g = Generator {
        wrap: MapSize::Custom(24, 24).topology().unwrap(),
        civilization_count: 2,
    };
    let mut tiles = vec![
        GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: TerrainBase::Grassland,
            altitude: 1,
            river: false,
            river_edges: 0,
            resource: None,
            hut: false
        };
        g.wrap.tile_count()
    ];
    let origin = g.index(3, 12);
    let rival = g.index(21, 12);
    let locations = [origin, rival];
    fn survey<'a>(g: &'a Generator, tiles: &'a [GeneratedTile]) -> Survey<'a> {
        Survey {
            g,
            tiles,
            cache: vec![Cell::new(None); g.wrap.tile_count()],
        }
    }
    assert!(!survey(&g, &tiles).spaced(origin, origin, &locations));
    for y in 0..g.wrap.height() {
        for x in [0, 12] {
            let t = &mut tiles[g.index(x, y)];
            t.terrain = Terrain::Coast;
            t.base_terrain = TerrainBase::Coast;
        }
    }
    let water = survey(&g, &tiles);
    assert!(water.spaced(origin, origin, &locations));
    assert!(!water.spaced(g.index(2, 12), origin, &locations));
    assert!(!water.land(origin, 32).iter().any(|&(i, _)| i == rival));
}
