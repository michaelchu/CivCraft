//! Manual and event-driven citizen placement: removing workers and
//! specialists, rearranging workers after city events, government changes and
//! AI emergencies, assigning specialists, toggling worked tiles, and
//! reconciling worker counts. The CM solver itself lives in `city_manager`.

use super::{City, Simulation};
use crate::sim::output_slot;
use crate::sim::{CityId, Specialist};
use crate::sim::{MapWrap, city_radius_order_key};

impl City {
    pub(crate) fn tile_workers(&self) -> i32 {
        (self.size - self.resisting() - self.total_specialists()).max(0)
    }

    /// Citizens the city manager may place. It leaves Policemen and Civil
    /// Engineers, which only a player assigns, where they are.
    pub(in crate::sim) fn movable_citizens(&self) -> i32 {
        (self.size - self.resisting() - self.policemen() - self.civil_engineers()).max(0)
    }

    pub(in crate::sim) fn remove_specialists(&mut self, mut excess: i32) {
        // Remove entertainers first, then scientists, taxmen, policemen, and civil engineers.
        for index in [2, 0, 1, 3, 4] {
            if let Some(count) = self.specialist_count_mut(index) {
                let removed = excess.min(*count);
                *count -= removed;
                excess -= removed;
            }
        }
    }

    pub(in crate::sim) fn remove_citizen_assignments(&mut self, loss: i32, wrap: MapWrap) {
        let before = self.total_specialists();
        self.remove_specialists(loss);
        let remaining = loss - (before - self.total_specialists());
        if remaining <= 0 {
            return;
        }
        // cityturn.c:city_reduce_workers removes the first worked fields in
        // native city-index order, before the whole city is rearranged.
        let mut order: Vec<_> = wrap.city_radius(self.x, self.y).collect();
        order.sort_by_key(|&(dx, dy, _, _)| city_radius_order_key(dx, dy));
        let removed: std::collections::HashSet<_> = order
            .into_iter()
            .map(|(_, _, x, y)| (x, y))
            .filter(|tile| self.worked_tiles.contains(tile))
            .take(remaining as usize)
            .collect();
        self.worked_tiles.retain(|tile| !removed.contains(tile));
    }
}

impl Simulation {
    /// Whether `owner` knows the technology `specialist` needs.
    pub(in crate::sim) fn specialist_available(
        &self,
        owner: usize,
        specialist: Specialist,
    ) -> bool {
        specialist
            .prerequisite()
            .is_none_or(|tech| self.has_tech(owner, tech))
    }

    /// Makes entertainers of the specialists the city's owner may not employ,
    /// as after a capture or in a save from before the requirement.
    pub(in crate::sim) fn release_unavailable_specialists(&mut self, index: usize) {
        for specialist in Specialist::ALL {
            if !self.specialist_available(self.cities[index].owner, specialist) {
                let city = &mut self.cities[index];
                let released = std::mem::take(city.specialist_mut(specialist));
                *city.entertainers_mut() += released;
            }
        }
    }

