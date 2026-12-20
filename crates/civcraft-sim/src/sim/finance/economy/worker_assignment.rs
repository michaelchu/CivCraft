//! Manual and event-driven citizen placement: removing workers and
//! specialists, rearranging workers after city events, government changes and
//! AI emergencies, assigning specialists, toggling worked tiles, and
//! reconciling worker counts. The CM solver itself lives in `city_manager`.

use super::{City, Simulation};
use crate::sim::output_slot;
use crate::sim::{CityId, Specialist};
use std::collections::{HashMap, HashSet};

impl City {
    pub(crate) fn tile_workers(&self) -> i32 {
        (self.size - self.resisting() - self.total_specialists()).max(0)
    }

    /// Citizens the city manager may place. It leaves Policemen and Civil
    /// Engineers, which only a player assigns, where they are.
    pub(in crate::sim) fn movable_citizens(&self) -> i32 {
        (self.size - self.resisting() - self.policemen() - self.civil_engineers()).max(0)
    }

    /// Jobs have no persistent citizen IDs. Use the saved order of worked
    /// tiles followed by the campaign specialist slots for active residents.
    pub(in crate::sim) fn release_job(&mut self, mut slot: usize) {
        if slot < self.worked_tiles.len() {
            self.worked_tiles.remove(slot);
            return;
        }
        slot -= self.worked_tiles.len();
        for job in Specialist::ALL {
            let count = self.specialist_mut(job);
            if slot < *count as usize {
                *count -= 1;
                return;
            }
            slot -= *count as usize;
        }
        // An unassigned citizen has no job to release.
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
        // Preserve valid manual jobs. Replan the event city and any town
        // whose assignment no longer fits its population or territory.
        let mut reserved = HashMap::new();
        let mut pending = vec![city_id];
        for city in &self.cities {
            let mut count = 0;
            for &(x, y) in city.worked_tiles.iter().take(city.tile_workers() as usize) {
                if self.tile_can_support_worker(city, x, y)
                    && let std::collections::hash_map::Entry::Vacant(slot) = reserved.entry((x, y))
                {
                    slot.insert(city.id);
                    count += 1;
                }
            }
            if city.id != city_id
                && (count != city.tile_workers() || count as usize != city.worked_tiles.len())
            {
                pending.push(city.id);
            }
        }
        self.plan_city_jobs(pending, reserved);
    }

    pub(in crate::sim) fn arrange_ai_emergency_workers(&mut self, owner: usize) {
        // A neighbor's worked tile is a reservation, even during a crisis.
        // Plan in city order so two towns cannot claim the same idle tile.
        let pending: Vec<_> = self
            .player_cities_ordered(owner)
            .filter_map(|city| {
                let output = self.city_forecast(city);
                let net = self.city_manager_surplus(city, &output);
                let hunger = city.food + net[output_slot::FOOD] < 0;
                let ready = city.food >= self.city_growth_box(city);
                (output.disorder || hunger || net[output_slot::SHIELD] < 0 || ready)
                    .then_some(city.id)
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        let reserved = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().map(|&tile| (tile, city.id)))
            .collect();
        self.plan_city_jobs(pending, reserved);
    }

    fn plan_city_jobs(&mut self, pending: Vec<CityId>, holders: HashMap<(i32, i32), CityId>) {
        let mut reserved: HashSet<_> = holders.keys().copied().collect();
        for id in pending {
            let Some(index) = self.city_index_by_id(id) else {
                continue;
            };
            let city = &self.cities[index];
            for tile in &city.worked_tiles {
                if holders.get(tile) == Some(&id) {
                    reserved.remove(tile);
                }
            }
            let plan = self.city_manager_result(city, &reserved);
            reserved.extend(plan.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = plan.worked_tiles;
            self.cities[index].specialists = plan.specialists;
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
        let mut occupied = std::collections::HashSet::with_capacity(self.cities.len() * 24);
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
            // Nearly always nothing changed; do not touch the cities then.
            if self.cities[index].worked_tiles != tiles {
                self.cities[index].worked_tiles = tiles;
            }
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
