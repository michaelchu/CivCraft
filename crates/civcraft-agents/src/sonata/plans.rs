//! The plan layer: settling, defense, exploration and campaigns (the last
//! run by [`super::campaigns`]), each a plan that spans turns and ends by its
//! expiry; the jobs of every military unit; and what each city builds for
//! those plans.

mod allocation;

use allocation::{Bid, Orders};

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
    allocation: Option<allocation::Allocation>,
    /// A between-turn prompt can precede the next strategic review.
    peace_restored: bool,
    investment: economy::investment::Forecast,
    replacements: (usize, usize),
    replacement_fronts: Vec<CityId>,
    delivery: Option<campaigns::Delivery>,
    assault_target: Option<(i32, i32)>,
    pub(crate) grid: Grid,
    pub(crate) turn: u32,
    pub(crate) cities: Vec<OwnCity>,
    pub(crate) units: Vec<OwnUnit>,
    /// Each city's threat and the defenders it keeps (E7).
    pub(crate) threats: Vec<CityThreat>,
    /// Known land borders unknown land near us.
    pub(crate) frontier: bool,
    sea_frontier: Option<(CityId, UnitSupport)>,
    /// E9's view of each city, by city.
    pub(crate) states: Vec<(CityId, CityState)>,
    /// New recurring costs that the current budget can cover.
    pub(crate) spare_gold: i32,
    /// Additional recurring costs during active mobilization.
    pub(crate) campaign_room: i32,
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
        let sea_frontier = if memory.director.enabled {
            naval::exploration::needed(view, &units, &cities, memory)
        } else {
            naval::exploration_needed(view, &units, &cities)
        };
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
        let war_posture = memory.posture == Posture::War;
        let fighting = war_posture
            && (memory.director.enabled || memory.campaigns.demand.is_some())
            && super::strategy::at_war(view);
        let mobilizing = fighting && memory.campaigns.demand.is_some();
        // Production prompts between turns can already see completed units
        // or a peace treaty before the next strategic observation.
        let replacements = if replacing(memory) && super::strategy::at_war(view) {
            let outstanding = |slot: usize, demand: usize, matches: &dyn Fn(UnitKind) -> bool| {
                let observed = usize::from(memory.wartime.history[0][slot]);
                let now = units.iter().filter(|u| matches(u.kind)).count();
                demand.saturating_sub(now.saturating_sub(observed))
            };
            (
                outstanding(0, memory.wartime.replacements, &|kind| {
                    campaigns::can_assault(kind, memory.director.enabled)
                }),
                outstanding(1, memory.wartime.siege, &campaigns::is_siege),
            )
        } else {
            (0, 0)
        };
        // A casualty can also be the campaign's missing attacker. Never
        // raise a second army from the same loss. Without an objective,
        // replace losses only on land shared with a known active front.
        let replacement_fronts = if memory.director.enabled && replacements != (0, 0) && !mobilizing
        {
            let land = campaigns::Land::new(view);
            let mut fronts: Vec<_> = view
                .known_cities()
                .iter()
                .filter(|c| campaigns::at_war_with(view, c.owner))
                .map(|c| land.component((c.x, c.y)))
                .collect();
            fronts.extend(
                cities
                    .iter()
                    .filter(|c| {
                        threats
                            .iter()
                            .any(|t| t.city == c.id && t.war_arrival.is_some())
                    })
                    .map(|c| land.component((c.x, c.y))),
            );
            cities
                .iter()
                .filter(|c| {
                    let component = land.component((c.x, c.y));
                    component != 0 && fronts.contains(&component)
                })
                .map(|c| c.id)
                .collect()
        } else {
            Vec::new()
        };
        // Once the army is ready, the only remaining campaign expense
        // may be a transport. Keep the war budget available for that hull.
        let need_lift = fighting && memory.director.enabled && memory.naval.transports > 0;
        let campaign_room = if mobilizing || need_lift {
            economy::campaign_room(
                view,
                memory,
                memory.city_lost || !memory.home_guard.is_empty(),
            )
        } else {
            0
        };
        let mut survey = Self {
            allocation: None,
            replacement_fronts,
            delivery: campaigns::Delivery::read(view, memory, &cities, &units),
            peace_restored: memory.director.enabled && war_posture && !fighting,
            assault_target: memory.campaigns.demand.and_then(|(id, _)| {
                view.known_cities()
                    .into_iter()
                    .find(|c| c.id == id)
                    .filter(|c| !memory.director.enabled || campaigns::at_war_with(view, c.owner))
                    .map(|c| (c.x, c.y))
            }),
            grid: Grid::new(view),
            turn: view.turn(),
            cities,
            units,
            threats,
            frontier,
            sea_frontier: sea_frontier.map(|id| (id, slots)),
            states,
            spare_gold: economy::spare_gold(view, memory),
            investment: economy::investment::forecast(view, memory),
            rates,
            outclassed: defense::outclassed(view, memory).is_some(),
            paying_units: slots.gold_with(0) > 0,
            campaign_room,
            replacements,
            support: (memory.director.enabled
                || mobilizing
                || replacements != (0, 0)
                || memory.profile.planning.government_budget)
                .then_some(slots),
            air,
        };
        survey.allocate(memory);
        survey
    }

    pub(super) fn delivery_report(&self, memory: &Memory) -> Option<String> {
        self.delivery.as_ref()?.report(memory, &self.cities)
    }

    pub(super) fn state(&self, city: CityId) -> Option<&CityState> {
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
        self.queue_cost(&self.cities, self.support, city, extra)
    }

    fn queue_cost(
        &self,
        cities: &[OwnCity],
        support: Option<UnitSupport>,
        city: CityId,
        extra: i32,
    ) -> i32 {
        let mut buildings = 0;
        let mut units = extra;
        for other in cities.iter().filter(|other| other.id != city) {
            match other.production {
                Production::Building(building) => {
                    buildings += self
                        .state(other.id)
                        .map_or(0, |state| state.upkeep(building));
                }
                Production::Unit(kind) if support.is_some() && kind.requires_support() => {
                    units += 1
                }
                _ => {}
            }
        }
        buildings + support.map_or(0, |s| s.gold_with(units) - s.gold_with(0))
    }

    /// The proposed order replaces this city's queue. Only a paid
    /// increment needs normal-rate income beyond the other commitments.
    fn reserve_funded(
        &self,
        cities: &[OwnCity],
        slots: UnitSupport,
        city: CityId,
        kind: UnitKind,
    ) -> bool {
        self.order_funded(cities, slots, city, kind, true)
    }

    // A reserved colony party has a specific voyage. It must still clear
    // the ordinary government support and investment floor.
    fn voyage_funded(&self, city: CityId, kind: UnitKind) -> bool {
        self.support
            .is_some_and(|slots| self.order_funded(&self.cities, slots, city, kind, false))
    }

    /// The first transport for waiting soldiers may use the same limited
    /// campaign funds as their recruitment. A second hull, a fleet scout
    /// or a speculative build still needs ordinary recurring income.
    fn funds_wartime_ship(&self, memory: &Memory, city: &OwnCity, kind: UnitKind) -> bool {
        if self.can_train(city.id, kind) {
            return true;
        }
        memory.director.enabled
            && memory.posture == Posture::War
            && !self.peace_restored
            && !memory.director.crisis
            && !memory.director.recovering
            && !memory.relief_due
            && !self.at_risk(city.id)
            && memory.naval.transports > 0
            && memory.campaigns.demand.is_none()
            && naval::is_transport(kind)
            && !self.units.iter().any(|u| naval::is_transport(u.kind))
            && !self.cities.iter().any(|c| {
                c.id != city.id
                    && matches!(c.production, Production::Unit(k) if naval::is_transport(k))
            })
            && self.pending_upkeep(city.id, 1) <= self.campaign_room
            && campaigns::free_force(self.grid, memory, &self.units, false)
                .iter()
                .any(|u| {
                    (u.x, u.y) == (city.x, city.y)
                        && campaigns::can_assault(u.kind, true)
                        && kind.can_carry(u.kind)
                })
    }

    fn order_funded(
        &self,
        cities: &[OwnCity],
        slots: UnitSupport,
        city: CityId,
        kind: UnitKind,
        discretionary: bool,
    ) -> bool {
        if !kind.requires_support() {
            return true;
        }
        let other = self.queue_cost(cities, Some(slots), city, 0);
        let total = self.queue_cost(cities, Some(slots), city, 1);
        total == other
            || (total <= self.investment.floor.min(self.spare_gold)
                && (!discretionary
                    || !is_land_military(kind)
                    || self.investment.permits_troops(total))
                && self.allocation.is_none_or(|a| total <= a.support_room))
    }

    /// A field reserve can cover one nearby city. Leave all city-based
    /// troops in place and let the existing relief planner issue moves.
    fn covered_by_reserve(
        &self,
        view: &SeatView<'_>,
        memory: &Memory,
        city: &OwnCity,
        kind: UnitKind,
    ) -> bool {
        let Some(state) = self.state(city.id) else {
            return false;
        };
        let build =
            1 + (kind.stats().cost - state.shields_stored - 1).max(0) / state.shield_surplus.max(1);
        let deadline = self
            .threat_of(city.id)
            .and_then(|t| t.war_arrival)
            .map_or(build, |eta| build.min(eta - 1));
        self.units.iter().any(|unit| {
            if unit.busy
                || naval::reserved(memory, unit.id)
                || campaigns::is_strike_kind(unit.kind)
                || !defense::city_defender(unit.kind)
                || unit.kind.stats().defense < kind.stats().defense
                || !memory.assignment(unit.id).is_some_and(|a| {
                    a.role == Role::Reserve && a.status == super::memory::Status::Idle
                })
                || view.transport_of(unit.id).is_some()
            {
                return false;
            }
            let pos = (unit.x, unit.y);
            // Match tactics::reserve's destination, including its tie break.
            let nearest = self
                .cities
                .iter()
                .min_by_key(|c| (self.grid.distance(pos, (c.x, c.y)), c.id));
            nearest.is_some_and(|c| c.id == city.id && pos != (c.x, c.y))
                && arrives_before_need(
                    view.travel_turns_next_turn(unit.id, city.x, city.y),
                    deadline,
                )
        })
    }

    fn workshop(&self, city: &OwnCity) -> campaigns::Workshop {
        let state = self.state(city.id);
        campaigns::Workshop {
            shields: state.map_or(0, |s| s.shield_surplus),
            stored: state.map_or(0, |s| s.shields_stored),
            distance: self
                .delivery
                .as_ref()
                .filter(|d| d.remaining.is_none())
                .map(|d| d.staging)
                .or(self.assault_target)
                .map_or(0, |target| self.grid.distance((city.x, city.y), target)),
        }
    }

    pub(super) fn strike_trace(&self, city: &OwnCity, production: Production) -> Option<String> {
        let Production::Unit(kind) = production else {
            return None;
        };
        let directed = self.allocation.is_some();
        (self.assault_target.is_some() && campaigns::can_assault(kind, directed))
            .then(|| self.workshop(city).trace(city, kind, directed))
    }

    /// A campaign need and a recent casualty can refer to the same unit.
    /// Both read the same queues. Never turn a loss into a second free slot
    /// or borrow from the emergency science allowance to replace it.
    fn replacement_order(&self, memory: &Memory, city: &OwnCity) -> Result<UnitKind, &'static str> {
        let slots = self.support.ok_or("support")?;
        if !replacing(memory) || memory.diplomacy.government_wanted.is_some() {
            return Err("posture");
        }
        // Do not let front preparation switch a defensive queue to a
        // replacement just because an attacker can also defend a city.
        if self.threatened(city.id) || self.at_risk(city.id) {
            return Err("threat");
        }
        if memory.director.enabled
            && (memory.campaigns.demand.is_some() || !self.replacement_fronts.contains(&city.id))
        {
            return Err("no_local_front");
        }
        let mut workshop = self.workshop(city);
        // Rebuild the field force independently of any distant invasion.
        workshop.distance = 0;
        let limit = memory.profile.campaign.strike_max_build_turns;
        let kind = campaigns::wanted_kind(
            &self.cities,
            city,
            self.replacements.0,
            self.replacements.1,
            workshop,
            limit,
            memory.director.enabled,
        )
        .ok_or("queued_or_unavailable")?;
        let kind = workshop.prefer_signature(city, memory, kind, limit);
        if workshop.eta(kind) > limit {
            return Err("slow");
        }
        if !self.reserve_funded(&self.cities, slots, city.id, kind) {
            return Err("upkeep");
        }
        Ok(kind)
    }

    /// Price the whole queue at this government's actual support rate.
    /// A free slot is still usable when there is no new recurring income.
    fn campaign_order(&self, memory: &Memory, city: &OwnCity) -> Result<UnitKind, &'static str> {
        if memory.posture != Posture::War || self.peace_restored || self.support.is_none() {
            return Err("posture");
        }
        if memory.director.enabled
            && memory.campaigns.demand.is_some()
            && self.assault_target.is_none()
        {
            return Err("target_lost");
        }
        if memory.director.enabled && memory.director.crisis {
            return Err("crisis");
        }
        if self.threatened(city.id) {
            return Err("threat");
        }
        let kind = campaigns::attacker_order(
            memory,
            &self.cities,
            city,
            self.workshop(city),
            self.delivery.as_ref(),
        )?;
        if kind.requires_support() {
            let cost = self.pending_upkeep(city.id, 1);
            if cost > self.campaign_room
                && (!memory.director.enabled || cost > self.pending_upkeep(city.id, 0))
            {
                return Err("upkeep");
            }
        }
        if self
            .state(city.id)
            .is_some_and(|state| state.shield_surplus <= 0)
        {
            return Err("no_shields");
        }
        Ok(kind)
    }

    /// A turn of construction and a turn of travel both delay arrival.
    /// Sort indices only so all later decisions see earlier accepted orders.
    pub(super) fn production_order(&self, memory: &Memory) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.cities.len()).collect();
        if memory.director.enabled {
            order.sort_by_cached_key(|&i| self.priority(memory, &self.cities[i]));
        } else if self.assault_target.is_some() {
            order.sort_by_cached_key(|&i| {
                let city = &self.cities[i];
                let workshop = self.workshop(city);
                campaigns::attacker_order(
                    memory,
                    &self.cities,
                    city,
                    workshop,
                    self.delivery.as_ref(),
                )
                .map_or(i32::MAX, |kind| workshop.eta(kind))
            });
        } else if self.replacements != (0, 0) {
            order.sort_by_cached_key(|&i| {
                let city = &self.cities[i];
                self.replacement_order(memory, city)
                    .map_or(i32::MAX, |kind| self.workshop(city).eta(kind))
            });
        }
        order
    }

    pub(super) fn can_train(&self, city: CityId, kind: UnitKind) -> bool {
        if self.allocation.is_some()
            && let Some(slots) = self.support
        {
            return self.reserve_funded(&self.cities, slots, city, kind);
        }
        self.support.is_none()
            || !kind.requires_support()
            || self.pending_upkeep(city, 1) <= self.spare_gold.max(0)
    }
}

