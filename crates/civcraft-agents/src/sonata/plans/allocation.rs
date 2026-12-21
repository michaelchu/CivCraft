//! Allocate this turn's workshops. The same choices serve ordinary turns,
//! front preparation and between-turn production prompts. A specialty ranks
//! opportunities. It never grants a build, a support slot or a new citizen.

use super::{Survey, building_budget, campaigns, defenders, is_worker};
use crate::sonata::{
    builds::{self, Category, Genus, Specialty},
    memory::{Memory, Posture, Role},
};
use civcraft_sim::agent_api::{
    Building, CityId, OwnCity, Production, UnitKind, allocate_trade, published_building_effects,
};
use std::cmp::Reverse;

#[derive(Clone, Copy)]
pub(super) struct Allocation {
    pub(super) support_room: i32,
    workers: usize,
}

/// Compare to what this empire can produce today. A two-shield town may
/// be the best workshop on an island, but it still faces the usual build ETA.
#[derive(Default)]
struct Peaks {
    food: i32,
    shields: i32,
    trade: i32,
}

fn share(value: i32, peak: i32) -> i32 {
    40 * value.max(0) / peak.max(1)
}

impl Survey {
    pub(super) fn allocate(&mut self, memory: &Memory) {
        let director = &memory.director;
        if !director.enabled {
            if self.allocation.take().is_some() {
                for (_, state) in &mut self.states {
                    state.specialty = None;
                }
            }
            return;
        }
        let p = director.priorities;
        let count = self.cities.len();
        let mut peaks = Peaks::default();
        let mut roads = 0;
        for (_, state) in &mut self.states {
            state.specialty = None;
            peaks.food = peaks.food.max(state.food_surplus);
            peaks.shields = peaks.shields.max(state.shield_surplus);
            peaks.trade = peaks.trade.max(state.trade);
            roads += state.unroaded + usize::from(state.resource_site);
        }
        // Keep a base crew even after all worked tiles have roads. Water
        // tiles require no labour, faster workers can cover larger backlogs.
        let crew = if self
            .states
            .first()
            .is_some_and(|(_, c)| c.strategy.industrious)
        {
            6
        } else {
            4
        };
        let workers = (count.div_ceil(2) + roads.div_ceil(crew)).min(count + count / 3);
        self.allocation = Some(Allocation {
            support_room: director.support_room,
            workers,
        });

        // Use marginal suitability for scarce jobs, so a versatile core does
        // not take the arsenal slot from a city with no better alternative.
        let mut slots = Vec::new();
        let naval = memory.naval.transports > 0 || memory.naval.escorts > 0;
        let military = memory.posture == Posture::War
            || memory.strike.is_some()
            || director.window >= 60
            || p.offense >= 65
            || p.defense >= 70;
        for (index, (id, state)) in self.states.iter_mut().enumerate() {
            use Specialty::*;
            let threat = self.threats.iter().find(|t| t.city == *id);
            if threat.is_some_and(|t| t.front >= 2 || t.war_arrival.is_some()) {
                state.specialty = Some(Frontier);
                continue;
            }
            if memory.victory.culture_city() == Some(*id) {
                state.specialty = Some(Culture);
                continue;
            }
            let shields = share(state.shield_surplus, peaks.shields);
            let food = share(state.food_surplus, peaks.food);
            let trade = share(state.trade, peaks.trade);
            let mut normal = (Growth, 20 + food / 2 + i32::from(state.size < 4) * 20);
            let mut offer = |role, score| {
                if score > normal.1 {
                    normal = (role, score);
                }
            };
            if state.resource_site {
                offer(Resource, 55 + i32::from(p.industry) / 4);
            }
            if threat.is_some_and(|t| t.front > 0 || t.arrival.is_some()) {
                offer(Frontier, 36 + i32::from(p.defense) / 2);
            }
            if state.unrest > 0 || p.culture >= 60 {
                offer(
                    Culture,
                    i32::from(p.culture) / 2 + 10 * state.unrest.min(4) + shields / 2,
                );
            }
            if state.trade > 1 {
                if self.rates[0] > 0 {
                    offer(
                        Research,
                        i32::from(p.science) / 2 + trade + self.rates[0] / 10,
                    );
                }
                offer(Trade, i32::from(p.economy) / 2 + trade + self.rates[1] / 10);
            }
            if state.shield_surplus > 1 {
                offer(Industry, i32::from(p.industry) / 2 + shields);
            }
            if state.coastal && (p.maritime >= 45 || naval) {
                offer(
                    Port,
                    i32::from(p.maritime) / 2
                        + shields
                        + 5 * state.water_worked.min(4)
                        + 25 * i32::from(naval),
                );
            }
            state.specialty = Some(normal.0);
            let mut bid = |role, score| {
                if score >= normal.1 {
                    slots.push((Reverse(score - normal.1), *id, role, index));
                }
            };
            if memory.posture == Posture::Expand
                && state.food_surplus > 0
                && state.shield_surplus > 0
            {
                bid(
                    Settlers,
                    12 + i32::from(p.expansion) / 2 + food + shields / 2,
                );
            }
            if military && state.shield_surplus > 1 {
                bid(
                    Arsenal,
                    12 + i32::from(p.offense.max(p.defense)) / 2
                        + shields
                        + 15 * i32::from(state.buildings.contains(&Building::BARRACKS)),
                );
            }
        }
        slots.sort_unstable();
        let mut farms = 1 + count / memory.profile.expansion.cities_per_extra_settler;
        let mut arsenals =
            (count as f64 * memory.profile.campaign.strike_city_share).ceil() as usize;
        for (_, _, job, index) in slots {
            let room = if job == Specialty::Settlers {
                &mut farms
            } else {
                &mut arsenals
            };
            let chosen = &mut self.states[index].1.specialty;
            if *room > 0 && !matches!(chosen, Some(Specialty::Settlers | Specialty::Arsenal)) {
                *room -= 1;
                *chosen = Some(job);
            }
        }
    }

