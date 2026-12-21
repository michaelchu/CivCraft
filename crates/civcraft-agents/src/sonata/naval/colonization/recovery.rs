//! A changed destination, interrupted landing or lost port must not leave
//! the settler on the wrong side of the crossing or release a loaded ship.
use super::{Actor, Command, Mission, REVIEW, STALLED, SeatView, Tile, own, sites};
use crate::sonata::{
    campaigns::Land,
    geometry::Grid,
    naval::{Reached, Sea, VOYAGE_MAX_RISK, danger, direction, enemy_warships, step, threat_reach},
};
use civcraft_sim::agent_api::OwnUnit;
use std::collections::BTreeSet;

/// A city on this landmass makes the beach a way home even if the port
/// has fallen. As a last resort after a long blockade, allow a safe neutral
/// landing where the ordinary civilian planner can take over.
fn beach(view: &SeatView<'_>, reached: &Reached, desperate: bool) -> Option<(Tile, Tile)> {
    let land = Land::new(view);
    let settled: BTreeSet<_> = view
        .cities()
        .iter()
        .map(|c| land.component((c.x, c.y)))
        .collect();
    let grid = land.grid();
    let seen = view.seen_units();
    view.known_tiles()
        .filter_map(|(x, y, t)| {
            if !t.terrain.allows_city() || t.owner.is_some_and(|owner| owner != view.seat()) {
                return None;
            }
            let shore = (x, y);
            let ours = settled.contains(&land.component(shore));
            if !ours && (!desperate || !view.can_found_at(x, y)) {
                return None;
            }
            if seen.iter().any(|u| grid.distance(shore, (u.x, u.y)) <= 2) {
                return None;
            }
            let (steps, anchor) = grid
                .ring(shore, 1)
                .into_iter()
                .filter_map(|p| Some((reached.get(&p)?.0, p)))
                .min()?;
            Some((!ours, steps, shore, anchor))
        })
        .min()
        .map(|(_, _, shore, anchor)| (anchor, shore))
}

struct Refuge {
    path: Vec<Tile>,
    landing: Option<(Tile, Tile)>,
}

fn threats(view: &SeatView<'_>) -> Vec<(Tile, i32)> {
    enemy_warships(view)
        .iter()
        .map(|u| ((u.x, u.y), threat_reach(view, u)))
        .collect()
}

/// A ship already under threat may need several moves to get out of range.
/// While exposed, every step must open the gap to every ship that can still
/// attack the new position. This also rules out entering a second blockade.
fn opens_gap(grid: Grid, hostile: &[(Tile, i32)], from: Tile, to: Tile) -> bool {
    hostile.iter().all(|&(at, reach)| {
        let after = grid.distance(at, to);
        after > reach || after > grid.distance(at, from)
    })
}

pub(super) fn escaping(view: &SeatView<'_>, from: Tile, to: Tile) -> bool {
    opens_gap(Grid::new(view), &threats(view), from, to)
}

/// Prefer a safe friendly port. A beach connected to a friendly city
/// can save the expedition even when that side of the island has no dock.
fn refuge(
    view: &SeatView<'_>,
    ship: &OwnUnit,
    preferred: Option<super::CityId>,
    desperate: bool,
) -> Option<Refuge> {
    let cities = view.cities();
    let at = (ship.x, ship.y);
    let mut landing = None;
    let sea = sites::waters(view, ship.kind);
    let grid = Grid::new(view);
    let defense = Some((ship.kind, ship.hp));
    // Only a returning civilian party can use the escape exception. It
    // rechecks sight and danger before each individual move in travel().
    let exposed = preferred.is_some() && danger(view, grid, &[at], defense) > VOYAGE_MAX_RISK;
    let reached = if exposed {
        let hostile = threats(view);
        sea.search(at, 64, |from, to| {
            opens_gap(grid, &hostile, from, to)
                && (from.1.abs_diff(to.1) == 1 || !view.sea_corner_blocked(ship.kind, from, to))
        })
    } else {
        sea.charted(view, ship.kind, at, 64)
    };
    let mut ports: Vec<_> = cities
        .iter()
        .filter_map(|c| {
            let pos = (c.x, c.y);
            Some((reached.get(&pos)?.0, Some(c.id) != preferred, pos))
        })
        .collect();
    ports.sort_unstable();
    let safe = |path: &[Tile]| exposed || danger(view, grid, path, defense) <= VOYAGE_MAX_RISK;
    let path = ports
        .into_iter()
        .filter_map(|(_, _, to)| Sea::route(&reached, to))
        .find(|path| safe(path))
        .or_else(|| {
            let (anchor, shore) = beach(view, &reached, desperate)?;
            landing = Some((anchor, shore));
            Sea::route(&reached, anchor).filter(|path| safe(path))
        });

    Some(Refuge {
        path: path?,
        landing,
    })
}

