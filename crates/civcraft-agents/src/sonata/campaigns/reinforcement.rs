//! Campaign reinforcement, production demand, and peacetime strike-force buildup.

use super::capability::{
    AssaultPolicy, Workshop, attacker_for, can_assault, field_power, siege_value, travel,
};
use super::forecast::{Attacker, Defender, Frozen, chance, defenders_of, kills, rival_strength};
use super::targeting::{Target, appraise, free_force, walking_etas};
use super::{Delivery, Land, Muster, can_take, is_force, is_siege, land_military, own_strength};
use crate::sonata::Actor;
use crate::sonata::constants::{
    DECLARE_AT, DEMAND_STAGES, ETA_SCALE, LOSING_WEIGHT, MAX_SIEGE_BUILD, MUSTER_MAX_BUILD,
    OPP_WEIGHT, SIEGE_MIN_ODDS, STRIKE_DESIRE_MARGIN, STRIKE_GOLD_SHARE, STRIKE_MAX_BUILD,
    STRIKE_MIN_SHIELDS, STRIKE_SPARE_KILLS, TRUST_EMPTY_ETA, WAR_MIN_SCORE, WAR_RATIO,
};
use crate::sonata::economy::{spare_gold, support};
use crate::sonata::geometry::Grid;
use crate::sonata::memory::{CampaignNote, Goal, Memory, Role, Status, StrikeNote};
use crate::sonata::naval;
use crate::sonata::naval::operations::{self, Preparation};
use crate::sonata::rivals;
use crate::sonata::war;
use civcraft_sim::agent_api::{
    CityId, OwnCity, OwnUnit, Pact, Production, SeatView, SeenCity, UnitKind,
};
use std::collections::BTreeSet;

/// Whether a running campaign whose target is in sight falls short of the
/// defenders it sees (wave 7A): `K` of its members not healing below
/// `margin` times their number. `None` while the target is out of sight.
pub(super) fn shortfall(view: &SeatView<'_>, memory: &Memory, note: &CampaignNote) -> Option<f64> {
    let plan = memory.plan(note.plan)?;
    let Goal::City(target) = plan.goal else {
        return None;
    };
    let city = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target && city.in_sight)?;
    let units = view.units();
    let present: Vec<Attacker<'_>> = units
        .iter()
        .filter(|unit| plan.units.contains(&unit.id))
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|job| job.status != Status::Healing)
        })
        .map(Attacker::Own)
        .collect();
    let defenders = defenders_of(
        view,
        memory,
        &city,
        usize::from(note.rival),
        Some(Frozen::of(note)),
        true,
    );
    let k = kills(
        view,
        &present,
        &defenders,
        &city,
        AssaultPolicy::committed(memory),
    );
    Some(k - defenders.len() as f64)
}

