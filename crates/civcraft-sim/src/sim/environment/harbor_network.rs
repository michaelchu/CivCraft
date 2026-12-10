//! Which water links a civilization's Harbors, as Civ III Conquests rules it.
//!
//! Conquests Civilopedia: Harbors are connected by coastal water from the
//! start, by sea squares after Astronomy (`TECH_Astronomy`), and by ocean
//! squares after Navigation or Magnetism (`TECH_Navigation`,
//! `TECH_Magnetism`).

use crate::sim::{Simulation, Tech, Terrain};

/// The number of water tiers: coastal, sea and ocean.
pub(in crate::sim) const HARBOR_WATER_TIERS: u8 = 3;

/// The lowest tier whose Harbors may link across `terrain`, or `None` for
/// land.
pub(in crate::sim) fn harbor_water_tier_of(terrain: Terrain) -> Option<u8> {
    match terrain {
        Terrain::Coast | Terrain::Lake => Some(0),
        Terrain::Sea => Some(1),
        Terrain::Ocean => Some(2),
        _ => None,
    }
}

impl Simulation {
    /// The deepest water `owner`'s Harbors may link across: 0 coastal, 1 sea
    /// (Astronomy), 2 ocean (Navigation or Magnetism).
    pub(in crate::sim) fn harbor_water_tier(&self, owner: usize) -> u8 {
        if self.has_tech(owner, Tech::NAVIGATION) || self.has_tech(owner, Tech::MAGNETISM) {
            2
        } else if self.has_tech(owner, Tech::ASTRONOMY) {
            1
        } else {
            0
        }
    }

    /// Labels each water tile usable at `tier` with its connected body of
    /// such water; other tiles get `None`. Two Harbors at this tier are
    /// linked when water beside them shares a label.
    pub(in crate::sim) fn harbor_water_labels(&self, tier: u8) -> Vec<Option<u32>> {
        let usable = |index: usize| {
            harbor_water_tier_of(self.tiles[index].terrain).is_some_and(|needed| needed <= tier)
        };
        let mut labels = vec![None; self.tiles.len()];
        let mut next = 0;
        let mut queue = Vec::new();
        for start in 0..self.tiles.len() {
            if labels[start].is_some() || !usable(start) {
                continue;
            }
            labels[start] = Some(next);
            queue.push(start);
            while let Some(index) = queue.pop() {
                let (x, y) = self.map_wrap.position(index);
                for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                    let neighbor = self.map_wrap.index(nx, ny);
                    if labels[neighbor].is_none() && usable(neighbor) {
                        labels[neighbor] = Some(next);
                        queue.push(neighbor);
                    }
                }
            }
            next += 1;
        }
        labels
    }

    /// The labels of the water beside a city, at the tier `labels` was made
    /// for.
    pub(in crate::sim) fn harbor_water_labels_beside(
        &self,
        labels: &[Option<u32>],
        x: i32,
        y: i32,
    ) -> Vec<u32> {
        let mut beside: Vec<u32> = self
            .map_wrap
            .eight_way_neighbors(x, y)
            .filter_map(|(nx, ny)| labels[self.map_wrap.index(nx, ny)])
            .collect();
        beside.sort_unstable();
        beside.dedup();
        beside
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Building, HUMAN, offset_native_by_map};

    /// Two `owner` cities with Harbors, joined only by a three-tile channel
    /// of `water`; every other tile is land.
    fn channel(water: Terrain, owners: [usize; 2]) -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Grassland;
            tile.road = false;
            tile.railroad = false;
            tile.resource = None;
            tile.owner = None;
        }
        let mut at = (10, 20);
        let first = at;
        for _ in 0..3 {
            at = offset_native_by_map(at.0, at.1, 1, 0);
            game.tile_mut(at.0, at.1).terrain = water;
        }
        let second = offset_native_by_map(at.0, at.1, 1, 0);
        game.create_city(owners[0], first.0, first.1);
        game.create_city(owners[1], second.0, second.1);
        for city in &mut game.cities {
            city.buildings.push(Building::HARBOR);
        }
        game
    }

    fn harbors_linked(game: &Simulation) -> bool {
        let components = game.connected_trade_city_components();
        components[&game.cities[0].id] == components[&game.cities[1].id]
    }

    #[test]
    fn harbors_cross_coast_at_once_sea_after_astronomy_and_ocean_after_navigation() {
        let owners = [HUMAN, HUMAN];
        assert!(harbors_linked(&channel(Terrain::Coast, owners)));
        assert!(harbors_linked(&channel(Terrain::Lake, owners)));

        let mut sea = channel(Terrain::Sea, owners);
        assert!(!harbors_linked(&sea));
        sea.players[HUMAN].known.push(Tech::ASTRONOMY);
        assert!(harbors_linked(&sea));

        for crossing in [Tech::NAVIGATION, Tech::MAGNETISM] {
            let mut ocean = channel(Terrain::Ocean, owners);
            ocean.players[HUMAN].known.push(Tech::ASTRONOMY);
            assert!(!harbors_linked(&ocean));
            ocean.players[HUMAN].known.push(crossing);
            assert!(harbors_linked(&ocean));
        }
    }

    #[test]
    fn a_water_route_needs_the_tech_on_both_sides() {
        let mut sea = channel(Terrain::Sea, [HUMAN, 1]);
        sea.players[HUMAN].known.push(Tech::ASTRONOMY);
        assert!(!harbors_linked(&sea));
        sea.players[1].known.push(Tech::ASTRONOMY);
        assert!(harbors_linked(&sea));
    }

    #[test]
    fn resource_network_harbors_follow_the_same_water() {
        let mut game = channel(Terrain::Sea, [HUMAN, HUMAN]);
        game.players[HUMAN].known.push(Tech::REFINING);
        let (x, y) = (game.cities[1].x, game.cities[1].y);
        game.tile_mut(x, y).terrain = Terrain::Desert;
        game.tile_mut(x, y).resource = Some(crate::world::Resource::Oil);
        assert!(!game.resource_connected_to_city(&game.cities[0], crate::world::Resource::Oil));
        game.players[HUMAN].known.push(Tech::ASTRONOMY);
        assert!(game.resource_connected_to_city(&game.cities[0], crate::world::Resource::Oil));
    }
}
