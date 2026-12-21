//! Director expeditions. A proposal buys lift for a particular strike, but
//! no projected unit counts towards the campaign or declaration checks.
//! Once a beachhead exists, one small follow-up convoy may support it.

pub(super) mod ferry;
mod supply;

use super::{
    Actor, CityId, Grid, Memory, OwnCity, OwnUnit, Production, Sea, SeaPlan, SeatView, SeenCity,
    Target, UnitId, UnitKind, Voyage, best_defence, best_escort, buildable_transport, danger,
    free_ships, is_escort, is_transport, launch_risk, own, sail_along, ship_speed,
};
use crate::sonata::{
    civilization::Strategy,
    constants::{MAX_FLEET_CARGO, NAVAL_MAX_BUILD, REVIEW_TURNS},
};
use serde::{Deserialize, Serialize};
pub(crate) use supply::supply;

type Tile = (i32, i32);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Operations {
    // The garrison counts themselves live in the ordinary campaign book.
    sightings: [Option<(CityId, u32)>; 6],
    preparation: Option<Preparation>,
    // Owned transports and escorts at the last review. Off-turn production
    // prompts can arrive immediately after a hull leaves the slipway.
    inventory: [u16; 2],
    watch: Option<CityId>,
    scout: Option<UnitId>,
    supply: Option<supply::Convoy>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preparation {
    target: CityId,
    port: Tile,
    ships: u8,
    escort: bool,
}

impl Preparation {
    /// Price the *deployable* force and only the missing berths. The
    /// staging port has to be able to build them on this body of water.
    pub(crate) fn for_strike(
        target: CityId,
        plan: &SeaPlan,
        passengers: usize,
        port: &OwnCity,
    ) -> Option<Self> {
        if passengers == 0 || passengers > MAX_FLEET_CARGO {
            return None;
        }
        let short = passengers.saturating_sub(plan.capacity);
        let ships = if short > 0 {
            let hull = buildable_transport(std::slice::from_ref(port))?;
            short.div_ceil(hull.transport_capacity().max(1))
        } else {
            0
        };
        let escort = plan.escorts_wanted > 0 && best_escort(port, true).is_some();
        if ships > NAVAL_MAX_BUILD || (plan.risk > super::VOYAGE_MAX_RISK && !escort) {
            return None;
        }
        Some(Self {
            target,
            port: plan.port,
            ships: ships as u8,
            escort,
        })
    }

    pub(crate) fn orders(self) -> usize {
        usize::from(self.ships) + usize::from(self.escort)
    }
}

impl Operations {
    pub(crate) fn valid(&self) -> bool {
        self.preparation
            .is_none_or(|p| usize::from(p.ships) <= NAVAL_MAX_BUILD)
            && self.supply.is_none_or(supply::Convoy::valid)
    }

    fn recent(&self, city: CityId, turn: u32) -> bool {
        self.sightings
            .iter()
            .flatten()
            .any(|&(id, seen)| id == city && turn.saturating_sub(seen) <= 2 * REVIEW_TURNS)
    }

    fn record(&mut self, city: CityId, turn: u32) {
        let index = self
            .sightings
            .iter()
            .position(|&entry| entry.is_some_and(|(id, _)| id == city))
            .unwrap_or(self.sightings.len() - 1);
        self.sightings[..=index].rotate_right(1);
        self.sightings[0] = Some((city, turn));
    }
}

pub(crate) fn observe(view: &SeatView<'_>, memory: &mut Memory) {
    if !memory.director.enabled {
        return;
    }
    let ops = &mut memory.maritime.operations;
    // The scout may be the very transport a newly verified operation needs.
    ops.scout = None;
    let previous = ops.watch.take().or(ops.preparation.map(|p| p.target));
    for city in view.known_cities() {
        if city.owner != view.seat() && city.in_sight {
            if previous == Some(city.id) && !ops.recent(city.id, view.turn()) {
                memory.review_due = true;
            }
            ops.record(city.id, view.turn());
        }
    }
}

pub(crate) fn reserved(memory: &Memory, id: UnitId) -> bool {
    let ops = &memory.maritime.operations;
    memory.director.enabled
        && (ops.scout == Some(id)
            || ops.supply.is_some_and(|trip| trip.holds(id))
            || memory.maritime.ferry.holds(id))
}

/// An interrupted supply run may need its own extraction voyage.
pub(super) fn room_for_voyage(memory: &Memory) -> bool {
    let reserved = usize::from(memory.maritime.operations.supply.is_some())
        + usize::from(memory.maritime.ferry.busy());
    memory.naval.voyages.len() + reserved < super::MAX_VOYAGES
}

/// The initial forecast considered the entire local reserve. Release
/// surplus hulls for a follow-up only when the actual force still fits
/// and the forecast had no ship threat.
pub(crate) fn deployment(view: &SeatView<'_>, sea: &SeaPlan, party: &[&OwnUnit]) -> SeaPlan {
    let mut fleet = sea.clone();
    if sea.risk > 0. {
        return fleet;
    }
    while fleet.transports.len() > 1 {
        let Some(id) = fleet.transports.pop() else {
            break;
        };
        if super::fit(view, &fleet, party.to_vec(), true).len() != party.len() {
            fleet.transports.push(id);
            break;
        }
        if let Some(unit) = own(view, id) {
            fleet.capacity = fleet
                .capacity
                .saturating_sub(unit.kind.transport_capacity());
        }
    }
    fleet
}

/// The last observation can predate the entire expedition. Check a coastal
/// garrison with an empty ship before committing troops to the crossing.
pub(super) fn needs_recon(memory: &Memory, city: &SeenCity, turn: u32) -> bool {
    memory.director.enabled && !city.in_sight && !memory.maritime.operations.recent(city.id, turn)
}

/// Pick a wartime intelligence objective from the campaign planner's
/// existing ranking. Peacetime uses the selected strike instead.
pub(crate) fn watch(memory: &mut Memory, targets: &[(usize, Target)]) {
    memory.maritime.operations.watch = targets.iter().find_map(|(_, target)| {
        let plan = target.sea.as_ref()?;
        (plan.force > 0 && plan.recon).then_some(target.city.id)
    });
}

pub(crate) fn prepare(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    proposal: Option<Preparation>,
) {
    if !memory.director.enabled {
        return;
    }
    let ops = &mut memory.maritime.operations;
    if ops.preparation == proposal {
        return;
    }
    if let Some(p) = proposal {
        if p.orders() == 0 {
            memory.review_due = true;
        }
        actor.turn.trace(
            "expedition_prepare",
            &format!(
                "city={} port={},{} transports={} escort={}",
                p.target, p.port.0, p.port.1, p.ships, p.escort
            ),
        );
    }
    ops.preparation = proposal;
}

fn inventory(units: &[OwnUnit]) -> [u16; 2] {
    let count = |role: fn(UnitKind) -> bool| {
        units
            .iter()
            .filter(|u| role(u.kind))
            .count()
            .min(u16::MAX as usize) as u16
    };
    [count(is_transport), count(is_escort)]
}

pub(super) fn completed(memory: &Memory, units: &[OwnUnit]) -> [usize; 2] {
    if !memory.director.enabled {
        return [0; 2];
    }
    let [hulls, escorts] = inventory(units);
    let [previous, guards] = memory.maritime.operations.inventory;
    [
        usize::from(hulls.saturating_sub(previous)),
        usize::from(escorts.saturating_sub(guards)),
    ]
}

/// One port at a time. The normal production arbiter checks the treasury,
/// support slots, other urgent orders and civilian commitments.
pub(crate) fn order(
    memory: &Memory,
    cities: &[OwnCity],
    units: &[OwnUnit],
    city: &OwnCity,
) -> Option<UnitKind> {
    if let Some(kind) = ferry::order(memory, cities, units, city) {
        return Some(kind);
    }
    let p = memory.maritime.operations.preparation?;
    let strike = memory.strike?;
    if !memory.director.enabled
        || memory.director.crisis
        || memory.director.recovering
        || memory.relief_due
        || strike.outmatched
        || strike.afford == 0
        || strike.target != p.target
        || strike.staging != p.port
        || (city.x, city.y) != p.port
    {
        return None;
    }
    let queued = |role: fn(UnitKind) -> bool| {
        cities
            .iter()
            .filter(|other| {
                other.id != city.id && matches!(other.production, Production::Unit(k) if role(k))
            })
            .count()
    };
    let [built, escorts] = completed(memory, units);
    if p.escort && escorts == 0 && queued(is_escort) == 0 {
        return best_escort(city, true);
    }
    if queued(is_transport) + built < usize::from(p.ships) {
        return buildable_transport(std::slice::from_ref(city));
    }
    None
}

pub(crate) fn assembled(view: &SeatView<'_>, voyage: &Voyage) -> bool {
    voyage
        .ships
        .iter()
        .filter_map(|&id| own(view, id))
        .all(|ship| (ship.x, ship.y) == voyage.port)
}

pub(crate) fn act(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    if memory.maritime.operations.preparation.is_some()
        || memory.naval.transports > 0
        || memory.naval.escorts > 0
    {
        memory.maritime.operations.inventory = inventory(&actor.view().units());
    }
    if !memory.director.enabled {
        return;
    }
    supply::advance(actor, memory);
    let ops = &memory.maritime.operations;
    let peacetime = ops
        .preparation
        .filter(|p| memory.strike.is_some_and(|s| s.target == p.target));
    let Some(target) = ops.watch.or(peacetime.map(|p| p.target)) else {
        return;
    };
    let view = actor.view();
    let Some(city) = view.known_cities().into_iter().find(|city| {
        city.id == target && city.owner != view.seat() && needs_recon(memory, city, view.turn())
    }) else {
        return;
    };
    let grid = Grid::new(&view);
    let goal = (city.x, city.y);
    let mut ships = free_ships(&view, memory);
    ships.retain(|ship| view.cargo(ship.id).is_empty() && ship.moves_left > 0);
    ships.sort_by_key(|s| (grid.distance((s.x, s.y), goal), !is_escort(s.kind), s.id));
    for ship in ships.iter().take(3) {
        let sea = Sea::new(&view, view.sea_safety(ship.kind));
        let from = (ship.x, ship.y);
        let speed = ship_speed(ship.kind, Strategy::read(&view).seafaring);
        let reached = sea.charted(&view, ship.kind, from, speed * (2 * REVIEW_TURNS) as i32);
        let Some((_, to)) = grid
            .ring(goal, 1)
            .into_iter()
            .filter(|&tile| sea.water(tile))
            .filter_map(|tile| Some((reached.get(&tile)?.0, tile)))
            .min()
        else {
            continue;
        };
        let Some(path) = Sea::route(&reached, to) else {
            continue;
        };
        let risk = danger(&view, grid, &path, best_defence(std::iter::once(ship)));
        if path.is_empty() || risk > launch_risk(memory.director.fronts.lost_at_sea(), false) {
            continue;
        }
        if sail_along(actor, ship.id, &path, speed).is_some_and(|at| at != from) {
            memory.maritime.operations.scout = Some(ship.id);
            actor.turn.trace(
                "expedition_recon",
                &format!("city={target} ship={} risk={risk:.2}", ship.id),
            );
        }
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::memory::StrikeNote;

    fn port() -> OwnCity {
        OwnCity {
            id: CityId::new(5),
            x: 4,
            y: 7,
            size: 6,
            production: Production::Unit(UnitKind::Spearman),
            build_choices: vec![
                Production::Unit(UnitKind::Galley),
                Production::Unit(UnitKind::Frigate),
            ],
        }
    }

    fn proposal() -> SeaPlan {
        SeaPlan {
            port: (4, 7),
            anchorage: (12, 6),
            landing: (13, 7),
            transports: vec![UnitId::new(1)],
            escorts: Vec::new(),
            capacity: 2,
            force: 8,
            risk: 0.,
            voyage: 3,
            escorts_wanted: 0,
            recon: false,
            build: Some(UnitKind::Galley),
        }
    }

    #[test]
    fn peace_orders_only_the_lift_a_real_expedition_is_missing() {
        let target = CityId::new(8);
        let mut plan = proposal();
        let port = port();
        let request = |n| Preparation::for_strike(target, &plan, n, &port).map(Preparation::orders);
        assert_eq!(request(0), None);
        assert_eq!(request(2), Some(0));
        assert_eq!(request(3), Some(1));
        assert_eq!(request(6), Some(2));
        assert_eq!(request(8), None);
        let mut inland = port.clone();
        inland.build_choices.clear();
        assert!(Preparation::for_strike(target, &plan, 4, &inland).is_none());
        plan.risk = 0.7;
        assert!(Preparation::for_strike(target, &plan, 3, &port).is_none());
        plan.escorts_wanted = 1;
        let mut memory = Memory::default();
        memory.maritime.operations.preparation = Preparation::for_strike(target, &plan, 4, &port);
        memory.strike = Some(StrikeNote {
            rival: 2,
            target,
            staging: plan.port,
            wanted: 0,
            afford: 3,
            outmatched: false,
        });
        assert_eq!(order(&memory, &[], &[], &port), None);
        memory.director.enabled = true;
        assert_eq!(order(&memory, &[], &[], &port), Some(UnitKind::Frigate));
        let mut other = port.clone();
        other.id = CityId::new(9);
        other.x += 3;
        other.production = Production::Unit(UnitKind::Frigate);
        assert_eq!(order(&memory, &[], &[], &other), None);
        assert_eq!(order(&memory, &[other], &[], &port), Some(UnitKind::Galley));
        let built = |kind, id| OwnUnit {
            kind,
            id: UnitId::new(id),
            x: port.x,
            y: port.y,
            hp: 3,
            moves_left: 0,
            busy: false,
            can_attack: false,
            uses_support: true,
        };
        let hulls = [built(UnitKind::Frigate, 70), built(UnitKind::Galley, 71)];
        assert_eq!(
            order(&memory, &[], &hulls[..1], &port),
            Some(UnitKind::Galley)
        );
        assert_eq!(order(&memory, &[], &hulls, &port), None);
        memory.director.crisis = true;
        assert_eq!(order(&memory, &[], &[], &port), None);
        memory.director.crisis = false;
        memory.strike = None;
        assert_eq!(order(&memory, &[], &[], &port), None);
    }

    #[test]
    fn stale_targets_require_recon_and_recent_sightings_expire() {
        let mut memory = Memory::default();
        let mut sea = proposal();
        sea.capacity = 0;
        sea.recon = true;
        super::super::demand(&mut memory, Some((&sea, 6, 2)));
        assert_eq!(memory.naval.transports, 1);
        let mut city = SeenCity {
            id: CityId::new(2),
            owner: 1,
            x: 10,
            y: 10,
            in_sight: false,
            size: 4,
            walls: true,
        };
        assert!(!needs_recon(&memory, &city, 100));
        memory.director.enabled = true;
        assert!(needs_recon(&memory, &city, 100));
        memory.maritime.operations.record(city.id, 100);
        assert!(!needs_recon(&memory, &city, 100 + 2 * REVIEW_TURNS));
        assert!(needs_recon(&memory, &city, 101 + 2 * REVIEW_TURNS));
        city.in_sight = true;
        assert!(!needs_recon(&memory, &city, 200));
        let ops = &mut memory.maritime.operations;
        for id in 1..=8 {
            ops.record(CityId::new(id), 200);
            ops.record(CityId::new(id), 201);
        }
        assert!(!ops.recent(CityId::new(2), 201));
        assert!(ops.recent(CityId::new(3), 201));
    }
}