/// Wave 7A: a running campaign that sees more defenders than its force can
/// take is sent the reserve's free attackers and siege units, the nearest
/// first, until its `K` reaches `UNSEEN_MARGIN` times the defenders it
/// sees; meanwhile it holds (see [`execute`]) rather than abort.
pub(super) fn reinforce(actor: &mut Actor<'_, '_>, memory: &mut Memory) -> bool {
    // Keep the original fleet available to extract the landing party.
    if memory.director.enabled {
        for note in memory.campaigns.notes.clone() {
            if memory
                .naval
                .voyage(note.plan)
                .is_some_and(|v| v.stage == naval::LANDED)
                && shortfall(&actor.view(), memory, &note).is_some_and(|short| short < 0.)
            {
                operations::supply(actor, memory, &note, false);
            }
        }
    }
    let mut request = None;
    let view = actor.view();
    let units = view.units();
    let grid = Grid::new(&view);
    let mut traces = Vec::new();
    for note in memory.campaigns.notes.clone() {
        // No reinforcement walks to a force across the sea.
        if naval::is_amphibious(memory, note.plan) {
            continue;
        }
        let Some(short) = shortfall(&view, memory, &note) else {
            continue;
        };
        if short >= 0.0 {
            continue;
        }
        let Some(plan) = memory.plan(note.plan) else {
            continue;
        };
        let Goal::City(target) = plan.goal else {
            continue;
        };
        let Some(city) = view
            .known_cities()
            .into_iter()
            .find(|city| city.id == target)
        else {
            continue;
        };
        let defenders = defenders_of(
            &view,
            memory,
            &city,
            usize::from(note.rival),
            Some(Frozen::of(&note)),
            true,
        );
        let wanted = memory.profile.campaign.launch_margin * defenders.len() as f64;
        let mut members: Vec<&OwnUnit> = units
            .iter()
            .filter(|unit| plan.units.contains(&unit.id))
            .collect();
        let mut free: Vec<&OwnUnit> = free_force(grid, memory, &units, false)
            .into_iter()
            .filter(|unit| can_assault(unit.kind, memory.director.enabled) || is_siege(unit.kind))
            .collect();
        free.sort_by_key(|unit| {
            (
                travel(grid.distance((unit.x, unit.y), note.target), unit.kind),
                std::cmp::Reverse(field_power(unit.kind, memory.director.enabled)),
                unit.id,
            )
        });
        let ttl = plan.expiry.get().saturating_sub(view.turn());
        // Only price the nearest plausible reinforcements in a single turn.
        // A distant reserve arriving after expiry cannot help this siege.
        let ground = memory.director.enabled.then(|| Land::new(&view));
        if let Some(land) = &ground {
            free = land.staged(&free, note.assault);
            free.truncate(12);
        }
        let mut sent = Vec::new();
        for unit in free {
            let attackers: Vec<Attacker<'_>> =
                members.iter().map(|&unit| Attacker::Own(unit)).collect();
            if kills(
                &view,
                &attackers,
                &defenders,
                &city,
                AssaultPolicy::committed(memory),
            ) >= wanted
            {
                break;
            }
            if memory.director.enabled
                && (unit.x, unit.y) != note.assault
                && view
                    .travel_turns(unit.id, note.assault.0, note.assault.1)
                    .is_none_or(|turns| turns as u32 > ttl)
            {
                continue;
            }
            members.push(unit);
            sent.push(unit.id);
        }
        // The first visible front still short after dispatching the
        // reserve gets production before another objective is considered.
        if request.is_none() {
            let attackers: Vec<_> = members.iter().map(|&u| Attacker::Own(u)).collect();
            let k = kills(
                &view,
                &attackers,
                &defenders,
                &city,
                AssaultPolicy::committed(memory),
            );
            let reachable = !memory.director.enabled
                || (ttl > 0
                    && view.cities().iter().any(|c| (c.x, c.y) == note.staging)
                    && !memory
                        .campaigns
                        .barred
                        .iter()
                        .any(|&(id, until)| id == target && until > view.turn()));
            if k < wanted
                && reachable
                && let Some(need) = build_request(
                    &view,
                    memory,
                    &members,
                    &city,
                    &defenders,
                    ground.as_ref().map(|land| (land, note.staging)),
                )
            {
                let route = Muster::new(
                    target,
                    note.rival,
                    note.staging,
                    false,
                    false,
                    Some(plan.expiry.get()),
                );
                let Request { fresh, guns, .. } = need;
                request = Some((
                    route,
                    need,
                    format!(
                        "target {} of {}: K {k:.2} of {} attackers against {} defenders, {fresh} more attackers, {guns} siege, reinforcement plan {}, turn {}",
                        target.get(),
                        note.rival,
                        members.len(),
                        defenders.len(),
                        note.plan.get(),
                        view.turn()
                    ),
                ));
            }
        }
        if sent.is_empty() {
            continue;
        }
        for &id in &sent {
            memory.assign(id, Role::Campaign, Some(note.plan));
        }
        traces.push(format!(
            "plan {} {} units against {} seen defenders, turn {}",
            note.plan,
            sent.len(),
            defenders.len(),
            view.turn()
        ));
    }
    for detail in traces {
        actor.turn.trace("campaign_reinforced", &detail);
    }
    if let Some((route, need, detail)) = request {
        if !route.register(&actor.view(), memory, need.gap) {
            actor.turn.trace(
                "muster_stalled",
                &format!("target={} reinforcement", route.target.get()),
            );
            return false;
        }
        memory.campaigns.demand = Some((route.target, need.fresh));
        memory.siege.demand = need.guns;
        naval::demand(memory, None);
        actor.turn.trace("campaign_demand", &detail);
        return true;
    }
    false
}

/// A defender from the reserve to guard a campaign's siege units (E18):
/// the best defence among free land soldiers not yet chosen, when it
/// defends better than every attacker chosen.
pub(super) fn escort_from_reserve<'u>(
    units: &[&'u OwnUnit],
    chosen: &[&OwnUnit],
) -> Option<&'u OwnUnit> {
    let best_chosen = chosen
        .iter()
        .filter(|unit| !is_siege(unit.kind))
        .map(|unit| unit.kind.stats().defense)
        .max()
        .unwrap_or(0);
    units
        .iter()
        .copied()
        .filter(|unit| land_military(unit.kind) && unit.kind.can_fortify())
        .filter(|unit| !chosen.iter().any(|other| other.id == unit.id))
        .filter(|unit| unit.kind.stats().defense > best_chosen)
        .max_by_key(|unit| {
            let stats = unit.kind.stats();
            (
                stats.defense,
                std::cmp::Reverse(stats.moves),
                std::cmp::Reverse(unit.id),
            )
        })
}