    pub(super) fn specialty(&self, id: CityId) -> Specialty {
        self.state(id).and_then(|s| s.specialty).unwrap_or_default()
    }

    pub(super) fn worker_target(&self) -> usize {
        self.allocation.map_or(self.cities.len(), |a| a.workers)
    }

    pub(in crate::sonata) fn allocation_report(&self) -> String {
        use Specialty::*;
        let count = |role| {
            self.states
                .iter()
                .filter(|(_, c)| c.specialty == Some(role))
                .count()
        };
        format!(
            "settlers={} arsenal={} industry={} research={} trade={} culture={} port={} frontier={} resource={} growth={} workers={}/{} support_room={} troop_room={}",
            count(Settlers),
            count(Arsenal),
            count(Industry),
            count(Research),
            count(Trade),
            count(Culture),
            count(Port),
            count(Frontier),
            count(Resource),
            count(Growth),
            self.units.iter().filter(|u| is_worker(u.kind)).count(),
            self.worker_target(),
            self.allocation.map_or(0, |a| a.support_room),
            self.investment.troop_room.unwrap_or_default()
        )
    }

    pub(in crate::sonata) fn support_constrained(&self, price: i32) -> bool {
        price > self.spare_gold
            || self.allocation.is_some_and(|a| price > a.support_room)
            || !self.investment.permits_troops(price)
    }

