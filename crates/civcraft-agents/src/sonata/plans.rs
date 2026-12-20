//! The plan layer: settling, defense, exploration and campaigns (the last
//! run by [`super::campaigns`]), each a plan that spans turns and ends by its
//! expiry; the jobs of every military unit; and what each city builds for
//! those plans.

use super::air;
use super::builds::{self, CityState, EmpireState, Genus};
use super::campaigns;
use super::constants::{
    EXPIRY_SLACK, EXPLORE_BUILD_UNTIL, EXPLORERS, FRONT_WORKER_KEEPS, GROWING_CITY_TURNS,
    MAX_CITY_NOTES, MAX_GARRISONS, MIN_GARRISON, REVIEW_TURNS, SETTLER_LEAVES,
};
use super::defense::{self, CityThreat};
use super::economy::{self, capital};
use super::geometry::Grid;
use super::memory::{CityNote, Goal, Memory, PlanId, PlanKind, Posture, Role};
use super::naval;
use super::sites::choose_site;
use civcraft_sim::agent_api::{
    Building, CityId, OwnCity, OwnUnit, Production, SeatView, Turn, TurnDuration, UnitId, UnitKind,
    UnitSupport,
};

/// How far around our cities (or units, before the first city) the seat
/// looks for unknown land to explore.
const FRONTIER_RADIUS: i32 = 8;

/// What a turn's plans need to know of the seat, read once.
#[cfg_attr(test, derive(Default))]
pub(crate) struct Survey {
    pub(crate) grid: Grid,
    pub(crate) turn: u32,
    pub(crate) cities: Vec<OwnCity>,
    pub(crate) units: Vec<OwnUnit>,
    /// Each city's threat and the defenders it keeps (E7).
    pub(crate) threats: Vec<CityThreat>,
    /// Known land borders unknown land near us.
    pub(crate) frontier: bool,
    /// E9's view of each city, by city.
    pub(crate) states: Vec<(CityId, CityState)>,
    /// New recurring costs that the current budget can cover.
    pub(crate) spare_gold: i32,
    pub(crate) rates: [i32; 3],
    /// Wave 6B: a menacing rival out-attacks our best defender
    /// (`defense::outclassed`).
    pub(crate) outclassed: bool,
    /// Wave 6B: some units cost gold beyond the cities' free support.
    pub(crate) paying_units: bool,
    /// Support for optional production, including units in other queues.
    support: Option<UnitSupport>,
    /// Wave 8B: the air war as production reads it (E18).
    pub(crate) air: air::AirSurvey,
}

impl Survey {
    pub(crate) fn new(view: &SeatView<'_>, memory: &Memory) -> Self {
        let cities = view.cities();
        let units = view.units();
        let threats = defense::assess(view, memory, &cities);
        let air = air::AirSurvey::new(view, memory, &cities);
        let frontier = frontier_near(view, &cities, &units);
        let grid = Grid::new(view);
        let capital = capital(view);
        let states = cities
            .iter()
            .filter_map(|city| {
                Some((
                    city.id,
                    CityState::read(
                        view,
                        grid,
                        city,
                        capital,
                        memory.profile.planning.corruption_weight,
                    )?,
                ))
            })
            .collect();
        let rates = view.rates();
        let slots = economy::support(view);
        Self {
            grid: Grid::new(view),
            turn: view.turn(),
            cities,
            units,
            threats,
            frontier,
            states,
            spare_gold: economy::spare_gold(view, memory),
            rates,
            outclassed: defense::outclassed(view, memory).is_some(),
            paying_units: slots.gold_with(0) > 0,
            support: memory.profile.planning.government_budget.then_some(slots),
            air,
        }
    }

    fn state(&self, city: CityId) -> Option<&CityState> {
        self.states
            .iter()
            .find(|(id, _)| *id == city)
            .map(|(_, state)| state)
    }

    fn threat_of(&self, city: CityId) -> Option<&CityThreat> {
        self.threats.iter().find(|threat| threat.city == city)
    }

    pub(super) fn need_of(&self, city: CityId) -> usize {
        self.threat_of(city)
            .map_or(MIN_GARRISON, |threat| threat.need)
    }

    /// Whether a seen enemy could reach the city within `THREAT_TURNS`.
    /// A unit of a nation at war with us can reach the city, or it lies on
    /// the front of one at war or preparing war. A unit of a nation at
    /// peace within reach is not this: it raises the garrison the city
    /// wants, which is built before any strike unit, and no more.
    pub(crate) fn at_risk(&self, city: CityId) -> bool {
        self.threat_of(city)
            .is_some_and(|threat| threat.war_arrival.is_some() || threat.front > 0)
    }

    pub(crate) fn threatened(&self, city: CityId) -> bool {
        self.threat_of(city)
            .is_some_and(|threat| threat.arrival.is_some())
    }

    /// Count only other cities' queued commitments. New units share free
    /// slots, and a replacement must not pay for the item being replaced.
    fn pending_upkeep(&self, city: CityId, extra: i32) -> i32 {
        let mut buildings = 0;
        let mut units = extra;
        for other in self.cities.iter().filter(|other| other.id != city) {
            match other.production {
                Production::Building(building) => {
                    buildings += self
                        .state(other.id)
                        .map_or(0, |state| state.upkeep(building));
                }
                Production::Unit(kind) if self.support.is_some() && kind.requires_support() => {
                    units += 1
                }
                _ => {}
            }
        }
        buildings
            + self
                .support
                .map_or(0, |s| s.gold_with(units) - s.gold_with(0))
    }