/// The cheapest units to build, attackers of `attacker` and siege units of
/// `siege` (at most `MAX_SIEGE_BUILD`), for `force` with them to reach
/// `needed` expected kills against `defenders` and hold a unit that can
/// take the city, at most `most` attackers. Cheapest by shield cost (wave 6A,
/// owner decision 2026-12-13), a siege unit charged `SIEGE_COST_SHARE` of
/// its shields since it survives to serve again; the more kills on a tie,
/// then the fewer units. `(0, 0)` when the force already does; `None` when
/// `most` attackers are not enough.
#[allow(clippy::too_many_arguments)]
fn to_build(
    memory: &Memory,
    view: &SeatView<'_>,
    force: &[&OwnUnit],
    attacker: Option<UnitKind>,
    siege: Option<UnitKind>,
    defenders: &[Defender],
    city: &SeenCity,
    needed: f64,
    most: usize,
) -> Option<(usize, usize)> {
    let mut base: Vec<Attacker<'_>> = force.iter().map(|&unit| Attacker::Own(unit)).collect();
    base.retain(|unit| is_force(unit.kind()));
    let cost = |kind: Option<UnitKind>| kind.map_or(0.0, |kind| f64::from(kind.stats().cost));
    let guns_most = if siege.is_some() { MAX_SIEGE_BUILD } else { 0 };
    let fresh_most = if attacker.is_some() { most } else { 0 };
    // (shields, -kills, units, fresh, guns), the least first.
    let mut best: Option<(f64, f64, usize, usize, usize)> = None;
    for guns in 0..=guns_most {
        for fresh in 0..=fresh_most {
            let shields = fresh as f64 * cost(attacker)
                + guns as f64 * cost(siege) * memory.profile.campaign.siege_cost_share;
            if best.is_some_and(|best| shields > best.0 + 1e-9) {
                continue;
            }
            let mut attackers = base.clone();
            attackers.extend(
                attacker
                    .into_iter()
                    .flat_map(|kind| std::iter::repeat_n(Attacker::Fresh(kind), fresh)),
            );
            attackers.extend(
                siege
                    .into_iter()
                    .flat_map(|kind| std::iter::repeat_n(Attacker::Fresh(kind), guns)),
            );
            if !attackers.iter().any(|unit| can_take(unit.kind())) {
                continue;
            }
            let k = if defenders.is_empty() {
                needed
            } else {
                kills(
                    view,
                    &attackers,
                    defenders,
                    city,
                    AssaultPolicy::launch(memory),
                )
            };
            if k + 1e-9 < needed {
                continue;
            }
            let entry = (shields, -k, fresh + guns, fresh, guns);
            let better = best.is_none_or(|old| {
                entry
                    .0
                    .total_cmp(&old.0)
                    .then(entry.1.total_cmp(&old.1))
                    .then(entry.2.cmp(&old.2))
                    .is_lt()
            });
            if better {
                best = Some(entry);
            }
            // More attackers of this split only cost more.
            break;
        }
    }
    best.map(|(_, _, _, fresh, guns)| (fresh, guns))
}

/// Mobilize up to half the capable cities in parallel. Small empires
/// still search several units ahead, even with one available workshop.
fn production_batch(capable: usize) -> usize {
    capable.div_ceil(2).clamp(1, MUSTER_MAX_BUILD)
}

/// Local queues get one batch at a time. A relief ship can fill more
/// than one berth even when an island has only one workshop. Use the
/// full forecast gap to distinguish real progress from a stalled order.
#[derive(Clone, Copy, Default)]
pub(super) struct Request {
    pub(super) fresh: u8,
    pub(super) guns: u8,
    pub(super) gap: u16,
}

/// Find the force still needed to reach the launch margin, then request
/// only the portion that can be built in the next batch.
pub(super) fn demand(
    view: &SeatView<'_>,
    memory: &Memory,
    force: &[&OwnUnit],
    rival: usize,
    target: &Target,
    land: &Land,
) -> Option<Request> {
    let trust_empty = target.eta <= TRUST_EMPTY_ETA;
    let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
    build_request(
        view,
        memory,
        force,
        &target.city,
        &defenders,
        memory.director.enabled.then_some((land, target.staging)),
    )
}