    /// Ask threatened cities before anyone spends the last free slot. When
    /// forces are needed keep the construction + travel ranking, then give
    /// the best-suited workshops first claim on shared opportunities.
    pub(super) fn priority(
        &self,
        memory: &Memory,
        city: &OwnCity,
    ) -> (bool, i32, Reverse<u8>, CityId) {
        use Specialty::*;
        let p = memory.director.priorities;
        let score = match self.specialty(city.id) {
            Frontier => p.defense,
            Settlers => p.expansion,
            Trade => p.economy,
            Research => p.science,
            Culture => p.culture,
            Port => p.maritime,
            Arsenal => p.offense.max(p.defense),
            Resource | Industry => p.industry,
            Growth => p.expansion / 2,
        };
        let workshop = self.workshop(city);
        let need = if self.assault_target.is_some() {
            campaigns::attacker_order(memory, &self.cities, city, workshop, self.delivery.as_ref())
                .ok()
        } else if memory.strike.is_some() {
            campaigns::strike_unit(
                memory,
                &self.cities,
                city,
                workshop,
                true,
                self.delivery.as_ref(),
            )
        } else if self.replacements != (0, 0) {
            self.replacement_order(memory, city).ok()
        } else {
            None
        };
        let emergency = self
            .threat_of(city.id)
            .is_some_and(|t| t.war_arrival.is_some())
            || super::unguarded(self, city);
        (
            !emergency,
            need.map_or(i32::MAX, |k| workshop.eta(k)),
            Reverse(score),
            city.id,
        )
    }

    /// Re-evaluate an ordinary improvement just begun when a newly visible
    /// invasion finds a short garrison. Never churn a committed wonder or
    /// cross production categories every turn for a speculative advantage.
    pub(in crate::sonata) fn redeploy(&self, memory: &Memory, city: &OwnCity) -> bool {
        memory.director.enabled
            && matches!(city.production, Production::Building(b)
                if b != Building::CITY_WALLS && builds::genus(b) == Genus::Improvement)
            && self
                .threat_of(city.id)
                .is_some_and(|t| t.war_arrival.is_some())
            && self
                .state(city.id)
                .is_some_and(|s| s.shields_stored <= s.shield_surplus.max(0))
            && defenders(memory, self, city) < self.need_of(city.id)
            && super::best_defender(city).is_some()
    }

    pub(super) fn reserved_project(&self, memory: &Memory, city: &OwnCity, b: Building) -> bool {
        memory.director.enabled
            && memory.victory.project(b).is_some()
            && self
                .cities
                .iter()
                .any(|other| other.id != city.id && other.production == Production::Building(b))
    }

    /// A small, funded response force for a threatened empire without an
    /// invasion target. Use an otherwise idle arsenal, excluding units on
    /// garrison, relief or escort duty from the available field reserve.
    pub(super) fn field_reserve(&self, memory: &Memory, city: &OwnCity) -> Option<UnitKind> {
        let d = &memory.director;
        if !d.enabled
            || self.peace_restored
            || memory.campaigns.demand.is_some()
            || memory.strike.is_some_and(|note| !note.outmatched)
            || self.specialty(city.id) != Specialty::Arsenal
            || self.threatened(city.id)
            || self.at_risk(city.id)
            || memory.diplomacy.government_wanted.is_some()
            || self.cities.len() < memory.profile.campaign.strike_min_cities
            || (d.priorities.defense < 65 && (d.window < 60 || !d.golden))
            || self.units.iter().any(|u| {
                campaigns::can_assault(u.kind, true)
                    && memory
                        .assignment(u.id)
                        .is_some_and(|a| a.role == Role::Reserve)
            }) || self.cities.iter().any(|c| {
            c.id != city.id
                && matches!(c.production, Production::Unit(k) if campaigns::can_assault(k, true))
        }) {
            return None;
        }
        let mut workshop = self.workshop(city);
        workshop.distance = 0;
        let limit = memory.profile.campaign.strike_max_build_turns;
        let candidate = workshop.best_for(city, limit, true)?;
        let kind = workshop.prefer_signature(city, memory, candidate, limit);
        if d.priorities.defense < 65 && d.signature != Some(kind) {
            return None;
        }
        (kind.stats().pop_cost == 0 && self.can_train(city.id, kind)).then_some(kind)
    }
}

