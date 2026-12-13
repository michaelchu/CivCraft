//! The plan layer: settling, defense, exploration and campaigns (the last
//! run by [`super::campaigns`]), each a plan that spans turns and ends by its
//! expiry; the jobs of every military unit; and what each city builds for
//! those plans.

use super::air;
use super::builds::{self, CityState, EmpireState, Genus};
use super::campaigns;
use super::constants::{
    BUILD_TAX_CAP, CITIES_PER_EXTRA_SETTLER, EXPIRY_SLACK, EXPLORE_BUILD_UNTIL, EXPLORERS,
    FRONT_WORKER_KEEPS, MIN_GARRISON, REVIEW_TURNS, SETTLER_LEAVES, SETTLER_LEAVES_FROM,
    SETTLER_SWITCH_LOSS,
};
use super::defense::{self, CityThreat};
use super::economy::{self, Ledger, capital, split};
use super::geometry::{Grid, distance};
use super::memory::{Goal, Memory, PlanKind, Posture, Role};
use super::naval;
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
    /// E9's view of each city, by city.
    pub(crate) states: Vec<(CityId, CityState)>,
    /// E15's gold forecast, the treasury, the rates and the tax E9 may count
    /// on for new upkeep.
    pub(crate) ledger: Ledger,
    pub(crate) treasury: i32,
    pub(crate) rates: [i32; 3],
    pub(crate) build_tax: i32,
    /// Wave 6B: a menacing rival out-attacks our best defender
    /// (`defense::outclassed`).
    pub(crate) outclassed: bool,
    /// Wave 6B: some units cost gold beyond the cities' free support.
    pub(crate) paying_units: bool,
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
            .filter_map(|city| Some((city.id, CityState::read(view, grid, city, capital)?)))
            .collect();
        let rates = view.rates();
        let max = view.max_rate();
        let build_tax = (0..=100 - rates[2])
            .rev()
            .step_by(10)
            .find(|&tax| split(rates[2], tax, max).is_some())
            .unwrap_or(0)
            .min(BUILD_TAX_CAP);
        Self {
            turn: view.turn(),
            cities,
            units,
            threats,
            frontier,
            states,
            ledger: Ledger::new(view),
            treasury: view.treasury(),
            rates,
            build_tax,
            outclassed: defense::outclassed(view, memory).is_some(),
            paying_units: economy::unit_gold(view, view.government()) > 0,
            air,
        }
    }

    /// E9's affordability: gold per turn left for new upkeep at the tax E9
    /// may count on, beyond the reserve's need.
    fn spare_gold(&self, residual: i32) -> i32 {
        self.ledger.net(self.build_tax, residual)
            - self.ledger.reserve_need(self.treasury, residual).max(0)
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
                plan.expiry = survey.turn + REVIEW_TURNS;
            }
        } else {
            memory.close_plan(id);
        }
    }
    assign_military(memory, survey);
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
/// known, a one-turn plan to walk towards unknown land. `refused` is a site
/// the game would not let it found on (a border or a city it cannot see),
/// kept clear like a site taken.
pub(crate) fn plan_settler(
    view: &SeatView<'_>,
    memory: &mut Memory,
    settler: &OwnUnit,
    refused: Option<(i32, i32)>,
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
        .chain(refused)
        .collect();
    let turn = view.turn();
    let (goal, expiry) = match choose_site(view, memory, settler, &taken) {
        Some(((x, y), travel)) => (Goal::Tile(x, y), turn + travel + EXPIRY_SLACK),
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
                    .is_some_and(|job| job.role == Role::Garrison && job.plan == plan)
            })
            .collect();
        // The nearest stay, the better defender first among equals; while
        // attackers are wanted (wave 4A), they leave first.
        let offensive = offensive(memory);
        members.sort_by_key(|unit| {
            (
                distance((unit.x, unit.y), (city.x, city.y)),
                offensive && campaigns::is_strike_kind(unit.kind),
                -unit.kind.stats().defense,
                unit.id,
            )
        });
        for surplus in members.iter().skip(survey.need_of(city.id)) {
            memory.assign(surplus.id, Role::Reserve, 0);
        }
        // While attackers are wanted, a city no seen enemy can reach gives
        // its attackers back and builds its own defenders.
        if offensive && !survey.threatened(city.id) {
            for member in &members {
                if campaigns::is_strike_kind(member.kind) {
                    memory.assign(member.id, Role::Reserve, 0);
                }
            }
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
                    let steps = distance((unit.x, unit.y), (city.x, city.y));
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
    let food = state.food_stored + state.food_surplus.max(0) * turns;
    let grown = if state.food_box > 0 {
        food / state.food_box
    } else {
        0
    };
    city.size + grown >= stats.pop_cost + leaves
}