fn build_request(
    view: &SeatView<'_>,
    memory: &Memory,
    force: &[&OwnUnit],
    city: &SeenCity,
    defenders: &[Defender],
    route: Option<(&Land, (i32, i32))>,
) -> Option<Request> {
    let cities = view.cities();
    let (attacker, siege, capable) = workshops(&cities, route);
    let needed = memory.profile.campaign.launch_margin * defenders.len() as f64;
    // Wave 7A: a target that needs more than the cap still gets the cap
    // built towards it, while `DEMAND_STAGES` caps reach it; the units
    // wait in the reserve until the force is enough.
    let batch = production_batch(capable);
    let (fresh, guns) = (1..=DEMAND_STAGES).find_map(|stage| {
        to_build(
            memory,
            view,
            force,
            attacker,
            siege,
            defenders,
            city,
            needed,
            batch.max(4) * stage,
        )
    })?;
    (fresh + guns > 0).then_some(Request {
        fresh: fresh.min(batch) as u8,
        guns: guns as u8,
        gap: (fresh + guns) as u16,
    })
}

/// The best siege unit the city can build: the most bombard per run, the
/// cheaper on a tie.
pub(crate) fn best_siege(city: &OwnCity) -> Option<UnitKind> {
    siege_for(city, false)
}

fn siege_for(city: &OwnCity, directed: bool) -> Option<UnitKind> {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(kind) if is_siege(kind) => Some(kind),
            _ => None,
        })
        .max_by_key(|kind| {
            let stats = kind.stats();
            (
                if directed {
                    siege_value(*kind)
                } else {
                    stats.bombard * stats.rate_of_fire
                },
                -stats.cost,
                std::cmp::Reverse(kind.index()),
            )
        })
}

/// Price the forecast with the same workshops that can actually serve
/// the staging point. In particular a local outpost does not inherit all
/// mainland resources or the mainland's parallel production capacity.
fn workshops(
    cities: &[OwnCity],
    route: Option<(&Land, (i32, i32))>,
) -> (Option<UnitKind>, Option<UnitKind>, usize) {
    let directed = route.is_some();
    let local = || {
        cities.iter().filter(|c| {
            route.is_none_or(|(land, staging)| {
                let home = land.component(staging);
                home != 0 && land.component((c.x, c.y)) == home
            })
        })
    };
    let mut capable = 0;
    let attacker = local()
        .filter_map(|c| attacker_for(c, directed))
        .inspect(|_| capable += 1)
        .max_by_key(|kind| (field_power(*kind, directed), -kind.stats().cost));
    let siege = local()
        .filter_map(|c| siege_for(c, directed))
        .max_by_key(|kind| {
            let stats = kind.stats();
            (
                if directed {
                    siege_value(*kind)
                } else {
                    stats.bombard * stats.rate_of_fire
                },
                -stats.cost,
            )
        });
    (attacker, siege, capable)
}

/// Units of each kind under way in cities other than `city`: attackers
/// and siege units.
fn under_way(cities: &[OwnCity], city: &OwnCity, directed: bool) -> (usize, usize) {
    let others = || cities.iter().filter(|other| other.id != city.id);
    let attackers = others()
        .filter(|other| matches!(other.production, Production::Unit(kind) if can_assault(kind, directed)))
        .count();
    let guns = others()
        .filter(|other| matches!(other.production, Production::Unit(kind) if is_siege(kind)))
        .count();
    (attackers, guns)
}

/// What a city builds for `attackers` attackers and `guns` siege units
/// wanted, given what is under way elsewhere: the kind that is further
/// short, and a siege unit when they are level (it bombards before every
/// assault). So one city building the whole force alternates between the
/// two, and the attackers do not wait for the last siege unit.
pub(crate) fn wanted_kind(
    cities: &[OwnCity],
    city: &OwnCity,
    attackers: usize,
    guns: usize,
    workshop: Workshop,
    max_build: i32,
    directed: bool,
) -> Option<UnitKind> {
    fill_shortfall(
        under_way(cities, city, directed),
        city,
        (attackers, guns),
        workshop,
        max_build,
        directed,
    )
}

fn fill_shortfall(
    (building, building_guns): (usize, usize),
    city: &OwnCity,
    (attackers, guns): (usize, usize),
    workshop: Workshop,
    max_build: i32,
    directed: bool,
) -> Option<UnitKind> {
    let short = attackers.saturating_sub(building);
    let short_guns = guns.saturating_sub(building_guns);
    let battery =
        || siege_for(city, directed).filter(|&k| !directed || workshop.build(k) <= max_build);
    if short_guns > 0
        && short_guns >= short
        && let Some(kind) = battery()
    {
        return Some(kind);
    }
    if short > 0
        && let Some(kind) = workshop.best_for(city, max_build, directed)
    {
        return Some(kind);
    }
    // No attacker here: a siege unit still wanted is better than nothing.
    if short_guns > 0 {
        return battery();
    }
    None
}

/// Every Director order, including Coinage substitutions, requires a
/// current destination. A ship somewhere in the empire grants no route.
fn committed(
    memory: &Memory,
    cities: &[OwnCity],
    city: &OwnCity,
    delivery: Option<&Delivery>,
) -> Result<(usize, usize), &'static str> {
    if !memory.director.enabled {
        return Ok(under_way(cities, city, false));
    }
    let route = delivery.ok_or("route_lost")?;
    if !route.serves(city.id) {
        return Err("unreachable");
    }
    Ok(route.committed(cities, city.id))
}

