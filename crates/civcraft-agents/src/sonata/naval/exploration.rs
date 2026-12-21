//! Buy information when it opens a real route to unexplored coast. An
//! isolated inland civilization that obtains a port benefits too. The two
//! scouting traits improve the bid and can support a second, distant front.
//! Campaigns, settlers and local defence always claim existing hulls first.

pub(super) mod routes;

use super::{Actor, Memory, PORT_TRIES, free_ships, is_escort, is_transport, patrol};
use crate::sonata::civilization::Strategy;
use civcraft_sim::agent_api::{
    CityId, OwnCity, OwnUnit, Production, SeatView, Terrain, UnitId, UnitKind,
};
use routes::{Course, Tile, Waters};
use serde::{Deserialize, Serialize};

const SCOUTS: usize = 2;
const SEPARATION: i32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Exploration {
    // Unit catalogue indices are compared only with a current build menu.
    request: Option<(CityId, u16)>,
    priority: u8,
    blocked: bool,
    fleet: u16,
    next_check: u32,
    goals: [Option<(UnitId, Tile)>; SCOUTS],
}

impl Exploration {
    pub(super) fn valid(&self) -> bool {
        self.priority <= 45
            && self
                .request
                .is_none_or(|(_, k)| usize::from(k) < UnitKind::count())
            && self
                .goals
                .iter()
                .flatten()
                .all(|&(_, (x, y))| (0..=65535).contains(&x) && (0..=65535).contains(&y))
    }
}

pub(crate) fn tech_blocked(memory: &Memory) -> bool {
    memory.maritime.exploration.blocked
}

pub(crate) fn bonus(memory: &Memory) -> i32 {
    i32::from(memory.maritime.exploration.priority.min(45))
}

fn fleet_size(units: &[OwnUnit]) -> u16 {
    units
        .iter()
        .filter(|u| u.kind.is_naval())
        .count()
        .min(u16::MAX as usize) as u16
}

/// Surveys and production prompts can run many times and also between turns.
/// The cached port is advisory. A finished ship invalidates yesterday's bid.
pub(crate) fn needed(
    _: &SeatView<'_>,
    units: &[OwnUnit],
    cities: &[OwnCity],
    memory: &Memory,
) -> Option<CityId> {
    let state = &memory.maritime.exploration;
    let (id, _) = state.request?;
    if fleet_size(units) > state.fleet || memory.director.crisis || memory.director.recovering {
        return None;
    }
    let city = cities.iter().find(|city| city.id == id)?;
    hull(memory, cities, city).map(|_| id)
}

pub(crate) fn hull(memory: &Memory, cities: &[OwnCity], city: &OwnCity) -> Option<UnitKind> {
    let (port, idx) = memory.maritime.exploration.request?;
    if port != city.id
        || cities
            .iter()
            .any(|c| c.id != port && matches!(c.production, Production::Unit(k) if k.is_naval()))
    {
        return None;
    }
    city.build_choices.iter().find_map(|choice| match *choice {
        Production::Unit(k) if k.index() == usize::from(idx) && k.is_naval() => Some(k),
        _ => None,
    })
}

#[derive(Clone, Copy)]
struct Opportunity {
    contacts: usize,
    maritime: bool,
    expansionist: bool,
}

impl Opportunity {
    fn read(view: &SeatView<'_>) -> Self {
        let strategy = Strategy::read(view);
        Self {
            contacts: view.rivals_met().len(),
            maritime: strategy.seafaring,
            expansionist: strategy.expansionist,
        }
    }

    fn limit(self, cities: usize) -> usize {
        if cities >= 3 && (self.contacts == 0 || self.maritime || self.expansionist) {
            SCOUTS
        } else {
            1
        }
    }

    fn priority(self, gain: i32, secondary: bool) -> u8 {
        let contact = match self.contacts {
            0 => 32,
            1 => 19,
            _ => 4,
        };
        (contact
            + gain.clamp(0, 60) / 6
            + 8 * i32::from(self.maritime)
            + 5 * i32::from(self.expansionist)
            - 16 * i32::from(secondary))
        .clamp(0, 45) as u8
    }
}

fn scout_hull(port: &OwnCity) -> Option<UnitKind> {
    // Avoid ordering a capital ship or a hidden-nationality raider for a
    // mapping job. A spare transport can later serve a colonization plan.
    port.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(k)
                if (is_escort(k) || is_transport(k))
                    && k != UnitKind::Privateer
                    && k.stats().cost <= UnitKind::Transport.stats().cost =>
            {
                Some(k)
            }
            _ => None,
        })
        .min_by_key(|k| (k.stats().cost, -k.stats().moves, k.index()))
}

