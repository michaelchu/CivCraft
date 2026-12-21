//! Score only shores the seat has charted and can reach from a real port.
//! Use the same city yields, spacing, resources and front checks as on land.
use super::{Actor, Memory, Mission, SeatView, Stage, Survey, Tile, UnitKind, own, staging};
use crate::sonata::{
    campaigns::Land,
    civilization::Strategy,
    constants::SITE_MIN_SCORE,
    geometry::Grid,
    naval::{PORT_TRIES, Reached, Sea, VOYAGE_MAX_RISK, danger, free_ships, ship_speed},
    sites::{SiteContext, tile_weights},
};
use std::cmp::Reverse;
use std::collections::BTreeSet;

pub(super) const MAX_STEPS: i32 = 42;
const SITE_TRIES: usize = 32;
const MAX_SAILING_TURNS: i32 = 12;

pub(super) struct Destination {
    pub(super) site: Tile,
    pub(super) anchor: Tile,
    value: i32,
    turns: i32,
}

/// A civilian convoy never uses a foreign border as a shortcut. This also
/// protects standing peace agreements when a newly seen city claims a strait.
pub(super) fn waters(view: &SeatView<'_>, kind: UnitKind) -> Sea {
    let mut sea = Sea::new(view, view.sea_safety(kind));
    for (x, y, tile) in view.known_tiles() {
        if tile.owner.is_some_and(|id| id != view.seat()) && tile.terrain.is_water() {
            sea.blocked.insert((x, y));
        }
    }
    sea
}

pub(super) fn open(view: &SeatView<'_>, memory: &Memory, site: Tile) -> bool {
    view.can_found_at(site.0, site.1)
        && !view.seen_units().iter().any(|u| (u.x, u.y) == site)
        && SiteContext::new(view, memory).score(view, site).is_some()
}

fn food(view: &SeatView<'_>, grid: Grid, site: Tile) -> bool {
    // Establish at least one workable food tile. Ocean alone and a barren
    // islet are poor investments even if many surrounding tiles are known.
    grid.ring(site, 1).into_iter().any(|(x, y)| {
        view.tile(x, y).is_some_and(|tile| {
            tile.owner.is_none_or(|id| id == view.seat())
                && (!tile.terrain.is_water() || tile.resource.is_some())
                && view.tile_yield(x, y).is_some_and(|yields| {
                    yields.now.0 >= 2
                        || yields
                            .improvements
                            .iter()
                            .any(|change| change.allowed == Some(true) && change.yields.0 >= 2)
                })
        })
    })
}

struct Chart {
    grid: Grid,
    shores: Vec<Tile>,
    context: SiteContext,
    home: i32,
    priority: i32,
    seafaring: bool,
}

impl Chart {
    fn new(view: &SeatView<'_>, memory: &Memory, land: &Land, compare_home: bool) -> Option<Self> {
        let grid = land.grid();
        let cities = view.cities();
        let settled: BTreeSet<_> = cities.iter().map(|c| land.component((c.x, c.y))).collect();
        let avoid = memory
            .maritime
            .colonies
            .avoid
            .filter(|(_, until)| *until > view.turn());
        let mut shores = vec![];
        let mut domestic = vec![];
        let spacing = view
            .minimum_city_distance()
            .max(memory.profile.expansion.min_city_spacing);
        for (x, y, tile) in view.known_tiles() {
            let site = (x, y);
            if !tile.terrain.allows_city() || tile.owner.is_some_and(|id| id != view.seat()) {
                continue;
            }
            let component = land.component(site);
            if component == 0 {
                continue;
            }
            if settled.contains(&component) {
                if compare_home {
                    let distance = cities
                        .iter()
                        .map(|c| grid.distance(site, (c.x, c.y)))
                        .min()?;
                    if (spacing..=7).contains(&distance) {
                        domestic.push((distance, site));
                    }
                }
            } else if avoid.is_none_or(|(bad, _)| grid.distance(bad, site) >= spacing.max(3)) {
                // A claimed shore casts doubt on the adjacent fogged tiles
                // too. Do not spend our only diversion on the same landing.
                shores.push(site);
            }
        }
        if shores.is_empty() {
            return None;
        }
        domestic.sort_unstable();
        let mut context = SiteContext::new(view, memory);
        let home = domestic
            .into_iter()
            .take(SITE_TRIES)
            .filter_map(|(d, at)| {
                let value = context.score(view, at)?;
                view.can_found_at(at.0, at.1)
                    .then_some(value.round() as i32 - d)
            })
            .max()
            .unwrap_or_default();
        let p = memory.director.priorities;
        let priority = i32::from(p.maritime.max(p.expansion).saturating_sub(40)) / 8;
        Some(Self {
            grid,
            shores,
            context,
            home,
            priority,
            seafaring: Strategy::read(view).seafaring,
        })
    }

