//! One bounded reinforcement trip. Never strand a landing party by
//! borrowing its extraction ships. After conquest the same fleet can turn
//! around at home, pick up occupation troops, and return to the new port.

use super::Tile;
use crate::sonata::{
    Actor,
    campaigns::{self, Land, can_assault, direction, own},
    constants::{GATHER_WAIT, MAX_VOYAGE_SHIPS, MAX_VOYAGES, RETURN_MAX_TURNS},
    defense,
    geometry::Grid,
    memory::{CampaignNote, Goal, Memory, PlanId, Role, Voyage},
    naval::{
        HOMEWARD, LANDED, best_defence, claim, danger, free_ships, is_escort, is_transport,
        launch_risk, sail_fleet, step, voyage_sea,
    },
};
use civcraft_sim::agent_api::{CityId, Command, OwnUnit, SeatView, UnitId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Convoy {
    city: CityId,
    // Only join the original siege. A later attempt at the same site
    // cannot inherit troops from a failed landing.
    siege: Option<u16>,
    port: Tile,
    ship: UnitId,
    escort: Option<UnitId>,
    troops: [Option<UnitId>; 2],
    since: u32,
    sailed: bool,
}

impl Convoy {
    pub(super) fn holds(self, id: UnitId) -> bool {
        self.ship == id || self.escort == Some(id) || self.troops.contains(&Some(id))
    }

    pub(super) fn valid(self) -> bool {
        self.siege != Some(0)
            && self.escort != Some(self.ship)
            && self.troops[0].is_some()
            && self.troops[0] != self.troops[1]
            && self
                .troops
                .iter()
                .flatten()
                .all(|&id| id != self.ship && Some(id) != self.escort)
    }

    fn fleet(self) -> Voyage {
        Voyage {
            port: self.port,
            ships: std::iter::once(self.ship).chain(self.escort).collect(),
            ..Voyage::default()
        }
    }
}

/// A city can donate only from its real surplus. Do not count an en route
/// replacement or a soldier already sitting on a ship as a local defender.
fn volunteers<'a>(
    view: &SeatView<'_>,
    memory: &Memory,
    units: &'a [OwnUnit],
    port: Tile,
    occupation: bool,
) -> Vec<&'a OwnUnit> {
    let grid = Grid::new(view);
    let mut surplus = std::collections::BTreeMap::new();
    for city in view.cities() {
        let at = (city.x, city.y);
        if grid.distance(at, port) > 5 {
            continue;
        }
        let local = units
            .iter()
            .filter(|u| {
                (u.x, u.y) == at
                    && view.transport_of(u.id).is_none()
                    && defense::city_defender(u.kind)
                    && memory
                        .assignment(u.id)
                        .is_some_and(|a| matches!(a.role, Role::Garrison | Role::Reserve))
                    && !crate::sonata::naval::reserved(memory, u.id)
            })
            .count();
        surplus.insert(
            at,
            local.saturating_sub(defense::exposed_minimum(view, &city)),
        );
    }
    let mut candidates: Vec<_> = campaigns::free_force(grid, memory, units, false)
        .into_iter()
        .filter(|u| {
            let here = (u.x, u.y);
            defense::city_defender(u.kind)
                && u.hp >= u.kind.stats().hp
                && (occupation || can_assault(u.kind, true))
                && view.transport_of(u.id).is_none()
                && !memory.director.fronts.alerted(here)
                && grid.distance(here, port) <= 5
        })
        .collect();
    candidates.sort_by_key(|u| {
        let s = u.kind.stats();
        let power = if occupation { s.defense } else { s.attack };
        (grid.distance((u.x, u.y), port), -power, -u.hp, u.id)
    });
    candidates.retain(|u| {
        let Some(left) = surplus.get_mut(&(u.x, u.y)) else {
            return true;
        };
        if *left == 0 {
            return false;
        }
        *left -= 1;
        true
    });
    candidates.truncate(6);
    candidates.retain(|u| {
        (u.x, u.y) == port
            || view
                .travel_turns(u.id, port.0, port.1)
                .is_some_and(|t| t <= GATHER_WAIT as i32)
    });
    candidates
}