/// Pick the missing role before asking the government what it costs.
pub(crate) fn attacker_order(
    memory: &Memory,
    cities: &[OwnCity],
    city: &OwnCity,
    workshop: Workshop,
    delivery: Option<&Delivery>,
) -> Result<UnitKind, &'static str> {
    let (_, wanted) = memory.campaigns.demand.ok_or("no_demand")?;
    let (building, building_guns) = committed(memory, cities, city, delivery)?;
    let attackers = usize::from(wanted);
    let guns = usize::from(memory.siege.demand);
    if building >= attackers && building_guns >= guns {
        return Err("queued");
    }
    let limit = if memory.director.enabled {
        memory.profile.campaign.strike_max_build_turns
    } else {
        i32::MAX
    };
    let kind = fill_shortfall(
        (building, building_guns),
        city,
        (attackers, guns),
        workshop,
        limit,
        memory.director.enabled,
    )
    .map(|kind| workshop.prefer_signature(city, memory, kind, limit))
    .ok_or("unavailable")?;
    if delivery
        .and_then(|d| d.remaining)
        .is_some_and(|ttl| workshop.eta(kind) as u32 >= ttl)
    {
        return Err("too_late");
    }
    Ok(kind)
}

// --- The peacetime strike force (wave 4A) ---

/// How many more units the treasury carries: the most (up to
/// `STRIKE_MAX_BUILD`) whose added unit upkeep stays within
/// `STRIKE_GOLD_SHARE` of E9's spare gold.
fn affordable_units(view: &SeatView<'_>, memory: &Memory) -> usize {
    let d = &memory.director;
    let funding = if d.enabled {
        spare_gold(view, memory).min(d.support_room)
    } else {
        spare_gold(view, memory)
    };
    let spare = (f64::from(funding) * STRIKE_GOLD_SHARE).floor() as i32;
    let slots = support(view);
    let now = slots.gold_with(0);
    (0..=STRIKE_MAX_BUILD)
        .take_while(|&extra| slots.gold_with(extra as i32) - now <= spare)
        .last()
        .unwrap_or(0)
}

/// A target appraised for a strike force.
struct Strike {
    note: StrikeNote,
    voyage: Option<Preparation>,
    /// Siege units to build beside the note's attackers.
    guns: usize,
    /// Units to build beyond the reserve's for the launch test.
    needed: usize,
    desire: f64,
}

/// Plans the strike force while we are at peace with everyone (wave 4A):
/// the rival city that a force we can afford would make worth a war, by
/// E13's own desire with that force counted, and the attackers still to
/// build for it. The reserve's attackers wait in the staging city, and once
/// they stand ready `opportunity` lets E13 declare. With no such target the
/// note is cleared, or records that our best attacker is outmatched so that
/// research leans towards the next one.
pub(super) fn prepare(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let mut planned = strike_plan(&actor.view(), memory);
    if let Some(order) = &planned {
        let note = order.note;
        let route = Muster::new(
            note.target,
            note.rival,
            note.staging,
            order.voyage.is_some(),
            true,
            None,
        );
        if !route.register(
            &actor.view(),
            memory,
            u16::from(note.wanted) + order.guns as u16,
        ) {
            actor.turn.trace(
                "muster_stalled",
                &format!("target={} peace", note.target.get()),
            );
            planned = None;
        }
    } else {
        memory.muster = None;
    }
    operations::prepare(actor, memory, planned.as_ref().and_then(|s| s.voyage));
    let plan = planned.as_ref().map(|s| s.note);
    let guns = planned.map_or(0, |s| s.guns.min(usize::from(u8::MAX)) as u8);
    let before = (memory.strike, memory.siege.strike);
    memory.strike = plan;
    memory.siege.strike = guns;
    if (plan, guns) == before {
        return;
    }
    // A force that has just become ready calls a review, so E13 decides on
    // it without waiting for the next one.
    let ready = |(note, guns): (Option<StrikeNote>, u8)| {
        note.filter(|note| note.wanted == 0 && guns == 0 && !note.outmatched)
            .map(|note| (note.rival, note.target))
    };
    if ready((plan, guns)).is_some() && ready((plan, guns)) != ready(before) {
        memory.review_due = true;
    }
    let detail = plan.map_or_else(
        || "none".to_string(),
        |note| {
            format!(
                "target {} of {} staging ({}, {}) wanted {} siege {guns}{} afford {} turn {}",
                note.target.get(),
                note.rival,
                note.staging.0,
                note.staging.1,
                note.wanted,
                if note.outmatched { " outmatched" } else { "" },
                note.afford,
                actor.view().turn()
            )
        },
    );
    actor.turn.trace("strike_plan", &detail);
}