fn information(unknown: i32, coast: bool, land: i32, resource: bool, steps: i32) -> Option<i32> {
    // An old, fogged tile is not a discovery. A glimpse of unclaimed land,
    // especially with a revealed resource, is worth mapping in more detail.
    (unknown > 0).then_some(
        10 * unknown + 8 * i32::from(coast) + 6 * land.min(2) + 12 * i32::from(resource)
            - 3 * steps,
    )
}

fn frontier(
    waters: &Waters<'_, '_>,
    origin: Tile,
    kind: UnitKind,
    prior: Option<Tile>,
    claimed: &[Tile],
) -> (Option<Course>, bool) {
    let view = waters.view;
    waters.course(origin, kind, false, |at, steps, ring| {
        if claimed
            .iter()
            .any(|&p| waters.grid.distance(at, p) < SEPARATION)
        {
            return None;
        }
        let (mut unknown, mut land, mut resource) = (0, 0, false);
        for &(x, y) in ring {
            match view.tile(x, y) {
                None => unknown += 1,
                Some(t) if !t.terrain.is_water() && t.owner.is_none() => {
                    land += 1;
                    resource |= t.resource.is_some();
                }
                _ => {}
            }
        }
        let coast = view.tile(at.0, at.1)?.terrain == Terrain::Coast;
        let gain = information(unknown, coast, land, resource, steps)?;
        Some(gain + 9 * i32::from(prior == Some(at)))
    })
}

/// Ports compete on new information and actual time to launch. Test only a
/// handful of them, skipping those in the area another scout already covers.
fn request(
    waters: &Waters<'_, '_>,
    cities: &[OwnCity],
    claimed: &[Tile],
    opportunity: Opportunity,
    state: &mut Exploration,
) {
    let mut ports: Vec<_> = cities
        .iter()
        .filter(|c| {
            let at = (c.x, c.y);
            !claimed
                .iter()
                .any(|&p| waters.grid.distance(at, p) < SEPARATION)
                && waters
                    .grid
                    .ring(at, 1)
                    .into_iter()
                    .any(|(x, y)| waters.view.tile(x, y).is_some_and(|t| t.terrain.is_water()))
        })
        .collect();
    ports.sort_by_key(|c| (-c.size, c.id));
    let mut best = i32::MIN;
    for city in ports.into_iter().take(PORT_TRIES) {
        let kind = scout_hull(city);
        let (route, deeper) = frontier(
            waters,
            (city.x, city.y),
            kind.unwrap_or(UnitKind::Curragh),
            None,
            claimed,
        );
        state.blocked |= deeper || (kind.is_none() && route.is_some());
        let (Some(route), Some(kind)) = (route, kind) else {
            continue;
        };
        let Some(workshop) = waters.view.city_details(city.id) else {
            continue;
        };
        let shields = workshop.shield_surplus;
        if shields <= 0 {
            continue;
        }
        let eta = ((kind.stats().cost - workshop.shields_stored).max(1) + shields - 1) / shields;
        let score = route.gain - 3 * eta;
        if score > best && eta <= 20 && (claimed.is_empty() || score >= 10) {
            best = score;
            state.request = Some((city.id, kind.index() as u16));
            state.priority = opportunity.priority(route.gain, !claimed.is_empty());
        }
    }
    if state.request.is_some() {
        state.blocked = false;
    }
}

