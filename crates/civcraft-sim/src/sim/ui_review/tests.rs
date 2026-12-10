//! Regression tests for the behavior of the parent module.

use super::*;
use crate::rules::Tech;
use crate::sim::UnitId;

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
    assert!(a.apply(Command::FoundCity(UnitId::new(founder))));
    assert!(b.apply(Command::FoundCity(UnitId::new(founder))));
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
    assert!(!sim.apply(Command::move_by_offset(&sim, UnitId::new(unit), 0, -1)));
    assert_eq!(sim.unit_by_id(unit).unwrap().y, 0);
    assert!(sim.apply(Command::move_by_offset(&sim, UnitId::new(unit), 1, 0)));
    assert_eq!(sim.unit_by_id(unit).unwrap().y, 1);
}
