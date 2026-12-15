//! The map as the seat knows it: its size, the tiles it knows, what a tile
//! yields under its government, and how far units can travel.
//!
//! The map's size and its horizontal wrap are public in Civ III (the world
//! map shows them). Tiles come from the seat's record ([`SeatView::tile`]);
//! yields and travel times are worked out over that record by the game's own
//! code, never over the real map.

use super::{SeatView, SeenTile};
use crate::sim::movement::MoveFragments;
pub use crate::world::topology::TilePos;

/// When to start counting a trip for the seat's own unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Departure {
    CurrentTurn,
    NextTurn,
}

/// Absolute campaign date. Adding a duration produces another date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn(u32);

impl Turn {
    pub const fn new(number: u32) -> Self {
        Self(number)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
    pub fn saturating_add(self, duration: TurnDuration) -> Self {
        Self(self.0.saturating_add(duration.get()))
    }
}

/// An elapsed number of turns, distinct from the campaign turn number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TurnDuration(u32);

impl TurnDuration {
    pub const fn new(turns: u32) -> Self {
        Self(turns)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
}

use crate::sim::{City, CityId, Tile, Unit, UnitId, UnitKind, WorkKind};

/// The map's size. Campaign maps always wrap east to west and stop at the
/// poles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapSize {
    pub width: i32,
    pub height: i32,
    /// Columns wrap: x = -1 is x = width - 1.
    pub wraps_horizontally: bool,
}

/// What a tile yields worked by the seat, now and with each improvement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileYield {
    /// Food, shields and trade now.
    pub now: (i32, i32, i32),
    /// Each improvement the tile lacks and its terrain takes, with the
    /// yields once it is built.
    pub improvements: Vec<ImprovementYield>,
}

/// One improvement on a tile and what the tile would then yield.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImprovementYield {
    pub kind: WorkKind,
    pub yields: (i32, i32, i32),
    /// Whether a worker of the seat could start it there now (its advances,
    /// a water source for irrigation, ...). Known only when the tile and its
    /// eight neighbours are under the seat's live sight; otherwise `None`.
    pub allowed: Option<bool>,
}

/// Improvements that change what a tile yields, in menu order.
const YIELD_IMPROVEMENTS: [WorkKind; 7] = [
    WorkKind::Road,
    WorkKind::Railroad,
    WorkKind::Irrigation,
    WorkKind::Farmland,
    WorkKind::Mine,
    WorkKind::OilWell,
    WorkKind::OilPlatform,
];

impl<'a> SeatView<'a> {
    pub fn map_size(&self) -> MapSize {
        let wrap = self.sim.map_wrap;
        MapSize {
            width: wrap.width(),
            height: wrap.height(),
            wraps_horizontally: true,
        }
    }

