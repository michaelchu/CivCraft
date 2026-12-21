//! Target appraisal, approach tiles, ETAs, and war opportunity scoring.

use super::forecast::{Attacker, city_value, defenders_of, forecast, military_ratio};
use super::{AssaultPolicy, Land, at_war_with, can_take, is_force};
use crate::sonata::constants::{
    ETA_SCALE, FAR_HOLD_FACTOR, HOLD_DISTANCE, TARGET_TRIES, TRUST_EMPTY_ETA, WAR_MIN_SCORE,
    WAR_RATIO,
};
use crate::sonata::defense;
use crate::sonata::geometry::Grid;
use crate::sonata::memory::{Memory, Role, Status};
use crate::sonata::naval;
use civcraft_sim::agent_api::{CityId, OwnCity, OwnUnit, SeatView, SeenCity};
use std::collections::{BTreeMap, BTreeSet};

// --- Targets (E4, E5) ---

/// A rival city appraised as a campaign target.
#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) city: SeenCity,
    pub(crate) value: f64,
    pub(crate) score: f64,
    pub(crate) eta: i32,
    pub(crate) staging: (i32, i32),
    pub(crate) assault: (i32, i32),
    pub(crate) defenders: usize,
    pub(crate) kills: f64,
    pub(crate) launchable: bool,
    /// Wave 10: how an amphibious target is reached (E20); `None` by land.
    pub(crate) sea: Option<naval::SeaPlan>,
}

/// A short walk from an outpost with no army does not rule out an
/// invasion from a stronger reserve overseas. Always keep the walk when
/// the local force is ready or no other landmass has assault troops.
pub(super) fn walking_etas<'a>(
    memory: &Memory,
    land: &Land,
    force: &[&OwnUnit],
    targets: impl Iterator<Item = &'a Target>,
) -> BTreeMap<CityId, i32> {
    targets
        .filter(|target| {
            !memory.director.enabled
                || target.launchable
                || !force.iter().any(|u| {
                    let from = land.component((u.x, u.y));
                    from != 0
                        && from != land.component(target.staging)
                        && super::can_assault(u.kind, true)
                })
        })
        .map(|t| (t.city.id, t.eta))
        .collect()
}

/// The tile beside `target` to attack from: known land, no city, no foreign
/// unit seen on it; the nearest to `staging`, the better defended on a tie.
pub(super) fn assault_tile(
    view: &SeatView<'_>,
    grid: Grid,
    target: (i32, i32),
    staging: (i32, i32),
) -> Option<(i32, i32)> {
    let seat = view.seat();
    let foreign: BTreeSet<(i32, i32)> = view
        .seen_units()
        .iter()
        .filter(|unit| unit.owner != seat)
        .map(|unit| (unit.x, unit.y))
        .collect();
    let cities: BTreeSet<(i32, i32)> = view
        .known_cities()
        .iter()
        .map(|city| (city.x, city.y))
        .collect();
    grid.ring(target, 1)
        .into_iter()
        .filter(|tile| !foreign.contains(tile) && !cities.contains(tile))
        .filter_map(|(x, y)| {
            let known = view.tile(x, y)?;
            (!known.terrain.is_water()).then_some(((x, y), known.terrain.defense_bonus()))
        })
        .min_by_key(|&(tile, defence)| (grid.distance(tile, staging), -defence, tile))
        .map(|(tile, _)| tile)
}

/// Turns the force needs to reach `assault`: the slowest unit's and the
/// farthest unit's travel, the longer. At war the route is planned over the
/// map as the seat knows it (`None`: no route); at peace its city would bar
/// it, so straight distance stands in.
pub(crate) fn eta(
    view: &SeatView<'_>,
    grid: Grid,
    force: &[&OwnUnit],
    staging: (i32, i32),
    assault: (i32, i32),
    at_war: bool,
) -> Option<i32> {
    let straight = |from: (i32, i32), moves: i32| {
        let steps = grid.distance(from, assault);
        (steps + moves.max(1) - 1) / moves.max(1)
    };
    if force.is_empty() {
        return Some(straight(staging, 1));
    }
    let slowest = force
        .iter()
        .min_by_key(|unit| {
            (
                unit.kind.stats().moves,
                -grid.distance((unit.x, unit.y), assault),
                unit.id,
            )
        })
        .copied();
    let farthest = force
        .iter()
        .max_by_key(|unit| {
            (
                straight((unit.x, unit.y), unit.kind.stats().moves),
                std::cmp::Reverse(unit.id),
            )
        })
        .copied();
    let mut longest = 0;
    for unit in [slowest, farthest].into_iter().flatten() {
        let turns = if at_war {
            view.travel_turns(unit.id, assault.0, assault.1)?
        } else {
            straight((unit.x, unit.y), unit.kind.stats().moves)
        };
        longest = longest.max(turns);
    }
    Some(longest)
}

