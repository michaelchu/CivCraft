//! Ground art is keyed by the southern tile of each junction.
//! Picks each junction's seeded variant directly, without anti-tiling swaps or mirroring.
use super::{Game, Ground, GroundArt, render_ground, variant_at, variant_count};
use crate::client::Terrain;
use crate::world::topology::MapWrap;
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::client) struct Pattern {
    stamp: Option<(u64, MapWrap, u64, bool)>,
    pub(super) ground: Vec<Ground>,
    pub(super) variants: Vec<u8>,
    _groups: HashMap<[Ground; 4], Vec<u8>>,
}

impl Pattern {
    pub(super) fn prepare(&mut self, game: &Game, _art: &GroundArt, biome_hills: bool) {
        let wrap = game.sim.map_wrap();
        let seed = game.world_seed();
        let stamp = (seed, wrap, game.sim.view_revision(), biome_hills);
        if self.stamp == Some(stamp) {
            return;
        }
        let mut changed = self.stamp.is_none_or(|(s, w, _, _)| s != seed || w != wrap);
        self.ground.resize(wrap.tile_count(), Ground::Ocean);
        for (i, tile) in self.ground.iter_mut().enumerate() {
            let (x, y) = wrap.position(i);
            let view = game.sim.render_tile_view(x, y);
            let mut next = render_ground(&view);
            // Match the ground exposed through the hill's feathered edge.
            // Legacy themes always use the original terrain underneath.
            if biome_hills
                && view.terrain == Terrain::Hills
                && let Some(soil) = super::super::overlay_choice(game, i).hill_soil
            {
                next = super::ground_of(view.terrain, soil);
            }
            changed |= *tile != next;
            *tile = next;
        }
        self.stamp = Some(stamp);
        if changed {
            self.variants = select(wrap, seed, &self.ground);
        }
    }
}

fn step(w: MapWrap, i: usize, d: usize) -> Option<usize> {
    let (x, y) = w.position(i);
    w.eight_way_neighbor(x, y, d).map(|(a, b)| w.index(a, b))
}

/// The four tiles of the junction stored at its southern tile.
fn corners(w: MapWrap, south: usize) -> Option<[usize; 4]> {
    Some([
        step(w, south, 0)?,
        step(w, south, 1)?,
        south,
        step(w, south, 7)?,
    ])
}

fn select(w: MapWrap, seed: u64, tiles: &[Ground]) -> Vec<u8> {
    let mut variants = vec![0; tiles.len()];
    for (i, slot) in variants
        .iter_mut()
        .enumerate()
        .skip((2 * w.width()) as usize)
    {
        let around = corners(w, i).unwrap();
        let ground = around.map(|j| tiles[j]);
        let (_, y) = w.position(i);
        if super::PolarCap::at(y - 1, w.height()).is_some()
            && ground.into_iter().all(super::is_water)
        {
            continue;
        }
        let count = variant_count(ground);
        let rank = super::initial_rank(seed, i, count);
        *slot = variant_at(ground, rank as u8);
    }
    variants
}