/// The strike note and the extra troops and ships needed to deliver it.
fn strike_plan(view: &SeatView<'_>, memory: &Memory) -> Option<Strike> {
    let d = &memory.director;
    if d.enabled && (d.crisis || d.recovering || !memory.victory.allows_offensive()) {
        return None;
    }
    let cities = view.cities();
    if cities.len() < memory.profile.campaign.strike_min_cities {
        return None;
    }
    let seat = view.seat();
    let units = view.units();
    let force = free_force(Grid::new(view), memory, &units, false);
    let affordable = affordable_units(view, memory);
    let turn = view.turn();
    let barred: BTreeSet<CityId> = memory
        .campaigns
        .barred
        .iter()
        .filter(|&&(_, until)| until > turn)
        .map(|&(city, _)| city)
        .collect();
    let ours: f64 = units
        .iter()
        .filter(|unit| unit.kind.is_military())
        .map(own_strength)
        .sum();
    let land = Land::new(view);
    let mut best: Option<Strike> = None;
    let mut outmatched: Option<Strike> = None;
    for relation in view.relations() {
        if relation.pact != Pact::Peace || relation.master == Some(seat) {
            continue;
        }
        let rival = relation.rival;
        let Ok(rival_seat) = u8::try_from(rival) else {
            continue;
        };
        let parts = war::desire(view, memory, rival);
        // E13's desire without the opportunity the force would bring.
        let base = parts.total() - OPP_WEIGHT * parts.opportunity;
        let theirs = rival_strength(view, memory, rival).max(1e-6);
        let ratio_now = rivals::ratio(view, memory, rival);
        let mut targets = appraise(view, memory, &land, rival, &force, &barred);
        if d.enabled && !memory.relief_due && !war::breaks_pact(view, memory, rival) {
            let etas = walking_etas(memory, &land, &force, targets.iter());
            let overseas = naval::appraise(view, memory, &land, rival, &force, &barred, &etas);
            // A weak foothold can receive a ferry or be bypassed by an
            // actual overseas army. A local shortcut is not a reason to
            // commission a fleet while at peace.
            targets.extend(overseas.into_iter().filter(|target| {
                let far = land.component((target.city.x, target.city.y));
                !cities.iter().any(|c| land.component((c.x, c.y)) == far)
                    || (!etas.contains_key(&target.city.id)
                        && land.component(target.staging) != far
                        && target.sea.as_ref().is_some_and(|s| s.force > 0))
            }));
        }
        for target in targets {
            let (kind, siege, _) = workshops(&cities, d.enabled.then_some((&land, target.staging)));
            let staged = d.enabled.then(|| land.staged(&force, target.staging));
            let force = staged.as_deref().unwrap_or(&force);
            let trust_empty = target.eta <= TRUST_EMPTY_ETA;
            let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
            let needed =
                memory.profile.campaign.launch_margin * defenders.len() as f64 + STRIKE_SPARE_KILLS;
            let fresh = to_build(
                memory,
                view,
                force,
                kind,
                siege,
                &defenders,
                &target.city,
                needed,
                STRIKE_MAX_BUILD,
            );
            // The force will set out from the staging city: E5's score
            // with the travel from there, whatever the reserve's place now.
            let moves = kind.map_or(1, |kind| kind.stats().moves).max(1);
            let steps = land.grid().distance(target.staging, target.assault);
            let eta = target
                .sea
                .as_ref()
                .map_or((steps + moves - 1) / moves, |sea| sea.voyage + 1);
            let hold = if target.value > 0.0 {
                target.score * (1.0 + f64::from(target.eta) / ETA_SCALE) / target.value
            } else {
                0.0
            };
            let score = target.value / (1.0 + f64::from(eta) / ETA_SCALE) * hold;
            let added = |extra: usize| {
                kind.map_or(0.0, |kind| extra as f64 * f64::from(kind.stats().attack))
            };
            // E13's desire with `extra` more attackers: the opportunity at
            // the stronger ratio, and less of the losing term.
            let projected = |extra: usize| {
                let m = (ours + added(extra)) / theirs;
                let opportunity = score / WAR_MIN_SCORE * (m / WAR_RATIO).min(2.0);
                let ratio = ratio_now * (ours + added(extra)) / ours.max(1e-6);
                let relief = (1.0 - ratio_now).max(0.0) - (1.0 - ratio).max(0.0);
                base + LOSING_WEIGHT * relief + OPP_WEIGHT * opportunity
            };
            let note = |wanted: usize, outmatched: bool| StrikeNote {
                rival: rival_seat,
                target: target.city.id,
                staging: target.staging,
                wanted: wanted.min(usize::from(u8::MAX)) as u8,
                afford: affordable.min(usize::from(u8::MAX)) as u8,
                outmatched,
            };
            match fresh {
                Some((extra, guns)) => {
                    let desire = projected(extra);
                    if desire <= DECLARE_AT + STRIKE_DESIRE_MARGIN {
                        continue;
                    }
                    let probe = target
                        .sea
                        .as_ref()
                        .is_some_and(|s| s.recon && !force.is_empty());
                    let voyage = if let Some(sea) = &target.sea {
                        let Some(port) = cities.iter().find(|c| (c.x, c.y) == sea.port) else {
                            continue;
                        };
                        let passengers = expedition_size(
                            view,
                            memory,
                            force,
                            &target.city,
                            &defenders,
                            &[(kind, extra), (siege, guns)],
                            needed,
                        );
                        // Verify a stale garrison with one empty transport
                        // before pricing the full lift and fresh troops.
                        let Some(order) = passengers.and_then(|n| {
                            Preparation::for_strike(
                                target.city.id,
                                sea,
                                if probe { 1 } else { n },
                                port,
                            )
                        }) else {
                            continue;
                        };
                        let troops = if probe { 0 } else { extra + guns };
                        if order.orders() + troops > affordable {
                            continue;
                        }
                        Some(order)
                    } else {
                        None
                    };
                    // The fewer to build, the sooner the war; then the
                    // stronger desire. The target already planned counts
                    // one attacker fewer, so that the plan does not swap
                    // between near-equal targets from turn to turn.
                    let held = memory
                        .strike
                        .is_some_and(|old| old.target == target.city.id && !old.outmatched);
                    let total = extra + guns + voyage.map_or(0, Preparation::orders);
                    let rank = if held { total.saturating_sub(1) } else { total };
                    let better = best
                        .as_ref()
                        .is_none_or(|old| (rank, -desire) < (old.needed, -old.desire));
                    if better {
                        best = Some(Strike {
                            note: note(if probe { 0 } else { extra }, false),
                            voyage,
                            guns: if probe { 0 } else { guns },
                            needed: rank,
                            desire,
                        });
                    }
                }
                None => {
                    // Our best attacker below `SIEGE_MIN_ODDS` against the
                    // first defender, at a target worth a war otherwise.
                    let weak = defenders.first().is_some_and(|defender| {
                        let best_chance = kind
                            .map(Attacker::Fresh)
                            .into_iter()
                            .chain(force.iter().map(|&unit| Attacker::Own(unit)))
                            .map(|attacker| chance(view, attacker, defender, &target.city, 0.0))
                            .fold(0.0, f64::max);
                        best_chance < SIEGE_MIN_ODDS
                    });
                    let desire = projected(STRIKE_MAX_BUILD);
                    if weak
                        && desire > DECLARE_AT + STRIKE_DESIRE_MARGIN
                        && outmatched.as_ref().is_none_or(|old| desire > old.desire)
                    {
                        outmatched = Some(Strike {
                            note: note(0, true),
                            voyage: None,
                            guns: 0,
                            needed: 0,
                            desire,
                        });
                    }
                }
            }
        }
    }
    best.or(outmatched)
}