/// Eligible projects, after the existing local safety and solvency tests.
/// A required first guard, urgent defence and counter-air precede all bids.
#[derive(Clone, Copy)]
pub(super) enum Bid {
    Settler(UnitKind),
    Explore(UnitKind),
    Campaign(UnitKind),
    Worker(UnitKind),
    Garrison(UnitKind),
    Strike(UnitKind),
    Naval(UnitKind),
    Expedition(UnitKind),
    Colony(UnitKind),
    Patrol(UnitKind),
    Aircraft(Production),
    Investment(Building),
    Replacement(UnitKind),
    Reserve(UnitKind),
    SeaExplore(UnitKind),
}

type Order = (Production, &'static str);

impl Bid {
    fn order(self) -> Order {
        use Production::Unit;
        match self {
            Self::Settler(u) => (Unit(u), "settler"),
            Self::Explore(u) => (Unit(u), "explore"),
            Self::Campaign(u) => (Unit(u), "campaign"),
            Self::Worker(u) => (Unit(u), "worker"),
            Self::Garrison(u) => (Unit(u), "garrison"),
            Self::Strike(u) => (Unit(u), "strike"),
            Self::Naval(u) => (Unit(u), "naval"),
            Self::Expedition(u) => (Unit(u), "expedition"),
            Self::Colony(u) => (Unit(u), "colony"),
            Self::Patrol(u) => (Unit(u), "patrol"),
            Self::Aircraft(aircraft) => (aircraft, "aircraft"),
            Self::Investment(b) => (Production::Building(b), "building"),
            Self::Replacement(u) => (Unit(u), "replacement"),
            Self::Reserve(u) => (Unit(u), "reserve"),
            Self::SeaExplore(u) => (Unit(u), "sea_explore"),
        }
    }
}

pub(super) struct Orders<'a> {
    memory: &'a Memory,
    survey: &'a Survey,
    city: &'a OwnCity,
    best: Option<(i32, Order)>,
}

impl<'a> Orders<'a> {
    pub(super) fn new(memory: &'a Memory, survey: &'a Survey, city: &'a OwnCity) -> Self {
        Self {
            memory,
            survey,
            city,
            best: None,
        }
    }

    /// The legacy policy accepts the first viable request. Under direction
    /// collect competing offers, breaking equal utilities in the same order.
    pub(super) fn consider(&mut self, bid: Bid) -> Option<Order> {
        let order = bid.order();
        if !self.memory.director.enabled {
            return Some(order);
        }
        let score = self.score(bid);
        if self.best.is_none_or(|(best, _)| best < score) {
            self.best = Some((score, order));
        }
        None
    }

    pub(super) fn winner(self) -> Option<Order> {
        self.best.map(|(_, order)| order)
    }

    /// Unitless planning scores. A real campaign has first call on a good
    /// arsenal. Other cities can beat a speculative request with a strong
    /// investment. Discount slow deliveries once, using actual stored shields.
    fn score(&self, bid: Bid) -> i32 {
        use Specialty::*;
        let d = &self.memory.director;
        let p = d.priorities;
        let role = self.survey.specialty(self.city.id);
        let suited = |v| 16 * i32::from(v);
        let military = p.offense.max(p.defense);
        let base = match bid {
            Bid::Settler(_) => 52 + i32::from(p.expansion) / 2 + suited(role == Settlers),
            Bid::Explore(_) => 32 + i32::from(p.expansion) / 2,
            Bid::Campaign(_) => 71 + i32::from(military) / 2 + suited(role == Arsenal),
            Bid::Worker(_) => {
                33 + i32::from(p.industry) / 2
                    + suited(matches!(role, Settlers | Resource | Growth))
                    + 14 * i32::from(!self.survey.units.iter().any(|u| is_worker(u.kind)))
            }
            Bid::Garrison(_) => 43 + i32::from(p.defense) / 2 + suited(role == Frontier),
            Bid::Strike(_) => 40 + i32::from(p.offense) / 2 + suited(role == Arsenal),
            Bid::Naval(_) => 62 + i32::from(p.maritime) / 2 + suited(role == Port),
            Bid::Aircraft(_) => 53 + i32::from(military) / 2,
            Bid::Investment(b) => return self.investment(b, role),
            Bid::Replacement(_) => 50 + i32::from(military) / 2 + suited(role == Arsenal),
            Bid::Reserve(_) => 24 + i32::from(p.defense) / 2 + suited(role == Frontier),
            Bid::Expedition(_) => {
                73 + i32::from(p.offense.max(p.maritime)) / 2 + suited(role == Port)
            }
            Bid::Colony(k) => {
                76 + i32::from(p.expansion.max(p.maritime)) / 2
                    + suited(if k.is_naval() {
                        role == Port
                    } else {
                        matches!(role, Settlers | Arsenal)
                    })
            }
            Bid::Patrol(_) => 57 + i32::from(p.defense.max(p.maritime)) / 2 + suited(role == Port),
            Bid::SeaExplore(_) => {
                35 + i32::from(p.maritime) / 2
                    + suited(role == Port)
                    + crate::sonata::naval::exploration::bonus(self.memory)
            }
        };
        let Production::Unit(kind) = bid.order().0 else {
            return base;
        };
        let mut workshop = self.survey.workshop(self.city);
        workshop.distance = 0;
        let turns = workshop.eta(kind).min(20);
        let window = d.signature == Some(kind) && d.window >= 60;
        let delay = if matches!(bid, Bid::Strike(_)) {
            self.deferred_science(turns)
        } else {
            0
        };
        base - turns + 10 * i32::from(window) - delay
    }

