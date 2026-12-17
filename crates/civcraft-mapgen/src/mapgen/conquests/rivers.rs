//! Rivers along the edges of tiles, grown inland from their mouths
//! (`0x6003d0`). They fork, never join, and end in a mountain.
use super::{Land, set};
use crate::mapgen::grid::step;
use crate::world::city_site::nearby_offset;
use crate::world::{Terrain, TerrainBase};

/// The way a river grows, and the sides of a tile: NE, SE, SW and NW.
const WAYS: [(i32, i32); 4] = [(1, -1), (1, 1), (-1, 1), (-1, -1)];
/// The four tiles round a corner, the first one north of it.
const CORNER: [(i32, i32); 4] = [(0, 0), (-1, 1), (1, 1), (0, 2)];
/// A river ends at this length.
const LONGEST: i32 = 21;
/// A river that can go no farther is kept if it has this many edges.
const SHORTEST: i32 = 5;
const MOST_MOUTHS: usize = 256;

/// The tip of a growing river. An edge lies halfway between two tiles, so its
/// place counts in halves of a tile's columns and rows.
#[derive(Clone, Copy)]
struct Tip {
    place: (i32, i32),
    way: usize,
    /// Edges behind it.
    length: i32,
    /// Edges since it last forked in two.
    unforked: i32,
    /// Right turns less left turns.
    turns: i32,
    /// Edges in a row without a turn.
    straight: i32,
}

fn ahead((x, y): (i32, i32), way: usize, steps: i32) -> (i32, i32) {
    (x + steps * WAYS[way].0, y + steps * WAYS[way].1)
}

/// The two ways that lie across `way`.
fn across(way: usize) -> usize {
    (way + 1) % 2
}

