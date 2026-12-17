//! Small lots of land that share one biome (`0x5fd7e0`, `0x5fdf10`).
use super::Land;
use crate::random::Civ3Rng;
use crate::world::Terrain;

/// Claims a lot may make.
const CLAIMS: usize = 16;
/// A walk ends before this many steps.
const WALK: usize = 3;
/// A lot with fewer tiles is offered to the lots round it.
const FULL: usize = 4;

/// The lot of each tile, numbered within its landmass. Water has none.
type Lots = Vec<Option<usize>>;

impl Land<'_> {
    fn is_rough(&self, tile: usize) -> bool {
        matches!(
            self.tiles[tile].terrain,
            Terrain::Hills | Terrain::Mountains
        )
    }

    /// The tile across an edge, if it is on the landmass of `home`.
    fn across(&self, tile: usize, edge: usize, home: usize) -> Option<usize> {
        let next = crate::mapgen::grid::step(self.g, tile, 2 * edge + 1)?;
        (self.masses.of(next) == self.masses.of(home)).then_some(next)
    }

    pub(super) fn lots(&self) -> Lots {
        let mut lots = vec![None; self.tiles.len()];
        let mut made = vec![0; self.masses.count()];
        for home in self.rng(0xd431).shuffled(self.tiles.len()) {
            if lots[home].is_some() || self.is_water(home) {
                continue;
            }
            let lot = &mut made[self.masses.of(home)];
            let mut size = self.claim(&mut lots, home, *lot);
            let mut before = 0;
            while size < FULL && size != before {
                before = size;
                for tile in [self.across(home, 0, home), Some(home)]
                    .into_iter()
                    .flatten()
                {
                    if lots[tile] == Some(*lot)
                        && let Some(other) = self.taker(&lots, tile, home, *lot)
                    {
                        lots[tile] = Some(other);
                        size -= 1;
                    }
                }
            }
            if size > 0 {
                *lot += 1;
            }
        }
        lots
    }

    /// Claims tiles for a lot by short walks from `home`. Returns how many.
    fn claim(&self, lots: &mut Lots, home: usize, lot: usize) -> usize {
        let seed = self.seed.wrapping_add(29 * lot as u32);
        let mut rng = Civ3Rng::new(seed).skip(4);
        let mut claimed = 0;
        for _ in 0..CLAIMS {
            let mut tile = home;
            let mut steps = 0;
            while lots[tile].is_some() && steps < WALK {
                let first = rng.below(4);
                let next = (first..first + 4)
                    .filter_map(|edge| self.across(tile, edge % 4, home))
                    .find(|&next| {
                        self.is_rough(next) == self.is_rough(home)
                            && lots[next].is_none_or(|other| other == lot)
                    });
                let Some(next) = next else {
                    return claimed;
                };
                tile = next;
                steps += 1;
            }
            if steps < WALK {
                lots[tile] = Some(lot);
                claimed += 1;
            }
        }
        claimed
    }

    /// The lot that takes over a tile: one with two edges on it, or else the
    /// last one round it.
    fn taker(&self, lots: &Lots, tile: usize, home: usize, lot: usize) -> Option<usize> {
        let round: [Option<usize>; 4] = std::array::from_fn(|edge| {
            let next = self.across(tile, edge, home)?;
            lots[next].filter(|&other| other != lot)
        });
        (0..3)
            .find(|&edge| round[edge].is_some() && round[edge + 1..].contains(&round[edge]))
            .and_then(|edge| round[edge])
            .or_else(|| round.into_iter().rev().flatten().next())
    }
}