    fn can_train(&self, city: CityId, kind: UnitKind) -> bool {
        self.support.is_none()
            || !kind.requires_support()
            || self.pending_upkeep(city, 1) <= self.spare_gold.max(0)
    }
}

/// A land unit that can hold a city.
pub(crate) fn is_land_military(kind: UnitKind) -> bool {
    kind.is_military() && !kind.is_naval() && !kind.is_fixed_wing_aircraft()
}

pub(crate) fn is_settler(kind: UnitKind) -> bool {
    kind.stats().can_found
}

fn is_worker(kind: UnitKind) -> bool {
    kind.stats().can_work && !kind.stats().can_found
}

/// Whether the known land tile at `position` borders a tile on the map the
/// seat has no record of.
pub(crate) fn borders_the_unknown(view: &SeatView<'_>, grid: Grid, position: (i32, i32)) -> bool {
    grid.ring(position, 1)
        .into_iter()
        .any(|(x, y)| view.tile(x, y).is_none())
}

/// E17's test for an Explore plan: unowned known land next to unknown
/// tiles within `FRONTIER_RADIUS` of our cities (of our first unit before
/// the first city).
pub(crate) fn frontier_near(view: &SeatView<'_>, cities: &[OwnCity], units: &[OwnUnit]) -> bool {
    let grid = Grid::new(view);
    let centres: Vec<(i32, i32)> = if cities.is_empty() {
        units.iter().map(|unit| (unit.x, unit.y)).take(1).collect()
    } else {
        cities.iter().map(|city| (city.x, city.y)).collect()
    };
    centres.into_iter().any(|centre| {
        (1..=FRONTIER_RADIUS)
            .flat_map(|radius| grid.ring(centre, radius))
            .any(|(x, y)| {
                view.tile(x, y)
                    .is_some_and(|tile| !tile.terrain.is_water() && tile.owner.is_none())
                    && borders_the_unknown(view, grid, (x, y))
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
                plan.expiry =
                    Turn::new(survey.turn).saturating_add(TurnDuration::new(REVIEW_TURNS));
            }
        } else {
            memory.close_plan(id);
        }
    }
    assign_military(memory, survey, Some(view));
    defense::recall_campaigns(view, memory, survey);
    defense::recall_mustering(view, memory, survey);
    memory.home_guard = defense::home_guard(view, memory, survey);
}

fn plan_settlers(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    for settler in survey.units.iter().filter(|unit| is_settler(unit.kind)) {
        if memory
            .plan_of(settler.id)
            .is_some_and(|plan| plan.kind == PlanKind::Settle)
        {
            continue;
        }
        plan_settler(view, memory, settler, None);
    }
}

/// Opens a Settle plan for `settler` towards the best site, or, with none
/// known, a one-turn plan to walk towards unknown land. A failed site
/// excludes just itself on the first retry. Consecutive failures widen
/// the search so a Settler cannot alternate between adjacent refusals.
/// The Settle plan's phase saves the number of failures across turns.
pub(crate) fn plan_settler(
    view: &SeatView<'_>,
    memory: &mut Memory,
    settler: &OwnUnit,
    refused: Option<((i32, i32), u8)>,
) {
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
    let turn = view.campaign_turn();
    let (goal, expiry) = match choose_site(view, memory, settler, &taken, refused) {
        Some(((x, y), travel)) => (
            Goal::Tile(x, y),
            turn.saturating_add(TurnDuration::new(travel.saturating_add(EXPIRY_SLACK))),
        ),
        None => (Goal::None, turn),
    };
    if let Some(id) = memory.open_plan(PlanKind::Settle, goal, expiry) {
        if let Some((_, failures)) = refused
            && let Some(plan) = memory.plan_mut(id)
        {
            plan.phase = failures;
        }
        memory.enlist(settler.id, id);
    }
}

fn plan_garrisons(memory: &mut Memory, survey: &Survey) {
    // If even the dedicated pool fills, renew the most threatened cities first.
    let mut cities: Vec<_> = survey.cities.iter().collect();
    if cities.len() > MAX_GARRISONS {
        prioritize_garrisons(survey, &mut cities);
        memory.refused_plans.extend(
            cities
                .drain(MAX_GARRISONS..)
                .map(|city| (PlanKind::Garrison, Goal::City(city.id))),
        );
    }
    let gone: Vec<PlanId> = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Garrison)
        .filter(|plan| match plan.goal {
            Goal::City(city) => !cities.iter().any(|c| c.id == city),
            _ => true,
        })
        .map(|plan| plan.id)
        .collect();
    for id in gone {
        memory.close_plan(id);
    }
    for city in cities {
        let existing = garrison_plan(memory, city.id);
        let id = existing.or_else(|| {
            memory.open_plan(
                PlanKind::Garrison,
                Goal::City(city.id),
                Turn::new(survey.turn).saturating_add(TurnDuration::new(REVIEW_TURNS)),
            )
        });
        if let Some(plan) = id.and_then(|id| memory.plan_mut(id)) {
            plan.expiry = Turn::new(survey.turn).saturating_add(TurnDuration::new(REVIEW_TURNS));
        }
    }
}

