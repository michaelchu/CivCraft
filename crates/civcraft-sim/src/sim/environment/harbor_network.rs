//! Which water links a civilization's Harbors, as Civ III Conquests rules it.
//!
//! Conquests Civilopedia: Harbors are connected by coastal water from the
//! start, by sea squares after Astronomy (`TECH_Astronomy`), and by ocean
//! squares after Navigation or Magnetism (`TECH_Navigation`,
//! `TECH_Magnetism`). The program adds that the Great Lighthouse opens sea
//! squares, and that every square must be explored, outside the waters of a
//! nation at war with the owner, and free of its ships
//! (docs/civ3-rules-audit/trade.md).

use crate::rules::unit_capabilities::Capability;
use crate::sim::{BARBARIANS, Building, PLAYER_SLOTS, Pact, Simulation, Tech, Terrain};
use std::{cell::Cell, sync::Arc};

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

/// The stamps of what an owner's trade water was last compared with (see
/// `Watched`), and the depth its advances allowed.
#[derive(Clone, Copy, PartialEq)]
struct WaterStamps {
    tier: u8,
    tiles: u64,
    units: u64,
    treaties: u64,
}

/// One owner's trade water and its labelling, kept while the water stands.
#[derive(Clone)]
pub(in crate::sim) struct TradeWater {
    stamps: WaterStamps,
    /// The water open to the owner before any unit blocks it.
    open: Vec<bool>,
    /// The water its trade may cross: what the labels were made from.
    usable: Vec<bool>,
    labels: Arc<[Option<u32>]>,
}

impl Simulation {
    /// The deepest water `owner`'s Harbors may link across: 0 coastal, 1 sea
    /// (Astronomy or the Great Lighthouse), 2 ocean (Navigation or Magnetism).
    pub(in crate::sim) fn harbor_water_tier(&self, owner: usize) -> u8 {
        if self.has_tech(owner, Tech::NAVIGATION) || self.has_tech(owner, Tech::MAGNETISM) {
            2
        } else if self.has_tech(owner, Tech::ASTRONOMY)
            || self.has_active_wonder(owner, Building::LIGHTHOUSE)
        {
            1
        } else {
            0
        }
    }

    /// Labels each water tile usable at `tier` with its connected body of
    /// such water; other tiles get `None`. Two Harbors at this tier are
    /// linked when water beside them shares a label.
    pub(in crate::sim) fn harbor_water_labels(&self, tier: u8) -> Vec<Option<u32>> {
        self.water_labels(|index| {
            harbor_water_tier_of(self.tiles[index].terrain).is_some_and(|needed| needed <= tier)
        })
    }

    /// Whether `owner` and `other` have met and are at war: the land, waters
    /// and cities of `other` are then closed to the owner's trade.
    pub(in crate::sim) fn trade_closed(&self, owner: usize, other: usize) -> bool {
        owner != other && self.contacted_pact(owner, other) == Some(Pact::War)
    }

    /// Like [`Self::harbor_water_labels`], for the water `owner`'s trade may
    /// cross now (`0x58c600-0x58cce0`): deep enough for its advances, explored,
    /// and neither owned nor blockaded by a nation at war with it.
    ///
    /// Every trade network walk that reaches a Harbor asks for these, so the
    /// last labelling for each owner is kept. It is reused only when the tiles
    /// the trade may cross are exactly the ones it was made from, which is
    /// everything the labels depend on.
    pub(in crate::sim) fn trade_water_labels(&self, owner: usize) -> Arc<[Option<u32>]> {
        let tier = self.harbor_water_tier(owner);
        let now = WaterStamps {
            tier,
            tiles: self.tiles.stamp(),
            units: self.units.stamp(),
            treaties: self.diplomacy.relations.stamp(),
        };
        let kept = &self.ai.advisor_cache.trade_water;
        let mut kept = kept.borrow_mut();
        if kept.len() <= owner {
            kept.resize(owner + 1, None);
        }
        // Unchanged stamps settle it at once. A changed one says only that
        // something may have changed: that part is read again and compared.
        let (open, usable) = match &mut kept[owner] {
            Some(water) if water.stamps == now => {
                debug_assert!(water.usable == self.trade_water(owner, tier).1);
                return water.labels.clone();
            }
            Some(water)
                if (water.stamps.tier, water.stamps.tiles, water.stamps.treaties)
                    == (now.tier, now.tiles, now.treaties) =>
            {
                // Only units were touched: the open water stands.
                debug_assert!(water.open == self.open_trade_water(owner, tier));
                let mut usable = water.open.clone();
                self.block_trade_water(owner, &mut usable);
                if usable == water.usable {
                    water.stamps = now;
                    return water.labels.clone();
                }
                (water.open.clone(), usable)
            }
            _ => self.trade_water(owner, tier),
        };
        if let Some(water) = &mut kept[owner]
            && water.usable == usable
        {
            water.open = open;
            water.stamps = now;
            return water.labels.clone();
        }
        let labels: Arc<[Option<u32>]> = self.water_labels(|index| usable[index]).into();
        kept[owner] = Some(TradeWater {
            stamps: now,
            open,
            usable,
            labels: labels.clone(),
        });
        labels
    }