/// Price lift for the troops that satisfy the strike forecast. Counting
/// every reserve unit on the continent can turn one Galley into a navy.
fn expedition_size(
    view: &SeatView<'_>,
    memory: &Memory,
    force: &[&OwnUnit],
    city: &SeenCity,
    defenders: &[Defender],
    additions: &[(Option<UnitKind>, usize)],
    needed: f64,
) -> Option<usize> {
    let mut available = force.to_vec();
    available.sort_by_key(|u| {
        (
            !can_assault(u.kind, true),
            !is_siege(u.kind),
            std::cmp::Reverse(super::landing_value(u.kind)),
            u.id,
        )
    });
    let mut party: Vec<_> = additions
        .iter()
        .filter_map(|&(kind, n)| Some(std::iter::repeat_n(Attacker::Fresh(kind?), n)))
        .flatten()
        .collect();
    let mut available = available.into_iter();
    for count in party.len()..=crate::sonata::constants::MAX_FLEET_CARGO {
        if party.iter().any(|unit| can_take(unit.kind()))
            && (defenders.is_empty()
                || kills(view, &party, defenders, city, AssaultPolicy::launch(memory)) + 1e-9
                    >= needed)
        {
            return Some(count);
        }
        party.push(Attacker::Own(available.next()?));
    }
    None
}

