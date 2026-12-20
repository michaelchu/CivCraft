//! Seeded choices are local to a junction. Compute them when its chunk
//! needs rebuilding, without filling the entire map after every command.
use super::{Game, Ground, PolarCap, ground_of, ground_variant, is_water, render_ground};
use crate::client::Terrain;

pub(super) fn ground(game: &Game, x: i32, y: i32, biome_hills: bool) -> Ground {
    let view = game.sim.render_tile_view(x, y);
    if biome_hills
        && view.terrain == Terrain::Hills
        && let Some(soil) =
            super::super::overlay_choice(game, game.sim.map_wrap().index(x, y)).hill_soil
    {
        return ground_of(view.terrain, soil);
    }
    render_ground(&view)
}

pub(super) fn variant(seed: u64, index: usize, jy: i32, height: i32, tiles: [Ground; 4]) -> u8 {
    if (2..height).contains(&(jy + 1))
        && PolarCap::at(jy, height, 0).is_some()
        && tiles.into_iter().all(is_water)
    {
        return 0;
    }
    ground_variant(seed, index, tiles)
}
