//! The plan layer: settling, defense, exploration and (later) campaigns,
//! each a plan that spans turns and ends by its expiry; the jobs of every
//! military unit; and what each city builds for those plans.

use super::constants::{
    CITIES_PER_EXTRA_SETTLER, EXPIRY_SLACK, EXPLORE_BUILD_UNTIL, EXPLORERS, MIN_GARRISON,
    REVIEW_TURNS,
};
use super::defense::{self, CityThreat};
use super::geometry::{distance, ring};
use super::memory::{Goal, Memory, PlanKind, Posture, Role};
use super::sites::choose_site;
use civcraft_sim::agent_api::{
    Building, CityId, OwnCity, OwnUnit, Production, SeatView, UnitId, UnitKind,
};

/// How far around our cities (or units, before the first city) the seat
/// looks for unknown land to explore.
const FRONTIER_RADIUS: i32 = 8;

/// What a turn's plans need to know of the seat, read once.
pub(crate) struct Survey {
    pub(crate) turn: u32,
    pub(crate) cities: Vec<OwnCity>,
    pub(crate) units: Vec<OwnUnit>,
    /// Each city's threat and the defenders it keeps (E7).
    pub(crate) threats: Vec<CityThreat>,
    /// Known land borders unknown land near us.
    pub(crate) frontier: bool,
}

impl Survey {
    pub(crate) fn new(view: &SeatView<'_>, memory: &Memory) -> Self {
        let cities = view.cities();
        let units = view.units();
        let threats = defense::assess(view, &memory.rivals, &cities);
        let frontier = frontier_near(view, &cities, &units);
        Self {
            turn: view.turn(),
            cities,
            units,
            threats,
            frontier,
        }
    }

    fn threat_of(&self, city: CityId) -> Option<&CityThreat> {
        self.threats.iter().find(|threat| threat.city == city)
    }

    fn need_of(&self, city: CityId) -> usize {
        self.threat_of(city)
            .map_or(MIN_GARRISON, |threat| threat.need)
    }

    /// Whether a seen enemy could reach the city within `THREAT_TURNS`.
    pub(crate) fn threatened(&self, city: CityId) -> bool {
        self.threat_of(city)
            .is_some_and(|threat| threat.arrival.is_some())
    }

    fn city(&self, id: CityId) -> Option<&OwnCity> {
        self.cities.iter().find(|city| city.id == id)
    }
}

/// A land unit that can hold a city.
pub(crate) fn is_land_military(kind: UnitKind) -> bool {
    kind.is_military() && !kind.is_naval() && !kind.is_fixed_wing_aircraft()
}

fn is_settler(kind: UnitKind) -> bool {
    kind.stats().can_found
}

fn is_worker(kind: UnitKind) -> bool {
    kind.stats().can_work && !kind.stats().can_found
}

/// Whether the known land tile at `position` borders a tile the seat has no
/// record of.
pub(crate) fn borders_the_unknown(view: &SeatView<'_>, position: (i32, i32)) -> bool {
    ring(position, 1).any(|(x, y)| y >= 0 && view.tile(x, y).is_none())
}

fn frontier_near(view: &SeatView<'_>, cities: &[OwnCity], units: &[OwnUnit]) -> bool {
    let centres: Vec<(i32, i32)> = if cities.is_empty() {
        units.iter().map(|unit| (unit.x, unit.y)).take(1).collect()
    } else {
        cities.iter().map(|city| (city.x, city.y)).collect()
    };
    centres.into_iter().any(|centre| {
        (1..=FRONTIER_RADIUS)
            .flat_map(|radius| ring(centre, radius))
            .any(|(x, y)| {
                view.tile(x, y)
                    .is_some_and(|tile| !tile.terrain.is_water() && tile.owner.is_none())
                    && borders_the_unknown(view, (x, y))
            })
    })
}

