//! How a Worker chooses its job, in Civ III's order (`Unit_ai_move_terraformer`,
//! `0x45ea70`). Computer Workers and a person's automated ones share it.

use super::{BTreeMap, HashSet, Simulation, Unit, WorkKind};
use crate::sim::{City, CityId, Contamination, Government, Terrain, Tile, UnitId};

/// Where this phase's Workers are heading, and what for.
#[derive(Default)]
pub(in crate::sim) struct WorkMap {
    pub(super) orders: BTreeMap<UnitId, ((i32, i32), WorkKind)>,
}

#[derive(Clone)]
pub(super) struct WorkerPlan {
    pub destination: (i32, i32),
    pub activity: WorkKind,
    pub path: Vec<(i32, i32)>,
    /// The city whose tile this is, which becomes the Worker's home.
    pub city: Option<CityId>,
}

const CONTAMINATIONS: [Contamination; 3] = [
    Contamination::Pollution,
    Contamination::Fallout,
    Contamination::Craters,
];
/// Workers that may share one tile (`0x437e3f`).
const WORKERS_PER_TILE: usize = 2;

impl Simulation {
    /// The tile `actor` would have after `activity`, and how long it takes.
    pub(super) fn worker_projection(
        &self,
        actor: &Unit,
        activity: WorkKind,
    ) -> Option<(Tile, i32)> {
        let done = |tile: &Tile| match activity {
            WorkKind::Road => tile.road,
            // A railroad goes on a road only.
            WorkKind::Railroad => tile.railroad || !tile.road,
            WorkKind::Irrigation => tile.irrigation,
            WorkKind::Mine => tile.mine,
            _ => false,
        };
        if !actor.kind.is_worker()
            || actor.transport.is_some()
            || done(self.tile(actor.x, actor.y))
            || !self.work_action_available_for_unit_fail_closed(actor, activity, (actor.x, actor.y))
        {
            return None;
        }
        let mut tile = self.tile(actor.x, actor.y).clone();
        let time = match activity {
            WorkKind::Road if tile.road => return None,
            WorkKind::Railroad if tile.railroad => return None,
            WorkKind::Irrigation if tile.irrigation => return None,
            WorkKind::Mine if tile.mine => return None,
            WorkKind::Road | WorkKind::Railroad | WorkKind::Irrigation | WorkKind::Mine => {
                if !crate::sim::action_rules::apply_work_extra(&mut tile, activity) {
                    return None;
                }
                self.work_activity_time_fail_closed(activity, tile.terrain)
            }
            WorkKind::Clean(target) if tile.has_contamination(target) => {
                match target {
                    Contamination::Pollution => tile.pollution = false,
                    Contamination::Fallout => tile.fallout = false,
                    Contamination::Craters => tile.craters = false,
                };
                self.work_activity_time(activity, tile.terrain).ok()?
            }
            WorkKind::Cultivate | WorkKind::Plant => {
                let (terrain, _) = self.terrain_work(actor, activity)?;
                let time = self.work_activity_time_fail_closed(activity, tile.terrain);
                tile.apply_terrain_change(terrain);
                time
            }
            _ => return None,
        };
        (time > 0).then_some((tile, time))
    }

    fn worker_probe(&self, actor: &Unit, (x, y): (i32, i32)) -> Unit {
        let mut probe = actor.clone();
        (probe.x, probe.y) = (x, y);
        probe
    }

    /// What a tile needs (`City_instruct_worker`, `0x437630`): cleaning,
    /// clearing, a road, a railroad, then irrigation or a mine. Computer
    /// Workers never plant: the original would only on Tundra (`0x45f513`),
    /// where the Civilopedia and our rules allow no forest.
    pub(super) fn job_on_tile(&mut self, actor: &Unit, at: (i32, i32)) -> Option<WorkKind> {
        if self.tile(at.0, at.1).terrain.is_water() || self.city_at(at.0, at.1).is_some() {
            return None;
        }
        let probe = self.worker_probe(actor, at);
        for target in CONTAMINATIONS {
            let kind = WorkKind::Clean(target);
            if self.worker_projection(&probe, kind).is_some() {
                return Some(kind);
            }
        }
        let terrain = self.tile(at.0, at.1).terrain;
        if matches!(terrain, Terrain::Forest | Terrain::Jungle | Terrain::Marsh)
            && let Some((after, _)) = self.worker_projection(&probe, WorkKind::Cultivate)
            && change_pays(terrain, after.terrain)
        {
            return Some(WorkKind::Cultivate);
        }
        [WorkKind::Road, WorkKind::Railroad]
            .into_iter()
            .find(|&kind| self.worker_projection(&probe, kind).is_some())
            .or_else(|| self.irrigate_or_mine(&probe))
    }