pub(crate) fn supply(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    note: &CampaignNote,
    captured: bool,
) {
    if !memory.director.enabled
        || memory.maritime.operations.supply.is_some()
        || memory.naval.voyages.len() >= MAX_VOYAGES
        || memory.director.fronts.alerted(note.staging)
    {
        return;
    }
    let view = actor.view();
    let Some(voyage) = memory.naval.voyage(note.plan) else {
        return;
    };
    let Some(plan) = memory.plan(note.plan) else {
        return;
    };
    let Goal::City(city) = plan.goal else { return };
    let land = Land::new(&view);
    if land.component(note.target) == land.component(voyage.port) {
        return;
    }
    let units = view.units();
    if captured {
        // Established overseas holdings can provide their own reserves.
        let held = view
            .cities()
            .iter()
            .any(|c| c.id != city && land.component((c.x, c.y)) == land.component(note.target));
        let guards = units
            .iter()
            .filter(|u| {
                (u.x, u.y) == note.target
                    && defense::city_defender(u.kind)
                    && view.transport_of(u.id).is_none()
            })
            .count();
        let pressure = view
            .seen_units()
            .iter()
            .filter(|u| {
                u.owner == usize::from(note.rival)
                    && campaigns::is_attacker(u.kind)
                    && land.component((u.x, u.y)) == land.component(note.target)
                    && land.grid().distance((u.x, u.y), note.target) <= 4
            })
            .count();
        if held || guards >= 2 + pressure {
            return;
        }
    }
    let free = volunteers(&view, memory, &units, voyage.port, captured);
    if free.is_empty() {
        return;
    }
    let ships: Vec<_> = if captured {
        // The ordinary homeward voyage brings these ships back first.
        units
            .iter()
            .filter(|u| {
                voyage.ships.contains(&u.id)
                    && view.cargo(u.id).is_empty()
                    && u.hp * 2 > u.kind.stats().hp
            })
            .cloned()
            .collect()
    } else {
        free_ships(&view, memory)
            .into_iter()
            .filter(|u| (u.x, u.y) == voyage.port)
            .collect()
    };
    let Some(ship) = ships
        .iter()
        .find(|s| is_transport(s.kind) && free.iter().any(|u| s.kind.can_carry(u.kind)))
    else {
        return;
    };
    let mut party = free
        .iter()
        .filter(|u| ship.kind.can_carry(u.kind))
        .take(ship.kind.transport_capacity())
        .map(|u| u.id);
    let escort = ships
        .iter()
        .filter(|s| is_escort(s.kind))
        .max_by_key(|s| (s.hp * s.kind.stats().defense, std::cmp::Reverse(s.id)))
        .map(|s| s.id);
    let trip = Convoy {
        city,
        siege: (!captured).then_some(note.plan.get()),
        port: voyage.port,
        ship: ship.id,
        escort,
        troops: [party.next(), party.next()],
        since: view.turn(),
        sailed: false,
    };
    let sea = voyage_sea(&view, &trip.fleet());
    let goal = if captured {
        note.target
    } else {
        voyage.anchorage
    };
    let Some(path) = sea.course(&view, ship.kind, voyage.port, goal) else {
        return;
    };
    let speed = ship.kind.stats().moves.max(1) as u32;
    let turns = (path.len() as u32).div_ceil(speed);
    if !captured
        && (view.turn() + turns >= plan.expiry.get()
            || voyage.ships.len() + trip.fleet().ships.len() > MAX_VOYAGE_SHIPS)
    {
        return;
    }
    memory.maritime.operations.supply = Some(trip);
    actor.turn.trace(
        "expedition_supply",
        &format!(
            "city={city} ship={} occupation={captured} troops={} crossing={turns}",
            ship.id,
            trip.troops.iter().flatten().count()
        ),
    );
}

