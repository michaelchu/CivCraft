//! Deterministic world generation and shared world-setup options.
#![warn(clippy::wildcard_imports)]

use civcraft_rules::random;
use civcraft_rules::world;

mod mapgen;
pub mod world_setup;

pub use mapgen::*;

/// Immutable seeded geography shared by non-mapgen tests. Every caller owns an
/// independent copy, including the post-generation gameplay RNG state.
#[cfg(any(test, feature = "test-support"))]
pub fn seeded_map() -> world::GeneratedMap {
    use std::sync::OnceLock;
    static MAP: OnceLock<world::GeneratedMap> = OnceLock::new();
    let map = MAP.get_or_init(|| mapgen::generate(42));
    world::GeneratedMap {
        seed: map.seed,
        map_seed: map.map_seed,
        map_wrap: map.map_wrap,
        game_random: map.game_random.clone(),
        tiles: map.tiles.clone(),
        starts: map.starts.clone(),
        civilization_count: map.civilization_count,
    }
}

#[cfg(test)]
#[test]
fn cached_maps_preserve_generation_and_isolate_mutations_and_random_draws() {
    let fresh = mapgen::generate(42);
    let mut first = seeded_map();
    let second = seeded_map();
    assert_eq!(fresh.seed, second.seed);
    assert_eq!(fresh.map_seed, second.map_seed);
    assert_eq!(fresh.map_wrap, second.map_wrap);
    assert_eq!(fresh.starts, second.starts);
    assert_eq!(fresh.civilization_count, second.civilization_count);
    assert_eq!(
        bincode::serialize(&fresh.tiles).unwrap(),
        bincode::serialize(&second.tiles).unwrap()
    );
    assert_eq!(fresh.game_random, second.game_random);
    first.tiles[0].hut = !first.tiles[0].hut;
    first.starts.clear();
    first.game_random.draw(1000);
    let third = seeded_map();
    assert_eq!(third.tiles[0].hut, second.tiles[0].hut);
    assert_eq!(third.starts, second.starts);
    assert_eq!(third.game_random, second.game_random);
}