    /// The terrain bonuses a tile could use: zero where the work is neither
    /// done nor possible.
    fn improvement_bonuses(&self, probe: &Unit) -> (i32, i32) {
        let tile = self.tile(probe.x, probe.y);
        let irrigation = tile.irrigation
            || self
                .worker_projection(probe, WorkKind::Irrigation)
                .is_some();
        let mine = tile.mine || self.worker_projection(probe, WorkKind::Mine).is_some();
        (
            if irrigation {
                tile.terrain.irrigation_bonus()
            } else {
                0
            },
            if mine { tile.terrain.mine_bonus() } else { 0 },
        )
    }

    /// Food and shields of the bare tile with its resource.
    fn bare_yields(&self, probe: &Unit) -> (i32, i32) {
        let tile = self.tile(probe.x, probe.y);
        let resource = tile
            .active_resource()
            .filter(|&resource| self.resource_visible_to(probe.owner, resource));
        let (food, shields, _) = tile.terrain.yields_with_resource(resource, tile.river);
        (food, shields)
    }

    /// Whether a tie between the two bonuses goes to irrigation, leaving the
    /// neighbours aside: `None` where they decide.
    fn tie_wants_irrigation(&self, probe: &Unit, irrigation: i32) -> Option<bool> {
        let (food, shields) = self.bare_yields(probe);
        let despotic = matches!(
            self.players[probe.owner].government,
            Government::ANARCHY | Government::DESPOTISM
        );
        // A despot loses the third food, so a rich tile is better mined.
        if despotic && food <= 2 && food + irrigation > 2 && shields > 2 {
            Some(false)
        } else if food != 2 {
            Some(food < 2)
        } else if shields > 1 || probe.y.rem_euclid(2) == 1 {
            Some(true)
        } else {
            None
        }
    }

    /// Irrigation or a mine (`0x42d390`): the larger terrain bonus. On a tie
    /// what is there stays; wheat and cattle are mined, poorer land is
    /// irrigated and open grassland takes turns. `None` when nothing is to do.
    pub(super) fn irrigate_or_mine(&mut self, probe: &Unit) -> Option<WorkKind> {
        let (irrigation, mine) = self.improvement_bonuses(probe);
        let tile = self.tile(probe.x, probe.y);
        let irrigate = if irrigation <= 0 {
            false
        } else if irrigation != mine {
            irrigation > mine
        } else if tile.mine || tile.irrigation {
            return None;
        } else {
            self.tie_wants_irrigation(probe, irrigation)
                .unwrap_or_else(|| {
                    // Mined only when three of the four neighbours irrigate.
                    let irrigating = [1, 3, 5, 7]
                        .into_iter()
                        .filter_map(|side| self.map_wrap.eight_way_neighbor(probe.x, probe.y, side))
                        .filter(|&at| self.wants_irrigation(&self.worker_probe(probe, at)))
                        .count();
                    irrigating < 3
                })
        };
        let kind = if irrigate {
            WorkKind::Irrigation
        } else {
            WorkKind::Mine
        };
        self.worker_projection(probe, kind).map(|_| kind)
    }

    fn wants_irrigation(&self, probe: &Unit) -> bool {
        if self.tile(probe.x, probe.y).irrigation {
            return true;
        }
        let (irrigation, mine) = self.improvement_bonuses(probe);
        irrigation > 0
            && (irrigation > mine
                || irrigation == mine
                    && !self.tile(probe.x, probe.y).mine
                    && self.tie_wants_irrigation(probe, irrigation) == Some(true))
    }