    /// Every tile the seat knows, as [`SeatView::tile`] gives it, row by row.
    pub fn known_tiles(&self) -> impl Iterator<Item = (i32, i32, SeenTile)> + 'a {
        let view = *self;
        (0..self.sim.map_wrap.tile_count()).filter_map(move |index| {
            let (x, y) = view.sim.map_wrap.position(index);
            view.tile(x, y).map(|tile| (x, y, tile))
        })
    }

    /// What the known tile at (x, y) yields worked by the seat's nearest
    /// city (or a new city of the seat's, before it has one) under its
    /// current government, Despotism's penalty included; and with each
    /// improvement it could take. `None` for a tile it does not know.
    pub fn tile_yield(&self, x: i32, y: i32) -> Option<TileYield> {
        let _profile = self.profile();
        let (x, y) = self.on_map(x, y)?;
        let tile = self.known_tile(x, y)?;
        let sim = self.sim;
        let in_sight = std::iter::once((x, y))
            .chain(sim.map_wrap.eight_way_neighbors(x, y))
            .all(|(nx, ny)| sim.seat_sees_at(self.seat, nx, ny));
        let worker = sim.make_unit(UnitId::VIRTUAL, self.seat, UnitKind::Worker, x, y);
        let improvements = YIELD_IMPROVEMENTS
            .into_iter()
            .filter(|&kind| !has_improvement(&tile, kind))
            .filter_map(|kind| {
                let mut after = tile.clone();
                if !crate::sim::action_rules::apply_work_extra(&mut after, kind) {
                    return None;
                }
                let allowed = in_sight.then(|| {
                    sim.work_action_available_for_unit_with_tile(&worker, kind, (x, y), Some(&tile))
                        .unwrap_or(false)
                });
                Some(ImprovementYield {
                    kind,
                    yields: self.tile_yields(x, y, &after),
                    allowed,
                })
            })
            .collect();
        Some(TileYield {
            now: self.tile_yields(x, y, &tile),
            improvements,
        })
    }

    /// Turns `unit` needs to reach (x, y), planned over the map as the seat
    /// knows it, as a goto order plans: 0 when it is already there, 1 when
    /// it arrives within its first turn of moving, and so on. The first turn
    /// is the current one for the seat's own unit (with the moves it has
    /// left), and the next one for another nation's unit the seat sees
    /// (with its full moves). `None` for a unit it does not see, or no route.
    ///
    /// Another nation's route is blocked by the borders of nations it is at
    /// peace with, read from the game's relations (not only those the seat
    /// has heard of).
    pub fn travel_turns(&self, unit: UnitId, x: i32, y: i32) -> Option<i32> {
        self.travel_time(unit, TilePos::new(x, y), Departure::CurrentTurn)
            .and_then(|time| i32::try_from(time.get()).ok())
    }

    /// As [`Self::travel_turns`], counting from the next turn with a full allowance.
    pub fn travel_turns_next_turn(&self, unit: UnitId, x: i32, y: i32) -> Option<i32> {
        self.travel_time(unit, TilePos::new(x, y), Departure::NextTurn)
            .and_then(|time| i32::try_from(time.get()).ok())
    }

    /// Travel over known terrain. Arrival at the origin takes zero turns.
    /// Otherwise the departure turn counts as one, even if already exhausted.
    /// Visible rivals always start with their full movement allowance.
    /// Returns None for a hidden unit, invalid row or unreachable tile.
    pub fn travel_time(
        &self,
        unit: UnitId,
        destination: TilePos,
        departure: Departure,
    ) -> Option<TurnDuration> {
        let _profile = self.profile();
        let sim = self.sim;
        let destination = sim.map_wrap.normalize_tile(destination)?;
        let real = sim.unit_by_id(unit)?;
        if real.owner != self.seat && !sim.unit_visible_to_seat(self.seat, real) {
            return None;
        }
        if TilePos::new(real.x, real.y) == destination {
            return Some(TurnDuration::new(0));
        }
        let mut unit: Unit = real.clone();
        let allowance = sim.movement_allowance(&unit);
        if departure == Departure::NextTurn || unit.owner != self.seat {
            unit.moves_left = allowance.get();
        }
        let (_, spent) = sim.search_route_graph(&unit, destination, Some(self.seat), None)?;
        Some(TurnDuration::new(spent.travel_turns(
            MoveFragments::new(unit.moves_left),
            allowance,
        )))
    }

    /// What `tile` at (x, y) yields to the seat's nearest city, or to a new
    /// city of the seat's before it has one (the Terrain Info panel's
    /// reading), under its current government.
    pub(super) fn tile_yields(&self, x: i32, y: i32, tile: &Tile) -> (i32, i32, i32) {
        let sim = self.sim;
        let nearest = sim
            .cities
            .iter()
            .filter(|city| city.owner == self.seat)
            .min_by_key(|city| sim.map_distance(city.x, city.y, x, y));
        let virtual_city;
        let city = match nearest {
            Some(city) => city,
            None => {
                // Beside the tile, so the tile is not read as its centre.
                let (cx, cy) = sim
                    .map_wrap
                    .eight_way_neighbors(x, y)
                    .next()
                    .unwrap_or((x, y));
                virtual_city = City::new(
                    CityId::VIRTUAL_MAX,
                    self.seat,
                    cx,
                    cy,
                    String::new(),
                    sim.turn,
                );
                &virtual_city
            }
        };
        sim.ruleset_city_tile_yields(
            city,
            (x, y),
            tile,
            (city.x, city.y) == (x, y),
            nearest.is_some_and(|city| sim.base_city_celebrating(city)),
            None,
            sim.players[self.seat].government,
        )
    }
}

fn has_improvement(tile: &Tile, kind: WorkKind) -> bool {
    match kind {
        WorkKind::Road => tile.road,
        WorkKind::Railroad => tile.railroad,
        WorkKind::Irrigation => tile.irrigation,
        WorkKind::Farmland => tile.farmland,
        WorkKind::Mine => tile.mine,
        WorkKind::OilWell => tile.oil_well,
        WorkKind::OilPlatform => tile.oil_platform,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