pub(crate) fn act(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let old = memory.maritime.exploration;
    let fleet = fleet_size(&view.units());
    let turn = view.turn();
    // A fully mapped coast with no scout in action needs only a periodic
    // check. New hulls are considered immediately.
    if old.fleet == fleet && turn < old.next_check {
        return;
    }
    let cities = view.cities();
    let opportunity = Opportunity::read(&view);
    let limit = opportunity.limit(cities.len());
    let mut state = Exploration {
        fleet,
        ..Exploration::default()
    };
    let mut ships: Vec<_> = if fleet == 0 {
        Vec::new()
    } else {
        free_ships(&view, memory)
            .into_iter()
            .filter(|s| {
                !patrol::on_duty(memory, s.id)
                    && routes::ready(s)
                    && s.hp >= s.kind.stats().hp
                    && (memory.naval.transports == 0 || !is_transport(s.kind))
                    && (memory.naval.escorts == 0 || !is_escort(s.kind))
            })
            .collect()
    };
    let previous = |id| {
        old.goals
            .iter()
            .flatten()
            .find(|(ship, _)| *ship == id)
            .map(|(_, p)| *p)
    };
    ships.sort_by_key(|u| {
        (
            previous(u.id).is_none(),
            u.kind.stats().cost,
            -u.kind.stats().moves,
            u.id,
        )
    });
    let mut claimed = Vec::new();
    for ship in ships.iter().take(PORT_TRIES) {
        if claimed.len() == limit {
            break;
        }
        let view = actor.view();
        let waters = Waters::new(&view);
        let (route, deeper) = frontier(
            &waters,
            (ship.x, ship.y),
            ship.kind,
            previous(ship.id),
            &claimed,
        );
        state.blocked |= deeper;
        let Some(course) = route else {
            continue;
        };
        let Some(&goal) = course.path.last() else {
            continue;
        };
        let Some(now) = routes::sail(actor, memory, ship, &course.path, false) else {
            continue;
        };
        state.goals[claimed.len()] = Some((ship.id, goal));
        claimed.push(goal);
        actor.turn.trace(
            "sea_exploration",
            &format!(
                "ship={} x={} y={} goal={},{}",
                ship.id.get(),
                now.x,
                now.y,
                goal.0,
                goal.1
            ),
        );
    }
    if claimed.len() < limit
        && !cities.is_empty()
        && !memory.director.crisis
        && !memory.director.recovering
        && memory.naval.transports == 0
        && memory.naval.escorts == 0
        && !patrol::seeking(memory)
        && !cities
            .iter()
            .any(|c| matches!(c.production, Production::Unit(k) if k.is_naval()))
    {
        let view = actor.view();
        request(
            &Waters::new(&view),
            &cities,
            &claimed,
            opportunity,
            &mut state,
        );
    }
    if claimed.is_empty() && state.request.is_none() {
        state.next_check = turn.saturating_add(4);
    }
    if state.request != old.request
        && let Some((city, kind)) = state.request
    {
        actor.turn.trace(
            "sea_frontier",
            &format!("port={} hull={kind} bonus={}", city.get(), state.priority),
        );
    } else if state.blocked && !old.blocked {
        actor.turn.trace("sea_frontier", "blocked=tech");
    }
    memory.maritime.exploration = state;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolation_matters_without_either_scouting_trait() {
        let isolated = Opportunity {
            contacts: 0,
            maritime: false,
            expansionist: false,
        };
        let trading = Opportunity {
            contacts: 3,
            ..isolated
        };
        let sailor = Opportunity {
            maritime: true,
            ..trading
        };
        assert!(isolated.priority(36, false) > trading.priority(36, false));
        assert!(sailor.priority(36, false) > trading.priority(36, false));
        assert_eq!(isolated.limit(1), 1);
        assert_eq!(trading.limit(5), 1);
        assert_eq!(sailor.limit(5), 2);
        assert!(isolated.priority(36, true) < isolated.priority(36, false));
    }

    #[test]
    fn novelty_and_a_possible_landing_site_beat_remapping_known_coast() {
        assert_eq!(information(0, true, 3, true, 1), None);
        assert!(information(3, true, 1, true, 3) > information(3, false, 0, false, 1));
        assert!(information(3, true, 1, true, 3) > information(3, true, 1, true, 9));
    }

    #[test]
    fn affordable_exploration_outlives_the_curragh() {
        let mut city = OwnCity {
            id: CityId::new(1),
            x: 4,
            y: 5,
            size: 4,
            production: Production::Unit(UnitKind::Warrior),
            build_choices: vec![
                Production::Unit(UnitKind::Privateer),
                Production::Unit(UnitKind::Battleship),
            ],
        };
        assert_eq!(scout_hull(&city), None);
        city.build_choices.push(Production::Unit(UnitKind::Carrack));
        assert_eq!(scout_hull(&city), Some(UnitKind::Carrack));
        city.build_choices.push(Production::Unit(UnitKind::Curragh));
        assert_eq!(scout_hull(&city), Some(UnitKind::Curragh));
    }

    #[test]
    fn recommendations_fit_the_save_budget_and_reject_bad_catalog_indices() {
        let mut state = Exploration {
            request: Some((CityId::new(1), UnitKind::Galley.index() as u16)),
            goals: [
                Some((UnitId::new(8), (2, 5))),
                Some((UnitId::new(7), (1, 2))),
            ],
            priority: 45,
            ..Exploration::default()
        };
        assert!(state.valid());
        assert!(bincode::serialized_size(&state).unwrap() <= 240);
        state.request = Some((CityId::new(1), u16::MAX));
        assert!(!state.valid());
    }
}
