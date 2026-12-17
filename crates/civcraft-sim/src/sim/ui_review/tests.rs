//! Regression tests for the behavior of the parent module.

use super::*;
use crate::rules::Tech;

#[test]
fn baseline_clones_preserve_rng_and_normal_campaign_results() {
    let initial = Simulation::new(crate::test_support::seeded_map());
    let original = initial.encode_campaign().unwrap();
    let mut a = initial.clone();
    let mut b = initial.clone();
    let founder = initial
        .units
        .iter()
        .find(|u| u.owner == HUMAN && u.kind == UnitKind::Settler)
        .unwrap()
        .id;
    assert!(a.apply(Command::FoundCity(founder)));
    assert!(b.apply(Command::FoundCity(founder)));
    assert!(a.apply(Command::EndTurn));
    assert!(b.apply(Command::EndTurn));
    assert_eq!(a.encode_campaign().unwrap(), b.encode_campaign().unwrap());
    for _ in 0..32 {
        assert_eq!(a.rand_below(1_000_000), b.rand_below(1_000_000));
    }
    assert_eq!(initial.encode_campaign().unwrap(), original);
}

/// Mirrors Civ III behavior.
#[test]
fn resource_shadow_review_scene_contains_every_native_resource() {
    use Resource::*;

    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[HUMAN].known = Tech::all().collect();
    ReviewFixture::new(&mut sim).resource_shadows();
    let placed: Vec<_> = sim
        .tiles
        .iter()
        .filter_map(|tile| tile.active_resource())
        .collect();
    let expected = [
        Aluminum,
        Coal,
        Horses,
        Iron,
        Oil,
        Rubber,
        Saltpeter,
        Uranium,
        Dyes,
        Furs,
        Gems,
        Incense,
        Ivory,
        Silk,
        Spice,
        Wine,
        Cattle,
        Fish,
        Gold,
        Game,
        Oasis,
        Sugar,
        Tobacco,
        TropicalFruit,
        Whales,
        Wheat,
    ];
    assert_eq!(placed.len(), expected.len());
    for resource in expected {
        assert!(placed.contains(&resource), "{resource:?}");
        assert!(sim.resource_visible_to(HUMAN, resource), "{resource:?}");
    }
    for resource in [Fish, Whales] {
        let tile = sim
            .tiles
            .iter()
            .find(|tile| tile.resource == Some(resource))
            .unwrap();
        assert_eq!(tile.terrain, Terrain::Sea, "{resource:?}");
    }
}

#[test]
fn wrap_seam_review_unit_can_move_after_polar_edge_rejection() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let unit = ReviewFixture::new(&mut sim).wrap_seam();
    assert!(!sim.apply(Command::move_by_offset(&sim, unit, 0, -1)));
    assert_eq!(sim.unit(unit).unwrap().y, 0);
    assert!(sim.apply(Command::move_by_offset(&sim, unit, 1, 0)));
    assert_eq!(sim.unit(unit).unwrap().y, 1);
}

#[test]
fn river_gallery_uses_reciprocal_banks_and_preserves_them_under_fog() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    ReviewFixture::new(&mut sim).rivers(false);
    let edges: Vec<_> = sim.tiles.iter().map(|t| t.river_edges).collect();
    let mut mouths = 0;
    for (i, &mask) in edges.iter().enumerate() {
        assert_eq!(mask & 0x55, 0);
        let (x, y) = sim.map_wrap.position(i);
        for d in [1, 3, 5, 7] {
            if mask & (1 << d) == 0 {
                continue;
            }
            let (a, b) = sim.map_wrap.eight_way_neighbor(x, y, d).unwrap();
            let other = sim.tile(a, b);
            assert_ne!(other.river_edges & (1 << ((d + 4) % 8)), 0);
            if sim.tile(x, y).terrain.is_water() {
                assert!(!other.terrain.is_water());
                mouths += 1;
            }
        }
    }
    assert_eq!(mouths, 9);
    ReviewFixture::new(&mut sim).rivers(true);
    assert!(sim.tiles.iter().map(|t| t.river_edges).eq(edges));
}

#[test]
fn lost_cities_review_scene_shows_the_capture_and_the_ruins() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    ReviewFixture::new(&mut sim).lost_cities();
    assert!(ReviewState(&sim).lost_cities_valid(false));
    ReviewFixture::new(&mut sim).take_lost_cities();
    assert!(ReviewState(&sim).lost_cities_valid(true));
}

/// The gallery offers peace for nothing, then for 150 gold.
#[test]
fn the_staged_peace_costs_at_most_150_gold() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    ReviewFixture::new(&mut sim).fixture();
    ReviewFixture::new(&mut sim).contacts();
    ReviewFixture::new(&mut sim).compensation_negotiation(1);
    let price = -sim.pact_clause_value(1, HUMAN, Pact::Peace);
    assert!((1..=150).contains(&price), "{price}");
}