/// Opens Settle plans for settlers without one and renews the standing
/// plans (garrisons, exploration), then gives every military unit a job.
pub(crate) fn organise(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    plan_settlers(view, memory, survey);
    plan_garrisons(memory, survey);
    let explore = memory
        .plans
        .iter()
        .find(|plan| plan.kind == PlanKind::Explore)
        .map(|plan| plan.id);
    if let Some(id) = explore {
        if survey.frontier {
            if let Some(plan) = memory.plan_mut(id) {
                plan.expiry = survey.turn + REVIEW_TURNS;
            }
        } else {
            memory.close_plan(id);
        }
    }
    assign_military(memory, survey);
    defense::recall_campaigns(view, memory, survey);
}

fn plan_settlers(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    for settler in survey.units.iter().filter(|unit| is_settler(unit.kind)) {
        if memory
            .plan_of(settler.id)
            .is_some_and(|plan| plan.kind == PlanKind::Settle)
        {
            continue;
        }
        plan_settler(view, memory, settler);
    }
}

/// Opens a Settle plan for `settler` towards the best site, or, with none
/// known, a one-turn plan to walk towards unknown land.
pub(crate) fn plan_settler(view: &SeatView<'_>, memory: &mut Memory, settler: &OwnUnit) {
    memory.unassign(settler.id);
    let taken: Vec<(i32, i32)> = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Settle)
        .filter_map(|plan| match plan.goal {
            Goal::Tile(x, y) => Some((x, y)),
            _ => None,
        })
        .collect();
    let turn = view.turn();
    let (goal, expiry) = match choose_site(view, settler, &taken) {
        Some(((x, y), steps)) => {
            let moves = settler.kind.stats().moves.max(1) as usize;
            let travel = u32::try_from(steps.div_ceil(moves)).unwrap_or(u32::MAX / 2);
            (Goal::Tile(x, y), turn + travel + EXPIRY_SLACK)
        }
        None => (Goal::None, turn),
    };
    if let Some(id) = memory.open_plan(PlanKind::Settle, goal, expiry) {
        memory.enlist(settler.id, id);
    }
}

fn plan_garrisons(memory: &mut Memory, survey: &Survey) {
    let gone: Vec<u16> = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Garrison)
        .filter(|plan| match plan.goal {
            Goal::City(city) => survey.city(city).is_none(),
            _ => true,
        })
        .map(|plan| plan.id)
        .collect();
    for id in gone {
        memory.close_plan(id);
    }
    for city in &survey.cities {
        let existing = garrison_plan(memory, city.id);
        let id = existing.or_else(|| {
            memory.open_plan(
                PlanKind::Garrison,
                Goal::City(city.id),
                survey.turn + REVIEW_TURNS,
            )
        });
        if let Some(plan) = id.and_then(|id| memory.plan_mut(id)) {
            plan.expiry = survey.turn + REVIEW_TURNS;
        }
    }
}

fn garrison_plan(memory: &Memory, city: CityId) -> Option<u16> {
    memory
        .plans
        .iter()
        .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city))
        .map(|plan| plan.id)
}

