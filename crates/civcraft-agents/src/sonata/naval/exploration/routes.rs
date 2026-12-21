//! Small local searches for uncommitted ships. In contrast to a campaign
//! voyage, neither a scout nor a patrol needs a full map flood.

use crate::sonata::{
    Actor,
    geometry::Grid,
    memory::{Memory, Status},
    naval::{direction, own, ship_speed},
};
use civcraft_sim::agent_api::{CivTrait, Command, OwnUnit, Pact, SeatView, UnitKind};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(in crate::sonata::naval) type Tile = (i32, i32);

const SEARCH_LIMIT: usize = 256;

pub(in crate::sonata::naval) struct Course {
    pub(in crate::sonata::naval) gain: i32,
    pub(in crate::sonata::naval) path: Vec<Tile>,
}

/// The destination with the best gain within a few steps of the first
/// opportunity. First in ring order wins a tie. Keep walls in the visited
/// set too, so even a narrow channel needs just one test per tile.
fn search(
    grid: Grid,
    origin: Tile,
    mut enter: impl FnMut(Tile) -> bool,
    mut crossing: impl FnMut(Tile, Tile) -> bool,
    mut score: impl FnMut(Tile, i32, &[Tile]) -> Option<i32>,
) -> Option<Course> {
    let mut prior = BTreeMap::from([(origin, origin)]);
    let mut todo = VecDeque::from([(origin, 0)]);
    let mut limit = i32::MAX;
    let mut best = None;
    while let Some((at, distance)) = todo.pop_front() {
        if distance > limit {
            break;
        }
        let ring = grid.ring(at, 1);
        if distance > 0
            && let Some(gain) = score(at, distance, &ring)
            && best.is_none_or(|(previous, _)| gain > previous)
        {
            limit = limit.min(distance + 3);
            best = Some((gain, at));
        }
        if distance < limit {
            for next in ring {
                if prior.len() >= SEARCH_LIMIT {
                    break;
                }
                if let std::collections::btree_map::Entry::Vacant(entry) = prior.entry(next) {
                    if !enter(next) {
                        entry.insert(at);
                    } else if crossing(at, next) {
                        // A blocked diagonal leaves the destination available
                        // for a legal approach from another direction.
                        entry.insert(at);
                        todo.push_back((next, distance + 1));
                    }
                }
            }
        }
    }
    let (gain, mut at) = best?;
    let mut path = Vec::new();
    while at != origin {
        path.push(at);
        at = prior[&at];
    }
    path.reverse();
    Some(Course { gain, path })
}

/// A frontier can be close to enemy waters. Exploration gives visible
/// attackers their full next move. A patrol can approach an enemy, but
/// cannot drift into a third party's territory or attack by pathfinding.
pub(in crate::sonata::naval) struct Waters<'a, 's> {
    pub(in crate::sonata::naval) view: &'a SeatView<'s>,
    pub(in crate::sonata::naval) grid: Grid,
    enemies: BTreeSet<usize>,
    occupied: BTreeSet<Tile>,
    threats: Vec<(Tile, i32)>,
}

impl<'a, 's> Waters<'a, 's> {
    pub(in crate::sonata::naval) fn new(view: &'a SeatView<'s>) -> Self {
        let relations = view.relations();
        let enemies: BTreeSet<_> = relations
            .iter()
            .filter(|r| r.pact == Pact::War)
            .map(|r| r.rival)
            .collect();
        let mut threats = Vec::new();
        let mut occupied = BTreeSet::new();
        for u in view.seen_units() {
            occupied.insert((u.x, u.y));
            if u.kind.is_naval()
                && u.kind.stats().attack > 0
                && (enemies.contains(&u.owner) || !relations.iter().any(|r| r.rival == u.owner))
            {
                let bonus = view
                    .civilization(u.owner)
                    .is_some_and(|c| c.traits.contains(&CivTrait::Seafaring));
                threats.push(((u.x, u.y), ship_speed(u.kind, bonus)));
            }
        }
        Self {
            view,
            grid: Grid::new(view),
            enemies,
            occupied,
            threats,
        }
    }

    fn open(&self, to: Tile, owner: Option<usize>, patrol: bool) -> bool {
        owner.is_none_or(|s| s == self.view.seat() || (patrol && self.enemies.contains(&s)))
            && !self.occupied.contains(&to)
            && (patrol
                || self
                    .threats
                    .iter()
                    .all(|&(at, reach)| self.grid.distance(at, to) > reach))
    }