/// Appraises the rival's known cities that our land reaches, the nearest
/// `TARGET_TRIES` first, against `force`. Cities in `taken` (other
/// campaigns' targets) are left out.
pub(super) fn appraise(
    view: &SeatView<'_>,
    memory: &Memory,
    land: &Land,
    rival: usize,
    force: &[&OwnUnit],
    taken: &BTreeSet<CityId>,
) -> Vec<Target> {
    let grid = land.grid();
    let ours = view.cities();
    if ours.is_empty() {
        return Vec::new();
    }
    let at_war = at_war_with(view, rival);
    let mut candidates: Vec<(i32, SeenCity, &OwnCity)> = view
        .known_cities()
        .into_iter()
        .filter(|city| city.owner == rival && !taken.contains(&city.id))
        .filter_map(|city| {
            let component = land.component((city.x, city.y));
            let staging = ours
                .iter()
                .filter(|own| component != 0 && land.component((own.x, own.y)) == component)
                .min_by_key(|own| (grid.distance((own.x, own.y), (city.x, city.y)), own.id))?;
            let steps = grid.distance((staging.x, staging.y), (city.x, city.y));
            Some((steps, city, staging))
        })
        .collect();
    candidates.sort_by_key(|(steps, city, _)| (*steps, city.id));
    candidates.truncate(TARGET_TRIES);
    candidates
        .into_iter()
        .filter_map(|(_, city, staging)| {
            let staging = (staging.x, staging.y);
            let target = (city.x, city.y);
            let assault = assault_tile(view, grid, target, staging)?;
            let staged = memory.director.enabled.then(|| land.staged(force, staging));
            let force = staged.as_deref().unwrap_or(force);
            let attackers: Vec<Attacker<'_>> =
                force.iter().map(|&unit| Attacker::Own(unit)).collect();
            let can_take_any = force.iter().any(|unit| can_take(unit.kind));
            let eta = eta(view, grid, force, staging, assault, at_war)?;
            let value = city_value(view, &city);
            let held = ours
                .iter()
                .any(|own| grid.distance((own.x, own.y), target) <= HOLD_DISTANCE);
            let hold = if held { 1.0 } else { FAR_HOLD_FACTOR };
            let score = value / (1.0 + f64::from(eta) / ETA_SCALE) * hold;
            let trust_empty = eta <= TRUST_EMPTY_ETA;
            let defenders = defenders_of(view, memory, &city, rival, None, trust_empty);
            let outcome = forecast(
                view,
                &attackers,
                &defenders,
                &city,
                AssaultPolicy::launch(memory),
            );
            let needed = memory.profile.campaign.launch_margin * defenders.len() as f64;
            let kills = outcome.kills;
            let launchable = can_take_any && kills + 1e-9 >= needed;
            let score = if launchable {
                score * outcome.value_factor(memory, defenders.len())
            } else {
                score
            };
            Some(Target {
                city,
                value,
                score,
                eta,
                staging,
                assault,
                defenders: defenders.len(),
                kills,
                launchable,
                sea: None,
            })
        })
        .collect()
}