enum Destination {
    Port(Tile),
    Beach {
        plan: PlanId,
        anchorage: Tile,
        landing: Tile,
    },
}

impl Destination {
    fn resolve(view: &SeatView<'_>, memory: &Memory, trip: Convoy) -> Option<Self> {
        if let Some(city) = view.cities().iter().find(|city| city.id == trip.city) {
            return Some(Self::Port((city.x, city.y)));
        }
        let original = trip.siege?;
        let note = memory
            .campaigns
            .notes
            .iter()
            .find(|n| n.plan.get() == original)?;
        let voyage = memory.naval.voyage(note.plan)?;
        let rival = usize::from(note.rival);
        let city = view
            .known_cities()
            .into_iter()
            .find(|c| c.id == trip.city)?;
        (memory.plan(note.plan)?.goal == Goal::City(trip.city)
            && city.owner == rival
            && campaigns::at_war_with(view, rival)
            && voyage.stage == LANDED
            && voyage.ships.len() + trip.fleet().ships.len() <= MAX_VOYAGE_SHIPS
            && !view
                .seen_units()
                .iter()
                .any(|u| (u.x, u.y) == voyage.landing))
        .then_some(Self::Beach {
            plan: note.plan,
            anchorage: voyage.anchorage,
            landing: voyage.landing,
        })
    }

    fn goal(&self) -> Tile {
        match *self {
            Self::Port(at) => at,
            Self::Beach { anchorage, .. } => anchorage,
        }
    }
}

/// Unload at a friendly port or join a live siege. Add the new ships to
/// that campaign so its evacuation still has room for every survivor.
fn deliver(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    trip: Convoy,
    goal: &Destination,
    fleet: &Voyage,
) -> bool {
    let cargo = actor.view().cargo(trip.ship);
    let mut count = 0;
    match *goal {
        Destination::Port(_) => {
            if !actor.apply(Command::UnloadAll(trip.ship)) {
                return false;
            }
            count = cargo
                .len()
                .saturating_sub(actor.view().cargo(trip.ship).len());
        }
        Destination::Beach {
            plan,
            anchorage,
            landing,
        } => {
            let Some(dir) = direction(&actor.view(), anchorage, landing) else {
                return false;
            };
            for id in cargo {
                if step(actor, id, dir) && actor.view().transport_of(id).is_none() {
                    memory.assign(id, Role::Campaign, Some(plan));
                    count += 1;
                }
            }
            if actor.view().cargo(trip.ship).is_empty() {
                for &id in &fleet.ships {
                    claim(memory, id);
                }
                if let Some(v) = memory.naval.voyage_mut(plan) {
                    v.ships.extend(&fleet.ships);
                }
            }
        }
    }
    if count != 0 {
        actor.turn.trace(
            "expedition_reinforced",
            &format!(
                "city={} ship={} troops={count} siege={}",
                trip.city,
                trip.ship,
                matches!(goal, Destination::Beach { .. })
            ),
        );
    }
    actor.view().cargo(trip.ship).is_empty()
}

/// Release soldiers still on land. A loaded ship enters the normal
/// extraction path, which also handles a lost home port.
fn extract(memory: &mut Memory, trip: Convoy, cargo: Vec<UnitId>, now: u32) {
    let mut fleet = trip.fleet();
    if !cargo.is_empty() && memory.naval.voyages.len() < MAX_VOYAGES {
        fleet.cargo = cargo;
        fleet.stage = HOMEWARD;
        fleet.since = now;
        for &id in fleet.ships.iter().chain(&fleet.cargo) {
            claim(memory, id);
        }
        memory.naval.voyages.push(fleet);
    }
}

fn recall(actor: &mut Actor<'_, '_>, memory: &mut Memory, trip: Convoy, reason: &str) {
    let view = actor.view();
    extract(memory, trip, view.cargo(trip.ship), view.turn());
    actor.turn.trace(
        "expedition_recall",
        &format!("city={} ship={} reason={reason}", trip.city, trip.ship),
    );
}