    pub(in crate::sim) fn arrange_city_event_workers(&mut self, city_id: CityId) {
        // The event may have given the city a new owner.
        if let Some(index) = self.city_index_by_id(city_id) {
            self.release_unavailable_specialists(index);
        }
        let mut occupied = std::collections::HashSet::new();
        let mut displaced = Vec::new();
        // Native city_map_update_all removes invalid workers, staging each
        // displaced citizen as the default specialist until queued CM runs.
        // Do not greedily fill those vacancies before the event city chooses.
        for index in 0..self.cities.len() {
            let city = &self.cities[index];
            let workers = city.tile_workers().max(0) as usize;
            let tiles: Vec<_> = city
                .worked_tiles
                .iter()
                .copied()
                .take(workers)
                .filter(|&(x, y)| self.tile_can_support_worker(city, x, y))
                .filter(|tile| occupied.insert(*tile))
                .collect();
            let missing = workers.saturating_sub(tiles.len());
            if missing > 0 {
                displaced.push(city.id);
            }
            *self.cities[index].entertainers_mut() += missing as i32;
            self.cities[index].worked_tiles = tiles;
        }
        // citytools founding/transfer arranges the event city before thawing
        // displaced neighboring cities. Existing valid manual allocations in
        // other cities remain untouched.
        let mut queue = vec![city_id];
        queue.extend(displaced.into_iter().filter(|&id| id != city_id));
        for id in queue {
            let Some(index) = self.city_index_by_id(id) else {
                continue;
            };
            for tile in &self.cities[index].worked_tiles {
                occupied.remove(tile);
            }
            let arranged = self.city_manager_result(&self.cities[index], &occupied);
            occupied.extend(arranged.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = arranged.worked_tiles;
            self.cities[index].specialists = arranged.specialists;
        }
    }

    pub(in crate::sim) fn arrange_ai_emergency_workers(&mut self, owner: usize) {
        let indices: Vec<_> = self
            .player_cities_ordered(owner)
            .filter_map(|city| {
                self.cities
                    .iter()
                    .position(|candidate| candidate.id == city.id)
            })
            .collect();
        let mut occupied: std::collections::HashSet<_> = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied())
            .collect();
        for index in indices {
            let city = self.cities[index].clone();
            let forecast = self.city_forecast(&city);
            let surplus = self.city_manager_surplus(&city, &forecast);
            // daicity.c:CITY_EMERGENCY or a full granary, not an arbitrary
            // low-food threshold or unconditional optimization every phase.
            if surplus[output_slot::SHIELD] >= 0
                && !forecast.disorder
                && city.food + surplus[output_slot::FOOD] >= 0
                && city.food != self.city_growth_box(&city)
            {
                continue;
            }
            for tile in &city.worked_tiles {
                occupied.remove(tile);
            }
            // daicity.c:resolve_city_emergency first frees every eligible
            // tile in the emergency city's radius that another same-owner
            // city is working. The donor keeps its population by converting
            // each displaced worker to the default specialist.
            let reclaim: Vec<_> = self
                .map_city_radius(&city)
                .filter_map(|(_, _, x, y)| {
                    let tile = (x, y);
                    if !self.tile_can_support_worker(&city, x, y) {
                        return None;
                    }
                    self.cities
                        .iter()
                        .enumerate()
                        .find(|(other_index, other)| {
                            *other_index != index
                                && other.owner == owner
                                && other.worked_tiles.contains(&tile)
                        })
                        .map(|(other_index, _)| (tile, other_index))
                })
                .collect();
            let mut donors = Vec::new();
            for (tile, donor_index) in reclaim {
                if let Some(worker) = self.cities[donor_index]
                    .worked_tiles
                    .iter()
                    .position(|&worked| worked == tile)
                {
                    self.cities[donor_index].worked_tiles.remove(worker);
                    *self.cities[donor_index].entertainers_mut() += 1;
                    occupied.remove(&tile);
                    if !donors.contains(&donor_index) {
                        donors.push(donor_index);
                    }
                }
            }
            let arranged = self.city_manager_result(&city, &occupied);
            occupied.extend(arranged.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = arranged.worked_tiles;
            self.cities[index].specialists = arranged.specialists;
            // daicity.c:resolve_city_emergency queues each donor with
            // city_freeze_workers_queue, so the donor is arranged again after
            // losing its tile instead of keeping an entertainer in its place.
            for donor in donors {
                for tile in &self.cities[donor].worked_tiles {
                    occupied.remove(tile);
                }
                let rearranged = self.city_manager_result(&self.cities[donor], &occupied);
                occupied.extend(rearranged.worked_tiles.iter().copied());
                self.cities[donor].worked_tiles = rearranged.worked_tiles;
                self.cities[donor].specialists = rearranged.specialists;
            }
        }
    }

    pub(in crate::sim) fn arrange_government_workers(&mut self, owner: usize) {
        let indices: Vec<_> = self
            .player_cities_ordered(owner)
            .filter_map(|city| {
                self.cities
                    .iter()
                    .position(|candidate| candidate.id == city.id)
            })
            .collect();
        let mut occupied: std::collections::HashSet<_> = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied())
            .collect();
        for index in indices {
            for tile in &self.cities[index].worked_tiles {
                occupied.remove(tile);
            }
            let arranged = self.city_manager_result(&self.cities[index], &occupied);
            occupied.extend(arranged.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = arranged.worked_tiles;
            self.cities[index].specialists = arranged.specialists;
        }
    }

    pub(in crate::sim) fn assign_specialist(
        &mut self,
        city_id: CityId,
        index: usize,
        delta: i32,
    ) -> bool {
        if self.governor_controls(city_id) {
            return false;
        }
        let actor = self.actor();
        if delta == 1
            && !Specialist::from_index(index)
                .is_some_and(|specialist| self.specialist_available(actor, specialist))
        {
            return false;
        }
        let Some(city) = self
            .cities
            .iter_mut()
            .find(|city| city.id == city_id && city.owner == actor)
        else {
            return false;
        };
        if index >= City::SPECIALIST_COUNT
            || !matches!(delta, -1 | 1)
            || (delta == 1 && city.tile_workers() == 0)
            || (delta == -1 && city.specialist_count(index) == 0)
        {
            return false;
        }
        if let Some(count) = city.specialist_count_mut(index) {
            *count += delta;
        }
        self.reconcile_city_workers();
        true
    }

    pub(in crate::sim) fn tile_can_support_worker(&self, city: &City, x: i32, y: i32) -> bool {
        self.tile(x, y).owner == Some(city.owner)
            && !self.any_city_at_cached(x, y)
            && !self.any_unit_at(x, y, |unit| {
                unit.kind.is_military()
                    && unit.transport.is_none()
                    && self.at_war(unit.owner, city.owner)
            })
    }

    pub(crate) fn can_assign_city_tile(&self, city: &City, x: i32, y: i32) -> bool {
        self.map_city_radius(city)
            .any(|(_, _, tx, ty)| (x, y) == (tx, ty))
            && self.tile_can_support_worker(city, x, y)
            && !self
                .cities
                .iter()
                .any(|other| other.worked_tiles.contains(&(x, y)))
    }

    pub(in crate::sim) fn toggle_city_tile(&mut self, id: CityId, x: i32, y: i32) -> bool {
        if self.governor_controls(id) {
            return false;
        }
        let Some(index) = self
            .cities
            .iter()
            .position(|city| city.id == id && self.is_actor(city.owner))
        else {
            return false;
        };
        let city = &self.cities[index];
        if let Some(tile) = city.worked_tiles.iter().position(|&pos| pos == (x, y)) {
            self.cities[index].worked_tiles.remove(tile);
            *self.cities[index].entertainers_mut() += 1;
        } else {
            let Some(specialist) = [2, 0, 1, 3, 4]
                .into_iter()
                .find(|&i| city.specialist_count(i) > 0)
            else {
                return false;
            };
            if !self.can_assign_city_tile(city, x, y) {
                return false;
            }
            if let Some(count) = self.cities[index].specialist_count_mut(specialist) {
                *count -= 1;
            }
            self.cities[index].worked_tiles.push((x, y));
        }
        true
    }

    /// The tiles a citizen of `city` without one may go to, best first.
    fn free_city_tiles(
        &self,
        city: &City,
        occupied: &std::collections::HashSet<(i32, i32)>,
    ) -> Vec<(i32, i32)> {
        let mut candidates: Vec<_> = self
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|at| !occupied.contains(at))
            .filter(|&(x, y)| self.tile_can_support_worker(city, x, y))
            .map(|(x, y)| {
                let (food, shields, trade) = self.city_tile_yields(city, x, y, false, None);
                (food * 4 + shields * 3 + trade * 2, (x, y))
            })
            .collect();
        candidates.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        candidates.into_iter().map(|(_, at)| at).collect()
    }

