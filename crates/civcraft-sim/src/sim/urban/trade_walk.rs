//! A city's trade network walk, kept until what it reads changes.
//!
//! Mood, corruption and production ask for the same networks many times a
//! turn. Roads, borders, buildings and treaties are written in hundreds of
//! places, so no single write is counted. Instead [`TradeLinks`] holds
//! everything a walk reads, the walk is worked out from it alone, and a kept
//! walk is used again only while the owner's links are equal to those it was
//! made from.
//!
//! The tiles, cities and treaties are `Watched`: while their stamps are the
//! ones the links were last compared at, nothing can have changed and the
//! comparison is skipped. A changed stamp only brings the comparison back.
//! Debug builds make it anyway and assert that it agrees. Water is checked
//! the same way by `trade_water_labels`.

use crate::sim::{Building, City, PLAYER_SLOTS, Simulation, Tile};
use crate::world::topology::MapWrap;
use std::{cell::Cell, collections::BTreeMap, ops::ControlFlow, sync::Arc};

type WaterLabels = Arc<[Option<u32>]>;

/// Everything a walk for one owner reads, apart from the water.
#[derive(Clone, PartialEq)]
pub(in crate::sim) struct TradeLinks {
    /// Tiles with a road on land that is not closed to the owner.
    road: Vec<bool>,
    /// Every city, in list order.
    cities: Vec<LinkCity>,
}

#[derive(Clone, Copy, PartialEq)]
struct LinkCity {
    tile: u32,
    /// Its nation is not at war with the owner; nothing else is read of a
    /// city that is.
    open: bool,
    own: bool,
    harbor: bool,
    airport: bool,
    /// The owner has explored its tile, so its Airport is a link.
    explored: bool,
}

/// One walk: the tiles in the order reached, each with whether one of the
/// owner's cities stands on it.
#[derive(Clone)]
struct TradeWalk {
    order: Arc<[(u32, bool)]>,
    reached: Arc<[bool]>,
    /// The water labels it read, if it came to a Harbor.
    water: Option<WaterLabels>,
}

/// The stamps of the tiles, cities and treaties, see `Watched`.
#[derive(Clone, Copy, PartialEq)]
struct LinkStamps {
    tiles: u64,
    cities: u64,
    treaties: u64,
}

/// The walks kept for one owner, by starting tile.
#[derive(Clone)]
pub(in crate::sim) struct OwnerWalks {
    links: Arc<TradeLinks>,
    /// The stamps of what the links were last compared with.
    stamps: LinkStamps,
    walks: BTreeMap<u32, TradeWalk>,
}

/// More starting tiles than a nation has cities are hypothetical sites; past
/// this many the owner's walks start again.
const KEPT_WALKS: usize = 256;

impl Simulation {
    /// What `owner`'s trade network walks read now.
    fn trade_links(&self, owner: usize) -> TradeLinks {
        TradeLinks {
            road: self.trade_roads(owner),
            cities: self.trade_link_cities(owner),
        }
    }