pub(super) fn advance(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let Some(mut trip) = memory.maritime.operations.supply.take() else {
        return;
    };
    let view = actor.view();
    let Some(ship) = own(&view, trip.ship) else {
        actor
            .turn
            .trace("expedition_recall", "reason=transport_lost");
        return;
    };
    let Some(destination) = Destination::resolve(&view, memory, trip) else {
        recall(actor, memory, trip, "objective_lost");
        return;
    };
    let elapsed = view.turn().saturating_sub(trip.since);
    if elapsed >= RETURN_MAX_TURNS
        || !view.cities().iter().any(|c| (c.x, c.y) == trip.port)
        || (!trip.sailed && memory.director.fronts.alerted(trip.port))
    {
        recall(actor, memory, trip, "expired_or_home_at_risk");
        return;
    }
    if memory
        .naval
        .voyages
        .iter()
        .any(|v| v.ships.contains(&trip.ship))
    {
        // The first voyage still controls the ship as it returns.
        memory.maritime.operations.supply = Some(trip);
        return;
    }
    trip.escort = trip
        .escort
        .filter(|&id| own(&view, id).is_some_and(|guard| (guard.x, guard.y) == (ship.x, ship.y)));
    let fleet = trip.fleet();
    let goal = destination.goal();
    let Some(path) = voyage_sea(&view, &fleet).course(&view, ship.kind, (ship.x, ship.y), goal)
    else {
        recall(actor, memory, trip, "route_lost");
        return;
    };
    let units = view.units();
    let defenders = units.iter().filter(|u| fleet.ships.contains(&u.id));
    let risk = danger(&view, Grid::new(&view), &path, best_defence(defenders));
    if risk > launch_risk(memory.director.fronts.lost_at_sea(), trip.escort.is_some()) {
        recall(actor, memory, trip, "unsafe_passage");
        return;
    }
    if !trip.sailed {
        if (ship.x, ship.y) != trip.port || !view.cargo(trip.ship).is_empty() {
            recall(actor, memory, trip, "ship_unavailable");
            return;
        }
        let mut free = volunteers(
            &view,
            memory,
            &units,
            trip.port,
            matches!(destination, Destination::Port(_)),
        );
        let mut waiting = Vec::new();
        let mut aboard = Vec::new();
        free.sort_by_key(|u| ((u.x, u.y) != trip.port, !trip.troops.contains(&Some(u.id))));
        for u in free
            .into_iter()
            .filter(|u| ship.kind.can_carry(u.kind))
            .take(trip.troops.iter().flatten().count())
        {
            if (u.x, u.y) == trip.port {
                aboard.push(u.id);
            } else {
                waiting.push(u.id);
            }
        }
        if !waiting.is_empty() && elapsed < GATHER_WAIT {
            let mut party = aboard.iter().chain(&waiting).copied();
            trip.troops = [party.next(), party.next()];
            for id in waiting {
                actor.apply(Command::GoTo(id, trip.port.0, trip.port.1));
            }
            memory.maritime.operations.supply = Some(trip);
            return;
        }
        let at_port = aboard.len();
        for id in aboard {
            // Boarding automatically picks a co-located carrier. Never
            // commit a passenger to another convoy or to an Army.
            if actor.view().boarding_target(id) != Some(trip.ship) {
                continue;
            }
            if actor.view().is_sentry(id) {
                actor.apply(Command::Wake(id));
            }
            actor.apply(Command::BoardOrDeboard(id));
        }
        let cargo = actor.view().cargo(trip.ship);
        if cargo.is_empty() {
            recall(
                actor,
                memory,
                trip,
                if at_port == 0 {
                    "no_surplus"
                } else {
                    "boarding_failed"
                },
            );
            return;
        }
        trip.troops = [cargo.first().copied(), cargo.get(1).copied()];
        trip.sailed = true;
        actor.turn.trace(
            "expedition_dispatch",
            &format!(
                "city={} ship={} troops={} risk={risk:.2}",
                trip.city,
                trip.ship,
                cargo.len()
            ),
        );
    }
    sail_fleet(actor, memory, &fleet, goal);
    if own(&actor.view(), trip.ship).is_some_and(|s| (s.x, s.y) == goal)
        && deliver(actor, memory, trip, &destination, &fleet)
    {
        return;
    }
    memory.maritime.operations.supply = Some(trip);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::naval::{operations::Operations, reserved};
    use civcraft_sim::agent_api::UnitKind;

    #[test]
    fn losing_the_destination_returns_only_the_still_embarked_troops() {
        let [ship, escort, first, other] = [1, 2, 3, 4].map(UnitId::new);
        let trip = Convoy {
            city: CityId::new(12),
            siege: None,
            port: (3, 5),
            ship,
            escort: Some(escort),
            troops: [Some(first), Some(other)],
            since: 30,
            sailed: true,
        };
        let mut memory = Memory::default();
        memory.director.enabled = true;
        for id in [first, other] {
            memory.assign(id, Role::Reserve, None);
        }
        extract(&mut memory, trip, Vec::new(), 33);
        assert!(memory.naval.voyages.is_empty());
        extract(&mut memory, trip, vec![other], 33);
        let voyage = &memory.naval.voyages[0];
        assert_eq!(voyage.stage, HOMEWARD);
        assert_eq!(voyage.ships, vec![ship, escort]);
        assert_eq!(voyage.port, trip.port);
        assert_eq!(voyage.cargo, vec![other]);
        assert_eq!(memory.assignment(other).unwrap().role, Role::Campaign);
        assert_eq!(memory.assignment(first).unwrap().role, Role::Reserve);
    }

    #[test]
    fn convoy_reserves_both_passengers_and_both_ships_across_saves() {
        let mut memory = Memory::default();
        memory.director.enabled = true;
        let [ship, escort, first, other] = [1, 2, 3, 4].map(UnitId::new);
        let convoy = Convoy {
            city: CityId::new(99),
            siege: Some(3),
            port: (5, 6),
            ship,
            escort: Some(escort),
            troops: [Some(first), Some(other)],
            since: 78,
            sailed: true,
        };
        let ops = &mut memory.maritime.operations;
        ops.supply = Some(convoy);
        ops.scout = Some(UnitId::new(5));
        ops.sightings = [Some((convoy.city, 74)); 6];
        let encoded = bincode::serialize(ops).unwrap();
        assert!(encoded.len() < 600);
        assert!(ops.valid());
        let decoded = bincode::deserialize::<Operations>(&encoded).unwrap();
        assert_eq!(&decoded, ops);
        memory.maritime.operations = decoded;
        assert!((1..=5).all(|id| reserved(&memory, UnitId::new(id))));
        let units: Vec<_> = [first, other, UnitId::new(6)]
            .into_iter()
            .map(|id| {
                memory.assign(id, Role::Reserve, None);
                OwnUnit {
                    id,
                    kind: UnitKind::Swordsman,
                    x: 5,
                    y: 6,
                    hp: 3,
                    moves_left: 1,
                    busy: false,
                    uses_support: true,
                    can_attack: true,
                }
            })
            .collect();
        assert_eq!(
            campaigns::free_force(Grid::default(), &memory, &units, false),
            vec![&units[2]]
        );
        memory.maritime.operations.supply = None;
        assert_eq!(
            campaigns::free_force(Grid::default(), &memory, &units, false).len(),
            3
        );
        assert!(
            !Convoy {
                escort: Some(ship),
                ..convoy
            }
            .valid()
        );
        assert!(
            !Convoy {
                troops: [Some(first); 2],
                ..convoy
            }
            .valid()
        );
    }
}