fn arrives_before_need(eta: Option<i32>, deadline: i32) -> bool {
    eta.is_some_and(|turns| turns >= 0 && turns <= deadline)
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
    memory.relief_due = relief_due(memory, survey);
}

/// A frontier watch alone should not prevent operations. A visible enemy
/// at war with us and a shortfall at that same city take priority.
fn relief_due(memory: &Memory, survey: &Survey) -> bool {
    survey.threats.iter().any(|threat| {
        threat.war_arrival.is_some()
            && survey.cities.iter().any(|city| {
                city.id == threat.city
                    && memory
                        .home_guard
                        .iter()
                        .any(|guard| guard.tile == (city.x, city.y))
            })
    })
}

fn plan_settlers(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    for settler in survey.units.iter().filter(|unit| is_settler(unit.kind)) {
        if naval::reserved(memory, settler.id)
            || (memory.director.enabled && view.transport_of(settler.id).is_some())
        {
            continue;
        }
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
        .filter(|unit| !naval::reserved(memory, unit.id))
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
        // The legacy plan exchanges attackers for defensive recruits in
        // calm cities. Direction only releases the actual surplus above.
        if !memory.director.enabled && offensive && !survey.threatened(city.id) {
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
    if survey.frontier
        && garrisons_full
        && !survey.cities.is_empty()
        && explorers < EXPLORERS
        && (!memory.director.enabled || !memory.director.crisis)
    {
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
                let speed = if memory.director.enabled {
                    campaigns::scout_value(unit.kind)
                } else {
                    stats.moves
                };
                (speed, -stats.defense, std::cmp::Reverse(unit.id))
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
                .filter(|unit| {
                    spare_attackers
                        || !campaigns::is_strike_kind(unit.kind)
                        || (memory.director.enabled
                            && unit.kind.stats().defense >= unit.kind.stats().attack)
                })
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
                    let attacker = offensive
                        && arrival.is_none()
                        && campaigns::can_assault(unit.kind, memory.director.enabled);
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
fn explorer(city: &OwnCity, directed: bool) -> Option<UnitKind> {
    best_unit(city, |kind| {
        let stats = kind.stats();
        is_land_military(kind).then_some((
            if directed {
                campaigns::scout_value(kind)
            } else {
                stats.moves
            },
            -stats.cost,
        ))
    })
}

pub(super) fn cheapest_unit(city: &OwnCity, wanted: impl Fn(UnitKind) -> bool) -> Option<UnitKind> {
    best_unit(city, |kind| wanted(kind).then_some((0, -kind.stats().cost)))
}

/// Whether the city can pay `kind`'s citizens without stalling: by the
/// time its shields finish the unit, the city (growing at its food surplus)
/// keeps at least `leaves` citizens once it has paid.
pub(super) fn can_spare(survey: &Survey, city: &OwnCity, kind: UnitKind, leaves: i32) -> bool {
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
pub(super) fn settler_leaves(memory: &Memory, survey: &Survey) -> i32 {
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
        .filter(|unit| {
            if memory.director.enabled {
                // A request for attackers is not a departure order. As in
                // fill_garrisons, a dual-purpose local reserve can defend
                // until assigned to a campaign, voyage or another post.
                let stats = unit.kind.stats();
                return defense::holds_city(memory, unit, city, plan)
                    && (!offensive
                        || stats.defense >= stats.attack
                        || memory
                            .assignment(unit.id)
                            .is_none_or(|job| job.role == Role::Garrison));
            }
            let here = (unit.x, unit.y) == (city.x, city.y);
            let assigned = plan.is_some_and(|plan| {
                memory
                    .assignment(unit.id)
                    .is_some_and(|job| job.role == Role::Garrison && job.plan == Some(plan))
            });
            (!offensive || !campaigns::is_strike_kind(unit.kind)) && (here || assigned)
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
            || (memory.director.enabled
                && (memory.director.crisis || !survey.can_train(city.id, kind)))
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
            let factory =
                memory.director.enabled && survey.specialty(city.id) == builds::Specialty::Settlers;
            // Prefer a city that regrows the citizens in a close race.
            let bonus = if factory {
                state.food_surplus.clamp(0, 3)
            } else {
                0
            };
            let priority = (
                state.shield_surplus + bonus,
                std::cmp::Reverse(city.id.get()),
            );
            if fastest.is_none_or(|best| priority > best) {
                fastest = Some(priority);
                options.best = Some((city.id, Production::Unit(kind)));
            }
        }
    }
    options
}

/// Keep the reason with the branch that actually selected the queue.
pub(super) fn production_request(
    view: &SeatView<'_>,
    memory: &Memory,
    survey: &Survey,
    city: &OwnCity,
) -> (Production, &'static str, &'static str) {
    let mut reserve = "unused";
    let ready = survey
        .threat_of(city.id)
        .and_then(|t| t.war_arrival)
        .filter(|_| memory.profile.planning.timely_relief)
        .map(|arrival| defense::ready_garrison(view, memory, &survey.units, city, arrival));
    let (order, role) = select_production(memory, survey, city, ready, |kind| {
        // Front preparation can run after earlier cities changed orders.
        reserve = if !survey.reserve_funded(&view.cities(), economy::support(view), city.id, kind) {
            "cost"
        } else if survey.covered_by_reserve(view, memory, city, kind) {
            "covered"
        } else {
            return true;
        };
        false
    });
    // A signature unit can win a Golden Age in a real war. Prefer it
    // only within a funded assault order, with no slower delivery,
    // weaker attack, extra support or change to the required role.
    let order = if let Production::Unit(chosen) = order
        && matches!(role, "campaign" | "strike" | "replacement")
        && !memory.director.enabled
        && campaigns::is_strike_kind(chosen)
        && let Some((unique, _, true)) = view.signature_unit()
        && chosen != unique
        && campaigns::is_strike_kind(unique)
        && city.build_choices.contains(&Production::Unit(unique))
        && unique.stats().cost <= chosen.stats().cost
        && unique.stats().attack >= chosen.stats().attack
        && unique.stats().defense >= chosen.stats().defense
        && unique.stats().moves >= chosen.stats().moves
        && (!unique.requires_support() || chosen.requires_support())
        && super::strategy::at_war(view)
    {
        Production::Unit(unique)
    } else {
        order
    };
    (
        order,
        role,
        if role == "reserve" { "funded" } else { reserve },
    )
}

fn replacing(memory: &Memory) -> bool {
    memory.profile.planning.wartime
        && matches!(memory.posture, Posture::War | Posture::Recover)
        && (memory.wartime.replacements > 0 || memory.wartime.siege > 0)
}

fn select_production(
    memory: &Memory,
    survey: &Survey,
    city: &OwnCity,
    ready: Option<usize>,
    allow_reserve: impl FnOnce(UnitKind) -> bool,
) -> (Production, &'static str) {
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
        .min(ready.unwrap_or(usize::MAX))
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
    // With dispatch enabled, count timely relief just as the rush pass does.
    let standing = ready.unwrap_or_else(|| {
        let plan = garrison_plan(memory, city.id);
        survey
            .units
            .iter()
            .filter(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
            .filter(|unit| {
                !memory.director.enabled || defense::holds_city(memory, unit, city, plan)
            })
            .count()
    });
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
        return (walls, "walls");
    }
    let defender = || {
        campaigns::defender_for(
            city,
            memory.director.enabled,
            war_short || have == 0 || survey.at_risk(city.id) || survey.threatened(city.id),
            survey.state(city.id).map_or(0, |s| s.shield_surplus),
        )
    };
    if (have < first || war_short)
        && let Some(kind) = defender()
    {
        return (
            Production::Unit(kind),
            if war_short { "emergency" } else { "garrison" },
        );
    }
    // Wave 8B: counter-air in a city an observed air threat touches (E18).
    if let Some(production) = air::counter_air(survey, city) {
        return (production, "counter_air");
    }
    let mut orders = Orders::new(memory, survey, city);
    let settlers = survey
        .units
        .iter()
        .filter(|unit| is_settler(unit.kind))
        .count()
        + building(&|other| matches!(other.production, Production::Unit(kind) if is_settler(kind)));
    if memory.posture == Posture::Expand
        && (!memory.director.enabled || !memory.director.crisis)
        && settlers < 1 + survey.cities.len() / memory.profile.expansion.cities_per_extra_settler
        && let Some(kind) = cheapest_unit(city, is_settler)
        && can_spare(survey, city, kind, settler_leaves(memory, survey))
        && citizens_free(memory, survey, city)
        && (!memory.director.enabled || survey.can_train(city.id, kind))
        && let Some(pick) = orders.consider(Bid::Settler(kind))
    {
        return pick;
    }
    let explorers = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Explore)
        .map(|plan| plan.units.len())
        .sum::<usize>();
    let spare = survey.units.iter().any(|unit| {
        is_land_military(unit.kind)
            && !naval::reserved(memory, unit.id)
            && memory
                .assignment(unit.id)
                .is_some_and(|job| job.role == Role::Reserve)
    });
    if survey.frontier
        && survey.turn < EXPLORE_BUILD_UNTIL
        && explorers < EXPLORERS
        && !spare
        && let Some(kind) = explorer(city, memory.director.enabled)
        && survey.can_train(city.id, kind)
        && building(&|other| other.production == Production::Unit(kind)) == 0
        && let Some(pick) = orders.consider(Bid::Explore(kind))
    {
        return pick;
    }
    // Emergency defense, walls and counter-air already had first call.
    // A complete garrison can send campaign reinforcements before growing
    // its workforce or ordering another optional defender.
    if have >= need
        && let Ok(kind) = survey.campaign_order(memory, city)
        && let Some(pick) = orders.consider(Bid::Campaign(kind))
    {
        return pick;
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
    if workers < survey.worker_target()
        && memory.posture != Posture::Recover
        && (!memory.director.enabled || !survey.at_risk(city.id))
        && let Some(kind) = cheapest_unit(city, is_worker)
        && can_spare(survey, city, kind, keeps)
        && citizens_free(memory, survey, city)
        && (!memory.director.enabled || survey.can_train(city.id, kind))
        && let Some(pick) = orders.consider(Bid::Worker(kind))
    {
        return pick;
    }
    if have < need
        && let Some(kind) = defender()
        && let Some(pick) = orders.consider(Bid::Garrison(kind))
    {
        return pick;
    }
    // Wave 4A: in peace, the strike force a worthwhile target calls for,
    // from a city no seen enemy can reach and whose garrison is whole.
    if matches!(memory.posture, Posture::Build | Posture::Expand)
        && !saving
        && !survey.at_risk(city.id)
        && (!memory.director.enabled || (have >= need && !survey.threatened(city.id)))
        && let Some(kind) = campaigns::strike_unit(
            memory,
            &survey.cities,
            city,
            survey.workshop(city),
            true,
            survey.delivery.as_ref(),
        )
        && survey.can_train(city.id, kind)
        && let Some(pick) = orders.consider(Bid::Strike(kind))
    {
        return pick;
    }
    if memory.director.enabled
        && have >= need
        && !saving
        && !memory.director.crisis
        && !survey.threatened(city.id)
        && !survey.at_risk(city.id)
    {
        if (campaigns::ground_destination(memory).is_none() || survey.delivery.is_some())
            && let Some(kind) =
                naval::operations::order(memory, &survey.cities, &survey.units, city)
            && survey.voyage_funded(city.id, kind)
        {
            orders.consider(Bid::Expedition(kind));
        }
        if let Some(kind) = naval::colony_order(memory, survey, city)
            && survey.voyage_funded(city.id, kind)
        {
            orders.consider(Bid::Colony(kind));
        }
        if !survey.peace_restored
            && let Some(kind) = naval::patrol::wanted(memory, &survey.cities, &survey.units, city)
            && survey.can_train(city.id, kind)
        {
            orders.consider(Bid::Patrol(kind));
        }
    }
    // Wave 10: transports and escorts an amphibious target still needs
    // (E20), within the same affordability.
    if memory.posture == Posture::War
        && !survey.peace_restored
        && (!memory.director.enabled
            || memory.campaigns.demand.is_none()
            || survey.assault_target.is_some())
        && !survey.threatened(city.id)
        && let Some(kind) = naval::wanted_ship(
            memory,
            &survey.cities,
            &survey.units,
            city,
            survey.spare_gold,
        )
        && survey.funds_wartime_ship(memory, city, kind)
        && let Some(pick) = orders.consider(Bid::Naval(kind))
    {
        return pick;
    }
    // Wave 8B: bombers while a war gives them a use (E18).
    if !survey.peace_restored
        && let Some(production) = air::strike_aircraft(survey, city)
        && !matches!(production, Production::Unit(kind) if !survey.can_train(city.id, kind))
        && let Some(pick) = orders.consider(Bid::Aircraft(production))
    {
        return pick;
    }
    // During mobilization keep useful infrastructure ahead of a spare
    // defender once the required garrison is in place.
    let mobilizing = memory.campaigns.demand.is_some() || survey.replacements != (0, 0);
    if mobilizing
        && let Some(building) = building_for(memory, survey, city)
        && let Some(pick) = orders.consider(Bid::Investment(building))
    {
        return pick;
    }
    if have >= need
        && survey.replacements != (0, 0)
        && let Ok(kind) = survey.replacement_order(memory, city)
        && let Some(pick) = orders.consider(Bid::Replacement(kind))
    {
        return pick;
    }
    if memory.posture == Posture::War
        && !survey.peace_restored
        && have <= need
        && let Some(kind) = defender()
        && allow_reserve(kind)
        && let Some(pick) = orders.consider(Bid::Reserve(kind))
    {
        return pick;
    }
    if !mobilizing
        && let Some(building) = building_for(memory, survey, city)
        && let Some(pick) = orders.consider(Bid::Investment(building))
    {
        return pick;
    }
    if !saving
        && have >= need
        && let Some((port, slots)) = survey.sea_frontier
        && port == city.id
        && !survey.at_risk(city.id)
        && !survey.threatened(city.id)
        && let Some(kind) = (if memory.director.enabled {
            naval::exploration::hull(memory, &survey.cities, city)
        } else {
            naval::explorer(&survey.cities, city)
        })
        && survey.reserve_funded(&survey.cities, slots, city.id, kind)
        && let Some(pick) = orders.consider(Bid::SeaExplore(kind))
    {
        return pick;
    }
    if let Some(pick) = orders.winner() {
        return pick;
    }
    // Only the original controller exempts Coinage cities from the cap.
    // Director orders competed above under one set of route and cost tests.
    if !memory.director.enabled
        && matches!(memory.posture, Posture::Build | Posture::Expand)
        && !saving
        && !survey.at_risk(city.id)
        && let Some(kind) = campaigns::strike_unit(
            memory,
            &survey.cities,
            city,
            survey.workshop(city),
            false,
            None,
        )
        && survey.can_train(city.id, kind)
    {
        return (Production::Unit(kind), "strike_fallback");
    }
    if have >= need
        && let Some(kind) = survey.field_reserve(memory, city)
    {
        return (Production::Unit(kind), "field_reserve");
    }
    (Production::Building(Building::COINAGE), "wealth")
}

/// E9 for buildings: the city's best building under the posture, its
/// upkeep within what the treasury can carry once the upkeep of buildings
/// under way elsewhere is counted. `None` leaves the city on Coinage.
fn building_for(memory: &Memory, survey: &Survey, city: &OwnCity) -> Option<Building> {
    let state = survey.state(city.id)?;
    let empire = building_budget(memory, survey, city);
    builds::best_building(city, state, &empire, |b| {
        survey.reserved_project(memory, city, b)
    })
}
fn building_budget(memory: &Memory, survey: &Survey, city: &OwnCity) -> EmpireState {
    let others = || survey.cities.iter().filter(|other| other.id != city.id);
    let pending_upkeep = survey.pending_upkeep(city.id, 0);
    let spare = if memory.director.enabled {
        survey
            .spare_gold
            .min(survey.investment.floor)
            .min(memory.director.support_room)
    } else {
        survey.spare_gold
    };
    let wonder_elsewhere = others().any(|other| {
        matches!(other.production, Production::Building(building)
            if builds::genus(building) == Genus::Great)
    });
    EmpireState {
        investment: survey.investment.after(pending_upkeep),
        victory: memory.victory,
        posture: memory.posture,
        rates: survey.rates,
        spare_gold: spare - pending_upkeep,
        wonder_allowed: !wonder_elsewhere
            && (memory.posture != Posture::Expand
                || survey.cities.len() >= memory.profile.expansion.wonder_min_cities),
        exposed: survey.need_of(city.id) > MIN_GARRISON,
        front: survey.threat_of(city.id).map_or(0, |threat| threat.front),
        outclassed: survey.outclassed,
    }
}

/// Counterfactual scores for legal choices even when a mandatory unit wins.
/// Numeric IDs keep the complete candidate list inside the trace budget.
pub(super) fn decision(
    memory: &Memory,
    survey: &Survey,
    city: &OwnCity,
    order: Production,
    role: &str,
    reserve: &str,
) -> String {
    use std::fmt::Write;
    let Some(state) = survey.state(city.id) else {
        return format!("city={} missing", city.id.get());
    };
    let budget = building_budget(memory, survey, city);
    let f = budget.investment;
    let selected = match order {
        Production::Unit(u) => format!("u{}", u.0),
        Production::Building(b) => format!("b{}", b.0),
    };
    let financed = matches!(order,Production::Building(b) if b!=Building::COINAGE && state.upkeep(b)>0 && state.upkeep(b)>budget.spare_gold);
    let mut out = format!(
        "city={} pick={} role={role} reserve={reserve} posture={:?} spare={} queued={} floor={} backed={} bridge={} funded={} science={} trade={} shields={}",
        city.id.get(),
        selected,
        memory.posture,
        budget.spare_gold,
        survey.investment.floor - budget.investment.floor,
        f.floor,
        f.backed,
        f.bridge,
        u8::from(financed),
        survey.rates[0],
        state.trade,
        state.shield_surplus
    );
    if memory.director.enabled {
        let _ = write!(out, " specialty={:?}", survey.specialty(city.id));
    }
    if survey.replacements != (0, 0) {
        let reason = if role == "replacement" {
            "approved"
        } else if role == "wealth" || role == "reserve" {
            survey
                .replacement_order(memory, city)
                .err()
                .unwrap_or("priority")
        } else {
            "priority"
        };
        let _ = write!(out, " replacement={reason}");
    }
    for &choice in &city.build_choices {
        let Production::Building(b) = choice else {
            continue;
        };
        if b == Building::COINAGE || b == Building::PALACE || state.buildings.contains(&b) {
            continue;
        }
        let score = if survey.reserved_project(memory, city, b) {
            "queued".to_owned()
        } else {
            builds::assess(b, state, &budget, city.production)
                .map_or_else(str::to_owned, |x| format!("{x:.4}"))
        };
        if memory.director.enabled
            && out.len()
                + 3
                + b.0.checked_ilog10().unwrap_or(0) as usize
                + score.len()
                + " more end".len()
                > civcraft_sim::agent_api::MAX_TRACE_DETAIL_BYTES
        {
            out.push_str(" more");
            break;
        }
        let _ = write!(out, " {}:{score}", b.0);
    }
    out.push_str(" end");
    out
}

impl Survey {
    /// Before reconsideration. Count all existing queues once, including
    /// those currently covered by free government support.
    pub(super) fn support_report(&self, view: &SeatView<'_>, memory: &Memory) -> String {
        let b = self.investment.current;
        let slots = economy::support(view);
        let mut queued = 0;
        let mut buildings = 0;
        for city in &self.cities {
            match city.production {
                Production::Unit(k) => queued += i32::from(k.requires_support()),
                Production::Building(k) => {
                    buildings += self.state(city.id).map_or(0, |state| state.upkeep(k))
                }
            }
        }
        let marginal = |n| slots.gold_with(n + 1) - slots.gold_with(n);
        let committed: u64 = memory
            .campaigns
            .notes
            .iter()
            .map(|n| u64::from(n.committed))
            .sum();
        let war = if super::strategy::at_war(view) {
            "active"
        } else if super::strategy::war_footing(view, memory) {
            "loss"
        } else {
            "none"
        };
        format!(
            "receipts={} free={} eligible={} price={} next={} queued={queued} queued_cost={} after={} queued_buildings={buildings} research={} purchase_floor={} guard={} campaigns={} committed={committed} demand={} posture={:?} since={} war={war} treasury={} government={:?}",
            b.net_gold() - b.coinage + b.building_upkeep + b.unit_upkeep,
            slots.free.unwrap_or(-1),
            slots.eligible,
            slots.price,
            marginal(0),
            slots.gold_with(queued) - slots.gold_with(0),
            marginal(queued),
            economy::research_commitment(view, memory),
            defense::purchase_floor(view, memory),
            memory.home_guard.len(),
            memory.campaigns.notes.len(),
            memory.campaigns.demand.map_or(0, |(_, n)| n),
            memory.posture,
            memory.posture_since,
            view.treasury(),
            view.government()
        )
    }

    pub(super) fn financial_report(&self) -> String {
        let f = self.investment;
        let b = f.current;
        format!(
            "state={} cash={} reserve={} refill={} tax={} net={} wealth={} buildings={} units={} pending={} spare={} floor={} backed={} bridge={} library={} university={} wealth_id={}",
            f.condition(),
            f.cash,
            f.reserve,
            f.refill,
            f.tax,
            b.net_gold(),
            b.coinage,
            b.building_upkeep,
            b.unit_upkeep,
            self.cities
                .iter()
                .map(|c| self.pending_upkeep(c.id, 0))
                .max()
                .unwrap_or_default(),
            self.spare_gold,
            f.floor,
            f.backed,
            f.bridge,
            Building::LIBRARY.0,
            Building::UNIVERSITY.0,
            Building::COINAGE.0
        )
    }
}

/// First applicable reason at the production pass, before tactical overrides.
/// The seat menu tells us what is legal, not why an item is absent.
pub(super) fn production_reason(
    memory: &Memory,
    survey: &Survey,
    city: &OwnCity,
    order: Production,
) -> &'static str {
    match order {
        Production::Unit(kind) if campaigns::can_assault(kind, memory.director.enabled) => {
            "attacker"
        }
        Production::Unit(kind) if campaigns::is_siege(kind) => "siege",
        Production::Unit(kind) if is_land_military(kind) => "defense",
        Production::Building(Building::COINAGE) => survey
            .campaign_order(memory, city)
            .err()
            .unwrap_or("fallback"),
        _ => "other",
    }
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

    fn production_for(memory: &Memory, survey: &Survey, city: &OwnCity) -> Production {
        select_production(memory, survey, city, None, |kind| {
            survey
                .support
                .is_none_or(|s| survey.reserve_funded(&survey.cities, s, city.id, kind))
        })
        .0
    }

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
    fn a_new_campaign_waits_for_relief_at_the_threatened_city() {
        let mut memory = Memory::default();
        let town = city(1, Production::Building(Building::COINAGE));
        let mut survey = Survey {
            threats: vec![CityThreat {
                city: town.id,
                threat: 2.0,
                arrival: Some(1),
                war_arrival: Some(1),
                need: 2,
                front: 2,
                adjusted_garrison: false,
            }],
            cities: vec![town],
            ..Survey::default()
        };
        memory.home_guard.push(crate::sonata::memory::HomeGuard {
            tile: (8, 10),
            missing: 1,
        });
        assert!(!relief_due(&memory, &survey));
        memory.home_guard[0].tile = (4, 10);
        assert!(relief_due(&memory, &survey));
        survey.threats[0].war_arrival = None;
        assert!(!relief_due(&memory, &survey));
    }

    #[test]
    fn replacements_use_real_support_and_shared_queues_even_without_a_target() {
        let mut memory = Memory {
            posture: Posture::War,
            ..Memory::default()
        };
        memory.profile.planning.wartime = true;
        memory.wartime.replacements = 1;
        let mut town = city(1, Production::Building(Building::COINAGE));
        let archer = Production::Unit(UnitKind::Archer);
        town.build_choices = vec![archer, Production::Unit(UnitKind::Catapult)];
        let mut state = CityState::default();
        state.shield_surplus = 10;
        let mut survey = Survey {
            cities: vec![town.clone()],
            states: vec![(town.id, state)],
            replacements: (1, 0),
            support: Some(UnitSupport {
                free: Some(5),
                eligible: 5,
                price: 2,
            }),
            ..Survey::default()
        };
        let replace = |s: &Survey, m: &Memory| s.replacement_order(m, &town);
        assert_eq!(replace(&survey, &memory), Err("upkeep"));
        survey.spare_gold = 2;
        assert_eq!(replace(&survey, &memory), Err("upkeep"));
        survey.investment.floor = 2;
        assert_eq!(replace(&survey, &memory), Ok(UnitKind::Archer));
        survey.units.push(OwnUnit {
            id: UnitId::new(1),
            kind: UnitKind::Spearman,
            x: town.x,
            y: town.y,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        });
        assert_eq!(
            select_production(&memory, &survey, &town, None, |_| true),
            (archer, "replacement")
        );
        survey.cities.push(city(2, archer));
        assert_eq!(replace(&survey, &memory), Err("queued_or_unavailable"));
        memory.wartime.siege = 1;
        survey.replacements.1 = 1;
        assert_eq!(replace(&survey, &memory), Err("upkeep"));
        survey.support.as_mut().unwrap().free = Some(7);
        survey.spare_gold = -3;
        assert_eq!(replace(&survey, &memory), Ok(UnitKind::Catapult));
        memory.profile.planning.wartime = false;
        assert_eq!(replace(&survey, &memory), Err("posture"));
    }

    #[test]
    fn campaign_queues_share_support_and_stop_at_demand() {
        let wealth = Production::Building(Building::COINAGE);
        let mut memory = Memory {
            posture: Posture::War,
            ..Memory::default()
        };
        memory.campaigns.demand = Some((CityId::new(7), 2));
        let mut survey = Survey {
            support: Some(UnitSupport {
                free: Some(6),
                eligible: 5,
                price: 2,
            }),
            ..Survey::default()
        };
        let mut town = city(1, wealth);
        let archer = Production::Unit(UnitKind::Archer);
        assert_eq!(
            production_reason(&memory, &survey, &town, wealth),
            "unavailable"
        );
        town.build_choices.push(archer);
        assert_eq!(survey.campaign_order(&memory, &town), Ok(UnitKind::Archer));
        survey.cities.push(city(2, archer));
        survey.campaign_room = 1;
        assert_eq!(production_reason(&memory, &survey, &town, wealth), "upkeep");
        survey.campaign_room = 2;
        assert_eq!(survey.campaign_order(&memory, &town), Ok(UnitKind::Archer));
        survey.cities.push(city(3, archer));
        assert_eq!(production_reason(&memory, &survey, &town, wealth), "queued");
    }

    #[test]
    fn a_war_request_replaces_wealth_only_after_the_city_is_safe() {
        let mut memory = Memory {
            posture: Posture::War,
            ..Memory::default()
        };
        memory.campaigns.demand = Some((CityId::new(7), 1));
        let mut town = city(1, Production::Building(Building::COINAGE));
        let guard = Production::Unit(UnitKind::Spearman);
        let attack = Production::Unit(UnitKind::Archer);
        town.build_choices = vec![guard, attack];
        let mut survey = Survey {
            cities: vec![town.clone()],
            support: Some(UnitSupport {
                free: Some(0),
                eligible: 4,
                price: 2,
            }),
            campaign_room: 2,
            ..Survey::default()
        };
        assert_eq!(production_for(&memory, &survey, &town), guard);
        survey.units.push(OwnUnit {
            id: UnitId::new(1),
            kind: UnitKind::Spearman,
            x: town.x,
            y: town.y,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        });
        assert_eq!(production_for(&memory, &survey, &town), attack);
        survey.campaign_room = 0;
        assert_eq!(
            select_production(&memory, &survey, &town, None, |_| true).1,
            "reserve"
        );
        assert_eq!(production_for(&memory, &survey, &town), town.production);
        survey.campaign_room = 2;
        survey.threats.push(CityThreat {
            city: town.id,
            threat: 1.0,
            arrival: Some(1),
            war_arrival: Some(1),
            need: 2,
            front: 1,
            adjusted_garrison: false,
        });
        // Late assignments and transported bodies cannot close this shortfall.
        assert_eq!(
            select_production(&memory, &survey, &town, Some(1), |_| false).1,
            "emergency"
        );
        assert_ne!(
            select_production(&memory, &survey, &town, Some(2), |_| false).1,
            "emergency"
        );
        assert_eq!(production_for(&memory, &survey, &town), guard);
    }

    #[test]
    fn workshop_priority_counts_construction_and_travel() {
        let workshop = campaigns::Workshop {
            shields: 10,
            stored: 49,
            distance: 5,
        };
        assert_eq!(workshop.eta(UnitKind::Knight), 6);
        let idle = campaigns::Workshop {
            shields: 0,
            ..workshop
        };
        assert_eq!(idle.eta(UnitKind::Knight), i32::MAX);
    }

    #[test]
    fn a_mounted_assault_respects_the_city_menu_and_build_deadline() {
        let mut town = city(1, Production::Building(Building::COINAGE));
        let workshop = campaigns::Workshop {
            shields: 5,
            stored: 0,
            distance: 14,
        };
        town.build_choices
            .push(Production::Unit(UnitKind::Longbowman));
        assert_eq!(workshop.best(&town, 20), Some(UnitKind::Longbowman));
        town.build_choices.push(Production::Unit(UnitKind::Knight));
        assert_eq!(workshop.best(&town, 20), Some(UnitKind::Knight));
        assert_eq!(workshop.best(&town, 10), Some(UnitKind::Longbowman));
        assert_eq!(workshop.best(&town, 7), None);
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
    fn optional_reserve_prices_replacements_other_orders_and_government_changes() {
        let mut survey = Survey {
            cities: vec![
                city(1, Production::Unit(UnitKind::Warrior)),
                city(2, Production::Building(Building::COINAGE)),
            ],
            spare_gold: 10,
            ..Survey::default()
        };
        let slots = UnitSupport {
            eligible: 5,
            free: Some(6),
            price: 2,
        };
        let allowed = |s: &Survey, slots, id| {
            s.reserve_funded(&s.cities, slots, CityId::new(id), UnitKind::Warrior)
        };
        assert!(allowed(&survey, slots, 1));
        assert!(!allowed(&survey, slots, 2));
        assert!(allowed(
            &survey,
            UnitSupport {
                free: None,
                ..slots
            },
            2
        ));
        survey.investment.floor = 2;
        assert!(allowed(&survey, slots, 2));
        assert!(!allowed(
            &survey,
            UnitSupport {
                free: Some(5),
                ..slots
            },
            2
        ));
    }

    #[test]
    fn unreachable_or_late_help_cannot_cover_a_reserve_order() {
        assert!(!arrives_before_need(None, 3));
        assert!(!arrives_before_need(Some(3), 2));
        assert!(arrives_before_need(Some(2), 2));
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