    /// Whether each nation's land and cities are open to `owner`'s trade,
    /// looking each up in the treaty table once.
    fn trade_open(&self, owner: usize) -> impl Fn(usize) -> bool + '_ {
        let known: [Cell<Option<bool>>; PLAYER_SLOTS] = std::array::from_fn(|_| Cell::new(None));
        move |other: usize| match known.get(other) {
            Some(slot) => slot.get().unwrap_or_else(|| {
                let answer = !self.trade_closed(owner, other);
                slot.set(Some(answer));
                answer
            }),
            None => !self.trade_closed(owner, other),
        }
    }

    /// Reads the tiles and the treaties.
    fn trade_roads(&self, owner: usize) -> Vec<bool> {
        let open = self.trade_open(owner);
        self.tiles
            .iter()
            .map(|tile| tile.road && tile.owner.is_none_or(&open))
            .collect()
    }

    /// Reads the cities, the tiles and the treaties.
    fn trade_link_cities(&self, owner: usize) -> Vec<LinkCity> {
        let open = self.trade_open(owner);
        self.cities
            .iter()
            .map(|city| {
                let index = self.map_wrap.index(city.x, city.y);
                let open = open(city.owner);
                LinkCity {
                    tile: index as u32,
                    open,
                    own: open && city.owner == owner,
                    harbor: open && city.has_building(Building::HARBOR),
                    airport: open && city.has_building(Building::AIRPORT),
                    explored: open && self.tiles[index].known_by[owner],
                }
            })
            .collect()
    }

    /// The stamps of everything [`Self::trade_links`] reads.
    fn trade_link_stamps(&self) -> LinkStamps {
        LinkStamps {
            tiles: self.tiles.stamp(),
            cities: self.cities.stamp(),
            treaties: self.diplomacy.relations.stamp(),
        }
    }

    /// The owner's links if the kept ones no longer stand, else `None`.
    /// Unchanged stamps settle it at once; a changed one says only that
    /// something may have changed, so that part is read again and compared.
    fn changed_trade_links(&self, owner: usize, kept: &mut OwnerWalks) -> Option<TradeLinks> {
        let now = self.trade_link_stamps();
        if kept.stamps == now {
            debug_assert!(*kept.links == self.trade_links(owner));
            return None;
        }
        let links = if (kept.stamps.tiles, kept.stamps.treaties) == (now.tiles, now.treaties) {
            // Only the cities were touched; the roads stand.
            let cities = self.trade_link_cities(owner);
            if cities == kept.links.cities {
                debug_assert!(kept.links.road == self.trade_roads(owner));
                kept.stamps = now;
                return None;
            }
            TradeLinks {
                road: kept.links.road.clone(),
                cities,
            }
        } else {
            self.trade_links(owner)
        };
        if *kept.links == links {
            kept.stamps = now;
            return None;
        }
        Some(links)
    }

    /// Breadth-first walk of a city's trade network, as its owner sees it
    /// (`0x58a680`): roads on any land but that of a nation at war with the
    /// owner, jumping between Harbors on water its trade may cross (see
    /// `harbor_network`) and between Airports on explored tiles. Cities of
    /// nations not at war with it are links too. `visit` gets each reached
    /// tile in the order of the walk, whether one of the owner's cities
    /// stands on it, and may stop early. Returns every tile of the network,
    /// indexed by `map_wrap.index`, also when `visit` stopped.
    pub(super) fn walk_resource_network(
        &self,
        city: &City,
        mut visit: impl FnMut(i32, i32, &Tile, bool) -> ControlFlow<()>,
    ) -> Arc<[bool]> {
        let walk = self.trade_walk(city);
        for &(index, own) in walk.order.iter() {
            let index = index as usize;
            let (x, y) = self.map_wrap.position(index);
            if visit(x, y, &self.tiles[index], own).is_break() {
                break;
            }
        }
        walk.reached
    }

    fn trade_walk(&self, city: &City) -> TradeWalk {
        let owner = city.owner;
        let start = self.map_wrap.index(city.x, city.y) as u32;
        let cache = &self.ai.advisor_cache;
        let kept = &cache.trade_walks;
        // Readers that hold the game still ask for many walks. The first in
        // such a scope checks the owner's links and water; the rest trust it.
        let scope = cache.read_only_scope().then(|| cache.memos());
        let checked = scope.and_then(|memos| memos.trade_checked(owner));
        let (links, found) = {
            let mut kept = kept.borrow_mut();
            if kept.len() <= owner {
                kept.resize(owner + 1, None);
            }
            let slot = &mut kept[owner];
            // A scope that checked vouches for the kept links; otherwise
            // they are compared with the game as it stands.
            let changed = match slot {
                Some(walks) if checked.is_some() => None,
                Some(walks) => self.changed_trade_links(owner, walks),
                None => Some(self.trade_links(owner)),
            };
            match (slot, changed) {
                (Some(walks), None) => (walks.links.clone(), walks.walks.get(&start).cloned()),
                (slot, links) => {
                    let links = Arc::new(links.unwrap_or_else(|| self.trade_links(owner)));
                    *slot = Some(OwnerWalks {
                        links: links.clone(),
                        stamps: self.trade_link_stamps(),
                        walks: BTreeMap::new(),
                    });
                    (links, None)
                }
            }
        };
        let seen_water = Cell::new(checked.flatten());
        let water = || {
            let labels = seen_water
                .take()
                .unwrap_or_else(|| self.trade_water_labels(owner));
            seen_water.set(Some(labels.clone()));
            labels
        };
        let walk = match found {
            Some(walk)
                if walk
                    .water
                    .as_ref()
                    .is_none_or(|labels| Arc::ptr_eq(labels, &water())) =>
            {
                walk
            }
            _ => {
                let walk = walk_links(&links, self.map_wrap, start, water);
                // Labelling the water does not touch these walks, but check
                // rather than rely on it.
                if let Some(Some(walks)) = kept.borrow_mut().get_mut(owner)
                    && Arc::ptr_eq(&walks.links, &links)
                {
                    if walks.walks.len() >= KEPT_WALKS {
                        walks.walks.clear();
                    }
                    walks.walks.insert(start, walk.clone());
                }
                walk
            }
        };
        if let Some(memos) = scope {
            memos.remember_trade_checked(owner, seen_water.take());
        }
        walk
    }
}

