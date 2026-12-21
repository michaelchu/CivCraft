//! Labour follows local demand. A worker sees the same food constraints and
//! production emphasis that the city uses when it chooses a tile to work.

use super::super::{
    constants::{ARRANGE_FOOD, ARRANGE_STARVING_FOOD, REVIEW_TURNS},
    geometry::Grid,
    memory::Memory,
};
use civcraft_sim::agent_api::{Building, CityDetails, SeatView, WorkOption};
use std::collections::{BTreeMap, BTreeSet};

type Pos = (i32, i32);
type Weights = (f64, f64, f64);
type Output = (i32, i32, i32);

pub(super) fn weights(city: &CityDetails, memory: &Memory, food: f64) -> Weights {
    let d = &memory.director;
    let p = d.priorities;
    let workshop =
        city.buildings.contains(&Building::BARRACKS) || city.buildings.contains(&Building::FACTORY);
    let commerce = city.buildings.contains(&Building::LIBRARY)
        || city.buildings.contains(&Building::MARKETPLACE);
    let grow = city.size < city.growth.size_limit && city.food_surplus >= 0;
    let f = if grow {
        food + f64::from(p.expansion.saturating_sub(60)) / 50.
    } else {
        food
    };
    let s = if workshop || d.crisis {
        p.industry.max(p.defense).max(p.offense)
    } else {
        p.industry
    };
    let t = p.economy.max(p.science);
    let multiplier = if commerce { 1.5 } else { 1. };
    (
        f,
        2. + f64::from(s.saturating_sub(45)) / 50.,
        1. + multiplier * f64::from(t.saturating_sub(45)) / 70.,
    )
}

#[derive(Default)]
pub(in crate::sonata) struct Crew {
    worked: BTreeMap<Pos, Weights>,
    assigned: BTreeSet<Pos>,
}

impl Crew {
    pub(in crate::sonata) fn for_seat(
        view: &SeatView<'_>,
        memory: &Memory,
        project: Option<Pos>,
    ) -> Option<Self> {
        if !memory.director.enabled {
            return None;
        }
        let units = view.units();
        if !units
            .iter()
            .any(|u| u.kind.stats().can_work && !u.busy && u.moves_left > 0)
        {
            return None;
        }
        let mut crew = Self::default();
        crew.assigned.extend(project);
        crew.assigned.extend(
            units
                .iter()
                .filter(|u| u.kind.stats().can_work && u.busy)
                .map(|u| (u.x, u.y)),
        );
        for city in view.cities() {
            let Some(details) = view.city_details(city.id) else {
                continue;
            };
            let food = if details.food_surplus < 0 {
                ARRANGE_STARVING_FOOD
            } else if details.size >= details.growth.size_limit {
                1.
            } else {
                ARRANGE_FOOD
            };
            let demand = weights(&details, memory, food);
            crew.worked
                .extend(details.worked_tiles.into_iter().map(|t| (t, demand)));
        }
        Some(crew)
    }

    pub(in crate::sonata) fn reserve(&mut self, pos: Pos) {
        self.assigned.insert(pos);
    }

    /// A two-step detour for a worked tile is worthwhile. Longer walks
    /// compete with nearer projects. Route and exposure checks still apply.
    pub(in crate::sonata) fn rank(&self, grid: Grid, here: Pos, targets: &mut Vec<Pos>) {
        targets.retain(|t| !self.assigned.contains(t));
        targets.sort_by_cached_key(|&t| {
            let worked = self.worked.contains_key(&t);
            (grid.distance(here, t) - 2 * i32::from(worked), !worked)
        });
    }

    pub(in crate::sonata) fn priority(
        &self,
        here: Pos,
        now: Output,
        job: &WorkOption,
    ) -> Option<(i32, Output)> {
        let &(f, s, t) = self.worked.get(&here)?;
        let gain = f * f64::from(job.yields.0 - now.0)
            + s * f64::from(job.yields.1 - now.1)
            + t * f64::from(job.yields.2 - now.2);
        let duration = (2 * REVIEW_TURNS as i32 - job.turns).max(1);
        Some((
            (100. * gain * f64::from(duration)).round() as i32,
            job.yields,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::WorkKind;

    #[test]
    fn one_worker_per_destination_across_the_map_seam() {
        let mut crew = Crew::default();
        crew.worked.insert((18, 4), (1., 2., 1.));
        let mut destinations = vec![(1, 4), (18, 4)];
        let grid = Grid::wrapping(20, 10);
        crew.rank(grid, (0, 4), &mut destinations);
        assert_eq!(destinations[0], (18, 4));
        crew.reserve(destinations[0]);
        crew.rank(grid, (0, 4), &mut destinations);
        assert_eq!(destinations, [(1, 4)]);
    }

    #[test]
    fn spare_food_releases_a_worker_to_raise_production() {
        let mut crew = Crew::default();
        let tile = (4, 2);
        let food = WorkOption {
            kind: WorkKind::Irrigation,
            turns: 5,
            yields: (3, 1, 0),
        };
        let mine = WorkOption {
            kind: WorkKind::Mine,
            turns: 5,
            yields: (2, 2, 0),
        };
        let priority = |crew: &Crew, job| crew.priority(tile, (2, 1, 0), job).unwrap();
        crew.worked.insert(tile, (6., 2., 1.));
        assert!(priority(&crew, &food) > priority(&crew, &mine));
        crew.worked.insert(tile, (1., 2., 1.));
        assert!(priority(&crew, &food) < priority(&crew, &mine));
    }
}