/// Gives every military unit a job: garrisons first (units already in the
/// city, then the nearest free ones), then an explorer, then escorts for
/// settlers before the first city, and the reserve for the rest.
pub(crate) fn assign_military(memory: &mut Memory, survey: &Survey) {
    let military: Vec<&OwnUnit> = survey
        .units
        .iter()
        .filter(|unit| unit.kind.is_military())
        .collect();
    // Garrisons: trim surplus, fill each city's first defender, then an
    // explorer, then the rest of each garrison.
    for city in &survey.cities {
        let Some(plan) = garrison_plan(memory, city.id) else {
            continue;
        };
        let mut members: Vec<&OwnUnit> = military
            .iter()
            .copied()
            .filter(|unit| {
                memory
                    .assignment(unit.id)
                    .is_some_and(|job| job.role == Role::Garrison && job.plan == plan)
            })
            .collect();
        // The nearest stay, the better defender first among equals.
        members.sort_by_key(|unit| {
            (
                distance((unit.x, unit.y), (city.x, city.y)),
                -unit.kind.stats().defense,
                unit.id,
            )
        });
        for surplus in members.iter().skip(survey.need_of(city.id)) {
            memory.assign(surplus.id, Role::Reserve, 0);
        }
    }
    // Every city's first defender, and the whole garrison of a city a seen
    // enemy could reach (E7), before an explorer.
    fill_garrisons(memory, survey, &military, |city| {
        if survey.threatened(city) {
            survey.need_of(city)
        } else {
            MIN_GARRISON
        }
    });
    // An explorer, once every city has its first defender.
    let garrisons_full = survey.cities.iter().all(|city| {
        garrison_plan(memory, city.id).is_some_and(|plan| {
            memory.plan(plan).map_or(0, |plan| plan.units.len()) >= MIN_GARRISON
        })
    });
    let explorers = memory
        .plans
        .iter()
        .find(|plan| plan.kind == PlanKind::Explore)
        .map_or(0, |plan| plan.units.len());
    if survey.frontier && garrisons_full && !survey.cities.is_empty() && explorers < EXPLORERS {
        let scout = military
            .iter()
            .copied()
            .filter(|unit| is_land_military(unit.kind))
            .filter(|unit| {
                memory
                    .assignment(unit.id)
                    .is_none_or(|job| job.role == Role::Reserve)
            })
            // A unit standing in a threatened city stays: taking it away
            // could raise the city's threat (E7 counts our best defender).
            .filter(|unit| {
                !survey
                    .cities
                    .iter()
                    .any(|city| (city.x, city.y) == (unit.x, unit.y) && survey.threatened(city.id))
            })
            .max_by_key(|unit| {
                let stats = unit.kind.stats();
                (stats.moves, -stats.defense, std::cmp::Reverse(unit.id))
            });
        if let Some(scout) = scout {
            let plan = memory
                .plans
                .iter()
                .find(|plan| plan.kind == PlanKind::Explore)
                .map(|plan| plan.id)
                .or_else(|| {
                    memory.open_plan(PlanKind::Explore, Goal::None, survey.turn + REVIEW_TURNS)
                });
            if let Some(plan) = plan {
                memory.assign(scout.id, Role::Explore, plan);
            }
        }
    }
    fill_garrisons(memory, survey, &military, |city| survey.need_of(city));
    // Before the first city, soldiers guard the settlers.
    if survey.cities.is_empty() {
        for unit in military.iter().filter(|unit| is_land_military(unit.kind)) {
            if memory.assignment(unit.id).is_some() {
                continue;
            }
            let guarded = memory
                .plans
                .iter()
                .filter(|plan| plan.kind == PlanKind::Settle)
                .filter_map(|plan| {
                    let settler = plan.units.first()?;
                    let at = survey.units.iter().find(|own| own.id == *settler)?;
                    Some((distance((unit.x, unit.y), (at.x, at.y)), plan.id))
                })
                .min();
            if let Some((_, plan)) = guarded {
                memory.assign(unit.id, Role::Escort, plan);
            }
        }
    }
    for unit in &military {
        if memory.assignment(unit.id).is_none() {
            memory.assign(unit.id, Role::Reserve, 0);
        }
    }
}

/// Fills each city's garrison up to `need(city)` from the reserve (and
/// escorts), the best defender first, the nearer on a tie.
fn fill_garrisons(
    memory: &mut Memory,
    survey: &Survey,
    military: &[&OwnUnit],
    need: impl Fn(CityId) -> usize,
) {
    // The most threatened cities choose first.
    let mut cities: Vec<&OwnCity> = survey.cities.iter().collect();
    cities.sort_by(|a, b| {
        let threat = |city: &OwnCity| survey.threat_of(city.id).map_or(0.0, |t| t.threat);
        threat(b).total_cmp(&threat(a)).then(a.id.cmp(&b.id))
    });
    for city in cities {
        let Some(plan) = garrison_plan(memory, city.id) else {
            continue;
        };
        let need = need(city.id);
        let arrival = survey.threat_of(city.id).and_then(|threat| threat.arrival);
        let mut have = memory.plan(plan).map_or(0, |plan| plan.units.len());
        while have < need {
            let free = military
                .iter()
                .copied()
                .filter(|unit| is_land_military(unit.kind) && unit.kind.can_fortify())
                .filter(|unit| {
                    memory
                        .assignment(unit.id)
                        .is_none_or(|job| matches!(job.role, Role::Reserve | Role::Escort))
                })
                .min_by_key(|unit| {
                    let stats = unit.kind.stats();
                    let steps = distance((unit.x, unit.y), (city.x, city.y));
                    // Under threat, a unit that can be there before the
                    // enemy comes first (E7), by straight distance.
                    let late = arrival.is_some_and(|turns| steps > turns * stats.moves.max(1));
                    (late, -stats.defense, steps, stats.moves, unit.id)
                });
            let Some(unit) = free else {
                break;
            };
            memory.assign(unit.id, Role::Garrison, plan);
            have += 1;
        }
    }
}