    /// Our own Workers on `at` or walking there, besides `actor`.
    pub(super) fn workers_at(&self, actor: &Unit, at: (i32, i32)) -> usize {
        self.units
            .iter()
            .filter(|unit| {
                unit.id != actor.id
                    && unit.owner == actor.owner
                    && unit.kind.is_worker()
                    && ((unit.x, unit.y) == at || self.goto_orders.get(unit.id) == Some(at))
            })
            .count()
    }

    /// Whether an enemy fighting unit is within three tiles on the same land
    /// (`0x45eae3`). An escort does not count.
    pub(super) fn worker_in_danger(&self, owner: usize, at: (i32, i32)) -> bool {
        let continents = self.continent_labels();
        self.worker_threats(&continents, owner).near(self, at)
    }

    /// [`Self::worker_in_danger`] for a caller that asks about many tiles and
    /// fetched the landmass labels once. The enemy's fighting units are
    /// gathered at the first question and serve every later one.
    pub(super) fn worker_threats<'a>(
        &self,
        continents: &'a [usize],
        owner: usize,
    ) -> WorkerThreats<'a> {
        WorkerThreats {
            continents,
            owner,
            units: std::cell::OnceCell::new(),
        }
    }

    fn same_land_on(&self, continents: &[usize], a: (i32, i32), b: (i32, i32)) -> bool {
        continents[self.map_wrap.index(a.0, a.1)] == continents[self.map_wrap.index(b.0, b.1)]
    }

    /// The city a Worker works for: the one it has, else the nearest on its
    /// land (`0x45ebf5`).
    pub(super) fn worker_home(&self, actor: &Unit) -> Option<&City> {
        let here = (actor.x, actor.y);
        let continents = self.continent_labels();
        let continents = &continents;
        let ours = || {
            self.cities_owned_by(actor.owner)
                .filter(move |city| self.same_land_on(continents, here, (city.x, city.y)))
        };
        ours()
            .find(|city| actor.home_city == Some(city.id))
            .or_else(|| ours().min_by_key(|city| self.map_distance(here.0, here.1, city.x, city.y)))
    }

    fn workers_homed(&self, actor: &Unit, city: CityId) -> usize {
        self.units
            .iter()
            .filter(|unit| {
                unit.id != actor.id
                    && unit.owner == actor.owner
                    && unit.kind.is_worker()
                    && unit.home_city == Some(city)
            })
            .count()
    }

    /// A tile's worth once improved (`0x438114`), in the original's weights.
    fn worker_score(&mut self, city: &City, probe: &Unit, job: WorkKind) -> i32 {
        let at = (probe.x, probe.y);
        let mut tile = self
            .worker_projection(probe, job)
            .map_or_else(|| self.tile(at.0, at.1).clone(), |(tile, _)| tile);
        let improvement = if tile.irrigation || tile.mine {
            None
        } else {
            self.with_virtual_tile(at, tile.clone(), |sim| sim.irrigate_or_mine(probe))
        };
        if let Some(kind) = improvement {
            crate::sim::action_rules::apply_work_extra(&mut tile, kind);
        }
        crate::sim::action_rules::apply_work_extra(&mut tile, WorkKind::Road);
        let irrigates = job == WorkKind::Irrigation || improvement == Some(WorkKind::Irrigation);
        let (food, shields, commerce) = self.with_virtual_tile(at, tile, |sim| {
            sim.city_tile_yields_under_government(
                city,
                at.0,
                at.1,
                false,
                None,
                sim.players[city.owner].government,
            )
        });
        let score = food * 56 / 10;
        let score = (shields * 44 + score * 10) / 10 + commerce;
        // 0x4381e8–0x438253: water on its way to a dry city counts twice only
        // when this tile has fresh water or the nation can irrigate without it.
        if irrigates
            && !self.has_fresh_water(city.x, city.y)
            && (self.has_fresh_water(at.0, at.1)
                || self.has_tech(city.owner, crate::rules::Tech::ELECTRICITY))
        {
            score * 2
        } else {
            score
        }
    }

    /// Our land in a city's radius with nothing left to do (`0x4382a0`).
    fn finished_tiles(&mut self, actor: &Unit, city: &City) -> i32 {
        let continents = self.continent_labels();
        let tiles: Vec<_> = self
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|&at| {
                at != (city.x, city.y)
                    && self.tile(at.0, at.1).owner == Some(city.owner)
                    && self.same_land_on(&continents, at, (city.x, city.y))
            })
            .collect();
        tiles
            .into_iter()
            .filter(|&at| self.job_on_tile(actor, at).is_none())
            .count() as i32
    }

    /// The best tile of a city to work on (`City_find_best_tile_to_work`,
    /// `0x437d60`): the first polluted one, else the highest score, however
    /// far. With `capped`, no unworked tile once the city has more finished
    /// ones than it has use for.
    pub(super) fn home_tile(
        &mut self,
        actor: &Unit,
        city: &City,
        capped: bool,
    ) -> Option<((i32, i32), WorkKind)> {
        let tiles: Vec<_> = self
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|&at| at != (city.x, city.y))
            .collect();
        let mut best = None;
        let mut best_score = 0;
        // Nothing below changes land into water, so one fetch serves all.
        let continents = self.continent_labels();
        let threats = self.worker_threats(&continents, actor.owner);
        for at in tiles {
            if self.tile(at.0, at.1).owner != Some(city.owner)
                || !self.same_land_on(&continents, (actor.x, actor.y), at)
                || threats.near(self, at)
                || self.workers_at(actor, at) >= WORKERS_PER_TILE
            {
                continue;
            }
            let Some(job) = self.job_on_tile(actor, at) else {
                continue;
            };
            if matches!(job, WorkKind::Clean(_)) {
                return Some((at, job));
            }
            let probe = self.worker_probe(actor, at);
            let score = self.worker_score(city, &probe, job);
            if score > best_score {
                (best, best_score) = (Some((at, job)), score);
            }
        }
        let (at, job) = best?;
        if capped && !city.worked_tiles.contains(&at) {
            let spare = 1 + i32::from(
                self.capital_of(city.owner)
                    .is_some_and(|capital| capital.id == city.id),
            );
            if self.finished_tiles(actor, city) > city.size + spare {
                return None;
            }
        }
        Some((at, job))
    }

    /// `activity` on `at`, if the Worker can walk there.
    fn walk_to(&self, actor: &Unit, at: (i32, i32), activity: WorkKind) -> Option<WorkerPlan> {
        let target = self.map_wrap.index(at.0, at.1);
        let routes = self.worker_routes_to(actor, Some(HashSet::from([target])));
        Some(WorkerPlan {
            destination: at,
            activity,
            path: routes.path(at)?,
            city: None,
        })
    }

    /// The nearest of `sites`, counting each Worker already there as the way
    /// again (`(path + 1) * (workers + 1)`).
    pub(super) fn nearest_site(
        &self,
        actor: &Unit,
        sites: Vec<(usize, WorkKind)>,
    ) -> Option<WorkerPlan> {
        if sites.is_empty() {
            return None;
        }
        let targets = sites.iter().map(|&(index, _)| index).collect();
        let routes = self.worker_routes_to(actor, Some(targets));
        let (_, index, activity) = sites
            .into_iter()
            .filter_map(|(index, activity)| {
                let cost = routes.costs[index];
                let workers = self.workers_at(actor, self.map_wrap.position(index));
                (cost != i32::MAX && workers < WORKERS_PER_TILE).then(|| {
                    let weight = (i64::from(cost) + 1) * (workers as i64 + 1);
                    (weight, index, activity)
                })
            })
            .min_by_key(|&(weight, index, _)| (weight, index))?;
        let at = self.map_wrap.position(index);
        Some(WorkerPlan {
            destination: at,
            activity,
            path: routes.path(at)?,
            city: None,
        })
    }

    fn pollution_plan(
        &self,
        actor: &Unit,
        within: impl Fn((i32, i32)) -> bool,
    ) -> Option<WorkerPlan> {
        let continents = self.continent_labels();
        let threats = self.worker_threats(&continents, actor.owner);
        let sites = self
            .tiles
            .iter()
            .enumerate()
            .filter(|&(_, tile)| {
                tile.owner == Some(actor.owner) && (tile.pollution || tile.fallout || tile.craters)
            })
            .filter_map(|(index, _)| {
                let at = self.map_wrap.position(index);
                if !within(at)
                    || !self.same_land_on(&continents, (actor.x, actor.y), at)
                    || threats.near(self, at)
                {
                    return None;
                }
                let probe = self.worker_probe(actor, at);
                CONTAMINATIONS
                    .into_iter()
                    .map(WorkKind::Clean)
                    .find(|&kind| self.worker_projection(&probe, kind).is_some())
                    .map(|kind| (index, kind))
            })
            .collect();
        self.nearest_site(actor, sites)
    }

    /// The next tile still without a road on the way from `home` to `goal`,
    /// if nobody else is on it, and how long the whole way is.
    fn road_gap(&self, actor: &Unit, home: &City, goal: (i32, i32)) -> Option<((i32, i32), i32)> {
        let probe = self.worker_probe(actor, (home.x, home.y));
        let target = self.map_wrap.index(goal.0, goal.1);
        let routes = self.worker_routes_to(&probe, Some(HashSet::from([target])));
        let mut at = (home.x, home.y);
        for (dx, dy) in routes.path(goal)? {
            at = self.map_wrap.eight_way_offset(at.0, at.1, dx, dy)?;
            if !self.tile(at.0, at.1).road && self.city_at(at.0, at.1).is_none() {
                return (self.workers_at(actor, at) == 0).then_some((at, routes.costs[target]));
            }
        }
        None
    }

    fn road_plan(&self, actor: &Unit, at: (i32, i32)) -> Option<WorkerPlan> {
        if self.worker_in_danger(actor.owner, at) {
            return None;
        }
        self.worker_projection(&self.worker_probe(actor, at), WorkKind::Road)?;
        self.walk_to(actor, at, WorkKind::Road)
    }

    /// A road to a luxury or strategic resource on our land that `home`
    /// lacks or anyone has yet to hook up: within its borders (`0x45ecb4`),
    /// or anywhere, where one it lacks counts as half as far (`0x45f558`).
    fn resource_road(&self, actor: &Unit, home: &City, within_borders: bool) -> Option<WorkerPlan> {
        // Read-only: one check of the trade network serves every walk below.
        self.ai.advisor_cache.with_memos(|| {
            let reach =
                crate::sim::culture::city_culture_border_radius(self.city_culture_score(home));
            let continents = self.continent_labels();
            let mut ways: Vec<(i32, usize, (i32, i32))> = self
                .tiles
                .iter()
                .enumerate()
                .filter_map(|(index, tile)| {
                    if tile.owner != Some(actor.owner) || !tile.known_by[actor.owner] {
                        return None;
                    }
                    let resource = tile.active_resource().filter(|&resource| {
                        (resource.is_luxury() || resource.is_strategic())
                            && self.resource_visible_to(actor.owner, resource)
                    })?;
                    let at = self.map_wrap.position(index);
                    let lacking = !self.resource_connected_to_city(home, resource);
                    if !self.same_land_on(&continents, (home.x, home.y), at)
                        || within_borders
                            && (!lacking
                                || self.map_wrap.step_distance(home.x, home.y, at.0, at.1) > reach)
                    {
                        return None;
                    }
                    let (gap, way) = self.road_gap(actor, home, at)?;
                    Some((if lacking { way / 2 } else { way }, index, gap))
                })
                .collect();
            ways.sort_unstable();
            ways.into_iter()
                .find_map(|(_, _, gap)| self.road_plan(actor, gap))
        })
    }

    /// A road from `home` to the nearest of our cities it cannot reach
    /// (`0x45f9de`), else to a friendly neighbour (`0x45fb96`).
    fn link_road(&self, actor: &Unit, home: &City) -> Option<WorkerPlan> {
        let (_, network) = self.city_resource_flood(home);
        let mut probe = actor.clone();
        let mut buildable = vec![None; self.tiles.len()];
        let continents = self.continent_labels();
        let threats = self.worker_threats(&continents, actor.owner);
        let mut can_build = |index: usize| {
            *buildable[index].get_or_insert_with(|| {
                let (x, y) = self.map_wrap.position(index);
                (probe.x, probe.y) = (x, y);
                !threats.near(self, (x, y))
                    && self.worker_projection(&probe, WorkKind::Road).is_some()
            })
        };
        // The nearest tile to build on the way found to `target`.
        let gap_on_way = |search: &super::connections::RoadSearch, target: usize| {
            let mut gap = None;
            let mut cursor = target;
            while !network[cursor] {
                let tile = &self.tiles[cursor];
                // Their side of a road to a neighbour is theirs to build.
                if !tile.road && tile.owner.is_none_or(|owner| owner == actor.owner) {
                    gap = Some(self.map_wrap.position(cursor));
                }
                let Some(previous) = search.parents[cursor] else {
                    break;
                };
                cursor = previous;
            }
            gap.filter(|&at| self.workers_at(actor, at) == 0)
        };
        let search = self.road_search(
            actor.owner,
            super::connections::network_tiles(&network),
            None,
            false,
            &mut can_build,
        );
        let own = search.reached.iter().copied().find(|&index| {
            let (x, y) = self.map_wrap.position(index);
            !network[index]
                && self
                    .city_at_cached(x, y)
                    .is_some_and(|city| city.owner == actor.owner)
        });
        if let Some(gap) = own.and_then(|target| gap_on_way(&search, target)) {
            return self.road_plan(actor, gap);
        }
        let capital = self.capital_of(actor.owner)?;
        if !self.trade_network_joins(capital, home) {
            return None;
        }
        for other in 0..self.civilization_count {
            if other == actor.owner
                || !self.player_alive(other)
                || self.contacted_pact(actor.owner, other).is_none()
                || self.at_war(actor.owner, other)
                || self.capitals_connected(actor.owner, other)
            {
                continue;
            }
            let Some(theirs) = self.capital_of(other) else {
                continue;
            };
            // Head for their own network, so both sides build one road.
            let (_, goal) = self.city_resource_flood(theirs);
            let search = self.road_search(
                actor.owner,
                super::connections::network_tiles(&network),
                Some(other),
                false,
                &mut can_build,
            );
            let target = search.reached.iter().copied().find(|&index| goal[index]);
            if let Some(gap) = target.and_then(|target| gap_on_way(&search, target)) {
                return self.road_plan(actor, gap);
            }
        }
        None
    }

    /// The home tile as a plan.
    fn home_plan(&mut self, actor: &Unit, city: &City, capped: bool) -> Option<WorkerPlan> {
        let (at, job) = self.home_tile(actor, city, capped)?;
        let mut plan = self.walk_to(actor, at, job)?;
        plan.city = Some(city.id);
        Some(plan)
    }

    /// Another of our cities with two Workers or fewer and something to do,
    /// preferring the near and the short-handed (`0x460082`).
    fn help_plan(&mut self, actor: &Unit, home: CityId) -> Option<WorkerPlan> {
        let continents = self.continent_labels();
        let others: Vec<_> = self
            .cities_owned_by(actor.owner)
            .filter(|city| {
                city.id != home
                    && self.same_land_on(&continents, (actor.x, actor.y), (city.x, city.y))
            })
            .map(|city| {
                (
                    self.map_wrap.index(city.x, city.y),
                    self.workers_homed(actor, city.id),
                    city.clone(),
                )
            })
            .filter(|&(_, workers, _)| workers <= 2)
            .collect();
        if others.is_empty() {
            return None;
        }
        let targets = others.iter().map(|&(index, ..)| index).collect();
        let routes = self.worker_routes_to(actor, Some(targets));
        let mut others: Vec<_> = others
            .into_iter()
            .filter(|&(index, ..)| routes.costs[index] != i32::MAX)
            .map(|(index, workers, city)| {
                let weight = (workers as i64 + 1) * i64::from(routes.costs[index]);
                (weight, index, city)
            })
            .collect();
        others.sort_by_key(|&(weight, index, _)| (weight, index));
        others
            .into_iter()
            .find_map(|(_, _, city)| self.home_plan(actor, &city, true))
    }

    /// The Worker's next job, in the original's order; `None` when there is
    /// nothing left anywhere.
    pub(super) fn worker_plan(&mut self, actor: &Unit) -> Option<WorkerPlan> {
        if !actor.kind.is_worker() || actor.transport.is_some() {
            return None;
        }
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("worker.plan");
        let home = self.worker_home(actor)?.clone();
        let computer = self.is_classic(actor.owner);
        let in_home: HashSet<_> = self
            .map_city_radius(&home)
            .map(|(_, _, x, y)| (x, y))
            .collect();
        self.resource_road(actor, &home, true)
            .or_else(|| {
                self.pollution_plan(actor, |at| {
                    in_home.contains(&at) && home.worked_tiles.contains(&at)
                })
            })
            .or_else(|| self.home_plan(actor, &home, true))
            .or_else(|| self.resource_road(actor, &home, false))
            .or_else(|| self.link_road(actor, &home))
            .or_else(|| self.help_plan(actor, home.id))
            .or_else(|| computer.then(|| self.colony_job(actor, true)).flatten())
            .or_else(|| {
                (self.workers_homed(actor, home.id) < 3
                    || self.cities_owned_by(actor.owner).count() == 1)
                    .then(|| self.home_plan(actor, &home, false))
                    .flatten()
            })
            .or_else(|| computer.then(|| self.radar_tower_job(actor)).flatten())
            .or_else(|| computer.then(|| self.colony_job(actor, false)).flatten())
            .or_else(|| self.pollution_plan(actor, |_| true))
            .or_else(|| self.pass_job(actor))
            .or_else(|| self.any_road_job(actor))
    }

    /// Whether a Worker would find a tile of its city to improve, and if so
    /// whether a citizen works it.
    pub(in crate::sim) fn improvement_on_worked_land(&mut self, actor: &Unit) -> Option<bool> {
        let city = self.worker_home(actor)?.clone();
        self.home_tile(actor, &city, true)
            .map(|(at, _)| city.worked_tiles.contains(&at))
    }
}