/// Whether attackers are wanted for a strike force in peace that the
/// treasury carries in full: they then hold garrisons only under threat, and
/// do not count as a city's defenders when it chooses what to build (wave
/// 4A). A force we cannot yet pay for leaves the garrisons as they are, and
/// at war they keep their usual rules.
fn offensive(memory: &Memory) -> bool {
    memory
        .strike
        .is_some_and(|note| !note.outmatched && note.wanted <= note.afford)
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
                        .is_some_and(|job| job.role == Role::Garrison && job.plan == plan)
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

/// Whether the city's garrison is short with nobody standing in it: the
/// one case a build in progress is changed for.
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
    let leaves = if survey.cities.len() < SETTLER_LEAVES_FROM {
        1
    } else {
        SETTLER_LEAVES
    };
    survey
        .cities
        .iter()
        .filter(|city| !survey.threatened(city.id) && !unguarded(survey, city))
        .filter(|city| {
            survey
                .threat_of(city.id)
                .is_none_or(|threat| threat.front < 2)
        })
        .filter_map(|city| {
            let state = survey.state(city.id)?;
            let loss = match city.production {
                Production::Unit(kind)
                    if is_land_military(kind)
                        && defenders(memory, survey, city) < survey.need_of(city.id) =>
                {
                    return None;
                }
                Production::Unit(_) => 0,
                Production::Building(building) => {
                    if matches!(builds::genus(building), Genus::Great | Genus::Small) {
                        return None;
                    }
                    state.shields_stored / 2
                }
            };
            let kind = cheapest_unit(city, is_settler)?;
            (loss <= SETTLER_SWITCH_LOSS && can_spare(survey, city, kind, leaves)).then_some((
                state.shield_surplus,
                city.id,
                kind,
            ))
        })
        .max_by_key(|&(shields, id, _)| (shields, std::cmp::Reverse(id.get())))
        .map(|(_, id, kind)| (id, Production::Unit(kind)))
}

/// Wave 11: the cities out of a seen enemy's reach that could build a
/// Settler now and still keep the citizens E9 leaves them (the founding
/// check's `able`).
pub(crate) fn settler_able(survey: &Survey) -> usize {
    let leaves = if survey.cities.len() < SETTLER_LEAVES_FROM {
        1
    } else {
        SETTLER_LEAVES
    };
    survey
        .cities
        .iter()
        .filter(|city| !survey.threatened(city.id))
        .filter(|city| {
            cheapest_unit(city, is_settler)
                .is_some_and(|kind| can_spare(survey, city, kind, leaves))
        })
        .count()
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
        && settlers < 1 + survey.cities.len() / CITIES_PER_EXTRA_SETTLER
        && let Some(kind) = cheapest_unit(city, is_settler)
        && can_spare(
            survey,
            city,
            kind,
            if survey.cities.len() < SETTLER_LEAVES_FROM {
                1
            } else {
                SETTLER_LEAVES
            },
        )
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
    // Wave 6B: a Worker costs a citizen; a city on a front or within an
    // enemy's reach keeps two, as the Workers it replaces there are the ones
    // captured, and a size-1 front city is the easiest to take.
    let keeps = if front > 0 || survey.threatened(city.id) {
        FRONT_WORKER_KEEPS
    } else {
        1
    };
    if workers < survey.cities.len()
        && memory.posture != Posture::Recover
        && let Some(kind) = cheapest_unit(city, is_worker)
        && can_spare(survey, city, kind, keeps)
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
        && !survey.threatened(city.id)
        && let Some(state) = survey.state(city.id)
        && let Some(kind) = campaigns::strike_unit(
            memory,
            &survey.cities,
            city,
            state.shield_surplus,
            state.shields_stored,
            true,
        )
    {
        return Production::Unit(kind);
    }
    // Attackers a campaign target still needs (E5's launch margin), within
    // E9's affordability, from a city no seen enemy can reach.
    if memory.posture == Posture::War
        && !survey.threatened(city.id)
        && let Some(kind) = campaigns::wanted_attacker(
            memory,
            &survey.cities,
            city,
            survey.spare_gold(memory.economy.gold_residual),
        )
    {
        return Production::Unit(kind);
    }
    // Wave 10: transports and escorts an amphibious target still needs
    // (E20), within the same affordability.
    if memory.posture == Posture::War
        && !survey.threatened(city.id)
        && let Some(kind) = naval::wanted_ship(
            memory,
            &survey.cities,
            city,
            survey.spare_gold(memory.economy.gold_residual),
        )
    {
        return Production::Unit(kind);
    }
    // Wave 8B: bombers while a war gives them a use (E18).
    if let Some(production) = air::strike_aircraft(survey, city) {
        return production;
    }
    if memory.posture == Posture::War
        && have <= need
        && let Some(kind) = best_defender(city)
    {
        return Production::Unit(kind);
    }
    if let Some(building) = building_for(memory, survey, city) {
        return Production::Building(building);
    }
    // A city that would make Coinage builds for the strike force instead,
    // beyond the share of cities (wave 4A): its shields have no other use.
    if matches!(memory.posture, Posture::Build | Posture::Expand)
        && !survey.threatened(city.id)
        && let Some(state) = survey.state(city.id)
        && let Some(kind) = campaigns::strike_unit(
            memory,
            &survey.cities,
            city,
            state.shield_surplus,
            state.shields_stored,
            false,
        )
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
    let pending_upkeep: i32 = others()
        .filter_map(|other| match other.production {
            Production::Building(building) => Some(building.data().upkeep.max(0)),
            Production::Unit(_) => None,
        })
        .sum();
    let wonder_elsewhere = others().any(|other| {
        matches!(other.production, Production::Building(building)
            if builds::genus(building) == Genus::Great)
    });
    let empire = EmpireState {
        posture: memory.posture,
        rates: survey.rates,
        spare_gold: survey.spare_gold(memory.economy.gold_residual) - pending_upkeep,
        wonder_elsewhere,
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
        .filter(|plan| plan.expiry < turn)
        .map(|plan| Fault::PlanExpired {
            plan: plan.id,
            expiry: plan.expiry,
        });
    unassigned.chain(expired).collect()
}