    fn destination(
        &mut self,
        view: &SeatView<'_>,
        sea: &Sea,
        reached: &Reached,
        kind: UnitKind,
    ) -> Option<Destination> {
        let speed = ship_speed(kind, self.seafaring);
        let mut candidates: Vec<_> = self
            .shores
            .iter()
            .filter_map(|&site| {
                let (steps, anchor) = sea
                    .terrain
                    .neighbors(site)
                    .into_iter()
                    .filter(|&tile| sea.water(tile))
                    .filter_map(|tile| Some((reached.get(&tile)?.0, tile)))
                    .min()?;
                let turns = (steps + speed - 1) / speed;
                (turns <= MAX_SAILING_TURNS).then_some((turns, steps, site, anchor))
            })
            .collect();
        candidates.sort_unstable();
        let seen = view.seen_units();
        let mut best = None;
        for (turns, _, site, anchor) in candidates.into_iter().take(SITE_TRIES) {
            let Some(score) = self.context.score(view, site) else {
                continue;
            };
            if seen.iter().any(|u| (u.x, u.y) == site)
                || !view.can_found_at(site.0, site.1)
                || !food(view, self.grid, site)
            {
                continue;
            }
            let value = score.round() as i32 + self.priority - turns;
            if best
                .as_ref()
                .is_some_and(|d: &Destination| d.value >= value)
            {
                continue;
            }
            let Some(path) = Sea::route(reached, anchor) else {
                continue;
            };
            if danger(view, self.grid, &path, Some((kind, kind.stats().hp))) > VOYAGE_MAX_RISK {
                continue;
            }
            best = Some(Destination {
                site,
                anchor,
                value,
                turns,
            });
        }
        best
    }
}

/// Allow a little more travel when out of land. The later era values food
/// less, so compare the opening floor in those same yield units.
fn worth_it(value: i32, home: i32, food_weight: f64, hull_cost: i32) -> bool {
    let floor = SITE_MIN_SCORE as i32 - (4 - food_weight as i32).max(0) * 5;
    value >= floor && (home < floor || value >= home + 5 + hull_cost / 5)
}

pub(super) fn plan(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    survey: &Survey,
) -> Option<Mission> {
    let view = actor.view();
    let mut ports: Vec<_> = survey
        .cities
        .iter()
        .filter(|c| !survey.at_risk(c.id) && !survey.threatened(c.id))
        .filter_map(|c| {
            let shields = survey.state(c.id)?.shield_surplus;
            let hull = staging::carrier(c)?;
            (shields > 0).then_some((Reverse(shields), c.id, c, hull))
        })
        .collect();
    if ports.is_empty() {
        return None;
    }
    ports.sort_by_key(|&(shields, id, ..)| (shields, id));
    let land = Land::new(&view);
    let mut chart = Chart::new(&view, memory, &land, true)?;
    let ships = free_ships(&view, memory);
    let mut winner = None;
    for (Reverse(rate), _, port, kind) in ports.into_iter().take(PORT_TRIES) {
        let start = (port.x, port.y);
        let Some(supplier) = staging::supplier(memory, survey, &land, port) else {
            continue;
        };
        let sea = waters(&view, kind);
        let reached = sea.charted(&view, kind, start, MAX_STEPS);
        let Some(goal) = chart.destination(&view, &sea, &reached, kind) else {
            continue;
        };
        let transport = staging::nearby_ship(&view, &ships, &reached, goal.anchor, kind);
        let cost = if transport.is_some() {
            0
        } else {
            kind.stats().cost
        };
        // The production policy preserves legal queues. A fast port
        // building a wonder can be a worse departure than a smaller town.
        let eta = if cost == 0 {
            0
        } else {
            use civcraft_sim::agent_api::{Building, Production};
            let stored = survey.state(port.id)?.shields_stored;
            let queued = match port.production {
                Production::Building(Building::COINAGE) => 0,
                Production::Building(b) => view.building_shields(b),
                Production::Unit(k) if k == kind => 0,
                Production::Unit(k) => k.stats().cost,
            };
            let work = if port.production == Production::Unit(kind) {
                (cost - stored).max(0)
            } else {
                cost + (queued - stored).max(0)
            };
            (work + rate - 1) / rate
        };
        if eta >= super::STALLED as i32
            || (cost > 0 && !survey.can_train(port.id, kind))
            || !worth_it(goal.value, chart.home, tile_weights(&view).0, cost)
        {
            continue;
        }
        let rank = goal.value - eta;
        if winner
            .as_ref()
            .is_none_or(|(best, ..): &(i32, Destination, Mission)| rank > *best)
        {
            let mission = Mission {
                port: port.id,
                supplier,
                site: goal.site,
                anchor: goal.anchor,
                ship: transport,
                guard: None,
                founder: None,
                stage: Stage::Muster,
                started: survey.turn,
                progress: survey.turn,
                diverted: false,
            };
            winner = Some((rank, goal, mission));
        }
    }
    let (_, goal, mission) = winner?;
    actor.turn.trace(
        "colony_plan",
        &format!(
            "port={} supplier={} x={} y={} value={} home={} turns={} ship={}",
            mission.port.get(),
            mission.supplier.get(),
            goal.site.0,
            goal.site.1,
            goal.value,
            chart.home,
            goal.turns,
            mission.ship.map_or(0, |id| id.get())
        ),
    );
    Some(mission)
}

pub(super) fn diversion(
    view: &SeatView<'_>,
    memory: &Memory,
    mission: &Mission,
) -> Option<Destination> {
    let id = mission.ship?;
    if [mission.guard?, mission.founder?]
        .iter()
        .any(|&passenger| view.transport_of(passenger) != Some(id))
    {
        return None;
    }
    let ship = own(view, id)?;
    let sea = waters(view, ship.kind);
    let reached = sea.charted(view, ship.kind, (ship.x, ship.y), 12);
    let mut chart = Chart::new(view, memory, &Land::new(view), false)?;
    let next = chart.destination(view, &sea, &reached, ship.kind)?;
    worth_it(next.value, 0, tile_weights(view).0, 0).then_some(next)
}

#[test]
fn shipping_costs_and_the_domestic_alternative_change_the_choice() {
    assert!(worth_it(61, 0, 4., 30));
    assert!(!worth_it(61, 60, 4., 0));
    assert!(worth_it(61, 54, 4., 0));
    assert!(!worth_it(61, 54, 4., 30));
    assert!(!worth_it(26, 0, 2., 0));
}