/// Whether replacing a terrain is worth it (`0x42d720`): what it can yield at
/// best must rise, or stay with more food.
fn change_pays(now: Terrain, after: Terrain) -> bool {
    let worth = |terrain: Terrain| {
        let (food, shields, commerce) = terrain.base_yields();
        let irrigation = terrain.irrigation_bonus();
        let all = food
            + shields
            + commerce
            + terrain.road_trade_bonus()
            + irrigation.max(terrain.mine_bonus());
        (all, food + irrigation)
    };
    worth(after) > worth(now)
}

/// The enemy fighting units that can endanger one nation's Workers, with
/// the land each stands on.
pub(super) struct WorkerThreats<'a> {
    continents: &'a [usize],
    owner: usize,
    units: std::cell::OnceCell<Vec<((i32, i32), usize)>>,
}

impl WorkerThreats<'_> {
    /// Whether one of them is within three tiles of `at` on the same land.
    /// The game must be the one the labels came from, its units and wars
    /// unchanged since the first question.
    pub(super) fn near(&self, game: &Simulation, (x, y): (i32, i32)) -> bool {
        let units = self.units.get_or_init(|| {
            game.units
                .iter()
                .filter(|unit| {
                    unit.owner != self.owner
                        && unit.kind.stats().attack > 0
                        && game.at_war(self.owner, unit.owner)
                        && game.spots(self.owner, unit)
                })
                .map(|unit| {
                    let at = (unit.x, unit.y);
                    (at, self.continents[game.map_wrap.index(at.0, at.1)])
                })
                .collect()
        });
        let here = self.continents[game.map_wrap.index(x, y)];
        units
            .iter()
            .any(|&((ux, uy), land)| land == here && game.map_wrap.step_distance(x, y, ux, uy) <= 3)
    }
}
