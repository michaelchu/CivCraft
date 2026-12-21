//! E17: where an explorer goes, and whether any frontier is left.
//!
//! A frontier tile is a known land tile next to an unknown one (or with a
//! hut) that the unit may enter: not inside the border of a nation we are
//! at peace with. The explorer heads for
//!
//! ```text
//! argmax (unknown tiles it would reveal + HUT_BONUS · hut) / (1 + travel turns)
//! ```
//!
//! over the tiles the seat knows ([`SeatView::known_tiles`]), with the
//! travel first guessed from the distance and then planned exactly
//! ([`SeatView::travel_turns`]) for the best `FRONTIER_TRIES`.

use super::constants::{FRONTIER_TRIES, HUT_BONUS};
use super::geometry::Grid;
use civcraft_sim::agent_api::{OwnUnit, Pact, SeatView};
use std::collections::BTreeSet;

/// The nations whose borders the seat's units may not enter: those it is at
/// peace with.
fn closed_borders(view: &SeatView<'_>) -> BTreeSet<usize> {
    view.relations()
        .into_iter()
        .filter(|relation| relation.pact == Pact::Peace)
        .map(|relation| relation.rival)
        .collect()
}

/// Unknown tiles next to (x, y), on the map.
fn unknown_around(view: &SeatView<'_>, grid: Grid, position: (i32, i32)) -> usize {
    grid.ring(position, 1)
        .into_iter()
        .filter(|&(x, y)| view.tile(x, y).is_none())
        .count()
}

// Expansionist village outcomes make a modest detour worthwhile. In
// the absence of villages, favor revealing broad frontiers over one-tile gaps.
fn discovery(unknown: usize, hut: bool, expansionist: bool) -> f64 {
    let reveal = unknown as f64;
    let frontier = if expansionist && unknown >= 4 {
        1.0
    } else {
        0.0
    };
    let village = if !hut {
        0.0
    } else if expansionist {
        1.5 * HUT_BONUS
    } else {
        HUT_BONUS
    };
    reveal + frontier + village
}

/// Frontier tiles with their gain, unordered.
fn frontier(view: &SeatView<'_>, grid: Grid) -> Vec<(f64, (i32, i32))> {
    let closed = closed_borders(view);
    let seat = view.seat();
    let expansionist = super::civilization::Strategy::read(view).expansionist;
    view.known_tiles()
        .filter(|(_, _, tile)| {
            !tile.terrain.is_water()
                && tile
                    .owner
                    .is_none_or(|owner| owner == seat || !closed.contains(&owner))
        })
        .filter_map(|(x, y, tile)| {
            let unknown = unknown_around(view, grid, (x, y));
            if unknown == 0 && !tile.hut {
                return None;
            }
            let gain = discovery(unknown, tile.hut, expansionist);
            Some((gain, (x, y)))
        })
        .collect()
}

/// The frontier tiles `unit` should head for, best first, each reachable.
pub(crate) fn targets(view: &SeatView<'_>, unit: &OwnUnit) -> Vec<(i32, i32)> {
    let grid = Grid::new(view);
    let here = (unit.x, unit.y);
    let moves = f64::from(unit.kind.stats().moves.max(1));
    let mut guessed: Vec<(f64, f64, (i32, i32))> = frontier(view, grid)
        .into_iter()
        .filter(|&(_, position)| position != here)
        .map(|(gain, position)| {
            let travel = f64::from(grid.distance(here, position)) / moves;
            (gain / (1.0 + travel), gain, position)
        })
        .collect();
    guessed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
    let mut planned: Vec<(f64, (i32, i32))> = guessed
        .into_iter()
        .take(4 * FRONTIER_TRIES)
        .filter_map(|(_, gain, (x, y))| {
            let turns = view.travel_turns(unit.id, x, y)?;
            Some((gain / (1.0 + f64::from(turns)), (x, y)))
        })
        .take(FRONTIER_TRIES)
        .collect();
    planned.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    planned.into_iter().map(|(_, position)| position).collect()
}

/// The first rival met, the first coast seen and the first hut seen, for
/// the harness (bits of `log`): the bits newly set this turn.
pub(crate) fn milestones(view: &SeatView<'_>, log: u8) -> u8 {
    let mut now = log;
    if !view.rivals_met().is_empty() {
        now |= 1;
    }
    if log & 0b110 != 0b110 {
        for (_, _, tile) in view.known_tiles() {
            if tile.terrain.is_water() {
                now |= 2;
            }
            if tile.hut {
                now |= 4;
            }
        }
    }
    now & !log
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn village_detour_depends_on_traits_and_travel() {
        let score = |bonus, turns: f64| discovery(0, true, bonus) / (1.0 + turns);
        let near = discovery(3, false, false) / 2.0;
        assert!(score(false, 7.) < near);
        assert!(score(true, 7.) > near);
        assert!(score(true, 15.) < near);
        assert_eq!(discovery(0, false, true), 0.);
    }
}