    /// A peacetime strike order delays the next research building by its
    /// own construction time, even with free unit support. Use the city's
    /// current trade and actual upkeep. Only a legal, affordable project
    /// that can finish in time competes. Bound this preference at two
    /// specialty bonuses so a signature window can still win a close bid.
    fn deferred_science(&self, turns: i32) -> i32 {
        let Some(state) = self.survey.state(self.city.id) else {
            return 0;
        };
        let empire = building_budget(self.memory, self.survey, self.city);
        let science = allocate_trade(state.trade, empire.rates).map_or(0, |a| a[0]);
        [
            Building::LIBRARY,
            Building::UNIVERSITY,
            Building::RESEARCH_LAB,
        ]
        .into_iter()
        .filter(|&b| self.city.build_choices.contains(&Production::Building(b)))
        .filter_map(|b| {
            builds::utility(b, state, &empire, self.city.production)?;
            // Building value also credits culture. Count only the
            // marginal beakers in the cost of delaying research.
            let bonus = published_building_effects(b, None).science_bonus_pct;
            let gain = science * bonus / 100 - state.upkeep(b);
            Some((gain * turns).clamp(0, 32))
        })
        .max()
        .unwrap_or(0)
    }

    fn investment(&self, b: Building, role: Specialty) -> i32 {
        use Specialty::*;
        let p = self.memory.director.priorities;
        let Some(state) = self.survey.state(self.city.id) else {
            return 0;
        };
        let empire = building_budget(self.memory, self.survey, self.city);
        let Some((category, _)) = builds::value(b, state, &empire) else {
            return 0;
        };
        let (priority, fit) = match category {
            Category::Science => (p.science, role == Research),
            Category::Gold => (p.economy, role == Trade),
            Category::Happiness | Category::Culture => (p.culture, role == Culture),
            Category::Production => (p.industry, role == Industry),
            Category::Growth if b == Building::HARBOR => (p.maritime, role == Port),
            Category::Growth => (p.expansion, matches!(role, Growth | Settlers)),
            Category::Military | Category::Defence => {
                (p.defense, matches!(role, Arsenal | Frontier))
            }
            Category::Wonder => (p.culture, matches!(role, Industry | Culture)),
        };
        let utility = builds::utility(b, state, &empire, self.city.production).unwrap_or_default();
        let project = self.memory.victory.project(b).is_some();
        22 + i32::from(priority) / 2
            + 16 * i32::from(fit)
            + (utility * 40.).min(24.) as i32
            + 60 * i32::from(project)
    }
}

#[cfg(test)]
mod tests;