/// A unit the city may build, if any matches.
fn best_unit(city: &OwnCity, key: impl Fn(UnitKind) -> Option<(i32, i32)>) -> Option<UnitKind> {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(kind) => Some(kind),
            Production::Building(_) => None,
        })
        .filter_map(|kind| Some((key(kind)?, kind)))
        .max_by_key(|&((first, second), kind)| (first, second, std::cmp::Reverse(kind.index())))
        .map(|(_, kind)| kind)
}

/// The strongest defender the city can build, the cheaper on a tie.
pub(crate) fn best_defender(city: &OwnCity) -> Option<UnitKind> {
    best_unit(city, |kind| {
        let stats = kind.stats();
        (is_land_military(kind) && kind.can_fortify() && stats.defense > 0)
            .then_some((stats.defense, -stats.cost - stats.moves))
    })
}

/// The fastest cheap soldier, to explore.
fn explorer(city: &OwnCity) -> Option<UnitKind> {
    best_unit(city, |kind| {
        let stats = kind.stats();
        is_land_military(kind).then_some((stats.moves, -stats.cost))
    })
}

fn cheapest_unit(city: &OwnCity, wanted: impl Fn(UnitKind) -> bool) -> Option<UnitKind> {
    best_unit(city, |kind| wanted(kind).then_some((0, -kind.stats().cost)))
}

/// Military land units in the city or on their way to garrison it.
fn defenders(memory: &Memory, survey: &Survey, city: &OwnCity) -> usize {
    let plan = garrison_plan(memory, city.id);
    survey
        .units
        .iter()
        .filter(|unit| is_land_military(unit.kind))
        .filter(|unit| {
            (unit.x, unit.y) == (city.x, city.y)
                || plan.is_some_and(|plan| {
                    memory
                        .assignment(unit.id)
                        .is_some_and(|job| job.role == Role::Garrison && job.plan == plan)
                })
        })
        .count()
}

