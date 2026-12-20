//! Stable subsequences of the projected tiles, built while queuing ground.
//! The map layer table still controls the order in which these passes run.
use super::super::{
    Terrain,
    map_layers::{MAP_LAYERS, MapLayer},
};
use super::cache::TileArt;
use crate::sim::Base;

#[derive(Default)]
pub(super) struct Passes {
    indices: [Vec<usize>; MAP_LAYERS.len()],
    pub foreground: Vec<usize>,
}

pub(super) fn terrain_layer(terrain: Terrain) -> MapLayer {
    match terrain {
        Terrain::Forest
        | Terrain::Jungle
        | Terrain::Hills
        | Terrain::Mountains
        | Terrain::Volcano => MapLayer::RaisedTerrain,
        _ => MapLayer::Terrain,
    }
}

impl Passes {
    pub fn clear(&mut self) {
        for pass in &mut self.indices {
            pass.clear();
        }
        self.foreground.clear();
    }

    pub fn tiles(&self, layer: MapLayer) -> &[usize] {
        &self.indices[layer as usize]
    }

    pub fn visits(&self) -> usize {
        self.indices.iter().map(Vec::len).sum()
    }

    pub fn push(&mut self, index: usize, art: &TileArt, city: bool, snapshot: bool) {
        let mut add = |layer: MapLayer| self.indices[layer as usize].push(index);
        // Border contours extend under fog. Playback can restore a border
        // that doesn't exist on the current map.
        if (snapshot && art.ground.is_some())
            || art.border.is_some_and(super::map::Border::has_edges)
        {
            add(MapLayer::Grid);
        }
        let tile = art.tile;
        if tile.visible && tile.base.is_some_and(Base::has_fortress) {
            self.foreground.push(index);
        }
        if !tile.seen {
            return;
        }
        add(terrain_layer(tile.terrain));
        if art.river.is_some() {
            add(MapLayer::Deltas);
        }
        if art.river.is_some() || (tile.irrigation && !city) {
            add(MapLayer::Water);
        }
        if tile.road || tile.railroad {
            add(MapLayer::Roads);
        }
        if tile.mine || tile.smoking || (tile.ruins.is_some() && !city) || tile.colony || tile.hut {
            add(MapLayer::Special1);
        }
        if matches!(
            tile.base,
            Some(Base::Airfield | Base::RadarTower | Base::Outpost)
        ) {
            add(MapLayer::Airfields);
        }
        if tile.craters || tile.pollution || tile.fallout {
            add(MapLayer::Contamination);
        }
        if tile.resource.is_some() {
            add(MapLayer::Resources);
        }
        if city {
            add(MapLayer::City);
        }
        if !tile.visible && tile.base.is_some_and(Base::has_fortress) {
            add(MapLayer::Special2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Game;

    #[test]
    fn revealed_map_skips_empty_layer_visits() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.sim.review_fixture().reveal_all_tiles();
        let wrap = game.sim.map_wrap();
        let cities: std::collections::HashSet<_> = game
            .sim
            .rendered_city_views()
            .into_iter()
            .map(|c| (c.x, c.y))
            .collect();
        let mut passes = Passes::default();
        for index in 0..wrap.tile_count() {
            let (x, y) = wrap.position(index);
            let art = TileArt::new(&game, x, y, true);
            passes.push(index, &art, cities.contains(&(x, y)), false);
        }
        let dense = (MAP_LAYERS.len() - 1) * wrap.tile_count();
        eprintln!("Revealed map layer visits: {} of {dense}", passes.visits());
        assert!(passes.visits() < dense / 2);
        assert_eq!(
            passes.tiles(MapLayer::Terrain).len() + passes.tiles(MapLayer::RaisedTerrain).len(),
            wrap.tile_count()
        );
    }

    #[test]
    fn passes_keep_order_and_split_remembered_defenses_from_foreground() {
        let game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let mut art = TileArt::new(&game, 0, 0, true);
        art.tile.seen = true;
        art.tile.visible = true;
        art.tile.terrain = Terrain::Hills;
        art.tile.base = Some(Base::Fortress);
        art.tile.railroad = true;
        art.tile.fallout = true;
        art.tile.road = false;
        let mut passes = Passes::default();
        passes.push(0, &art, true, false);
        art.tile.visible = false;
        art.tile.terrain = Terrain::Grassland;
        art.tile.railroad = false;
        art.tile.fallout = false;
        art.tile.pollution = false;
        art.tile.craters = false;
        passes.push(1, &art, false, false);
        art.tile.base = Some(Base::Outpost);
        art.tile.road = true;
        passes.push(2, &art, true, false);
        assert_eq!(passes.tiles(MapLayer::RaisedTerrain), [0]);
        assert_eq!(passes.tiles(MapLayer::Terrain), [1, 2]);
        assert_eq!(passes.tiles(MapLayer::Roads), [0, 2]);
        assert_eq!(passes.tiles(MapLayer::City), [0, 2]);
        assert_eq!(passes.tiles(MapLayer::Contamination), [0]);
        assert_eq!(passes.tiles(MapLayer::Airfields), [2]);
        assert_eq!(passes.tiles(MapLayer::Special2), [1]);
        assert_eq!(passes.foreground, [0]);
        let capacity = passes.indices[MapLayer::Roads as usize].capacity();
        passes.clear();
        assert_eq!(passes.visits(), 0);
        assert!(passes.foreground.is_empty());
        assert_eq!(
            passes.indices[MapLayer::Roads as usize].capacity(),
            capacity
        );
    }

    #[test]
    fn unseen_fringe_still_accepts_snapshot_borders() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.sim.review_fixture().reveal_all_tiles();
        let mut art = TileArt::new(&game, 0, 0, true);
        art.border = None;
        art.tile.seen = false;
        art.tile.visible = false;
        let mut passes = Passes::default();
        passes.push(0, &art, true, false);
        passes.push(1, &art, true, true);
        assert_eq!(passes.tiles(MapLayer::Grid), [1]);
        assert_eq!(passes.visits(), 1);
    }
}
