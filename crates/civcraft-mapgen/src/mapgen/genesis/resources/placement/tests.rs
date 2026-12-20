use super::*;
use crate::mapgen::{MapWrap, tests::tile};

#[derive(Default)]
struct ScriptedRng {
    values: Vec<i32>,
    next_value: usize,
    limits: Vec<i32>,
}

impl BoundedRandom for ScriptedRng {
    fn below(&mut self, limit: i32) -> i32 {
        self.limits.push(limit);
        let value = self.values.get(self.next_value).copied().unwrap_or(0);
        self.next_value += 1;
        if limit <= 1 {
            0
        } else {
            value.rem_euclid(limit)
        }
    }
}

fn placement_fixture(wrap: MapWrap) -> (Generator, MapGenerationSettings) {
    (
        Generator {
            wrap,
            civilization_count: 4,
        },
        crate::mapgen::defaults::default_map_generation_settings(),
    )
}
#[test]
fn resource_reservations_match_radius_one_at_the_seam_and_poles() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, _) = placement_fixture(wrap);
    for i in 0..wrap.tile_count() {
        assert!(
            generator
                .resource_neighborhood(i)
                .eq(generator.within(i, 1))
        );
        // Marking outward from resources must also cover every tile
        // that would have found that resource by looking inward.
        for j in generator.resource_neighborhood(i) {
            assert!(generator.resource_neighborhood(j).any(|k| k == i));
        }
    }
}

#[test]
fn ocean_resources_respect_settings() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, mut settings) = placement_fixture(wrap);
    settings.specials_per_thousand = 1000;
    let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
    let mut rng = ScriptedRng::default();

    generator.place_map_resources(&mut tiles, &mut rng, settings);

    assert!(tiles.iter().all(|tile| tile.resource.is_none()));

    settings.ocean_resources = true;
    let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
    let mut rng = ScriptedRng::default();
    generator.place_map_resources(&mut tiles, &mut rng, settings);

    assert!(tiles[0].resource.is_some());
    for i in generator.neighbors(0) {
        assert!(tiles[i].resource.is_none());
    }
}

#[test]
fn huts_respect_eligibility_and_existing_villages() {
    use crate::mapgen::MapRng;

    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, settings) = placement_fixture(wrap);
    let mut tiles = vec![tile(Terrain::Plains, None, false); wrap.tile_count()];
    tiles[wrap.index(8, 8)].hut = true;
    generator.place_map_huts(&mut tiles, &mut MapRng::new(42), settings);
    assert!(tiles[wrap.index(8, 8)].hut);
    assert!(tiles.iter().filter(|t| t.hut).count() > 1);
    for (i, t) in tiles.iter().enumerate().filter(|(_, t)| t.hut) {
        assert!(hut_is_eligible(
            &generator,
            i,
            t.terrain,
            settings.hut_placement
        ));
        assert_eq!(generator.within(i, 3).filter(|&j| tiles[j].hut).count(), 1);
    }
}

#[test]
fn removing_an_unused_habitat_preserves_other_resource_rolls() {
    use crate::mapgen::MapRng;
    let wrap = MapWrap::with_dimensions(32, 32).unwrap();
    let (g, settings) = placement_fixture(wrap);
    let mut tiles = vec![tile(Terrain::Plains, None, false); wrap.tile_count()];
    let mut original = tiles.clone();
    g.place_map_resources(&mut original, &mut MapRng::new(81), settings);
    assert!(original.iter().any(|t| t.resource.is_some()));
    // No deposit needs to move. A smaller candidate list used to shuffle
    // the entire world again.
    let empty = original.iter().position(|t| t.resource.is_none()).unwrap();
    tiles[empty].terrain = Terrain::Ocean;
    assert!(tiles[empty].terrain.resource_options().is_empty());
    g.place_map_resources(&mut tiles, &mut MapRng::new(81), settings);
    for (a, b) in original.iter().zip(tiles) {
        assert_eq!(a.resource, b.resource);
    }
}

#[test]
fn huts_consume_attempts_on_ocean_and_skip_resources() {
    use crate::mapgen::MapRng;
    use crate::world::Resource;

    let wrap = MapWrap::with_dimensions(60, 60).unwrap();
    let (g, settings) = placement_fixture(wrap);
    let mut tiles = vec![tile(Terrain::Ocean, None, false); wrap.tile_count()];
    // Make 30% of the map land (70% ocean), matching standard world coverage.
    let land_count = wrap.tile_count() * 3 / 10;
    for t in tiles.iter_mut().take(land_count) {
        t.terrain = Terrain::Plains;
    }
    tiles[0].resource = Some(Resource::Wheat);

    g.place_map_huts(&mut tiles, &mut MapRng::new(42), settings);
    let huts = tiles.iter().filter(|t| t.hut).count();
    let attempts = (settings.huts_per_thousand * wrap.tile_count() as i32 / 1000) as usize;
    // Ocean draws consume attempts, so land hut count stays well below total attempts
    // (roughly matching Conquests 0x601fd0's ~30% land yield).
    assert!(
        huts > 0 && huts < attempts / 2,
        "got {huts} huts for {attempts} attempts"
    );
    assert!(!tiles[0].hut, "resource tiles cannot host villages");
}