    /// The boolean result records a depth barrier with unexplored water or
    /// land immediately beyond. Known unsafe depths are never destinations.
    pub(in crate::sonata::naval) fn course(
        &self,
        from: Tile,
        kind: UnitKind,
        patrol: bool,
        score: impl FnMut(Tile, i32, &[Tile]) -> Option<i32>,
    ) -> (Option<Course>, bool) {
        let safety = self.view.sea_safety(kind);
        let mut deeper = false;
        let route = search(
            self.grid,
            from,
            |to| {
                let Some(t) = self.view.tile(to.0, to.1) else {
                    return false;
                };
                if !t.terrain.is_water() || !self.open(to, t.owner, patrol) {
                    return false;
                }
                if safety.allows(t.terrain) {
                    return true;
                }
                if !patrol && !deeper {
                    deeper = self
                        .grid
                        .ring(to, 1)
                        .into_iter()
                        .any(|(x, y)| self.view.tile(x, y).is_none());
                }
                false
            },
            |a, b| !self.view.sea_corner_blocked(kind, a, b),
            score,
        );
        (route, deeper)
    }
}

/// free_ships already excluded cargo, campaigns and mission reservations.
/// A busy ship has a separate order. A sentry is a distinct standing state.
pub(in crate::sonata::naval) fn ready(ship: &OwnUnit) -> bool {
    ship.moves_left > 0 && !ship.busy
}

pub(in crate::sonata::naval) fn wake(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    ship: &OwnUnit,
) -> bool {
    if actor.view().is_sentry(ship.id) && !actor.apply(Command::Wake(ship.id)) {
        return false;
    }
    memory.set_status(ship.id, Status::Idle);
    true
}

/// Recheck every step with current sight. A previously unoccupied route
/// may reveal a ship or a change of borders en route.
pub(in crate::sonata::naval) fn sail(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    ship: &OwnUnit,
    path: &[Tile],
    patrol: bool,
) -> Option<OwnUnit> {
    if !wake(actor, memory, ship) {
        return None;
    }
    let mut here = ship.clone();
    for &to in path {
        if here.moves_left <= 0 {
            break;
        }
        let view = actor.view();
        let Some(tile) = view.tile(to.0, to.1) else {
            break;
        };
        if !tile.terrain.is_water()
            || !view.sea_safety(here.kind).allows(tile.terrain)
            || view.sea_corner_blocked(here.kind, (here.x, here.y), to)
            || !Waters::new(&view).open(to, tile.owner, patrol)
        {
            break;
        }
        let step = direction(&view, (here.x, here.y), to)?;
        if !actor.apply(Command::MoveByDirection(here.id, step)) {
            break;
        }
        here = own(&actor.view(), here.id)?;
        if (here.x, here.y) != to {
            break;
        }
    }
    ((here.x, here.y) != (ship.x, ship.y)).then_some(here)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_known_water_across_the_seam_and_keeps_a_hard_work_bound() {
        let grid = Grid::wrapping(12, 20);
        let route = search(
            grid,
            (0, 4),
            |p| matches!(p, (11, 4) | (10, 4)),
            |_, _| true,
            |p, d, _| Some(5 - d + 10 * i32::from(p == (10, 4))),
        )
        .unwrap();
        assert_eq!(route.path, [(11, 4), (10, 4)]);
        assert!(
            search(
                grid,
                (0, 4),
                |p| p == (10, 4),
                |_, _| true,
                |_, _, _| Some(1)
            )
            .is_none()
        );
        let mut visits = 0;
        assert!(
            search(
                Grid::wrapping(200, 160),
                (50, 50),
                |_| {
                    visits += 1;
                    true
                },
                |_, _| true,
                |_, _, _| None
            )
            .is_none()
        );
        assert_eq!(visits, SEARCH_LIMIT - 1);
    }

    #[test]
    fn a_closed_corner_does_not_close_every_approach_to_a_tile() {
        let grid = Grid::wrapping(12, 20);
        let (start, goal) = ((0, 4), (11, 4));
        let via = grid
            .ring(start, 1)
            .into_iter()
            .find(|&p| p.1 != start.1 && grid.distance(p, goal) == 1)
            .unwrap();
        let path = search(
            grid,
            start,
            |p| p == via || p == goal,
            |a, b| (a, b) != (start, goal),
            |p, _, _| (p == goal).then_some(1),
        )
        .unwrap()
        .path;
        assert_eq!(path, [via, goal]);
    }
}