    /// The citizen working `tile` leaves it as it becomes polluted
    /// (`0x5e992d`): for the best free clean tile, or else to be an
    /// entertainer. Nobody else moves, and nothing keeps a later arrangement
    /// or the player from putting a citizen back.
    pub(in crate::sim) fn leave_polluted_tile(&mut self, city_id: CityId, tile: (i32, i32)) {
        let Some(index) = self.city_index_by_id(city_id) else {
            return;
        };
        let Some(worker) = self.cities[index]
            .worked_tiles
            .iter()
            .position(|&at| at == tile)
        else {
            return;
        };
        let occupied = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied())
            .collect();
        let refuge = self
            .free_city_tiles(&self.cities[index], &occupied)
            .into_iter()
            .find(|&(x, y)| !self.tile(x, y).pollution);
        let city = &mut self.cities[index];
        city.worked_tiles.remove(worker);
        match refuge {
            Some(at) => city.worked_tiles.push(at),
            None => *city.entertainers_mut() += 1,
        }
    }

    pub(in crate::sim) fn reconcile_city_workers(&mut self) {
        let mut occupied = std::collections::HashSet::new();
        // Preserve existing assignments before placing any newly available workers.
        for index in 0..self.cities.len() {
            let city = &self.cities[index];
            let tiles = city
                .worked_tiles
                .iter()
                .copied()
                .filter(|&(x, y)| self.tile_can_support_worker(city, x, y))
                .filter(|pos| !occupied.contains(pos))
                .take(city.tile_workers() as usize)
                .collect::<Vec<_>>();
            occupied.extend(tiles.iter().copied());
            self.cities[index].worked_tiles = tiles;
        }
        for index in 0..self.cities.len() {
            let city = &self.cities[index];
            let needed = city.tile_workers() as usize - city.worked_tiles.len();
            if needed == 0 {
                continue;
            }
            let candidates = self.free_city_tiles(city, &occupied);
            let city = &mut self.cities[index];
            for pos in candidates.into_iter().take(needed) {
                city.worked_tiles.push(pos);
                occupied.insert(pos);
            }
            *city.entertainers_mut() += city.tile_workers() - city.worked_tiles.len() as i32;
        }
    }
}