/// What a city builds for the strike force, if it should: attackers still
/// wanted beyond those under way elsewhere, in at most
/// `STRIKE_CITY_SHARE` of our reachable cities at once (only the
/// original controller exempts idle cities), and only in a city that
/// makes `STRIKE_MIN_SHIELDS` and finishes the unit within
/// `STRIKE_MAX_BUILD_TURNS`.
pub(crate) fn strike_unit(
    memory: &Memory,
    cities: &[OwnCity],
    city: &OwnCity,
    workshop: Workshop,
    capped: bool,
    delivery: Option<&Delivery>,
) -> Option<UnitKind> {
    let note = memory.strike?;
    let Workshop {
        shields, stored, ..
    } = workshop;
    if note.outmatched
        || (note.wanted == 0 && memory.siege.strike == 0)
        || note.afford == 0
        || shields < STRIKE_MIN_SHIELDS
    {
        return None;
    }
    let (attackers, guns) = committed(memory, cities, city, delivery).ok()?;
    let count = delivery.map_or(cities.len(), |d| d.workshops.len());
    let cap = ((count as f64 * memory.profile.campaign.strike_city_share).floor() as usize).max(1);
    // The cities build what the treasury carries now; the rest waits for
    // the income to grow.
    let afford = usize::from(note.afford);
    let guns_wanted = usize::from(memory.siege.strike).min(afford);
    let wanted = usize::from(note.wanted).min(afford - guns_wanted);
    if attackers + guns >= wanted + guns_wanted
        || ((capped || memory.director.enabled) && attackers + guns >= cap)
    {
        return None;
    }
    let kind = fill_shortfall(
        (attackers, guns),
        city,
        (wanted, guns_wanted),
        workshop,
        memory.profile.campaign.strike_max_build_turns,
        memory.director.enabled,
    )?;
    let kind = workshop.prefer_signature(
        city,
        memory,
        kind,
        memory.profile.campaign.strike_max_build_turns,
    );
    let turns = ((kind.stats().cost - stored).max(0) + shields - 1) / shields;
    (turns <= memory.profile.campaign.strike_max_build_turns).then_some(kind)
}

/// Where the reserve's strike units wait: the strike note's staging tile,
/// while one of our cities stands there.
pub(crate) fn strike_staging(
    view: &SeatView<'_>,
    memory: &Memory,
    unit: &OwnUnit,
) -> Option<(i32, i32)> {
    let note = memory.strike?;
    let staging = note.staging;
    if memory.director.enabled
        && (note.outmatched
            || ((unit.x, unit.y) != staging
                && view.travel_turns(unit.id, staging.0, staging.1).is_none()))
    {
        return None;
    }
    view.cities()
        .iter()
        .any(|city| (city.x, city.y) == staging)
        .then_some(staging)
}

#[cfg(test)]
mod tests {
    use super::super::is_strike_kind;
    use super::*;

    #[test]
    fn an_order_counts_funded_hybrids_once_and_respects_battery_deadlines() {
        let depot = Workshop {
            shields: 4,
            stored: 0,
            distance: 3,
        };
        let town = OwnCity {
            id: CityId::new(7),
            x: 3,
            y: 4,
            size: 3,
            production: Production::Unit(UnitKind::Spearman),
            build_choices: vec![
                Production::Unit(UnitKind::Bowman),
                Production::Unit(UnitKind::Hwacha),
            ],
        };
        let other = OwnCity {
            id: CityId::new(8),
            production: Production::Unit(UnitKind::Bowman),
            ..town.clone()
        };
        assert_eq!(wanted_kind(&[], &town, 1, 0, depot, 6, false), None);
        assert_eq!(
            wanted_kind(&[], &town, 1, 0, depot, 6, true),
            Some(UnitKind::Bowman)
        );
        assert_eq!(wanted_kind(&[other], &town, 1, 0, depot, 6, true), None);
        assert_eq!(
            wanted_kind(&[], &town, 1, 1, depot, 6, true),
            Some(UnitKind::Bowman)
        );
        assert_eq!(
            wanted_kind(&[], &town, 1, 1, depot, 10, true),
            Some(UnitKind::Hwacha)
        );
        assert_eq!(wanted_kind(&[], &town, 0, 1, depot, 6, true), None);
    }

    #[test]
    fn campaign_batches_scale_with_workshops_but_bound_the_search() {
        assert_eq!(production_batch(1), 1);
        assert_eq!(production_batch(13), 7);
        assert_eq!(production_batch(100), MUSTER_MAX_BUILD);
    }

    #[test]
    fn a_strike_force_is_attackers() {
        for kind in [UnitKind::Archer, UnitKind::Swordsman, UnitKind::Knight] {
            assert!(is_strike_kind(kind), "{kind:?}");
        }
        for kind in [
            UnitKind::Spearman,
            UnitKind::Pikeman,
            UnitKind::Worker,
            UnitKind::Catapult,
        ] {
            assert!(!is_strike_kind(kind), "{kind:?}");
        }
    }
}
