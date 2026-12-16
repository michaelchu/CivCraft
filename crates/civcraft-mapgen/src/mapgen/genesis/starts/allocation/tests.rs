use super::*;
use crate::mapgen::{MapWrap, tests::tile};

#[test]
fn start_tile_value_uses_ruleset_outputs_and_retains_native_resources() {
    let terrain_properties = defaults::default_terrain_mapgen_properties();
    let scoring = defaults::default_start_position_scoring_settings();

    assert_eq!(scoring.road_trade_increment, 1);
    assert_eq!(scoring.irrigation_percent, 100);
    assert_eq!(scoring.desert_river_irrigation_percent, 100);
    assert_eq!(scoring.mining_percent, 100);

    let grassland = tile(Terrain::Grassland, None, false);
    assert_eq!(
        start_tile_value(&grassland, &terrain_properties, scoring),
        3,
        "C2C3 Grassland is 2 base output plus half of a road-and-irrigation delta"
    );

    let cattle_grassland = tile(Terrain::Grassland, Some(Resource::Cattle), false);
    assert_eq!(
        start_tile_value(&cattle_grassland, &terrain_properties, scoring),
        6,
        "the native C2C3 terrain score should retain Civ III's resource output delta"
    );

    let hills = tile(Terrain::Hills, None, false);
    assert_eq!(
        start_tile_value(&hills, &terrain_properties, scoring),
        3,
        "Hills use C2C3's better mine increment, with no road trade bonus"
    );

    let iron = tile(Terrain::Hills, Some(Resource::Iron), false);
    assert_eq!(
        start_tile_value(&iron, &terrain_properties, scoring),
        start_tile_value(&hills, &terrain_properties, scoring)
    );

    let plain_desert = tile(Terrain::Desert, None, false);
    let desert_river = tile(Terrain::Desert, None, true);
    let desert_oasis_river = tile(Terrain::Desert, Some(Resource::Oasis), true);
    assert_eq!(
        start_tile_value(&plain_desert, &terrain_properties, scoring),
        2
    );
    assert_eq!(
        start_tile_value(&desert_river, &terrain_properties, scoring),
        3,
        "C2C3's extra Nile irrigation output applies only to Desert+River without Oasis"
    );
    assert_eq!(
        start_tile_value(&desert_oasis_river, &terrain_properties, scoring),
        5,
        "the Oasis resource suppresses the Nile bonus while preserving Civ III output"
    );

    let flood_plains = tile(Terrain::FloodPlains, None, true);
    assert_eq!(
        start_tile_value(&flood_plains, &terrain_properties, scoring),
        5,
        "Civ III Flood Plains retain their output delta over Freeciv Desert"
    );
}

#[test]
fn start_site_local_comparison_radius_adapts_to_x_wrap_and_bounded_y() {
    let wrap = MapWrap::with_dimensions(20, 20).unwrap();
    let center = wrap.index(0, 10);
    let radius: Vec<_> = wrap
        .city_radius(0, 10)
        .map(|(_, _, x, y)| wrap.index(x, y))
        .collect();
    assert_eq!(radius.len(), 21);
    assert!(radius.iter().all(|&tile| {
        let (x, y) = wrap.position(tile);
        (0..wrap.height()).contains(&y) && (0..wrap.width()).contains(&x)
    }));
    assert!(radius.contains(&center));
    assert!(
        radius
            .iter()
            .any(|&tile| wrap.position(tile).0 == wrap.width() - 1)
    );

    let polar_radius: Vec<_> = wrap
        .city_radius(0, 0)
        .map(|(_, _, x, y)| wrap.index(x, y))
        .collect();
    assert!(polar_radius.len() < 21);
    assert!(polar_radius.iter().all(|&tile| wrap.position(tile).1 >= 0));
}

#[test]
fn proportional_starts_give_both_large_continents_a_share() {
    assert_eq!(
        proportional_allocations(&[6000, 4000, 100, 0], 8),
        Some(vec![5, 3, 0, 0])
    );
    assert_eq!(proportional_allocations(&[0, 0], 4), None);
}

#[test]
fn fallback_rejects_villages_and_both_edge_rows() {
    let wrap = MapWrap::with_dimensions(24, 24).unwrap();
    let g = Generator {
        wrap,
        civilization_count: 1,
    };
    let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
    for (x, y) in [(1, 0), (1, 23), (4, 12), (9, 12)] {
        tiles[wrap.index(x, y)] = tile(Terrain::Grassland, None, false);
    }
    tiles[wrap.index(4, 12)].hut = true;
    assert_eq!(
        dispersed_starts(&g, &tiles, &[Terrain::Grassland]),
        vec![(9, 12)]
    );
}