impl Land<'_> {
    /// The tile at a column and row, going round the map.
    fn tile_round(&self, (x, y): (i32, i32)) -> Option<usize> {
        let (width, height) = self.size();
        (0..height)
            .contains(&y)
            .then(|| self.g.wrap.index(x.rem_euclid(width) / 2, y))
    }

    /// The tile that a place in halves falls on. Rivers do not go round.
    fn tile_at(&self, (x, y): (i32, i32)) -> Option<usize> {
        let ((x, y), (width, height)) = ((x / 2, y / 2), self.size());
        ((0..width).contains(&x) && (0..height).contains(&y)).then(|| self.g.wrap.index(x / 2, y))
    }

    pub(super) fn add_rivers(&mut self) {
        for mouth in self.mouths() {
            let (x, y) = self.place(mouth);
            let round = CORNER.map(|(dx, dy)| self.tile_round((x + dx, y + dy)));
            let wet = round.map(|tile| tile.is_some_and(|tile| self.is_water(tile)));
            // The first edge lies between the two tiles of land. Across the
            // map's seam the middle of their columns is half a map away, and
            // there the river starts inland (`0x600d2b`).
            let place = round
                .into_iter()
                .flatten()
                .filter(|&tile| !self.is_water(tile))
                .map(|tile| self.place(tile))
                .fold((0, 0), |sum, (x, y)| (sum.0 + x, sum.1 + y));
            let way = match (wet[0], wet[1]) {
                (true, true) => 1,
                (true, false) => 2,
                (false, true) => 0,
                (false, false) => 3,
            };
            self.grow(Tip {
                place,
                way,
                length: 0,
                unforked: 0,
                turns: 0,
                straight: 0,
            });
        }
        self.flood_corners();
        for tile in &mut self.tiles {
            tile.river = tile.river_edges != 0 && !tile.terrain.is_water();
        }
    }

    /// How many mouths each landmass and body of water may have: the ranks
    /// from the first number up to the second.
    fn shares(&self) -> Vec<(usize, usize)> {
        let count = self.masses.count();
        let sizes: Vec<_> = (0..count).map(|mass| self.masses.size(mass)).collect();
        let mut shares: Vec<_> = sizes.iter().map(|&size| usize::from(size >= 37)).collect();
        let slots = (self.tiles.len() * 3 / 200).min(MOST_MOUTHS);
        let mut left = slots.saturating_sub(shares.iter().sum());
        let mut tiles: usize = sizes.iter().sum();
        for mass in (1..count).rev() {
            let share = sizes[mass] * left / tiles;
            shares[mass] += share;
            left -= share;
            tiles -= sizes[mass];
        }
        shares[0] += left;
        // The first mass without a share ends the running total, so the waters
        // after it begin again and contend for the ranks of the land.
        for mass in 1..count {
            if shares[mass] == 0 {
                break;
            }
            shares[mass] += shares[mass - 1];
        }
        (0..count)
            .map(|mass| {
                (
                    mass.checked_sub(1).map_or(0, |last| shares[last]),
                    shares[mass],
                )
            })
            .collect()
    }

    /// The north tile of each mouth, the latest ones first within a landmass.
    fn mouths(&self) -> Vec<usize> {
        let shares = self.shares();
        let mut ranks = [(0, 0); MOST_MOUTHS];
        let (width, _) = self.size();
        for tile in self.rng(0x87b01).shuffled(self.tiles.len()) {
            let (first, end) = shares[self.masses.of(tile)];
            let (x, y) = self.place(tile);
            let round = CORNER.map(|(dx, dy)| self.tile_round((x + dx, y + dy)));
            if end == 0 || round.contains(&None) {
                continue;
            }
            let wet = round.map(|tile| tile.is_some_and(|tile| self.is_water(tile)));
            if wet.into_iter().filter(|&wet| wet).count() != 2 || wet[0] == wet[3] {
                continue;
            }
            let worth = self.mouth_worth(tile);
            // Civ III puts a mouth one rank below the one it beats, so the first
            // rank stays empty and the order has little to do with worth.
            let beaten = (first..end).find(|&rank| worth > ranks[rank].0);
            let Some(rank) = beaten.map(|rank| rank + 1).filter(|&rank| rank < end) else {
                continue;
            };
            let near = |&(_, other): &(i32, usize)| {
                let (a, b) = self.place(other);
                let dx = (x - a).abs();
                (dx.min(width - dx) + (y - b).abs()) / 2 <= 3
            };
            if ranks[first..end].iter().any(near) {
                continue;
            }
            ranks[rank..end].rotate_right(1);
            ranks[rank] = (worth, tile);
        }
        // Tile 0 stands for an empty rank.
        let mouths = ranks.into_iter().map(|(_, tile)| tile);
        mouths.filter(|&tile| tile != 0).collect()
    }

    /// Land within five steps, with more for wet land close by.
    fn mouth_worth(&self, mouth: usize) -> i32 {
        let close = self.g.within(mouth, 5);
        close
            .filter(|&tile| self.masses.of(tile) == self.masses.of(mouth))
            .map(|tile| {
                let [two, one, here] = match self.tiles[tile].terrain {
                    terrain if terrain.is_water() => [0, 0, 0],
                    Terrain::FloodPlains => [0, 0, 0],
                    Terrain::Jungle => [16, 32, 64],
                    Terrain::Marsh => [32, 64, 64],
                    _ => [8, 16, 32],
                };
                8 + match self.g.distance(mouth, tile) {
                    0 => two + one + here,
                    1 => two + one,
                    2 => two,
                    _ => 0,
                }
            })
            .sum()
    }

    /// Draws or wipes one edge, on both its tiles (`0x5fff40`, `0x600020`).
    fn paint(&mut self, place: (i32, i32), way: usize, draw: bool) {
        let side = across(way);
        // The tile on that side has the edge on its far side.
        for (from, edge) in [(side, (side + 2) % 4), (side + 2, side)] {
            let Some(tile) = self.tile_at(ahead(place, from, 1)) else {
                continue;
            };
            let tile = &mut self.tiles[tile];
            let bit = 1 << (2 * edge + 1);
            if draw {
                tile.river_edges |= bit;
            } else {
                tile.river_edges &= !bit;
            }
            if matches!(tile.terrain, Terrain::Desert | Terrain::FloodPlains) {
                set(tile, Terrain::Desert);
            }
        }
    }

    /// A river's head stands on a mountain.
    fn end(&mut self, (x, y): (i32, i32)) -> bool {
        if let Some(tile) = self.tile_round((x / 2, y / 2 - 1)) {
            self.set(tile, Terrain::Mountains);
        }
        true
    }

    /// Adds the edge at `tip` and all that follows (`0x5ffc30`). A river that
    /// stays too short is wiped, and `false` returned.
    fn grow(&mut self, tip: Tip) -> bool {
        if tip.length >= LONGEST {
            return self.end(ahead(tip.place, tip.way, -1));
        }
        self.paint(tip.place, tip.way, true);
        let next = ahead(tip.place, tip.way, 1);
        // Left, straight on and right.
        let worth: [i32; 3] = std::array::from_fn(|turn| {
            let way = (tip.way + 3 + turn) % 4;
            let divisor = match turn as i32 - 1 {
                0 if tip.straight >= 2 => 1 << (tip.straight - 1),
                0 => 1,
                side if side * tip.turns > 1 => return -1,
                side if side * tip.turns > 0 => 2,
                _ => 1,
            };
            self.worth_ahead(ahead(next, way, 1), way, tip.length)
                .map_or(-1, |worth| worth / divisor)
        });
        let kept = if worth.iter().all(|&worth| worth < 0) {
            tip.length + 1 >= SHORTEST && tip.unforked >= 2 && self.end(next)
        } else {
            self.fork(tip, next, worth)
        };
        if !kept {
            self.paint(tip.place, tip.way, false);
        }
        kept
    }

    /// Goes on along the best one, two or three ways (`0x600100`).
    fn fork(&mut self, tip: Tip, next: (i32, i32), worth: [i32; 3]) -> bool {
        let index = (self.g.wrap.width() * next.1 + next.0 / 2) as u32 & 0xffff;
        let mut rng = self.rng(42 * index).skip(4);
        let mut turns = [0, 1, 2];
        turns.sort_by_key(|&turn| std::cmp::Reverse(worth[turn]));
        let [best, second, third] = turns.map(|turn| worth[turn]);
        let ways = if tip.unforked < 2 {
            1
        } else if best - second <= best >> 3 {
            if third < 0 { 2 } else { 2 + rng.below(2) }
        } else if second >= 0 {
            1 + rng.below(2)
        } else {
            1
        };
        let mut kept = false;
        for &turn in &turns[..ways] {
            let way = (tip.way + 3 + turn) % 4;
            kept |= self.grow(Tip {
                place: ahead(next, way, 1),
                way,
                length: tip.length + 1,
                unforked: if ways == 2 { 0 } else { tip.unforked + 1 },
                turns: tip.turns + turn as i32 - 1,
                straight: if turn == 1 { tip.straight + 1 } else { 0 },
            });
        }
        kept
    }

    /// The worth of the land ahead of an edge, or `None` where it may not lie
    /// (`0x5ff610`).
    fn worth_ahead(&self, place: (i32, i32), way: usize, length: i32) -> Option<i32> {
        let side = across(way);
        let tile = |on, off| self.tile_at(ahead(ahead(place, way, 2 * on), side, off));
        // Steps on and off to a side, and whether the tile must be dry land
        // and without a river. All must be on the map.
        for (on, off, dry, clear) in [
            (0, 1, true, false),
            (1, 1, true, true),
            (1, 3, false, true),
            (2, 1, false, true),
            (2, 3, false, true),
            (3, 1, false, false),
        ] {
            for off in [off, -off] {
                let tile = tile(on, off)?;
                if dry && self.is_water(tile) || clear && self.tiles[tile].river_edges != 0 {
                    return None;
                }
            }
        }
        let mut worth = 0;
        for center in [tile(3, 1)?, tile(3, -1)?] {
            let (x, y) = self.place(center);
            for order in 0..49 {
                let (dx, dy) = nearby_offset(order);
                if let Some(tile) = self.tile_at((2 * (x + dx), 2 * (y + dy))) {
                    worth += self.tile_worth(tile, length, order);
                }
            }
        }
        Some(worth)
    }

    /// What one tile at place `order` adds to a river of this length
    /// (`0x5ff400`). Rivers seek low land at first and mountains later.
    fn tile_worth(&self, tile: usize, length: i32, order: i32) -> i32 {
        let by_length = match self.tiles[tile].terrain {
            terrain if terrain.is_water() => return -10,
            Terrain::Desert => [2, 0, -1],
            Terrain::Grassland => [5, 2, -1],
            Terrain::Tundra | Terrain::FloodPlains => [0, 0, -1],
            Terrain::Hills => [-3, 5, 5],
            Terrain::Mountains => [-3, 10, 15],
            Terrain::Volcano => [-5, -5, -5],
            _ => [4, 2, -1],
        };
        let mut rng = self.rng(666 * tile as u32).skip(4);
        let mut noise = || rng.below(11) as i32 - 5;
        let worth = by_length[(length / 4).min(2) as usize] + noise();
        let weight = match order {
            0 => 4,
            1 => 2,
            _ => 1,
        };
        worth * weight + noise()
    }

    /// A river that runs past a corner of a desert floods it too
    /// (`0x600dce`). We keep no mark of the corner itself.
    fn flood_corners(&mut self) {
        let desert = |tile: &usize| self.tiles[*tile].terrain == Terrain::Desert;
        let touched: Vec<_> = (0..self.tiles.len())
            .filter(desert)
            .filter(|&tile| self.turns_past(tile))
            .collect();
        for tile in touched {
            self.tiles[tile].terrain = Terrain::FloodPlains;
            debug_assert_eq!(self.tiles[tile].base_terrain, TerrainBase::Desert);
        }
    }

    /// Whether a river runs past a corner of a tile that has none itself.
    pub(super) fn turns_past(&self, tile: usize) -> bool {
        let has = |side: usize, edge: usize| {
            step(self.g, tile, side % 8)
                .is_some_and(|near| self.tiles[near].river_edges & (1 << (edge % 8)) != 0)
        };
        (0..8)
            .step_by(2)
            .any(|corner| has(corner + 7, corner + 1) && has(corner + 1, corner + 7))
    }
}