/// Whether the city's garrison is short with nobody standing in it: the
/// one case a build in progress is changed for.
pub(crate) fn unguarded(survey: &Survey, city: &OwnCity) -> bool {
    !survey
        .units
        .iter()
        .any(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
}

/// What the city should build for the plans (the skeleton's E9): the city's
/// first defender, a settler while expanding, an explorer, workers, the rest
/// of the garrison, then buildings by posture, then Coinage. Outside the
/// Expand posture the whole garrison comes first.
pub(crate) fn production_for(memory: &Memory, survey: &Survey, city: &OwnCity) -> Production {
    let can = |production: Production| city.build_choices.contains(&production);
    let building = |others: &dyn Fn(&OwnCity) -> bool| {
        survey
            .cities
            .iter()
            .filter(|other| other.id != city.id && others(other))
            .count()
    };
    let need = survey.need_of(city.id);
    let have = defenders(memory, survey, city);
    // While expanding, a city's first defender comes first and the rest of
    // its garrison after settlers, workers and an explorer; a city a seen
    // enemy could reach builds its whole garrison first (E7).
    let first = if memory.posture == Posture::Expand && !survey.threatened(city.id) {
        MIN_GARRISON
    } else {
        need
    };
    if have < first
        && let Some(kind) = best_defender(city)
    {
        return Production::Unit(kind);
    }
    let settlers = survey
        .units
        .iter()
        .filter(|unit| is_settler(unit.kind))
        .count()
        + building(&|other| matches!(other.production, Production::Unit(kind) if is_settler(kind)));
    if memory.posture == Posture::Expand
        && settlers < 1 + survey.cities.len() / CITIES_PER_EXTRA_SETTLER
        && let Some(kind) = cheapest_unit(city, is_settler)
    {
        return Production::Unit(kind);
    }
    let explorers = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Explore)
        .map(|plan| plan.units.len())
        .sum::<usize>();
    let spare = survey.units.iter().any(|unit| {
        is_land_military(unit.kind)
            && memory
                .assignment(unit.id)
                .is_some_and(|job| job.role == Role::Reserve)
    });
    if survey.frontier
        && survey.turn < EXPLORE_BUILD_UNTIL
        && explorers < EXPLORERS
        && !spare
        && let Some(kind) = explorer(city)
        && building(&|other| other.production == Production::Unit(kind)) == 0
    {
        return Production::Unit(kind);
    }
    let workers = survey
        .units
        .iter()
        .filter(|unit| is_worker(unit.kind))
        .count()
        + building(&|other| matches!(other.production, Production::Unit(kind) if is_worker(kind)));
    if workers < survey.cities.len()
        && memory.posture != Posture::Recover
        && let Some(kind) = cheapest_unit(city, is_worker)
    {
        return Production::Unit(kind);
    }
    if have < need
        && let Some(kind) = best_defender(city)
    {
        return Production::Unit(kind);
    }
    if memory.posture == Posture::War
        && have <= need
        && let Some(kind) = best_defender(city)
    {
        return Production::Unit(kind);
    }
    let size = city.size;
    let wanted: Vec<(Building, bool)> = match memory.posture {
        Posture::Recover => vec![
            (Building::MARKETPLACE, true),
            (Building::TEMPLE, true),
            (Building::LIBRARY, true),
        ],
        Posture::War => vec![
            (Building::CITY_WALLS, need > MIN_GARRISON),
            (Building::BARRACKS, true),
            (Building::TEMPLE, true),
            (Building::LIBRARY, true),
            (Building::MARKETPLACE, true),
        ],
        Posture::Expand | Posture::Build => vec![
            (Building::TEMPLE, true),
            (Building::LIBRARY, true),
            (Building::MARKETPLACE, true),
            (Building::HARBOR, true),
            (Building::GRANARY, size >= 3),
            (Building::AQUEDUCT, size >= 5),
            (Building::COURTHOUSE, survey.cities.len() >= 4),
            (Building::COLOSSEUM, size >= 6),
            (Building::UNIVERSITY, true),
            (Building::BANK, true),
            (Building::CATHEDRAL, size >= 8),
        ],
    };
    wanted
        .into_iter()
        .filter(|&(_, when)| when)
        .map(|(building, _)| Production::Building(building))
        .find(|&choice| can(choice))
        .unwrap_or(Production::Building(Building::COINAGE))
}

/// Something Sonata's own rules forbid at the end of its turn, for the
/// harness to report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A military unit with no job.
    Unassigned(UnitId),
    /// A plan still held after its expiry turn.
    PlanExpired { plan: u16, expiry: u32 },
}

pub(crate) fn faults(view: &SeatView<'_>, memory: &Memory) -> Vec<Fault> {
    let turn = view.turn();
    let unassigned = view
        .units()
        .into_iter()
        .filter(|unit| unit.kind.is_military() && memory.assignment(unit.id).is_none())
        .map(|unit| Fault::Unassigned(unit.id));
    let expired = memory
        .plans
        .iter()
        .filter(|plan| plan.expiry < turn)
        .map(|plan| Fault::PlanExpired {
            plan: plan.id,
            expiry: plan.expiry,
        });
    unassigned.chain(expired).collect()
}