/// The walk from `start`, from `links` and the water alone.
fn walk_links(
    links: &TradeLinks,
    map: MapWrap,
    start: u32,
    water: impl Fn() -> WaterLabels,
) -> TradeWalk {
    // Which city stands on each tile. City tiles are unique; filling in
    // reverse keeps the first of the list should two ever share one.
    const NO_CITY: u32 = u32::MAX;
    let mut city_on = vec![NO_CITY; links.road.len()];
    for (slot, city) in links.cities.iter().enumerate().rev() {
        city_on[city.tile as usize] = slot as u32;
    }
    let mut reached = vec![false; links.road.len()];
    let mut order = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    reached[start as usize] = true;
    queue.push_back(start);

    // Harbor links depend on which water bodies the owner may cross. The
    // water is labelled at the first Harbor reached; each body expands once.
    let mut labels: Option<WaterLabels> = None;
    let mut expanded_water: Vec<u32> = Vec::new();
    let mut air_network_expanded = false;
    let beside = |labels: &WaterLabels, tile: u32, body: u32| {
        let (x, y) = map.position(tile as usize);
        map.eight_way_neighbors(x, y)
            .any(|(nx, ny)| labels[map.index(nx, ny)] == Some(body))
    };
    while let Some(here) = queue.pop_front() {
        let hub = links
            .cities
            .get(city_on[here as usize] as usize)
            .filter(|city| city.open);
        order.push((here, hub.is_some_and(|hub| hub.own)));
        let (x, y) = map.position(here as usize);
        if let Some(hub) = hub {
            if hub.harbor {
                let labels = labels.get_or_insert_with(&water);
                let labels = &*labels;
                let mut bodies: Vec<u32> = map
                    .eight_way_neighbors(x, y)
                    .filter_map(|(nx, ny)| labels[map.index(nx, ny)])
                    .collect();
                bodies.sort_unstable();
                bodies.dedup();
                for body in bodies {
                    if expanded_water.contains(&body) {
                        continue;
                    }
                    expanded_water.push(body);
                    for peer in links
                        .cities
                        .iter()
                        .filter(|peer| peer.harbor && beside(labels, peer.tile, body))
                    {
                        if !reached[peer.tile as usize] {
                            reached[peer.tile as usize] = true;
                            queue.push_back(peer.tile);
                        }
                    }
                }
            }
            if !air_network_expanded && hub.airport {
                air_network_expanded = true;
                for peer in links
                    .cities
                    .iter()
                    .filter(|peer| peer.airport && peer.explored)
                {
                    if !reached[peer.tile as usize] {
                        reached[peer.tile as usize] = true;
                        queue.push_back(peer.tile);
                    }
                }
            }
        }
        for (nx, ny) in map.eight_way_neighbors(x, y) {
            let next = map.index(nx, ny);
            if links.road[next] && !reached[next] {
                reached[next] = true;
                queue.push_back(next as u32);
            }
        }
    }
    TradeWalk {
        order: order.into(),
        reached: reached.into(),
        water: labels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Pact, Terrain, offset_native_by_map};

    /// Two of our cities three tiles apart on bare land, and the tiles
    /// between them.
    fn two_cities() -> (Simulation, Vec<(i32, i32)>) {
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
        let first = (10, 20);
        let between: Vec<_> = (1..=3)
            .map(|step| offset_native_by_map(first.0, first.1, step, 0))
            .collect();
        let second = offset_native_by_map(first.0, first.1, 4, 0);
        game.create_city(HUMAN, first.0, first.1);
        game.create_city(HUMAN, second.0, second.1);
        (game, between)
    }

    fn network(game: &Simulation) -> Arc<[bool]> {
        game.walk_resource_network(&game.cities[0], |_, _, _, _| ControlFlow::Continue(()))
    }

    fn joined(game: &Simulation) -> bool {
        let far = &game.cities[1];
        network(game)[game.map_wrap.index(far.x, far.y)]
    }

    #[test]
    fn a_walk_is_kept_while_its_links_stand_and_made_again_when_they_change() {
        let (mut game, between) = two_cities();
        assert!(!joined(&game));
        assert!(Arc::ptr_eq(&network(&game), &network(&game)));

        for &(x, y) in &between {
            game.tile_mut(x, y).road = true;
        }
        assert!(joined(&game));
        let kept = network(&game);
        // What a walk does not read leaves it alone.
        game.tile_mut(between[1].0, between[1].1).irrigation = true;
        game.cities[1].size += 1;
        assert!(Arc::ptr_eq(&kept, &network(&game)));

        // Enemy land closes the road, and peace opens it again.
        game.tile_mut(between[1].0, between[1].1).owner = Some(1);
        game.set_scenario_diplomacy(HUMAN, 1, Pact::War, 1, [0; 2]);
        assert!(!joined(&game));
        game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 1, [0; 2]);
        assert!(joined(&game));

        game.tile_mut(between[0].0, between[0].1).road = false;
        assert!(!joined(&game));
        for city in &mut game.cities {
            city.buildings.push(Building::AIRPORT);
        }
        assert!(joined(&game));
        let far = (game.cities[1].x, game.cities[1].y);
        game.tile_mut(far.0, far.1).known_by.set(HUMAN, false);
        assert!(!joined(&game));
    }

    #[test]
    fn a_walk_is_kept_for_each_owner_and_start_and_stops_when_told() {
        let (mut game, between) = two_cities();
        for &(x, y) in &between {
            game.tile_mut(x, y).road = true;
        }
        let from_first = network(&game);
        let from_second =
            game.walk_resource_network(&game.cities[1], |_, _, _, _| ControlFlow::Continue(()));
        assert!(!Arc::ptr_eq(&from_first, &from_second));
        assert_eq!(from_first, from_second);
        assert!(Arc::ptr_eq(&from_first, &network(&game)));

        let mut visited = Vec::new();
        game.walk_resource_network(&game.cities[0], |x, y, _, own| {
            visited.push(((x, y), own));
            if visited.len() == 2 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        let first = (game.cities[0].x, game.cities[0].y);
        assert_eq!(visited, [(first, true), (between[0], false)]);

        // A copy of the game checks its own links.
        let mut copy = game.clone();
        copy.tile_mut(between[1].0, between[1].1).road = false;
        assert!(!joined(&copy));
        assert!(joined(&game));
    }
}
