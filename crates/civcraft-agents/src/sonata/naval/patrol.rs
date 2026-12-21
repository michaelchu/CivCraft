//! Regional sea defence. A sighting buys a few turns of watch, never a
//! license to fire into fog. A ship carrying soldiers is an important asset
//! to cover. An enemy transport is a potential landing, regardless of what
//! might be aboard. Only the seat's own cargo is read.

use super::{
    Actor, Grid, Memory, PORT_TRIES, campaigns, danger, direction,
    exploration::routes::{self, Tile, Waters},
    free_ships, is_escort, is_transport, sail_along, ship_speed,
};
use crate::sonata::civilization::Strategy;
use civcraft_sim::agent_api::{
    CityId, Command, OwnCity, OwnUnit, Pact, Production, SeatView, SeenUnit, TilePos, UnitId,
    UnitKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const REGIONS: usize = 3;
const WATCH: u8 = 5;
const REACH: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Alert {
    home: Tile,
    at: Tile,
    rival: u8,
    urgency: u8,
    watch: u8,
    naval: bool,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Patrol {
    areas: [Option<Alert>; REGIONS],
    duty: [Option<UnitId>; REGIONS],
    request: Option<(CityId, u16)>,
    fleet: u16,
}

impl Patrol {
    pub(super) fn valid(&self) -> bool {
        let sane = |(x, y): Tile| (0..=65535).contains(&x) && (0..=65535).contains(&y);
        self.request
            .is_none_or(|(_, k)| usize::from(k) < UnitKind::count())
            && self.areas.iter().flatten().all(|a| {
                sane(a.home)
                    && sane(a.at)
                    && usize::from(a.rival) < crate::sonata::constants::MAX_RIVALS
                    && (1..=WATCH).contains(&a.watch)
                    && a.urgency <= 60
            })
    }
}

pub(super) fn on_duty(memory: &Memory, id: UnitId) -> bool {
    memory.maritime.patrol.duty.contains(&Some(id))
}

pub(super) fn seeking(memory: &Memory) -> bool {
    memory.maritime.patrol.request.is_some()
}

/// A dual-role ship is only a candidate if it brings fighting ability
/// beyond an ordinary transport. Mission reservations and cargo take priority.
fn warship(k: UnitKind) -> bool {
    is_escort(k) || (is_transport(k) && (k.can_bombard() || k.stats().attack > 1))
}

fn strength(kind: UnitKind) -> i32 {
    let s = kind.stats();
    3 * s.attack + 3 * s.defense + s.bombard * s.rate_of_fire + s.moves
}

fn fleet_size(units: &[OwnUnit]) -> u16 {
    units
        .iter()
        .filter(|u| warship(u.kind))
        .count()
        .min(u16::MAX as usize) as u16
}

pub(crate) fn wanted(
    memory: &Memory,
    cities: &[OwnCity],
    units: &[OwnUnit],
    city: &OwnCity,
) -> Option<UnitKind> {
    let state = &memory.maritime.patrol;
    let (id, idx) = state.request?;
    if id != city.id
        || memory.director.crisis
        || fleet_size(units) > state.fleet
        || cities
            .iter()
            .any(|c| c.id != id && matches!(c.production, Production::Unit(k) if warship(k)))
    {
        return None;
    }
    city.build_choices.iter().find_map(|choice| match *choice {
        Production::Unit(k) if k.index() == usize::from(idx) && warship(k) => Some(k),
        _ => None,
    })
}

fn region_priority(naval: bool, transport: bool, distance: i32) -> u8 {
    (20 + 15 * i32::from(naval) + 25 * i32::from(transport) - 3 * distance.min(REACH)) as u8
}

/// Take one point of contact per area. Never keep a remembered assignment
/// after peace or when the asset it protected has disappeared.
fn regions(
    grid: Grid,
    mut fresh: Vec<Alert>,
    old: Patrol,
    enemies: &BTreeSet<usize>,
    assets: &[Tile],
) -> [Option<Alert>; REGIONS] {
    fresh.sort_by_key(|a| (std::cmp::Reverse(a.urgency), a.home, a.at, a.rival));
    let remembered = old
        .areas
        .into_iter()
        .flatten()
        .filter(|a| {
            a.watch > 1 && enemies.contains(&usize::from(a.rival)) && assets.contains(&a.home)
        })
        .map(|a| Alert {
            watch: a.watch - 1,
            ..a
        });
    let mut posts: [Option<Alert>; REGIONS] = [None; REGIONS];
    let mut count = 0;
    for alert in fresh.into_iter().chain(remembered) {
        if !posts
            .iter()
            .flatten()
            .any(|a| grid.distance(a.home, alert.home) <= REACH)
        {
            posts[count] = Some(alert);
            count += 1;
            if count == REGIONS {
                break;
            }
        }
    }
    posts
}

fn observe(
    view: &SeatView<'_>,
    memory: &Memory,
    cities: &[OwnCity],
    units: &[OwnUnit],
    enemies: &BTreeSet<usize>,
) -> [Option<Alert>; REGIONS] {
    let grid = Grid::new(view);
    let mut assets: Vec<_> = cities.iter().map(|c| (c.x, c.y)).collect();
    assets.extend(
        units
            .iter()
            .filter(|s| is_transport(s.kind) && !view.cargo(s.id).is_empty())
            .map(|s| (s.x, s.y)),
    );
    assets.extend(
        memory
            .naval
            .voyages
            .iter()
            .filter(|v| v.plan.is_some())
            .map(|v| v.anchorage),
    );
    let mut fresh = Vec::new();
    let seen = view.seen_units();
    for u in &seen {
        let at = (u.x, u.y);
        let naval = u.kind.is_naval();
        if !enemies.contains(&u.owner)
            || !(naval || u.kind.is_military() || u.kind.can_bombard())
            || u.kind.is_fixed_wing_aircraft()
            || !view.tile(u.x, u.y).is_some_and(|t| {
                t.visible
                    && t.owner
                        .is_none_or(|s| s == view.seat() || enemies.contains(&s))
            })
            || seen
                .iter()
                .any(|v| (v.x, v.y) == at && !enemies.contains(&v.owner))
        {
            continue;
        }
        let Some((distance, home)) = assets.iter().map(|&p| (grid.distance(p, at), p)).min() else {
            continue;
        };
        if distance > REACH
            || (!naval
                && !grid
                    .ring(at, 1)
                    .into_iter()
                    .any(|(x, y)| view.tile(x, y).is_some_and(|t| t.terrain.is_water())))
        {
            continue;
        }
        fresh.push(Alert {
            home,
            at,
            rival: u.owner as u8,
            urgency: region_priority(naval, is_transport(u.kind), distance),
            watch: WATCH,
            naval,
        });
    }
    regions(grid, fresh, memory.maritime.patrol, enemies, &assets)
}

/// Forecast every visible defender on the tile. Give a carrier of soldiers
/// extra value as a *possible* landing, without assuming a full hold.
fn favorable(view: &SeatView<'_>, ship: &OwnUnit, enemy: &SeenUnit, minimum: f64) -> bool {
    let value =
        f64::from(enemy.kind.stats().cost) * if is_transport(enemy.kind) { 1.5 } else { 1. };
    view.combat_odds(ship.id, enemy.id).is_some_and(|odds| {
        campaigns::should_attack(
            odds.attacker_wins,
            value,
            campaigns::value_self(ship.kind, ship.hp),
            minimum,
        )
    })
}

fn fire(
    view: &SeatView<'_>,
    memory: &Memory,
    ship: &OwnUnit,
    alert: Alert,
) -> Option<(Command, &'static str)> {
    if alert.watch != WATCH || !ship.can_attack || ship.moves_left <= 0 {
        return None;
    }
    let (x, y) = alert.at;
    let tile = view.tile(x, y)?;
    let rival = usize::from(alert.rival);
    if !tile.visible
        || !campaigns::at_war_with(view, rival)
        || tile
            .owner
            .is_some_and(|owner| owner != view.seat() && owner != rival)
    {
        return None;
    }
    let defenders: Vec<_> = view
        .seen_units()
        .into_iter()
        .filter(|u| (u.x, u.y) == alert.at)
        .collect();
    if defenders.is_empty() || defenders.iter().any(|u| u.owner != rival) {
        return None;
    }
    let here = (ship.x, ship.y);
    if tile.terrain.is_water()
        && view.sea_safety(ship.kind).allows(tile.terrain)
        && let Some(step) = direction(view, here, alert.at)
        && !view.sea_corner_blocked(ship.kind, here, alert.at)
        && defenders.iter().all(|e| {
            e.kind.is_naval() && favorable(view, ship, e, memory.profile.defense.counter_min_odds)
        })
    {
        return Some((Command::MoveByDirection(ship.id, step), "intercept"));
    }
    if !ship.kind.can_bombard()
        || Grid::new(view).distance(here, alert.at) > ship.kind.stats().bombard_range
    {
        return None;
    }
    let damage = defenders.iter().any(|e| {
        view.bombard_odds(ship.id, e.id)
            .is_some_and(|o| o.expected_hp_removed > 0.)
    });
    let walls = !damage
        && !tile.terrain.is_water()
        && view.known_cities().iter().any(|c| {
            c.in_sight
                && c.owner == rival
                && (c.x, c.y) == alert.at
                && view
                    .bombard_city_odds(ship.id, c.id)
                    .is_some_and(|o| o.fortification.unwrap_or_default() > 0.)
        });
    (damage || walls).then_some((
        Command::Bombard(ship.id, TilePos::new(x, y)),
        if tile.terrain.is_water() {
            "bombard"
        } else {
            "shore_fire"
        },
    ))
}

fn engage(actor: &mut Actor<'_, '_>, memory: &mut Memory, ship: &OwnUnit, alert: Alert) -> bool {
    let Some((command, action)) = fire(&actor.view(), memory, ship, alert) else {
        return false;
    };
    if routes::wake(actor, memory, ship) && actor.apply(command) {
        actor.turn.trace(
            "coastal_watch",
            &format!(
                "ship={} action={action} target={},{}",
                ship.id, alert.at.0, alert.at.1
            ),
        );
        return true;
    }
    false
}

/// Prefer a firing position if profitable, else screen the approach to
/// the threatened port or convoy. Stay close to shelter after losing sight.
fn respond(actor: &mut Actor<'_, '_>, memory: &mut Memory, ship: &OwnUnit, alert: Alert) -> bool {
    if engage(actor, memory, ship, alert) {
        return true;
    }
    let view = actor.view();
    let waters = Waters::new(&view);
    let grid = waters.grid;
    let origin = (ship.x, ship.y);
    let live = alert.watch == WATCH;
    let guns = ship.kind.can_bombard();
    if !alert.naval && !guns {
        return false;
    }
    let range = ship.kind.stats().bombard_range.max(1);
    let attack = live
        && grid.distance(origin, alert.at) > range
        && (guns
            || view.seen_units().iter().any(|e| {
                (e.x, e.y) == alert.at
                    && favorable(&view, ship, e, memory.profile.defense.counter_min_odds)
            }));
    let risk = |at| danger(&view, grid, &[at], Some((ship.kind, ship.hp)));
    let hold = grid.distance(origin, alert.home) <= 2;
    if !attack && hold && (origin == alert.home || risk(origin) < 0.5) {
        return true;
    }
    let (course, _) = waters.course(origin, ship.kind, true, |at, steps, ring| {
        let home = grid.distance(at, alert.home);
        let contact = grid.distance(at, alert.at);
        let can_fire = attack && contact <= range;
        if !can_fire && (home > 2 || hold) {
            return None;
        }
        let strait = ring
            .iter()
            .filter(|&&(x, y)| view.tile(x, y).is_some_and(|t| !t.terrain.is_water()))
            .count() as i32;
        Some(50 * i32::from(can_fire) + 2 * strait - 3 * steps - contact - home)
    });
    let Some(course) = course else {
        return hold;
    };
    // moves_left is measured in movement fragments, not whole sea steps.
    // Give a dangerous approach a chance only if we can finish the attack
    // now against one favorable target without other ships covering it.
    let pace = ship_speed(ship.kind, Strategy::read(&view).seafaring) as usize;
    let endpoint = course.path[pace.min(course.path.len()) - 1];
    if risk(endpoint) > 0.55 {
        let near = super::enemy_warships(&view);
        let isolated = near.iter().all(|e| {
            (e.x, e.y) == alert.at || grid.distance(endpoint, (e.x, e.y)) > ship_speed(e.kind, true)
        });
        let target = near
            .iter()
            .filter(|e| (e.x, e.y) == alert.at)
            .collect::<Vec<_>>();
        if !(attack
            && course.path.len() < pace
            && grid.distance(endpoint, alert.at) == 1
            && isolated
            && target.len() == 1
            && favorable(
                &view,
                ship,
                target[0],
                memory.profile.defense.counter_min_odds,
            ))
        {
            return hold;
        }
    }
    let Some(now) = routes::sail(actor, memory, ship, &course.path, true) else {
        return false;
    };
    if !engage(actor, memory, &now, alert) {
        let action = if attack { "screen" } else { "guard" };
        actor.turn.trace(
            "coastal_watch",
            &format!(
                "ship={} action={action} home={},{}",
                ship.id, alert.home.0, alert.home.1
            ),
        );
    }
    true
}

/// Ships recover only in port. E19 already handles the badly injured.
/// Bring a lightly damaged reserve home before assigning it another mission.
fn repair(actor: &mut Actor<'_, '_>, memory: &mut Memory, ship: &OwnUnit, cities: &[OwnCity]) {
    let from = (ship.x, ship.y);
    let home = |at| cities.iter().any(|c| (c.x, c.y) == at);
    if home(from) {
        return;
    }
    let view = actor.view();
    let waters = Waters::new(&view);
    let adjacent = |at| waters.grid.ring(at, 1).into_iter().find(|&p| home(p));
    let path = if adjacent(from).is_some() {
        vec![]
    } else {
        let (route, _) = waters.course(from, ship.kind, true, |_, steps, ring| {
            ring.iter().any(|&p| home(p)).then_some(-steps)
        });
        let Some(route) = route else {
            return;
        };
        route.path
    };
    let last = path.last().copied().unwrap_or(from);
    let Some(port) = adjacent(last) else {
        return;
    };
    let now = if path.is_empty() {
        if !routes::wake(actor, memory, ship) {
            return;
        }
        ship.clone()
    } else {
        let Some(now) = routes::sail(actor, memory, ship, &path, true) else {
            return;
        };
        now
    };
    if (now.x, now.y) == last && now.moves_left > 0 {
        sail_along(actor, ship.id, &[port], 1);
    }
    actor.turn.trace(
        "coastal_watch",
        &format!(
            "ship={} action=withdraw port={},{}",
            ship.id, port.0, port.1
        ),
    );
}

/// Compare local reserves against actual sightings after our reaction.
/// A transport warrants cover even when its own attack is small. No port
/// keeps building into an unfavorable exchange after three local defenders.
fn shortage(view: &SeatView<'_>, memory: &Memory, area: Alert, enemies: &BTreeSet<usize>) -> i32 {
    let grid = Grid::new(view);
    let close = |at| grid.distance(area.home, at) <= REACH;
    let pressure: i32 = view
        .seen_units()
        .iter()
        .filter(|s| s.kind.is_naval() && enemies.contains(&s.owner) && close((s.x, s.y)))
        .map(|s| strength(s.kind) + 6 * i32::from(is_transport(s.kind)))
        .sum();
    if pressure == 0 {
        return 0;
    }
    let mut friendly = 0;
    let mut count = 0;
    for s in free_ships(view, memory) {
        if close((s.x, s.y)) && warship(s.kind) && view.cargo(s.id).is_empty() {
            count += 1;
            friendly += strength(s.kind);
        }
    }
    if count >= REGIONS {
        0
    } else {
        (pressure - friendly).max(0)
    }
}

fn order(
    view: &SeatView<'_>,
    cities: &[OwnCity],
    alert: Alert,
    deficit: i32,
) -> Option<(CityId, u16)> {
    let waters = Waters::new(view);
    let mut ports: Vec<_> = cities
        .iter()
        .filter_map(|c| {
            let kind = c
                .build_choices
                .iter()
                .filter_map(|p| match *p {
                    Production::Unit(k)
                        if warship(k) && (k.stats().attack > 1 || k.can_bombard()) =>
                    {
                        Some(k)
                    }
                    _ => None,
                })
                .max_by_key(|k| {
                    (
                        strength(*k).min(deficit),
                        -k.stats().cost,
                        strength(*k),
                        std::cmp::Reverse(k.index()),
                    )
                })?;
            Some((waters.grid.distance((c.x, c.y), alert.home), c, kind))
        })
        .collect();
    ports.sort_by_key(|(d, c, _)| (*d, -c.size, c.id));
    ports
        .into_iter()
        .take(PORT_TRIES)
        .find_map(|(_, city, kind)| {
            let route = waters
                .course((city.x, city.y), kind, true, |p, d, _| {
                    (waters.grid.distance(p, alert.at) <= 2).then_some(-d)
                })
                .0?;
            let workshop = view.city_details(city.id)?;
            let shields = workshop.shield_surplus;
            let timely =
                shields > 0 && (kind.stats().cost - workshop.shields_stored).max(1) <= 20 * shields;
            (timely && route.path.len() <= 12).then_some((city.id, kind.index() as u16))
        })
}

pub(crate) fn act(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let enemies: BTreeSet<_> = view
        .relations()
        .iter()
        .filter(|r| r.pact == Pact::War)
        .map(|r| r.rival)
        .collect();
    let units = view.units();
    let damaged = units
        .iter()
        .any(|s| s.kind.is_naval() && s.hp < s.kind.stats().hp);
    if enemies.is_empty() && !damaged {
        memory.maritime.patrol = Patrol::default();
        return;
    }
    let cities = view.cities();
    let mut state = Patrol {
        fleet: fleet_size(&units),
        ..Patrol::default()
    };
    if !enemies.is_empty() {
        state.areas = observe(&view, memory, &cities, &units, &enemies);
    }
    let mut available: Vec<_> = free_ships(&view, memory)
        .into_iter()
        .filter(routes::ready)
        .collect();
    for ship in available
        .iter()
        .filter(|s| s.hp < s.kind.stats().hp)
        .take(PORT_TRIES)
    {
        repair(actor, memory, ship, &cities);
    }
    available.retain(|s| {
        warship(s.kind)
            && s.hp >= s.kind.stats().hp
            && (!is_transport(s.kind) || memory.naval.transports == 0)
    });
    let grid = Grid::new(&actor.view());
    for (i, area) in state.areas.iter().flatten().enumerate() {
        available.sort_by_key(|s| {
            let distance = grid.distance((s.x, s.y), area.at);
            // Prefer an effective nearby warship over a weak scout holding
            // station or a stronger ship several turns away.
            (
                distance.saturating_sub(s.kind.stats().moves).max(0),
                -strength(s.kind),
                distance,
                s.id,
            )
        });
        if let Some(index) = available.iter().take(PORT_TRIES).position(|s| {
            grid.distance((s.x, s.y), area.home) <= REACH * 2 && respond(actor, memory, s, *area)
        }) {
            state.duty[i] = Some(available.remove(index).id);
        }
        if area.naval
            && area.watch == WATCH
            && state.request.is_none()
            && !memory.director.crisis
            && (area.urgency >= 45
                || memory.director.fronts.coastal_pressure()
                || memory.director.fronts.lost_at_sea())
        {
            let view = actor.view();
            let deficit = shortage(&view, memory, *area, &enemies);
            if deficit > 0 {
                state.request = order(&view, &cities, *area, deficit);
            }
        }
    }
    if state.request != memory.maritime.patrol.request
        && let Some((port, kind)) = state.request
    {
        actor.turn.trace(
            "coastal_watch",
            &format!("request=escort port={port} hull={kind}"),
        );
    }
    memory.maritime.patrol = state;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sighting(home: Tile, transport: bool) -> Alert {
        Alert {
            home,
            at: (home.0, home.1 + 1),
            rival: 1,
            urgency: region_priority(true, transport, 1),
            watch: WATCH,
            naval: true,
        }
    }

    #[test]
    fn separate_seas_get_guards_and_a_possible_landing_comes_first() {
        let grid = Grid::wrapping(40, 20);
        let transport = sighting((39, 4), true);
        let same_sea = sighting((1, 4), false);
        let other = sighting((19, 4), false);
        let posts = regions(
            grid,
            vec![same_sea, other, transport],
            Patrol::default(),
            &BTreeSet::from([1]),
            &[],
        );
        assert_eq!(posts, [Some(transport), Some(other), None]);
    }

    #[test]
    fn watch_decays_and_ends_on_peace_or_loss_of_home() {
        let grid = Grid::wrapping(40, 20);
        let alert = sighting((6, 6), true);
        let mut old = Patrol {
            areas: [Some(alert), None, None],
            ..Patrol::default()
        };
        let war = BTreeSet::from([1]);
        let homes = [alert.home];
        assert_eq!(
            regions(grid, vec![], old, &BTreeSet::new(), &homes),
            [None; REGIONS]
        );
        assert_eq!(regions(grid, vec![], old, &war, &[]), [None; REGIONS]);
        for count in (1..WATCH).rev() {
            old.areas = regions(grid, vec![], old, &war, &homes);
            assert_eq!(old.areas[0].unwrap().watch, count);
        }
        assert_eq!(regions(grid, vec![], old, &war, &homes), [None; REGIONS]);
    }

    #[test]
    fn only_capable_carriers_fight_and_broadside_strength_counts() {
        assert!(warship(UnitKind::Dromon));
        assert!(warship(UnitKind::Carrack));
        assert!(!warship(UnitKind::Galley));
        assert!(!warship(UnitKind::Transport));
        assert!(strength(UnitKind::ManOWar) > strength(UnitKind::Frigate));
    }

    #[test]
    fn bounded_orders_reject_invalid_sightings() {
        let mut state = Patrol {
            areas: [Some(sighting((4, 4), true)); REGIONS],
            duty: [Some(UnitId::new(8)); REGIONS],
            request: Some((CityId::new(3), UnitKind::Dromon.index() as u16)),
            fleet: 3,
        };
        assert!(state.valid());
        assert!(bincode::serialized_size(&state).unwrap() <= 240);
        state.areas[0].as_mut().unwrap().watch = WATCH + 1;
        assert!(!state.valid());
    }
}
