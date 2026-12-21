//! Move reserves between our own ports. Unlike an amphibious assault, a
//! crossing delivers to a friendly foothold and gives command straight back
//! to the land planner. A proposed hull never counts as a delivered force.
use super::{
    Actor, CityId, Grid, Memory, OwnCity, OwnUnit, Production, Sea, SeatView, Tile, UnitId,
    UnitKind, best_defence, buildable_transport, danger, free_ships, is_escort, is_transport,
    launch_risk, own, ship_speed,
    supply::{self, Assignment, Convoy},
};
use crate::sonata::{
    campaigns::{self, Land, can_assault, is_siege},
    civilization::Strategy,
    constants::{GATHER_WAIT, MAX_RIVALS, PORT_TRIES, REVIEW_TURNS},
    defense,
    memory::{Role, Status},
    naval::{formation, sail_fleet, voyage_sea},
    plans::Survey,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Front {
    target: CityId,
    rival: u8,
    war: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Transfer {
    trip: Convoy,
    // None is local defense at the receiving port.
    front: Option<Front>,
    guns: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Order {
    port: CityId,
    target: CityId,
    passenger: UnitId,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sonata::naval) struct Transfers {
    active: Option<Transfer>,
    order: Option<Order>,
    retry: Option<(CityId, u32)>,
}

impl Transfers {
    pub(in crate::sonata::naval) fn valid(&self) -> bool {
        self.active.is_none_or(|t| {
            t.trip.valid()
                && t.trip.siege.is_none()
                && (0..=65535).contains(&t.trip.port.0)
                && (0..=65535).contains(&t.trip.port.1)
                && t.front
                    .is_none_or(|f| f.target != t.trip.city && usize::from(f.rival) < MAX_RIVALS)
                && self.order.is_none()
                && (t.front.is_some() || t.guns == 0)
                && usize::from(t.guns) <= t.trip.troops.iter().flatten().count()
        })
    }

    pub(super) fn holds(&self, id: UnitId) -> bool {
        self.active.is_some_and(|t| t.trip.holds(id))
    }

    pub(super) fn busy(&self) -> bool {
        self.active.is_some()
    }
}

/// Subtract a committed manifest exactly once, only from its own request.
/// Readiness and odds still depend entirely on soldiers actually ashore.
pub(crate) fn in_transit(memory: &Memory, target: CityId) -> (usize, usize) {
    let ferry = &memory.maritime.ferry;
    if !memory.director.enabled {
        return (0, 0);
    }
    if let Some(t) = ferry.active
        && t.front.is_some_and(|f| f.target == target)
    {
        let guns = usize::from(t.guns);
        return (
            t.trip.troops.iter().flatten().count().saturating_sub(guns),
            guns,
        );
    }
    (0, 0)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Need {
    attackers: usize,
    guns: usize,
    pub(super) guards: usize,
}

impl Need {
    pub(super) fn accepts(self, kind: UnitKind) -> bool {
        (self.attackers > 0 && can_assault(kind, true))
            || (self.guns > 0 && is_siege(kind))
            || (self.guards > 0 && defense::city_defender(kind))
    }

    // Count only queues that can already supply this landmass, never a
    // second island's new build or an unrelated garrison unit.
    fn less_local_builds(mut self, queues: impl Iterator<Item = Production>) -> Option<Self> {
        for item in queues {
            if let Production::Unit(kind) = item {
                if is_siege(kind) {
                    self.guns = self.guns.saturating_sub(1);
                } else if can_assault(kind, true) {
                    self.attackers = self.attackers.saturating_sub(1);
                }
            }
        }
        (self.attackers + self.guns > 0).then_some(self)
    }

    fn party(mut self, free: &[&OwnUnit], kind: UnitKind) -> Option<([Option<UnitId>; 2], u8)> {
        let mut ids = [None; 2];
        let mut guns = 0;
        let capacity = kind.transport_capacity().min(ids.len());
        let mut count = 0;
        for unit in free {
            if count == capacity {
                break;
            }
            if !self.accepts(unit.kind) || !kind.can_carry(unit.kind) {
                continue;
            }
            if self.guards > 0 {
                self.guards -= 1;
            } else if is_siege(unit.kind) {
                self.guns -= 1;
                guns += 1;
            } else {
                self.attackers -= 1;
            }
            ids[count] = Some(unit.id);
            count += 1;
        }
        (count > 0).then_some((ids, guns))
    }
}

/// A demand must still have a reachable friendly staging point on the
/// same land as its objective. No foreign landing and no war declaration.
fn front(view: &SeatView<'_>, memory: &Memory) -> Option<(Front, Tile, Need)> {
    let (target, staging, attackers, guns) = campaigns::ground_destination(memory)?;
    if attackers + guns == 0
        || memory.director.recovering
        || memory.muster?.expiry.is_some_and(|t| t <= view.turn())
    {
        return None;
    }
    let rival = view
        .known_cities()
        .into_iter()
        .find(|c| c.id == target)?
        .owner;
    let war = campaigns::at_war_with(view, rival);
    if rival == view.seat()
        || (!war
            && (memory.director.crisis
                || memory.relief_due
                || !memory.strike.is_some_and(|s| {
                    s.target == target && usize::from(s.rival) == rival && !s.outmatched
                })))
    {
        return None;
    }
    Some((
        Front {
            target,
            rival: rival.try_into().ok()?,
            war,
        },
        staging,
        Need {
            attackers,
            guns,
            guards: 0,
        },
    ))
}

fn relief(
    view: &SeatView<'_>,
    memory: &Memory,
    survey: &Survey,
    city: &OwnCity,
) -> Option<(i32, Need)> {
    let t = survey.threats.iter().find(|t| t.city == city.id)?;
    let arrival = t.war_arrival?;
    let guards = t.need.saturating_sub(defense::ready_garrison(
        view,
        memory,
        &survey.units,
        city,
        arrival,
    ));
    (guards > 0).then_some((
        arrival,
        Need {
            guards,
            ..Need::default()
        },
    ))
}

fn coast(view: &SeatView<'_>, grid: Grid, city: &OwnCity) -> bool {
    grid.ring((city.x, city.y), 1)
        .iter()
        .any(|&(x, y)| view.tile(x, y).is_some_and(|tile| tile.terrain.is_water()))
}

pub(super) fn order(
    memory: &Memory,
    cities: &[OwnCity],
    units: &[OwnUnit],
    city: &OwnCity,
) -> Option<UnitKind> {
    let order = memory.maritime.ferry.order?;
    if !memory.director.enabled
        || city.id != order.port
        || memory.director.crisis
        || memory.director.recovering
        || memory.relief_due
        || campaigns::ground_destination(memory)?.0 != order.target
        || super::completed(memory, units)[0] > 0
        || cities.iter().any(|c| {
            c.id != city.id && matches!(c.production, Production::Unit(kind) if is_transport(kind))
        })
        || !memory
            .assignment(order.passenger)
            .is_some_and(|a| a.role == Role::Reserve && a.status != Status::Healing)
        || crate::sonata::naval::reserved(memory, order.passenger)
    {
        return None;
    }
    let hull = buildable_transport(std::slice::from_ref(city))?;
    units
        .iter()
        .any(|u| u.id == order.passenger && hull.can_carry(u.kind))
        .then_some(hull)
}

struct Request<'a> {
    port: &'a OwnCity,
    front: Option<Front>,
    need: Need,
    due: Option<i32>,
}

enum Proposal {
    Sail(Transfer),
    Build(Order),
}

/// Price both the pickup and the crossing on a chart for the actual hull,
/// including the return of an empty ship from a previous delivery.
fn propose(
    view: &SeatView<'_>,
    memory: &Memory,
    survey: &Survey,
    land: &Land,
    request: Request<'_>,
) -> Option<Proposal> {
    let goal = (request.port.x, request.port.y);
    let grid = land.grid();
    let mut ships = free_ships(view, memory);
    ships.retain(|s| !crate::sonata::naval::patrol::on_duty(memory, s.id));
    let transports: Vec<_> = ships.iter().filter(|s| is_transport(s.kind)).collect();
    if request.front.is_none() && transports.is_empty() {
        return None;
    }
    let units = view.units();
    let ready = campaigns::free_force(grid, memory, &units, false);
    let mut ports: Vec<_> = survey
        .cities
        .iter()
        .filter(|c| {
            let at = (c.x, c.y);
            land.component(at) != land.component(goal)
                && !survey.threatened(c.id)
                && !memory.director.fronts.alerted(at)
                && coast(view, grid, c)
                && ready.iter().any(|u| {
                    request.need.accepts(u.kind)
                        && grid.distance((u.x, u.y), at) <= 5
                        && land.component((u.x, u.y)) == land.component(at)
                })
        })
        .collect();
    ports.sort_by_key(|c| {
        let at = (c.x, c.y);
        (
            !transports.iter().any(|s| (s.x, s.y) == at),
            grid.distance(at, goal),
            c.id,
        )
    });
    let mut build = None;
    let seafaring = Strategy::read(view).seafaring;
    let loss = memory.director.fronts.lost_at_sea();
    for port in ports.into_iter().take(PORT_TRIES) {
        let at = (port.x, port.y);
        let mut free = supply::volunteers(
            view,
            memory,
            &units,
            at,
            Assignment::Ferry(survey, request.need),
        );
        free.retain(|u| land.component((u.x, u.y)) == land.component(at));
        if free.is_empty() {
            continue;
        }
        let hull = request
            .front
            .and_then(|_| buildable_transport(std::slice::from_ref(port)));
        let mut best = None;
        for chart in formation::charts(view, &transports, hull, true, seafaring) {
            let routes = chart.sea.charted(view, chart.kind, at, i32::MAX);
            let Some(path) = Sea::route(&routes, goal) else {
                continue;
            };
            // Do not commission a ship for a reinforcement window that
            // could close before construction, even if this route is safe.
            if request.due.is_none()
                && let (Some(front), Some(kind)) = (request.front, hull)
                && view.sea_safety(kind) == chart.sea.safety
                && !units
                    .iter()
                    .any(|u| is_transport(u.kind) && (u.x, u.y) == at)
                && let Some(([Some(passenger), _], _)) = request.need.party(&free, kind)
                && danger(view, grid, &path, Some((kind, kind.stats().hp)))
                    <= launch_risk(loss, false)
            {
                build.get_or_insert(Order {
                    port: port.id,
                    target: front.target,
                    passenger,
                });
            }
            for &ship in &transports {
                if view.sea_safety(ship.kind) != chart.sea.safety {
                    continue;
                }
                let here = (ship.x, ship.y);
                let Some(mut pickup) = Sea::route(&routes, here) else {
                    continue;
                };
                let speed = ship_speed(ship.kind, seafaring);
                let Some((troops, guns)) = request.need.party(&free, ship.kind) else {
                    continue;
                };
                if here == at
                    && troops.iter().flatten().any(|&id| {
                        free.iter().any(|u| u.id == id && (u.x, u.y) == at)
                            && view.boarding_target(id) != Some(ship.id)
                    })
                {
                    continue;
                }
                let gathering = free
                    .iter()
                    .filter(|u| troops.contains(&Some(u.id)) && (u.x, u.y) != at)
                    .map(|u| {
                        view.travel_turns(u.id, at.0, at.1)
                            .unwrap_or(GATHER_WAIT as i32)
                    })
                    .max()
                    .unwrap_or(0);
                let distance = pickup.len() as i32;
                pickup.extend(&path);
                let mut escort = None;
                let mut pace = speed;
                if danger(view, grid, &pickup, Some((ship.kind, ship.hp)))
                    > launch_risk(loss, false)
                {
                    let Some(guard) = ships
                        .iter()
                        .filter(|g| {
                            is_escort(g.kind)
                                && (g.x, g.y) == here
                                && formation::fits(view, g.kind, &chart.sea, &pickup)
                        })
                        .max_by_key(|g| (g.hp * g.kind.stats().defense, std::cmp::Reverse(g.id)))
                    else {
                        continue;
                    };
                    let defense = best_defence([ship, guard].into_iter());
                    if danger(view, grid, &pickup, defense) > launch_risk(loss, true) {
                        continue;
                    }
                    escort = Some(guard.id);
                    pace = pace.min(ship_speed(guard.kind, seafaring));
                }
                let approach = formation::turns(distance, pace);
                if approach > REVIEW_TURNS as i32 {
                    continue;
                }
                let eta = approach.max(gathering) + formation::turns(path.len() as i32, pace);
                if request.due.is_some_and(|arrival| eta > arrival) {
                    continue;
                }
                let rank = (eta, troops[1].is_none(), ship.id);
                if best.as_ref().is_none_or(|&(score, _)| rank < score) {
                    best = Some((
                        rank,
                        Transfer {
                            trip: Convoy {
                                city: request.port.id,
                                siege: None,
                                port: at,
                                ship: ship.id,
                                escort,
                                troops,
                                since: view.turn(),
                                sailed: false,
                            },
                            front: request.front,
                            guns,
                        },
                    ));
                }
            }
        }
        if let Some((_, candidate)) = best {
            return Some(Proposal::Sail(candidate));
        }
    }
    build.map(Proposal::Build)
}

fn plan(view: &SeatView<'_>, memory: &Memory, survey: &Survey) -> Option<Proposal> {
    if survey.cities.len() < 2 || !super::room_for_voyage(memory) {
        return None;
    }
    let grid = survey.grid;
    let mut emergency: Vec<_> = survey
        .threats
        .iter()
        .filter(|t| t.war_arrival.is_some())
        .filter_map(|t| {
            let c = survey.cities.iter().find(|c| c.id == t.city)?;
            let (due, need) = relief(view, memory, survey, c)?;
            coast(view, grid, c).then_some((due, c, need))
        })
        .collect();
    emergency.sort_by_key(|&(due, c, _)| (due, c.id));
    let objective = front(view, memory);
    if emergency.is_empty() && objective.is_none() {
        return None;
    }
    let land = Land::new(view);
    let cooling = |city| {
        memory
            .maritime
            .ferry
            .retry
            .is_some_and(|(id, until)| id == city && view.turn() < until)
    };
    for (due, port, need) in emergency.into_iter().take(PORT_TRIES) {
        if !cooling(port.id)
            && let Some(sail) = propose(
                view,
                memory,
                survey,
                &land,
                Request {
                    port,
                    need,
                    due: Some(due),
                    front: None,
                },
            )
        {
            return Some(sail);
        }
    }
    let (objective, staging, need) = objective?;
    let region = land.component(staging);
    let destination = view
        .known_cities()
        .into_iter()
        .find(|c| c.id == objective.target)?;
    if region == 0 || region != land.component((destination.x, destination.y)) {
        return None;
    }
    let need = need.less_local_builds(
        survey
            .cities
            .iter()
            .filter(|c| land.component((c.x, c.y)) == region)
            .map(|c| c.production),
    )?;
    let port = survey
        .cities
        .iter()
        .filter(|c| {
            land.component((c.x, c.y)) == region
                && grid.distance((c.x, c.y), staging) <= 5
                && !cooling(c.id)
                && coast(view, grid, c)
        })
        .min_by_key(|c| (grid.distance((c.x, c.y), staging), c.id))?;
    let due = memory
        .muster?
        .expiry
        .map(|t| t.saturating_sub(view.turn()) as i32);
    propose(
        view,
        memory,
        survey,
        &land,
        Request {
            port,
            need,
            due,
            front: Some(objective),
        },
    )
}

/// After sailing, finish a crossing for a still-active campaign even if
/// the next reinforcement bid has changed. A peace treaty or lost port
/// always ends service to that goal.
fn recheck(
    view: &SeatView<'_>,
    memory: &Memory,
    survey: &Survey,
    t: &mut Transfer,
) -> Option<Need> {
    let port = survey.cities.iter().find(|c| c.id == t.trip.city)?;
    let Some(previous) = t.front else {
        return relief(view, memory, survey, port).map(|(_, need)| need);
    };
    if let Some((current, staging, need)) = front(view, memory)
        && previous.target == current.target
        && previous.rival == current.rival
        && (!previous.war || current.war)
        && survey.grid.distance((port.x, port.y), staging) <= 5
    {
        t.front = Some(current);
        return Some(need);
    }
    if t.trip.sailed
        && campaigns::at_war_with(view, usize::from(previous.rival))
        && let Some(c) = view
            .known_cities()
            .iter()
            .find(|c| c.id == previous.target && c.owner == usize::from(previous.rival))
        && memory
            .campaigns
            .notes
            .iter()
            .any(|n| n.target == (c.x, c.y) && n.rival == previous.rival)
    {
        t.front = Some(Front {
            war: true,
            ..previous
        });
        return Some(Need::default());
    }
    None
}

fn pickup(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    survey: &Survey,
    t: &mut Transfer,
    need: Need,
) -> Result<bool, &'static str> {
    let trip = &mut t.trip;
    let view = actor.view();
    let ship = own(&view, trip.ship).ok_or("transport_lost")?;
    if !view.cargo(trip.ship).is_empty()
        || !survey
            .cities
            .iter()
            .any(|c| (c.x, c.y) == trip.port && !survey.threatened(c.id))
        || memory.director.fronts.alerted(trip.port)
    {
        return Err("port_unavailable");
    }
    let units = view.units();
    let mut eligible = supply::volunteers(
        &view,
        memory,
        &units,
        trip.port,
        Assignment::Ferry(survey, need),
    );
    eligible.retain(|u| trip.troops.contains(&Some(u.id)));
    (trip.troops, t.guns) = need.party(&eligible, ship.kind).ok_or("surplus_lost")?;
    let here = (ship.x, ship.y);
    if here == trip.port {
        return Ok(true);
    }
    if view.turn().saturating_sub(trip.since) >= REVIEW_TURNS {
        return Err("pickup_timeout");
    }
    trip.escort = trip
        .escort
        .filter(|&id| own(&view, id).is_some_and(|g| (g.x, g.y) == here));
    let fleet = trip.fleet();
    let path = voyage_sea(&view, &fleet)
        .course(&view, ship.kind, here, trip.port)
        .ok_or("pickup_blocked")?;
    let defense = best_defence(units.iter().filter(|u| fleet.ships.contains(&u.id)));
    if danger(&view, survey.grid, &path, defense)
        > launch_risk(memory.director.fronts.lost_at_sea(), trip.escort.is_some())
    {
        return Err("pickup_unsafe");
    }
    for unit in eligible
        .into_iter()
        .filter(|u| trip.troops.contains(&Some(u.id)) && (u.x, u.y) != trip.port)
    {
        actor.apply(civcraft_sim::agent_api::Command::GoTo(
            unit.id,
            trip.port.0,
            trip.port.1,
        ));
    }
    sail_fleet(actor, memory, &fleet, trip.port);
    Ok(own(&actor.view(), trip.ship).is_some_and(|s| (s.x, s.y) == trip.port))
}

pub(in crate::sonata::naval) fn act(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    survey: &Survey,
) {
    let old = memory.maritime.ferry.order.take();
    let mut transfer = if let Some(t) = memory.maritime.ferry.active.take() {
        t
    } else {
        match plan(&actor.view(), memory, survey) {
            None => return,
            Some(Proposal::Build(order)) => {
                memory.maritime.operations.inventory = super::inventory(&actor.view().units());
                memory.maritime.ferry.order = Some(order);
                if old != Some(order) {
                    actor.turn.trace(
                        "ferry_order",
                        &format!(
                            "port={} target={} passenger={}",
                            order.port, order.target, order.passenger
                        ),
                    );
                }
                return;
            }
            Some(Proposal::Sail(t)) => {
                let trip = t.trip;
                actor.turn.trace(
                    "ferry_plan",
                    &format!(
                        "city={} ship={} from={},{} troops={} guns={} relief={}",
                        trip.city,
                        trip.ship,
                        trip.port.0,
                        trip.port.1,
                        trip.troops.iter().flatten().count(),
                        t.guns,
                        t.front.is_none()
                    ),
                );
                t
            }
        }
    };
    if transfer.trip.since != survey.turn
        || !own(&actor.view(), transfer.trip.ship).is_some_and(|s| (s.x, s.y) == transfer.trip.port)
    {
        let Some(need) = recheck(&actor.view(), memory, survey, &mut transfer) else {
            supply::recall(actor, memory, transfer.trip, true, "objective_lost");
            return;
        };
        if !transfer.trip.sailed {
            match pickup(actor, memory, survey, &mut transfer, need) {
                Ok(true) => (),
                Ok(false) => {
                    memory.maritime.ferry.active = Some(transfer);
                    return;
                }
                Err(reason) => {
                    supply::recall(actor, memory, transfer.trip, true, reason);
                    memory.maritime.ferry.retry =
                        Some((transfer.trip.city, survey.turn.saturating_add(GATHER_WAIT)));
                    return;
                }
            }
        }
    }
    let selected = transfer.trip;
    if let Some(trip) = supply::run(actor, memory, selected, true) {
        transfer.trip = trip;
        if trip.sailed {
            let units = actor.view().units();
            transfer.guns = units
                .iter()
                .filter(|u| trip.troops.contains(&Some(u.id)) && is_siege(u.kind))
                .count() as u8;
        }
        memory.maritime.ferry.active = Some(transfer);
    } else if !own(&actor.view(), selected.ship).is_some_and(|s| {
        survey
            .cities
            .iter()
            .any(|c| c.id == selected.city && (s.x, s.y) == (c.x, c.y))
    }) {
        memory.maritime.ferry.retry =
            Some((selected.city, survey.turn.saturating_add(GATHER_WAIT)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::{
        constants::MAX_VOYAGES,
        memory::Voyage,
        naval::{Maritime, reserved},
    };

    fn unit(id: u32, kind: UnitKind) -> OwnUnit {
        OwnUnit {
            id: UnitId::new(id),
            kind,
            x: 4,
            y: 6,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        }
    }

    #[test]
    fn fill_only_requested_roles_and_real_berths() {
        let [pike, bow, second, catapult, other] = [
            unit(1, UnitKind::Spearman),
            unit(2, UnitKind::Archer),
            unit(3, UnitKind::Archer),
            unit(4, UnitKind::Catapult),
            unit(5, UnitKind::Catapult),
        ];
        let reserves = [&pike, &bow, &second, &catapult, &other];
        let offensive = Need {
            attackers: 1,
            guns: 1,
            guards: 0,
        };
        assert_eq!(
            offensive.party(&reserves, UnitKind::Galley),
            Some(([Some(bow.id), Some(catapult.id)], 1))
        );
        assert_eq!(offensive.party(&[&pike], UnitKind::Galley), None);
        assert_eq!(offensive.party(&reserves, UnitKind::Frigate), None);
        let defensive = Need {
            guards: 1,
            ..Need::default()
        };
        assert_eq!(
            defensive.party(&reserves, UnitKind::Galley),
            Some(([Some(pike.id), None], 0))
        );
        assert_eq!(Need::default().party(&reserves, UnitKind::Galley), None);
    }

    #[test]
    fn queues_only_cover_matching_jobs_and_never_create_negative_demand() {
        let request = Need {
            attackers: 2,
            guns: 1,
            guards: 0,
        };
        let queues = [
            UnitKind::Catapult,
            UnitKind::Catapult,
            UnitKind::Archer,
            UnitKind::Spearman,
        ];
        let short = request
            .less_local_builds(queues.into_iter().map(Production::Unit))
            .unwrap();
        assert_eq!((short.attackers, short.guns), (1, 0));
        assert!(
            short
                .less_local_builds(std::iter::once(Production::Unit(UnitKind::Archer)))
                .is_none()
        );
    }

    fn transfer() -> Transfer {
        Transfer {
            trip: Convoy {
                city: CityId::new(7),
                siege: None,
                port: (2, 4),
                ship: UnitId::new(1),
                escort: Some(UnitId::new(2)),
                troops: [Some(UnitId::new(3)), Some(UnitId::new(4))],
                since: 115,
                sailed: true,
            },
            front: Some(Front {
                target: CityId::new(18),
                rival: 4,
                war: false,
            }),
            guns: 1,
        }
    }

    #[test]
    fn saved_trip_holds_both_ships_both_units_and_an_extraction_slot() {
        let mut memory = Memory::default();
        memory.director.enabled = true;
        memory.naval.voyages = vec![Voyage::default(); MAX_VOYAGES - 1];
        assert!(super::super::room_for_voyage(&memory));
        let t = transfer();
        memory.maritime.ferry.active = Some(t);
        memory.maritime.ferry.retry = Some((CityId::new(8), 120));
        let bytes = memory.maritime.save();
        memory.maritime = Maritime::restore(&bytes).unwrap();
        assert_eq!(memory.maritime.ferry.active, Some(t));
        for id in 1..=4 {
            assert!(reserved(&memory, UnitId::new(id)));
        }
        assert!(!reserved(&memory, UnitId::new(5)));
        assert!(!super::super::room_for_voyage(&memory));
        assert_eq!(in_transit(&memory, t.front.unwrap().target), (1, 1));
        assert_eq!(in_transit(&memory, t.trip.city), (0, 0));
        memory.director.enabled = false;
        assert_eq!(in_transit(&memory, t.front.unwrap().target), (0, 0));
        assert!(!reserved(&memory, t.trip.ship));
    }

    #[test]
    fn invalid_manifests_are_rejected_and_proposals_supply_no_troops() {
        let mut memory = Memory::default();
        memory.director.enabled = true;
        let mut t = transfer();
        let target = t.front.unwrap().target;
        t.trip.port = (-1, 2);
        memory.maritime.ferry.active = Some(t);
        assert!(Maritime::restore(&memory.maritime.save()).is_none());
        memory.maritime.ferry.active = None;
        t = transfer();
        memory.maritime.ferry.order = Some(Order {
            port: t.trip.city,
            target,
            passenger: UnitId::new(3),
        });
        assert_eq!(in_transit(&memory, target), (0, 0));
        assert!(!reserved(&memory, UnitId::new(3)));
        memory.maritime.ferry.active = Some(t);
        assert!(Maritime::restore(&memory.maritime.save()).is_none());
        memory.maritime.ferry.order = None;
        t.guns = 3;
        memory.maritime.ferry.active = Some(t);
        assert!(Maritime::restore(&memory.maritime.save()).is_none());
        t.guns = 1;
        t.trip.troops[1] = t.trip.troops[0];
        memory.maritime.ferry.active = Some(t);
        assert!(Maritime::restore(&memory.maritime.save()).is_none());
    }
}