/// Our land attackers and siege units free for a campaign: in the reserve
/// and not healing. Only assessments of an existing war may count
/// deployed units. Opening another front requires fresh reserves.
///
/// Wave 7B: less the home guard (`defense::home_guard`): for each city short
/// of the defenders E7 keeps there, that many of these units nearest it
/// stay home.
pub(crate) fn free_force<'u>(
    grid: Grid,
    memory: &Memory,
    units: &'u [OwnUnit],
    campaigns: bool,
) -> Vec<&'u OwnUnit> {
    let free: Vec<&OwnUnit> = units
        .iter()
        .filter(|unit| is_force(unit.kind))
        .filter(|unit| !memory.director.enabled || !naval::reserved(memory, unit.id))
        .filter(|unit| {
            memory.assignment(unit.id).is_some_and(|job| {
                job.status != Status::Healing
                    && (job.role == Role::Reserve || (campaigns && job.role == Role::Campaign))
            })
        })
        .collect();
    let held = defense::guarded_units(grid, &memory.home_guard, &free);
    free.into_iter()
        .filter(|unit| !held.contains(&unit.id))
        .filter(|unit| !memory.director.enabled || memory.director.fronts.post(unit.id).is_none())
        // Leave the immediate approaches to an endangered city covered
        // when lifting the empire-wide hold. Include mobile strike units.
        .filter(|unit| {
            campaigns
                || !memory.profile.planning.wartime
                || !memory.relief_due
                || !memory.home_guard.iter().any(|guard| {
                    grid.distance((unit.x, unit.y), guard.tile)
                        <= crate::sonata::constants::PRESSURE_RADIUS
                })
        })
        .collect()
}

/// E13's `opportunity_r` against rival `rival` (its seat):
/// `(best target score against r (E5) / WAR_MIN_SCORE) · min(M_r / WAR_RATIO, 2)`,
/// 0 when no city of r is a worthwhile target (none our land reaches that
/// the attackers not holding a city could take).
// Read by the E13 war decision (diplomacy), which lands separately.
pub(crate) fn opportunity(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let units = view.units();
    let force = free_force(Grid::new(view), memory, &units, at_war_with(view, rival));
    if force.is_empty() {
        return 0.0;
    }
    let land = Land::new(view);
    let by_land = appraise(view, memory, &land, rival, &force, &BTreeSet::new());
    // Wave 10: amphibious targets the fleet at hand could launch on count
    // too (E20).
    let etas = walking_etas(memory, &land, &force, by_land.iter());
    let by_sea = naval::appraise(view, memory, &land, rival, &force, &BTreeSet::new(), &etas);
    let best = by_land
        .into_iter()
        .chain(by_sea)
        .filter(|target| target.launchable)
        .map(|target| target.score)
        .fold(0.0, f64::max);
    if best <= 0.0 {
        return 0.0;
    }
    let ratio = military_ratio(view, memory, rival);
    best / WAR_MIN_SCORE * (ratio / WAR_RATIO).min(2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::memory::HomeGuard;
    use civcraft_sim::agent_api::{UnitId, UnitKind};

    #[test]
    fn a_new_front_cannot_borrow_the_home_guard_healing_or_committed_units() {
        let units: Vec<_> = (1..=4)
            .map(|id| OwnUnit {
                id: UnitId::new(id),
                kind: UnitKind::Archer,
                x: id as i32 * 2,
                y: 4,
                hp: 3,
                moves_left: 1,
                busy: false,
                uses_support: true,
                can_attack: true,
            })
            .collect();
        let mut memory = Memory::default();
        for unit in &units {
            memory.assign(unit.id, Role::Reserve, None);
        }
        memory.assign(units[1].id, Role::Campaign, None);
        memory.assignment_mut(units[2].id).unwrap().status = Status::Healing;
        memory.home_guard.push(HomeGuard {
            tile: (2, 4),
            missing: 1,
        });
        let ids = |existing| {
            free_force(Grid::default(), &memory, &units, existing)
                .into_iter()
                .map(|u| u.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(false), [units[3].id]);
        assert_eq!(ids(true), [units[1].id, units[3].id]);

        memory.profile.planning.wartime = true;
        memory.relief_due = true;
        memory.assign(units[1].id, Role::Reserve, None);
        // The nearest archer stays as home guard. Its neighbour also
        // stays within interception range while the far reserve can act.
        let free = free_force(Grid::default(), &memory, &units, false);
        assert_eq!(free, [&units[3]]);
        memory.relief_due = false;
        let free = free_force(Grid::default(), &memory, &units, false);
        assert_eq!(free, [&units[1], &units[3]]);
        let mut hybrids = units;
        for u in &mut hybrids {
            u.kind = UnitKind::Bowman;
        }
        memory.director.enabled = true;
        memory.assign(hybrids[1].id, Role::Garrison, None);
        let free = free_force(Grid::default(), &memory, &hybrids, false);
        assert_eq!(free, [&hybrids[3]]);
    }
}