pub(super) fn garrison_plan(memory: &Memory, city: CityId) -> Option<PlanId> {
    memory
        .plans
        .iter()
        .find(|plan| plan.kind == PlanKind::Garrison && plan.goal == Goal::City(city))
        .map(|plan| plan.id)
}

/// Gives every military unit a job: garrisons first (units already in the
/// city, then the nearest free ones), then an explorer, then escorts for
/// settlers before the first city, and the reserve for the rest.
pub(crate) fn assign_military(
    memory: &mut Memory,
    survey: &Survey,
    before_moves: Option<&SeatView<'_>>,
) {
    // Siege units have no attack of their own; they join the reserve (the
    // garrison and explorer choices below take only land soldiers).
    let military: Vec<&OwnUnit> = survey
        .units
        .iter()
        .filter(|unit| unit.kind.is_military() || campaigns::is_siege(unit.kind))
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
                    .is_some_and(|job| job.role == Role::Garrison && job.plan == Some(plan))
            })
            .collect();
        // The nearest stay, the better defender first among equals; while
        // attackers are wanted (wave 4A), they leave first.
        let offensive = offensive(memory);
        members.sort_by_key(|unit| {
            (
                survey.grid.distance((unit.x, unit.y), (city.x, city.y)),
                offensive && campaigns::is_strike_kind(unit.kind),
                -unit.kind.stats().defense,
                unit.id,
            )
        });
        for surplus in members.iter().skip(survey.need_of(city.id)) {
            memory.assign(surplus.id, Role::Reserve, None);
        }
        // While attackers are wanted, a city no seen enemy can reach gives
        // its attackers back and builds its own defenders.
        if offensive && !survey.threatened(city.id) {
            for member in &members {
                if campaigns::is_strike_kind(member.kind) {
                    memory.assign(member.id, Role::Reserve, None);
                }
            }
        }
    }
    if memory.profile.planning.timely_relief
        && let Some(view) = before_moves
    {
        super::relief::allocate(view, memory, survey);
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
                    memory.open_plan(
                        PlanKind::Explore,
                        Goal::None,
                        Turn::new(survey.turn).saturating_add(TurnDuration::new(REVIEW_TURNS)),
                    )
                });
            if let Some(plan) = plan {
                memory.assign(scout.id, Role::Explore, Some(plan));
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
                    Some((
                        survey.grid.distance((unit.x, unit.y), (at.x, at.y)),
                        plan.id,
                    ))
                })
                .min();
            if let Some((_, plan)) = guarded {
                memory.assign(unit.id, Role::Escort, Some(plan));
            }
        }
    }
    for unit in &military {
        if memory.assignment(unit.id).is_none() {
            memory.assign(unit.id, Role::Reserve, None);
        }
    }
}

