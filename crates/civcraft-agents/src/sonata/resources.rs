//! Shared missing military inputs. Only the seat's own trade access and
//! revealed map are used. A road here is a project, never proof of access.
use super::{economy::capital, geometry::Grid, memory::Memory};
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

/// A planned unit affects diplomacy, settlement and worker priorities only
/// once its strategic input is visible. Existing imports satisfy the need.
fn project_gaps(view: &SeatView<'_>, memory: &Memory) -> Vec<Resource> {
    let mut inputs = memory
        .director
        .signature
        .filter(|_| memory.director.enabled && !memory.director.obsolete)
        .map(|unit| view.unit_inputs(unit))
        .unwrap_or_default();
    if memory.director.enabled && memory.victory.goal == super::victory::Goal::Space {
        // Apollo, exterior casing and fuel cells in the building catalogue.
        for r in [Resource::Aluminum, Resource::Rubber, Resource::Uranium] {
            if !inputs.contains(&r) {
                inputs.push(r);
            }
        }
    }
    inputs
        .into_iter()
        .filter(|r| {
            r.visibility_tech().is_none_or(|t| view.knows_advance(t)) && !view.has_resource(*r)
        })
        .collect()
}

pub(crate) fn missing_for(view: &SeatView<'_>, memory: &Memory) -> Vec<Resource> {
    let mut unmet = project_gaps(view, memory);
    for resource in missing(view) {
        if !unmet.contains(&resource) {
            unmet.push(resource);
        }
    }
    unmet
}

pub(crate) fn project_for(view: &SeatView<'_>, memory: &Memory) -> Option<(Pos, Resource)> {
    let preferred = project_gaps(view, memory);
    let unmet = missing(view);
    if unmet.is_empty() && preferred.is_empty() {
        return None;
    }
    let start = capital(view)?;
    let cities: Vec<_> = view.cities().iter().map(|c| (c.x, c.y)).collect();
    frontier(Grid::new(view), start, &preferred, |p| {
        let tile = view.tile(p.0, p.1)?;
        if tile.owner != Some(view.seat()) || tile.terrain.is_water() {
            return None;
        }
        let road = tile.road || tile.railroad || cities.contains(&p);
        Some((
            road,
            tile.resource
                .filter(|r| preferred.contains(r) || unmet.contains(r)),
        ))
    })
}

// Zero-one BFS. Roads cost zero, new segments one. Build the first missing
// segment from the capital, including when the source itself has a road.
// Foreign routes and shipping are intentionally outside worker planning.
fn frontier(
    grid: Grid,
    start: Pos,
    preferred: &[Resource],
    mut tile: impl FnMut(Pos) -> Option<(bool, Option<Resource>)>,
) -> Option<(Pos, Resource)> {
    let mut queue = VecDeque::from([(start, 0, None)]);
    let mut best = BTreeMap::from([(start, 0)]);
    let mut fallback = None;
    while let Some((pos, cost, gap)) = queue.pop_front() {
        if best[&pos] != cost {
            continue;
        }
        // Allow at most one extra segment to unlock the signature unit.
        if fallback.is_some_and(|(distance, _)| cost > distance + 1) {
            break;
        }
        if let Some(first) = gap
            && let Some((_, Some(resource))) = tile(pos)
        {
            if preferred.is_empty() || preferred.contains(&resource) {
                return Some((first, resource));
            }
            fallback.get_or_insert((cost, (first, resource)));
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
    fallback.map(|(_, job)| job)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connect_the_gap_to_a_roaded_source_across_the_seam() {
        let grid = Grid::wrapping(20, 10);
        let road = frontier(grid, (0, 4), &[], |p| match p {
            (19, 4) => Some((false, None)),
            (18, 4) => Some((true, Some(Resource::Iron))),
            _ => None,
        });
        assert_eq!(road, Some(((19, 4), Resource::Iron)));
        assert_eq!(
            frontier(grid, (0, 4), &[], |p| (p == (18, 4))
                .then_some((false, Some(Resource::Iron)))),
            None
        );
    }

    #[test]
    fn prefer_a_real_signature_project_but_do_not_detour_forever() {
        let grid = Grid::wrapping(20, 10);
        let project = |target, preferred: &[Resource]| {
            frontier(grid, (0, 4), preferred, |p| match p {
                (19, 4) => Some((false, Some(Resource::Iron))),
                (x, 4) if (1..=target).contains(&x) => {
                    Some((false, (x == target).then_some(Resource::Horses)))
                }
                _ => None,
            })
        };
        assert_eq!(project(2, &[]), Some(((19, 4), Resource::Iron)));
        assert_eq!(
            project(2, &[Resource::Horses]),
            Some(((1, 4), Resource::Horses))
        );
        assert_eq!(
            project(3, &[Resource::Horses]),
            Some(((19, 4), Resource::Iron))
        );
    }
}
