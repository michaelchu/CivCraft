use super::*;
use crate::mapgen::{GameRng, MapWrap, filtered_rand_map_pos, tests::tile};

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

fn placement_fixture(
    wrap: MapWrap,
) -> (
    Generator,
    MapGenerationSettings,
    Vec<TerrainMapgenProperties>,
) {
    (
        Generator {
            wrap,
            civilization_count: 4,
        },
        crate::mapgen::defaults::default_map_generation_settings(),
        crate::mapgen::defaults::default_terrain_mapgen_properties(),
    )
}
#[test]
fn resource_reservations_match_radius_one_at_the_seam_and_poles() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, _, _) = placement_fixture(wrap);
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

/// Mirrors Freeciv behavior.
#[test]
fn reference_resource_chance_draw_is_skipped_near_existing_resources() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, mut settings, properties) = placement_fixture(wrap);
    settings.specials_per_thousand = 0;
    let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
    let resource_tile = wrap.index(8, 8);
    tiles[resource_tile].resource = Some(Resource::Fish);
    let skipped: Vec<_> = generator.within(resource_tile, 1).collect();
    let expected_rolls = wrap.tile_count() - skipped.len();
    let mut rng = ScriptedRng::default();

    generator.place_map_resources(&mut tiles, &mut rng, settings, &properties);

    assert_eq!(rng.limits, vec![1000; expected_rolls]);
    assert!(
        tiles
            .iter()
            .filter(|tile| tile.resource.is_some())
            .all(|tile| tile.terrain == Terrain::Sea)
    );
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_ocean_resource_gate_runs_after_chance_and_respects_setting() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, mut settings, properties) = placement_fixture(wrap);
    settings.specials_per_thousand = 1000;
    let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
    let mut rng = ScriptedRng::default();

    generator.place_map_resources(&mut tiles, &mut rng, settings, &properties);

    assert!(tiles.iter().all(|tile| tile.resource.is_none()));
    assert_eq!(rng.limits, vec![1000; wrap.tile_count()]);

    settings.ocean_resources = true;
    let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
    let mut rng = ScriptedRng::default();
    generator.place_map_resources(&mut tiles, &mut rng, settings, &properties);

    assert_eq!(tiles[0].resource, Some(Resource::Whales));
    assert_eq!(&rng.limits[..3], &[1000, 1, 2]);
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_resource_picker_uses_sequential_weighted_replacement() {
    let mut rng = ScriptedRng {
        values: vec![1, 3],
        ..ScriptedRng::default()
    };
    let selected = pick_weighted_resource([(Resource::Fish, 2), (Resource::Whales, 3)], &mut rng);

    assert_eq!(selected, Some(Resource::Fish));
    assert_eq!(rng.limits, [2, 5]);
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_huts_consume_ineligible_attempts_and_reserve_radius_three() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (generator, settings, _) = placement_fixture(wrap);
    let tiles = &mut vec![tile(Terrain::Plains, None, false); wrap.tile_count()];
    let mut rng = ScriptedRng::default();

    assert!(!hut_is_eligible(
        &generator,
        wrap.index(0, 0),
        Terrain::Plains,
        settings.hut_placement,
    ));
    assert!(hut_is_eligible(
        &generator,
        wrap.index(0, 1),
        Terrain::Plains,
        settings.hut_placement,
    ));
    assert!(!hut_is_eligible(
        &generator,
        wrap.index(0, 0),
        Terrain::Coast,
        settings.hut_placement,
    ));

    generator.place_map_huts(tiles, &mut rng, settings, &[Terrain::Plains]);

    let first_reserved = generator.within(wrap.index(0, 0), 3).count();
    assert_eq!(rng.limits[0], wrap.tile_count() as i32);
    assert_eq!(
        rng.limits[26],
        (wrap.tile_count() - first_reserved) as i32,
        "the first polar attempt reserves radius three before the next filtered fallback"
    );
    assert_eq!(
        rng.limits
            .iter()
            .filter(|&&limit| limit == wrap.tile_count() as i32)
            .count(),
        51,
        "all three hut attempts are consumed even when candidates are polar"
    );
    assert!(!tiles[wrap.index(0, 0)].hut);
}

/// Mirrors the civ2civ3 ruleset and Civ III behavior.
#[test]
fn reference_filtered_map_draw_returns_the_first_valid_index() {
    let mut expected_rng = GameRng::new(42);
    let expected = expected_rng.draw(32) as usize;
    let mut actual_rng = GameRng::new(42);
    assert_eq!(
        filtered_rand_map_pos(32, &mut actual_rng, |tile| tile == expected),
        Some(expected)
    );
    assert_eq!(actual_rng, expected_rng);
}

/// Mirrors Freeciv behavior.
#[test]
fn reference_filtered_map_fallback_draws_from_valid_map_order() {
    let count = 30;
    let mut expected_rng = GameRng::new(314);
    let rejected: Vec<_> = (0..count / 10)
        .map(|_| expected_rng.draw(count as u32) as usize)
        .collect();
    let candidates: Vec<_> = (0..count)
        .filter(|tile| !rejected.contains(tile))
        .take(4)
        .collect();
    let expected = candidates[expected_rng.draw(candidates.len() as u32) as usize];

    let mut actual_rng = GameRng::new(314);
    assert_eq!(
        filtered_rand_map_pos(count, &mut actual_rng, |tile| {
            candidates.contains(&tile)
        }),
        Some(expected)
    );
    assert_eq!(actual_rng, expected_rng);
}

#[test]
fn villages_leave_enough_sites_for_the_roster() {
    let wrap = MapWrap::with_dimensions(16, 16).unwrap();
    let (g, settings, _) = placement_fixture(wrap);
    for count in [4, 5] {
        let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
        for x in 0..count {
            tiles[wrap.index(x, 6)] = tile(Terrain::Plains, None, false);
        }
        let pick = wrap.index(0, 6);
        let mut rng = ScriptedRng {
            values: vec![pick as i32],
            ..Default::default()
        };
        g.place_map_huts(&mut tiles, &mut rng, settings, &[Terrain::Plains]);
        assert_eq!(tiles[pick].hut, count == 5);
    }
}