fn prioritize_garrisons(survey: &Survey, cities: &mut [&OwnCity]) {
    cities.sort_by(|a, b| {
        let threat = |city: &OwnCity| survey.threat_of(city.id).map_or(0.0, |t| t.threat);
        threat(b).total_cmp(&threat(a)).then(a.id.cmp(&b.id))
    });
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
    prioritize_garrisons(survey, &mut cities);
    for city in cities {
        let Some(plan) = garrison_plan(memory, city.id) else {
            continue;
        };
        let need = need(city.id);
        let arrival = survey.threat_of(city.id).and_then(|threat| threat.arrival);
        let mut have = memory.plan(plan).map_or(0, |plan| plan.units.len());
        // While attackers are wanted (wave 4A), they hold only a garrison a
        // seen enemy could reach; other cities build their defenders.
        let offensive = offensive(memory);
        while have < need {
            let spare_attackers = !offensive || arrival.is_some();
            let free = military
                .iter()
                .copied()
                .filter(|unit| is_land_military(unit.kind) && unit.kind.can_fortify())
                .filter(|unit| spare_attackers || !campaigns::is_strike_kind(unit.kind))
                .filter(|unit| {
                    memory
                        .assignment(unit.id)
                        .is_none_or(|job| matches!(job.role, Role::Reserve | Role::Escort))
                })
                .min_by_key(|unit| {
                    let stats = unit.kind.stats();
                    let steps = survey.grid.distance((unit.x, unit.y), (city.x, city.y));
                    // Under threat, a unit that can be there before the
                    // enemy comes first (E7), by straight distance.
                    let late = arrival.is_some_and(|turns| steps > turns * stats.moves.max(1));
                    let attacker =
                        offensive && arrival.is_none() && campaigns::is_strike_kind(unit.kind);
                    (late, attacker, -stats.defense, steps, stats.moves, unit.id)
                });
            let Some(unit) = free else {
                break;
            };
            memory.assign(unit.id, Role::Garrison, Some(plan));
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

/// Whether the city can pay `kind`'s citizens without stalling: by the
/// time its shields finish the unit, the city (growing at its food surplus)
/// keeps at least `leaves` citizens once it has paid.
fn can_spare(survey: &Survey, city: &OwnCity, kind: UnitKind, leaves: i32) -> bool {
    let stats = kind.stats();
    if stats.pop_cost <= 0 {
        return true;
    }
    let Some(state) = survey.state(city.id) else {
        return city.size >= stats.pop_cost + leaves;
    };
    let shields = state.shield_surplus.max(1);
    let turns = ((stats.cost - state.shields_stored).max(0) + shields - 1) / shields;
    // The growth of the turn that finishes the unit still comes first.
    let grown = state.growth.size_after(
        city.size,
        state.food_stored,
        state.food_surplus.max(0),
        turns.max(1),
    );
    grown >= stats.pop_cost + leaves
}

/// Wave 13 (E9): keeps the city block: the turn each city became ours, its
/// size and the last turn it lost citizens (a Worker or Settler paid, a
/// citizen hurried, starved or killed). Cities no longer ours are dropped.
/// Cities held before the block existed (memory saved by an older layout)
/// count as old.
pub(crate) fn note_cities(view: &SeatView<'_>, memory: &mut Memory) {
    let turn = view.turn();
    let cities = view.cities();
    let migrated = memory.cities.is_empty() && !memory.diplomacy.own_cities.is_empty();
    memory
        .cities
        .retain(|note| cities.iter().any(|city| city.id == note.city));
    for city in &cities {
        let size = u8::try_from(city.size.max(0)).unwrap_or(u8::MAX);
        if let Some(note) = memory.cities.iter_mut().find(|note| note.city == city.id) {
            if size < note.size {
                note.paid = turn;
            }
            note.size = size;
        } else if memory.cities.len() < MAX_CITY_NOTES {
            let old = migrated && memory.diplomacy.own_cities.contains(&city.id);
            memory.cities.push(CityNote {
                city: city.id,
                since: if old { 0 } else { turn },
                size,
                paid: 0,
            });
        }
    }
}

/// E9's citizens a city keeps after paying for a Settler.
fn settler_leaves(memory: &Memory, survey: &Survey) -> i32 {
    if survey.cities.len() < memory.profile.expansion.settler_leaves_from {
        1
    } else {
        SETTLER_LEAVES
    }
}

/// Wave 13 (E9): whether the city is still growing up: held fewer than
/// `GROWING_CITY_TURNS` turns, once we hold `SETTLER_LEAVES_FROM` cities
/// (before that the first cities found the next ones). A city ours since our
/// last turn counts as growing, unless the notes are full
/// (`MAX_CITY_NOTES`); with no city notes (memory saved by an older layout)
/// none does.
fn growing(memory: &Memory, survey: &Survey, city: &OwnCity) -> bool {
    if survey.cities.len() < memory.profile.expansion.settler_leaves_from
        || memory.cities.is_empty()
    {
        return false;
    }
    memory
        .cities
        .iter()
        .find(|note| note.city == city.id)
        .map_or(memory.cities.len() < MAX_CITY_NOTES, |note| {
            survey.turn < note.since + GROWING_CITY_TURNS
        })
}

/// Wave 13 (E9): whether the city may pay citizens for a Worker or a
/// Settler. A growing city ([`growing`]) that lost citizens in the last
/// `CITIZEN_REST_TURNS` turns (or since our last turn, as a prompt after a
/// completed Settler sees) grows instead; older cities pay as before. In the wave-12 games young cities
/// paid again and again: seed 3's city founded on turn 138 paid four
/// citizens in 57 turns, seed 11's founded on turn 136 two Settlers by its
/// 60th, and the growth check failed.
pub(crate) fn citizens_free(memory: &Memory, survey: &Survey, city: &OwnCity) -> bool {
    if !growing(memory, survey, city) {
        return true;
    }
    memory
        .cities
        .iter()
        .find(|note| note.city == city.id)
        .is_some_and(|note| {
            (note.paid == 0
                || survey.turn >= note.paid + memory.profile.expansion.citizen_rest_turns)
                && city.size >= i32::from(note.size)
        })
}

/// Whether attackers are wanted for a strike force in peace that the
/// treasury carries in full: they then hold garrisons only under threat, and
/// do not count as a city's defenders when it chooses what to build (wave
/// 4A). A force we cannot yet pay for leaves the garrisons as they are.
/// At war the same holds while a campaign target still wants attackers
/// (`campaigns.demand`): the force built for the strike would otherwise be
/// spent on the garrisons of newly founded cities as soon as war began.
fn offensive(memory: &Memory) -> bool {
    memory
        .strike
        .is_some_and(|note| !note.outmatched && note.wanted <= note.afford)
        || memory.campaigns.demand.is_some()
}

/// Military land units in the city or on their way to garrison it (while
/// attackers are wanted, defenders only). Wave 6B: in a city on a front or
/// in a seen enemy's reach, a unit outdated as a defender
/// (`defense::outdated`: a Warrior once Spearmen can be built) counts as
/// half, so the city builds a real defender and the old one leaves the
/// garrison for the reserve, where it is retired. So it does wherever the
/// units cost gold beyond the cities' free support: two Warriors cost as
/// much as two Spearmen. Elsewhere a Warrior is a first defender good
/// enough to let settlers and workers come first.
fn defenders(memory: &Memory, survey: &Survey, city: &OwnCity) -> usize {
    let plan = garrison_plan(memory, city.id);
    let offensive = offensive(memory);
    let exposed = survey.paying_units
        || survey.threatened(city.id)
        || survey
            .threat_of(city.id)
            .is_some_and(|threat| threat.front > 0);
    let best = best_defender(city).filter(|_| exposed);
    let (full, old) = survey
        .units
        .iter()
        .filter(|unit| is_land_military(unit.kind))
        .filter(|unit| !offensive || !campaigns::is_strike_kind(unit.kind))
        .filter(|unit| {
            (unit.x, unit.y) == (city.x, city.y)
                || plan.is_some_and(|plan| {
                    memory
                        .assignment(unit.id)
                        .is_some_and(|job| job.role == Role::Garrison && job.plan == Some(plan))
                })
        })
        .fold((0, 0), |(full, old), unit| {
            if defense::outdated(unit.kind, best) {
                (full, old + 1)
            } else {
                (full + 1, old)
            }
        });
    full + old / 2
}

/// Wave 5B: whether every defender standing in the city defends worse than
/// the best defender the city can build (none standing there counts as not
/// outdated: the garrison is then simply short).
fn outdated_garrison(survey: &Survey, city: &OwnCity) -> bool {
    let Some(best) = best_defender(city) else {
        return false;
    };
    survey
        .units
        .iter()
        .filter(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
        .map(|unit| unit.kind.stats().defense)
        .max()
        .is_some_and(|defense| defense < best.stats().defense)
}

/// A new unit adds to every turn of the anarchy bill. Reconsider a
/// just-started defender when a full garrison of stronger units already
/// stands here. This also covers units inherited from a city's default
/// queue, before the agent first chose its production.
pub(crate) fn surplus_before_revolt(memory: &Memory, survey: &Survey, city: &OwnCity) -> bool {
    if !memory.profile.planning.government_budget || memory.diplomacy.government_wanted.is_none() {
        return false;
    }
    let Production::Unit(kind) = city.production else {
        return false;
    };
    let Some(plan) = garrison_plan(memory, city.id) else {
        return false;
    };
    kind.requires_support()
        && defense::city_defender(kind)
        && !campaigns::is_strike_kind(kind)
        && !survey.threatened(city.id)
        && survey
            .state(city.id)
            .is_some_and(|s| s.shields_stored <= s.shield_surplus.max(0))
        && survey
            .units
            .iter()
            .filter(|u| {
                (u.x, u.y) == (city.x, city.y)
                    && defense::city_defender(u.kind)
                    && defense::outdated(kind, Some(u.kind))
                    && memory
                        .assignment(u.id)
                        .is_some_and(|a| a.role == Role::Garrison && a.plan == Some(plan))
            })
            .count()
            >= survey.need_of(city.id)
}

/// Whether the city has nobody standing in it.
pub(crate) fn unguarded(survey: &Survey, city: &OwnCity) -> bool {
    !survey
        .units
        .iter()
        .any(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
}

/// Wave 11 (E8, E9): while Sonata expands with no Settler alive or being
/// built, the city that can spare one and builds fastest switches to it, if
/// it stands guarded and out of a seen enemy's reach, its build is no
/// wonder and no defender its garrison still lacks, and the switch loses at
/// most `SETTLER_SWITCH_LOSS` shields. A build in progress is otherwise
/// kept until it completes, and in the wave-9 games cities expanding with
/// sites in reach often had no Settler under way for 8 to 16 turns.
pub(crate) fn settler_switch(memory: &Memory, survey: &Survey) -> Option<(CityId, Production)> {
    if memory.posture != Posture::Expand {
        return None;
    }
    let settling = survey.units.iter().any(|unit| is_settler(unit.kind))
        || survey
            .cities
            .iter()
            .any(|city| matches!(city.production, Production::Unit(kind) if is_settler(kind)));
    if settling {
        return None;
    }
    settler_options(memory, survey).best
}

/// Distinguish a city that can afford a Settler from a build we can actually
/// interrupt. Keep the original eligibility test for the expansion check.
#[derive(Default)]
pub(crate) struct SettlerOptions {
    pub(crate) able: usize,
    pub(crate) switchable: usize,
    pub(crate) on_wonders: usize,
    best: Option<(CityId, Production)>,
}

pub(crate) fn settler_options(memory: &Memory, survey: &Survey) -> SettlerOptions {
    let leaves = settler_leaves(memory, survey);
    let mut options = SettlerOptions::default();
    let mut fastest = None;
    for city in &survey.cities {
        let Some(kind) = cheapest_unit(city, is_settler) else {
            continue;
        };
        if survey.threatened(city.id)
            || !can_spare(survey, city, kind, leaves)
            || !citizens_free(memory, survey, city)
        {
            continue;
        }
        options.able += 1;
        if matches!(city.production, Production::Unit(u) if is_settler(u)) {
            continue;
        }
        if matches!(city.production, Production::Building(b)
            if matches!(builds::genus(b), Genus::Great | Genus::Small))
        {
            options.on_wonders += 1;
            continue;
        }
        let Some(state) = survey.state(city.id) else {
            continue;
        };
        if unguarded(survey, city)
            || survey
                .threat_of(city.id)
                .is_some_and(|threat| threat.front >= 2)
        {
            continue;
        }
        let loss = match city.production {
            Production::Unit(unit)
                if is_land_military(unit)
                    && defenders(memory, survey, city) < survey.need_of(city.id) =>
            {
                continue;
            }
            Production::Unit(_) => 0,
            Production::Building(_) => state.shields_stored / 2,
        };
        if loss <= memory.profile.expansion.settler_switch_loss {
            options.switchable += 1;
            let priority = (state.shield_surplus, std::cmp::Reverse(city.id.get()));
            if fastest.is_none_or(|best| priority > best) {
                fastest = Some(priority);
                options.best = Some((city.id, Production::Unit(kind)));
            }
        }
    }
    options
}

/// What the city should build for the plans (the skeleton's E9): the city's
/// first defender, a settler while expanding, an explorer, workers, the rest
/// of the garrison, then buildings by posture, then Coinage. Outside the
/// Expand posture the whole garrison comes first.
pub(crate) fn production_for(memory: &Memory, survey: &Survey, city: &OwnCity) -> Production {
    let building = |others: &dyn Fn(&OwnCity) -> bool| {
        survey
            .cities
            .iter()
            .filter(|other| other.id != city.id && others(other))
            .count()
    };
    let need = survey.need_of(city.id);
    let front = survey.threat_of(city.id).map_or(0, |threat| threat.front);
    // Wave 14: while a revolution is wanted (E10), no attackers for a
    // strike in peace: each would add a turn's gold to every turn of the
    // anarchy's bill, and in the wave-13 games the units grew faster than
    // the treasury could save for it.
    let saving = memory.diplomacy.government_wanted.is_some();
    // Wave 5B: a front city whose defenders are all weaker than the best it
    // can build counts one short, so a modern defender comes; the weakest
    // then leaves the garrison for the reserve.
    let have = defenders(memory, survey, city)
        .saturating_sub(usize::from(front > 0 && outdated_garrison(survey, city)));
    // While expanding, a city's first defender comes first and the rest of
    // its garrison after settlers, workers and an explorer; a city a seen
    // enemy could reach, or on the front of a rival at war with us or
    // preparing war (wave 5B), builds its whole garrison first (E7).
    let first = if memory.posture == Posture::Expand && !survey.threatened(city.id) && front < 2 {
        MIN_GARRISON
    } else {
        need
    };
    // Wave 5B: on the front of a rival at war with us or preparing war, a
    // city holding at least one defender builds City Walls before the rest
    // of its garrison (reserves move in meanwhile) and before settlers and
    // workers: they are cheap, cost no upkeep and add half to every land
    // defence.
    // Wave 6B: only once a defender stands in the city; an empty city
    // building walls was walked into in every case seen.
    // Wave 7B: not while an enemy at war with us is in reach of a city
    // short of defenders: E7's response then switches to a defender each
    // turn, and the two crossed categories every turn, halving the box.
    let walls = Production::Building(Building::CITY_WALLS);
    // Counted as E7's response counts: the defenders standing in the city.
    let standing = survey
        .units
        .iter()
        .filter(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
        .count();
    let war_short = standing < need
        && survey
            .threat_of(city.id)
            .is_some_and(|threat| threat.war_arrival.is_some());
    if front >= 2
        && have >= MIN_GARRISON
        && !war_short
        && !unguarded(survey, city)
        && city.build_choices.contains(&walls)
    {
        return walls;
    }
    if (have < first || war_short)
        && let Some(kind) = best_defender(city)
    {
        return Production::Unit(kind);
    }
    // Wave 8B: counter-air in a city an observed air threat touches (E18).
    if let Some(production) = air::counter_air(survey, city) {
        return production;
    }
    let settlers = survey
        .units
        .iter()
        .filter(|unit| is_settler(unit.kind))
        .count()
        + building(&|other| matches!(other.production, Production::Unit(kind) if is_settler(kind)));
    if memory.posture == Posture::Expand
        && settlers < 1 + survey.cities.len() / memory.profile.expansion.cities_per_extra_settler
        && let Some(kind) = cheapest_unit(city, is_settler)
        && can_spare(survey, city, kind, settler_leaves(memory, survey))
        && citizens_free(memory, survey, city)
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
        && survey.can_train(city.id, kind)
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
    // Wave 6B: a Worker costs a citizen; a city on a front or within an
    // enemy's reach keeps two, as the Workers it replaces there are the ones
    // captured, and a size-1 front city is the easiest to take.
    // Wave 13: so does a growing city (`growing`): Workers come from the
    // older cities.
    let keeps = if front > 0 || survey.threatened(city.id) || growing(memory, survey, city) {
        FRONT_WORKER_KEEPS
    } else {
        1
    };
    if workers < survey.cities.len()
        && memory.posture != Posture::Recover
        && let Some(kind) = cheapest_unit(city, is_worker)
        && can_spare(survey, city, kind, keeps)
        && citizens_free(memory, survey, city)
    {
        return Production::Unit(kind);
    }
    if have < need
        && let Some(kind) = best_defender(city)
    {
        return Production::Unit(kind);
    }
    // Wave 4A: in peace, the strike force a worthwhile target calls for,
    // from a city no seen enemy can reach and whose garrison is whole.
    if matches!(memory.posture, Posture::Build | Posture::Expand)
        && !saving
        && !survey.at_risk(city.id)
        && let Some(state) = survey.state(city.id)
        && let Some(kind) = campaigns::strike_unit(
            memory,
            &survey.cities,
            city,
            state.shield_surplus,
            state.shields_stored,
            true,
        )
        && survey.can_train(city.id, kind)
    {
        return Production::Unit(kind);
    }
    // Attackers a campaign target still needs (E5's launch margin), within
    // E9's affordability, from a city no seen enemy can reach.
    if memory.posture == Posture::War
        && !survey.threatened(city.id)
        && let Some(kind) =
            campaigns::wanted_attacker(memory, &survey.cities, city, survey.spare_gold)
        && survey.can_train(city.id, kind)
    {
        return Production::Unit(kind);
    }
    // Wave 10: transports and escorts an amphibious target still needs
    // (E20), within the same affordability.
    if memory.posture == Posture::War
        && !survey.threatened(city.id)
        && let Some(kind) = naval::wanted_ship(memory, &survey.cities, city, survey.spare_gold)
        && survey.can_train(city.id, kind)
    {
        return Production::Unit(kind);
    }
    // Wave 8B: bombers while a war gives them a use (E18).
    if let Some(production) = air::strike_aircraft(survey, city)
        && !matches!(production, Production::Unit(kind) if !survey.can_train(city.id, kind))
    {
        return production;
    }
    if memory.posture == Posture::War
        && have <= need
        && let Some(kind) = best_defender(city)
        && survey.can_train(city.id, kind)
    {
        return Production::Unit(kind);
    }
    if let Some(building) = building_for(memory, survey, city) {
        return Production::Building(building);
    }
    // A city that would make Coinage builds for the strike force instead,
    // beyond the share of cities (wave 4A): its shields have no other use.
    if matches!(memory.posture, Posture::Build | Posture::Expand)
        && !saving
        && !survey.at_risk(city.id)
        && let Some(state) = survey.state(city.id)
        && let Some(kind) = campaigns::strike_unit(
            memory,
            &survey.cities,
            city,
            state.shield_surplus,
            state.shields_stored,
            false,
        )
        && survey.can_train(city.id, kind)
    {
        return Production::Unit(kind);
    }
    Production::Building(Building::COINAGE)
}

/// E9 for buildings: the city's best building under the posture, its
/// upkeep within what the treasury can carry once the upkeep of buildings
/// under way elsewhere is counted. `None` leaves the city on Coinage.
fn building_for(memory: &Memory, survey: &Survey, city: &OwnCity) -> Option<Building> {
    let state = survey.state(city.id)?;
    let others = || survey.cities.iter().filter(|other| other.id != city.id);
    let pending_upkeep = survey.pending_upkeep(city.id, 0);
    let wonder_elsewhere = others().any(|other| {
        matches!(other.production, Production::Building(building)
            if builds::genus(building) == Genus::Great)
    });
    let empire = EmpireState {
        posture: memory.posture,
        rates: survey.rates,
        spare_gold: survey.spare_gold - pending_upkeep,
        wonder_allowed: !wonder_elsewhere
            && (memory.posture != Posture::Expand
                || survey.cities.len() >= memory.profile.expansion.wonder_min_cities),
        exposed: survey.need_of(city.id) > MIN_GARRISON,
        front: survey.threat_of(city.id).map_or(0, |threat| threat.front),
        outclassed: survey.outclassed,
    };
    builds::best_building(city, state, &empire)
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
        .filter(|plan| plan.expiry < Turn::new(turn))
        .map(|plan| Fault::PlanExpired {
            plan: plan.id.get(),
            expiry: plan.expiry.get(),
        });
    unassigned.chain(expired).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city(id: u32, production: Production) -> OwnCity {
        OwnCity {
            id: CityId::new(id),
            x: id as i32 * 4,
            y: 10,
            size: 3,
            production,
            build_choices: vec![Production::Unit(UnitKind::Warrior)],
        }
    }

    #[test]
    fn garrison_selection_is_stable_across_the_map_seam() {
        for (grid, x, expected) in [
            (Grid::wrapping(30, 40), 0, 1),
            (Grid::wrapping(30, 40), 10, 1),
            (Grid::default(), 0, 2),
        ] {
            let mut town = city(1, Production::Unit(UnitKind::Warrior));
            town.x = x;
            let guard = |id, x| OwnUnit {
                id: UnitId::new(id),
                kind: UnitKind::Spearman,
                x,
                y: 10,
                hp: 3,
                moves_left: 1,
                busy: false,
                uses_support: true,
                can_attack: true,
            };
            let near = guard(1, (x + 29) % 30);
            let far = guard(2, x + 3);
            let survey = Survey {
                grid,
                cities: vec![town],
                ..Survey::default()
            };
            let mut memory = Memory::default();
            plan_garrisons(&mut memory, &survey);
            fill_garrisons(&mut memory, &survey, &[&far, &near], |_| 1);
            assert_eq!(
                memory.assignment(UnitId::new(expected)).unwrap().role,
                Role::Garrison
            );
        }
    }

    #[test]
    fn large_empires_can_reinforce_and_open_a_campaign_in_either_city_order() {
        for count in [31, 32, 33, 35, MAX_GARRISONS as u32 + 1] {
            for reverse in [false, true] {
                let mut memory = Memory::default();
                for settler in 1..=4 {
                    let plan = memory
                        .open_plan(PlanKind::Settle, Goal::None, Turn::new(10))
                        .unwrap();
                    memory.enlist(UnitId::new(settler), plan);
                }
                let mut survey = Survey {
                    cities: (1..=count)
                        .map(|id| city(id, Production::Unit(UnitKind::Warrior)))
                        .collect(),
                    ..Survey::default()
                };
                if reverse {
                    survey.cities.reverse();
                }
                plan_garrisons(&mut memory, &survey);
                let target = CityId::new(count);
                survey.threats.push(CityThreat {
                    city: target,
                    threat: 1.0,
                    arrival: Some(1),
                    war_arrival: Some(1),
                    need: 1,
                    front: 1,
                    adjusted_garrison: false,
                });
                plan_garrisons(&mut memory, &survey);
                let plan = garrison_plan(&memory, target).unwrap();
                let guard = OwnUnit {
                    id: UnitId::new(5),
                    kind: UnitKind::Spearman,
                    x: count as i32 * 4 - 1,
                    y: 10,
                    hp: 3,
                    moves_left: 1,
                    busy: false,
                    uses_support: true,
                    can_attack: true,
                };
                fill_garrisons(&mut memory, &survey, &[&guard], |_| 1);
                let campaign = memory
                    .open_plan(
                        PlanKind::Campaign,
                        Goal::City(CityId::new(900)),
                        Turn::new(10),
                    )
                    .unwrap();
                let loaded = Memory::decode(&memory.encode()).unwrap();
                assert_eq!(loaded.assignment(guard.id).unwrap().plan, Some(plan));
                assert!(loaded.plan(campaign).is_some());
                assert_eq!(loaded.plans.len(), (count as usize).min(MAX_GARRISONS) + 5);
            }
        }
    }

    #[test]
    fn a_revolution_can_interrupt_only_a_new_surplus_defender() {
        use civcraft_sim::agent_api::Government;
        let city = city(1, Production::Unit(UnitKind::Warrior));
        let guard = OwnUnit {
            id: UnitId::new(3),
            kind: UnitKind::Spearman,
            x: city.x,
            y: city.y,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        };
        let mut survey = Survey {
            states: vec![(city.id, CityState::default())],
            units: vec![guard.clone()],
            ..Survey::default()
        };
        let mut memory = Memory::default();
        let local = memory
            .open_plan(PlanKind::Garrison, Goal::City(city.id), Turn::new(10))
            .unwrap();
        let other = memory
            .open_plan(
                PlanKind::Garrison,
                Goal::City(CityId::new(2)),
                Turn::new(10),
            )
            .unwrap();
        memory.assign(guard.id, Role::Garrison, Some(local));
        memory.diplomacy.government_wanted = Some(Government::MONARCHY);
        assert!(!surplus_before_revolt(&memory, &survey, &city));
        memory.profile.planning.government_budget = true;
        assert!(surplus_before_revolt(&memory, &survey, &city));
        memory.assign(guard.id, Role::Garrison, Some(other));
        assert!(!surplus_before_revolt(&memory, &survey, &city));
        memory.assign(guard.id, Role::Garrison, Some(local));
        survey.states[0].1.shields_stored = 5;
        assert!(!surplus_before_revolt(&memory, &survey, &city));
        survey.states[0].1.shields_stored = 0;
        survey.threats.push(CityThreat {
            city: city.id,
            threat: 0.5,
            arrival: Some(1),
            war_arrival: Some(1),
            need: 1,
            front: 1,
            adjusted_garrison: false,
        });
        assert!(!surplus_before_revolt(&memory, &survey, &city));
    }

    #[test]
    fn optional_units_compete_for_the_same_remaining_slot() {
        let mut survey = Survey {
            cities: vec![
                city(1, Production::Unit(UnitKind::Warrior)),
                city(2, Production::Building(Building::COINAGE)),
            ],
            support: Some(UnitSupport {
                free: Some(6),
                eligible: 5,
                price: 2,
            }),
            ..Survey::default()
        };
        let first = survey.cities[0].id;
        let second = survey.cities[1].id;
        assert!(survey.can_train(first, UnitKind::Warrior));
        assert!(!survey.can_train(second, UnitKind::Warrior));
        survey.spare_gold = 2;
        assert!(survey.can_train(second, UnitKind::Warrior));
        survey
            .cities
            .push(city(3, Production::Building(Building::LIBRARY)));
        let mut library_city = CityState::default();
        library_city.upkeep = vec![0; Building::all().count()];
        library_city.upkeep[Building::LIBRARY.0] = 1;
        survey.states.push((CityId::new(3), library_city));
        assert!(!survey.can_train(second, UnitKind::Warrior));
        survey.support = None;
        assert!(survey.can_train(second, UnitKind::Warrior));
    }

    #[test]
    fn an_emergency_defender_can_go_over_budget() {
        let city = city(1, Production::Building(Building::COINAGE));
        let survey = Survey {
            cities: vec![city.clone()],
            support: Some(UnitSupport {
                free: Some(0),
                eligible: 3,
                price: 2,
            }),
            spare_gold: -20,
            ..Survey::default()
        };
        assert!(!survey.can_train(city.id, UnitKind::Warrior));
        assert_eq!(
            production_for(&Memory::default(), &survey, &city),
            Production::Unit(UnitKind::Warrior)
        );
    }
}