fn leave_at(
    crew: impl Iterator<Item = super::UnitId>,
    actor: &mut Actor<'_, '_>,
    ship: &OwnUnit,
    anchor: Tile,
    at: Tile,
) {
    let view = actor.view();
    if !view
        .tile(at.0, at.1)
        .is_some_and(|t| t.visible && t.owner.is_none_or(|i| i == view.seat()))
        || view
            .seen_units()
            .iter()
            .any(|u| Grid::new(&view).distance((u.x, u.y), at) <= 2)
    {
        return;
    }
    let Some(dir) = direction(&view, anchor, at) else {
        return;
    };
    for id in crew {
        if actor.view().transport_of(id) == Some(ship.id)
            && (own(&actor.view(), id).is_none_or(|u| u.moves_left <= 0) || !step(actor, id, dir))
        {
            break;
        }
    }
}

/// A dispersed military convoy has exceeded its usual return window.
/// Each loaded ship now uses its own draft and the nearest safe refuge.
pub(in crate::sonata::naval) fn rescue(actor: &mut Actor<'_, '_>, ship: &OwnUnit) {
    let view = actor.view();
    if view.cities().iter().any(|c| (c.x, c.y) == (ship.x, ship.y)) {
        actor.apply(Command::UnloadAll(ship.id));
        return;
    }
    let Some(route) = refuge(&view, ship, None, false) else {
        return;
    };
    let dest = route.path.last().copied().unwrap_or((ship.x, ship.y));
    if super::super::sail_along(actor, ship.id, &route.path, ship.moves_left) != Some(dest) {
        return;
    }
    if let Some((anchor, shore)) = route.landing {
        leave_at(
            actor.view().cargo(ship.id).into_iter(),
            actor,
            ship,
            anchor,
            shore,
        );
    } else {
        actor.apply(Command::UnloadAll(ship.id));
    }
}

impl Mission {
    /// In particular, the guard may have spent its last move going ashore
    /// just before a threat was revealed. Give it time to reboard.
    fn gathering(&self, actor: &mut Actor<'_, '_>, ship: &OwnUnit) -> bool {
        if (ship.x, ship.y) != self.anchor || actor.view().turn().saturating_sub(self.progress) > 3
        {
            return false;
        }
        let Some(dir) = direction(&actor.view(), self.site, self.anchor) else {
            return false;
        };
        for id in [self.founder, self.guard].into_iter().flatten() {
            let Some(u) = own(&actor.view(), id) else {
                continue;
            };
            if actor.view().transport_of(id).is_none()
                && (u.x, u.y) == self.site
                && (u.moves_left <= 0 || !step(actor, id, dir))
            {
                return true;
            }
        }
        false
    }

    pub(super) fn return_home(&mut self, actor: &mut Actor<'_, '_>) -> bool {
        let Some(ship) = self.ship.and_then(|id| own(&actor.view(), id)) else {
            return false;
        };
        if self.gathering(actor, &ship) {
            return true;
        }
        let view = actor.view();
        if view.cargo(ship.id).is_empty() {
            return false;
        }
        let at = (ship.x, ship.y);
        let cities = view.cities();
        let mut landing = None;
        if !cities.iter().any(|c| (c.x, c.y) == at) {
            if ship.moves_left <= 0 {
                return true;
            }
            let stalled = view.turn().saturating_sub(self.progress);
            // After a prolonged blockade, recheck at the ordinary survey
            // cadence. Retain the cargo until there is a legal way ashore.
            if stalled > STALLED && !stalled.is_multiple_of(REVIEW) {
                return true;
            }
            let Some(route) = refuge(&view, &ship, Some(self.port), stalled >= STALLED) else {
                if stalled.is_multiple_of(REVIEW) {
                    actor.turn.trace("colony_wait", "reason=no_safe_port");
                }
                return true;
            };
            landing = route.landing;
            if self.travel(actor, &ship, &route.path) != Ok(true) {
                return true;
            }
        }
        if let Some((anchor, shore)) = landing {
            leave_at(
                [self.guard, self.founder].into_iter().flatten(),
                actor,
                &ship,
                anchor,
                shore,
            );
        } else {
            actor.apply(Command::UnloadAll(ship.id));
        }
        if !actor.view().cargo(ship.id).is_empty() {
            return true;
        }
        actor.turn.trace(
            "colony_stage",
            &format!(
                "stage=Recovered ship={} beach={}",
                ship.id.get(),
                landing.is_some()
            ),
        );
        false
    }
}

#[test]
fn retreat_opens_range_across_the_wrap_without_entering_a_second_threat() {
    let grid = Grid::wrapping(40, 80);
    let behind = ((39, 22), 4);
    let ahead = ((4, 22), 3);
    assert!(opens_gap(grid, &[behind], (0, 22), (1, 22)));
    assert!(!opens_gap(grid, &[behind], (1, 22), (0, 22)));
    assert!(!opens_gap(grid, &[behind, ahead], (0, 22), (1, 22)));
    assert!(opens_gap(grid, &[behind, ahead], (10, 22), (9, 22)));
}
