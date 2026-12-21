//! Shared missing military inputs. Only the seat's own trade access and
//! revealed map are used. A road here is a project, never proof of access.
use super::{economy::capital, geometry::Grid};
use civcraft_sim::agent_api::{Resource, SeatView, Tech};
use std::collections::{BTreeMap, VecDeque};

type Pos = (i32, i32);

pub(crate) fn needed(view: &SeatView<'_>, resource: Resource) -> bool {
    let tech = match resource {
        Resource::Horses => Tech::HORSEBACK_RIDING,
        Resource::Iron => Tech::IRON_WORKING,
        Resource::Saltpeter => Tech::GUNPOWDER,
        _ => return false,
    };
    view.knows_advance(tech) && !view.has_resource(resource)
}

pub(crate) fn missing(view: &SeatView<'_>) -> Vec<Resource> {
    [Resource::Horses, Resource::Iron, Resource::Saltpeter]
        .into_iter()
        .filter(|&r| needed(view, r))
        .collect()
}

pub(crate) fn project(view: &SeatView<'_>) -> Option<(Pos, Resource)> {
    let unmet = missing(view);
    if unmet.is_empty() {
        return None;
    }
    let start = capital(view)?;
    let cities: Vec<_> = view.cities().iter().map(|c| (c.x, c.y)).collect();
    frontier(Grid::new(view), start, |p| {
        let tile = view.tile(p.0, p.1)?;
        if tile.owner != Some(view.seat()) || tile.terrain.is_water() {
            return None;
        }
        let road = tile.road || tile.railroad || cities.contains(&p);
        Some((road, tile.resource.filter(|r| unmet.contains(r))))
    })
}

// Zero-one BFS. Roads cost zero, new segments one. Build the first missing
// segment from the capital, including when the source itself has a road.
// Foreign routes and shipping are intentionally outside worker planning.
fn frontier(
    grid: Grid,
    start: Pos,
    mut tile: impl FnMut(Pos) -> Option<(bool, Option<Resource>)>,
) -> Option<(Pos, Resource)> {
    let mut queue = VecDeque::from([(start, 0, None)]);
    let mut best = BTreeMap::from([(start, 0)]);
    while let Some((pos, cost, gap)) = queue.pop_front() {
        if best[&pos] != cost {
            continue;
        }
        if let Some(first) = gap
            && let Some((_, Some(resource))) = tile(pos)
        {
            return Some((first, resource));
        }
        for next in grid.ring(pos, 1) {
            if best.get(&next).is_some_and(|&old| old <= cost) {
                continue;
            }
            let Some((road, _)) = tile(next) else {
                continue;
            };
            let distance = cost + i32::from(!road);
            if best.get(&next).is_some_and(|&old| old <= distance) {
                continue;
            }
            best.insert(next, distance);
            if road {
                queue.push_front((next, cost, gap));
            } else {
                queue.push_back((next, distance, gap.or(Some(next))));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connect_the_gap_to_a_roaded_source_across_the_seam() {
        let grid = Grid::wrapping(20, 10);
        let road = frontier(grid, (0, 4), |p| match p {
            (19, 4) => Some((false, None)),
            (18, 4) => Some((true, Some(Resource::Iron))),
            _ => None,
        });
        assert_eq!(road, Some(((19, 4), Resource::Iron)));
        assert_eq!(
            frontier(grid, (0, 4), |p| (p == (18, 4))
                .then_some((false, Some(Resource::Iron)))),
            None
        );
    }
}