    /// The water open to `owner`'s trade before any unit blocks it, and the
    /// tiles its trade may cross by water now.
    fn trade_water(&self, owner: usize, tier: u8) -> (Vec<bool>, Vec<bool>) {
        let open = self.open_trade_water(owner, tier);
        let mut usable = open.clone();
        self.block_trade_water(owner, &mut usable);
        (open, usable)
    }

    /// Whether each nation closes its waters to `owner`, asked at most once.
    fn waters_closed(&self, owner: usize) -> impl Fn(usize) -> bool + '_ {
        let known: [Cell<Option<bool>>; PLAYER_SLOTS] = std::array::from_fn(|_| Cell::new(None));
        move |other: usize| match known.get(other) {
            Some(slot) => slot.get().unwrap_or_else(|| {
                let answer = self.trade_closed(owner, other);
                slot.set(Some(answer));
                answer
            }),
            None => self.trade_closed(owner, other),
        }
    }

    /// Reads the tiles and the treaties.
    fn open_trade_water(&self, owner: usize, tier: u8) -> Vec<bool> {
        let closed = self.waters_closed(owner);
        self.tiles
            .iter()
            .map(|tile| {
                harbor_water_tier_of(tile.terrain).is_some_and(|needed| needed <= tier)
                    && tile.known_by[owner]
                    && !tile.owner.is_some_and(&closed)
            })
            .collect()
    }

    /// Takes out the open water that a unit blocks. Reads the units and the
    /// treaties.
    fn block_trade_water(&self, owner: usize, usable: &mut [bool]) {
        let closed = self.waters_closed(owner);
        // 0x579cc0 returns the first ordinary combat owner on a tile.
        // A foreign privateer or barbarian is a fallback if none is found.
        // Only tiles still usable matter, and those are all water.
        let mut occupants = std::collections::BTreeMap::new();
        for unit in self.units.iter() {
            let index = self.map_wrap.index(unit.x, unit.y);
            if !usable[index] || !unit.kind.keeps_order() {
                continue;
            }
            let apparent = occupants.entry(index).or_insert(BARBARIANS);
            if *apparent == BARBARIANS
                && (unit.owner == owner
                    || !unit
                        .kind
                        .conquests_rule()
                        .has_capability(Capability::HiddenNationality))
            {
                *apparent = unit.owner;
            }
        }
        for (index, other) in occupants {
            let blocked = if other == BARBARIANS {
                owner != BARBARIANS
            } else {
                closed(other)
            };
            if blocked {
                usable[index] = false;
            }
        }
    }

    fn water_labels(&self, usable: impl Fn(usize) -> bool) -> Vec<Option<u32>> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, UnitKind, offset_native_by_map};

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
            tile.known_by.fill(true);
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
        network_links(game)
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

    /// The resource network links the two Harbor cities of `channel`.
    fn network_links(game: &Simulation) -> bool {
        game.trade_network_joins(&game.cities[0], &game.cities[1])
    }

    #[test]
    fn the_great_lighthouse_opens_the_sea() {
        let mut game = channel(Terrain::Sea, [HUMAN, HUMAN]);
        assert!(!network_links(&game));
        game.cities[0].buildings.push(Building::LIGHTHOUSE);
        assert!(network_links(&game));
    }

    #[test]
    fn a_water_route_must_be_explored() {
        let mut game = channel(Terrain::Coast, [HUMAN, HUMAN]);
        assert!(network_links(&game));
        let (x, y) = offset_native_by_map(game.cities[0].x, game.cities[0].y, 2, 0);
        game.tile_mut(x, y).known_by.set(HUMAN, false);
        assert!(!network_links(&game));
    }

    #[test]
    fn water_labels_are_kept_until_the_water_trade_may_cross_changes() {
        let mut game = channel(Terrain::Coast, [HUMAN, HUMAN]);
        let first = game.trade_water_labels(HUMAN);
        assert!(Arc::ptr_eq(&first, &game.trade_water_labels(HUMAN)));

        let (x, y) = offset_native_by_map(game.cities[0].x, game.cities[0].y, 2, 0);
        let blocked = game.map_wrap.index(x, y);
        assert!(first[blocked].is_some());
        game.spawn_unit(BARBARIANS, UnitKind::Galley, x, y);
        let second = game.trade_water_labels(HUMAN);
        assert!(second[blocked].is_none());
        // A copy of the game checks the water for itself.
        let mut copy = game.clone();
        copy.units.clear();
        assert!(copy.trade_water_labels(HUMAN)[blocked].is_some());
        assert!(game.trade_water_labels(HUMAN)[blocked].is_none());
    }

    #[test]
    fn foreign_privateers_and_barbarians_block_the_sea_without_a_declared_war() {
        for (owner, kind, open) in [
            (BARBARIANS, UnitKind::Galley, false),
            (1, UnitKind::Privateer, false),
            (HUMAN, UnitKind::Privateer, true),
        ] {
            let mut game = channel(Terrain::Coast, [HUMAN, HUMAN]);
            game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 1, [0; 2]);
            let (x, y) = offset_native_by_map(game.cities[0].x, game.cities[0].y, 2, 0);
            game.spawn_unit(owner, kind, x, y);
            assert_eq!(network_links(&game), open);
            if owner == 1 {
                game.spawn_unit(1, UnitKind::Galley, x, y);
                assert!(network_links(&game));
            }
        }
    }

    #[test]
    fn only_an_enemy_closes_waters_or_blockades() {
        for pact in [Pact::Peace, Pact::War] {
            let mut game = channel(Terrain::Coast, [HUMAN, HUMAN]);
            game.set_scenario_diplomacy(HUMAN, 1, pact, 1, [0; 2]);
            let (x, y) = offset_native_by_map(game.cities[0].x, game.cities[0].y, 2, 0);
            let open = pact == Pact::Peace;

            game.tile_mut(x, y).owner = Some(1);
            assert_eq!(network_links(&game), open, "waters, {pact:?}");
            game.tile_mut(x, y).owner = None;
            assert!(network_links(&game));

            let ship = game.spawn_unit(1, UnitKind::Galley, x, y);
            assert_eq!(network_links(&game), open, "blockade, {pact:?}");
            game.units.retain(|unit| unit.id != ship);
            assert!(network_links(&game));
        }
    }

    #[test]
    fn peaceful_land_and_harbors_are_links_and_enemy_ones_are_not() {
        for pact in [Pact::Peace, Pact::War] {
            let mut game = channel(Terrain::Coast, [HUMAN, 1]);
            game.set_scenario_diplomacy(HUMAN, 1, pact, 1, [0; 2]);
            assert_eq!(network_links(&game), pact == Pact::Peace);
            // A road from the foreign Harbor city to a third city of ours.
            let mut at = (game.cities[1].x, game.cities[1].y);
            for _ in 0..4 {
                at = offset_native_by_map(at.0, at.1, 1, 0);
                let tile = game.tile_mut(at.0, at.1);
                tile.road = true;
                tile.owner = Some(1);
            }
            game.create_city(HUMAN, at.0, at.1);
            assert_eq!(
                game.trade_network_joins(&game.cities[0], &game.cities[2]),
                pact == Pact::Peace
            );
        }
    }
}
