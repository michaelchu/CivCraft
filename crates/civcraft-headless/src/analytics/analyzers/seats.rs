//! Per-seat play checks for judging a computer player over a whole game
//! (the "Full games" checks of the Sonata design,
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`).
//!
//! It publishes one record per civilization under `seats.civilizations`:
//! forced upkeep losses, the longest run of disorder in any of its cities,
//! turns ended with nothing being researched, realized science output and
//! stretches with zero output, each city's size when it has
//! been held [`GROWTH_TURNS`] (for comparing growth with the classic seats in
//! the same game), cities lost,
//! and the agent's own `agent.trace` reports counted by kind. It raises no
//! findings: the harness (`scripts/check-sonata.sh`) decides what fails.
//!
//! It also reads three reports an agent may make about its own play (wave 11
//! of the Sonata design; the agent side is `sonata/audit.rs`):
//!
//! - `expansion` at each strategy review (`posture P sites 0|1 settlers N
//!   building N able N`), with the seat's `settlement.city_founded` events, gives
//!   `expansion.stalled_reviews`: Expand reviews, following an Expand
//!   review, at which a city could build a Settler at both reviews (`able
//!   N`, taken as 1 when missing) but the seat had none alive or in
//!   production and founded no city since the earlier one. Version 3 also
//!   sums the elapsed turns between those pairs of reviews and counts those
//!   where every eligible city is building a wonder (`on_wonders`).
//! - `campaign_launched` (`plan N ... expiry N`) and the end kinds
//!   (`campaign_captured`, `_aborted`, `_expired`, `_ended`, `_dissolved`,
//!   each with `plan N` and `survivors N`), with `campaign_released`
//!   (`plan N`: a member given another job while the campaign ran), give
//!   `campaigns`: captured, withdrawn (ended with survivors or with members
//!   released before), destroyed (neither; `destroyed_piecemeal` when its
//!   `campaign_losses` reports came on two or more turns), still running,
//!   dangling
//!   (running past its expiry at the end of the run) and ends with no
//!   launch.
//! - `city_threat` (`city N ... defended 0|1`), each turn a seen enemy at war
//!   can reach the city, gives each city lost (`city_losses`): whether its
//!   loss was seen coming (a report within [`WARNING_TURNS`] of the loss)
//!   and defended (any report of that run, reports no more than
//!   [`WARNING_TURNS`] apart, says `defended 1`).
//!
//! `agent.trace_limit` (more than 256 reports in a turn, so later ones were
//! dropped) is counted as `trace_limit_turns`; any makes the agent's
//! evidence incomplete.
use crate::analytics::{AnalysisOutput, Analyzer, Descriptor};
use crate::sim::{
    CityId,
    observation::Snapshot,
    trace::{Entity, Event},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The age, in turns held by its nation, at which a city's size is taken
/// (the design's `GROWTH_TURNS`).
pub const GROWTH_TURNS: i32 = 60;
/// A city whose size limit is below this cannot show its growth, so it is
/// left out of the comparison (the Aqueduct-free limit).
pub const LAND_LIMIT_SIZE: i32 = 6;

/// A city lost within this many turns of a `city_threat` report about it
/// was seen coming (the Sonata design's `THREAT_TURNS`).
pub const WARNING_TURNS: i32 = 2;

/// The campaign end reports.
const CAMPAIGN_ENDS: &[&str] = &[
    "campaign_captured",
    "campaign_aborted",
    "campaign_expired",
    "campaign_ended",
    "campaign_dissolved",
];

/// The number after `name ` in an agent's report.
fn field(detail: &str, name: &str) -> Option<i64> {
    let mut words = detail.split_whitespace();
    while let Some(word) = words.next() {
        if word == name {
            return words
                .next()?
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse()
                .ok();
        }
    }
    None
}

/// The word after `name ` in an agent's report.
fn word<'a>(detail: &'a str, name: &str) -> Option<&'a str> {
    let mut words = detail.split_whitespace();
    while let Some(word) = words.next() {
        if word == name {
            return words.next();
        }
    }
    None
}

/// Upkeep shortfall actions that cost the nation a building or a unit.
const FORCED_LOSSES: &[&str] = &["building_sale", "unit_upkeep_action"];

struct Warning {
    turn: i32,
    attempted: bool,
    capable: Option<u32>,
    timely: Option<u32>,
    production_in_time: Option<bool>,
}

#[derive(Default)]
struct Seat {
    name: String,
    alive: bool,
    eliminated_turn: Option<i32>,
    cities: usize,
    units: usize,
    score: i32,
    gold: i32,
    techs: usize,
    forced_upkeep_losses: u64,
    treasury_writeoffs: u64,
    longest_disorder_streak: u32,
    longest_disorder_city: Option<CityId>,
    research_stalled_turns: u64,
    first_research_stall_turn: Option<i32>,
    science: Science,
    cities_lost: u64,
    /// Every city that reached [`GROWTH_TURNS`] under this nation.
    aged_cities: Vec<Value>,
    /// Count and summed size of those its land could feed.
    growth_cities: u64,
    growth_size_total: i64,
    agent_traces: BTreeMap<String, u64>,
    first_traces: Vec<Value>,
    trace_limit_turns: u64,
    expansion: Expansion,
    campaigns: Campaigns,
    /// Each city's `city_threat` reports, oldest first.
    threats: BTreeMap<CityId, Vec<Warning>>,
    city_losses: Vec<Value>,
}

/// Each accounting turn can occur in multiple snapshots. A research
/// target can stay selected for many turns without any science reaching it.
#[derive(Default)]
struct Science {
    last_turn: Option<i32>,
    observed: u64,
    total: i64,
    zero: u64,
    streak: u64,
    start: i32,
    longest: u64,
    longest_start: Option<i32>,
}

impl Science {
    fn record(&mut self, turn: i32, amount: i32, active: bool) {
        if self.last_turn.is_some_and(|last| last >= turn) {
            return;
        }
        if !active || amount != 0 || self.last_turn != turn.checked_sub(1) {
            self.streak = 0;
        }
        self.last_turn = Some(turn);
        if !active {
            return;
        }
        self.observed += 1;
        self.total += i64::from(amount);
        if amount == 0 {
            self.zero += 1;
            if self.streak == 0 {
                self.start = turn;
            }
            self.streak += 1;
            if self.streak > self.longest {
                self.longest = self.streak;
                self.longest_start = Some(self.start);
            }
        }
    }
}

#[derive(Default)]
struct Expansion {
    reviews: u64,
    expand_reviews: u64,
    stalled_reviews: u64,
    first_stall_turn: Option<i32>,
    /// Intervals ending in a flagged review, not a continuous idle clock.
    stalled_review_turns: i32,
    /// All eligible producers building wonders at the flagged review.
    stalled_on_wonders: u64,
    last_review_turn: i32,
    /// Reviews in another posture that still found a site.
    other_reviews_with_sites: u64,
    cities_founded: u64,
    founded_since_review: u64,
    last_posture: Option<String>,
    /// `able` at the last review.
    last_able: i64,
    /// The turn the current Expand stretch began or last founded a city.
    expand_clock: Option<i32>,
    longest_expand_gap: i32,
}

#[derive(Default)]
struct Campaigns {
    /// Running campaigns: plan, (launch turn, expiry).
    running: BTreeMap<i64, (i32, Option<i64>)>,
    launched: u64,
    captured: u64,
    /// Campaigns that ended without a capture: plan, launch turn, end
    /// turn, kind, survivors, detail.
    ended: Vec<(i64, i32, i32, String, i64, String)>,
    /// Members given another job while their campaign ran, by plan.
    released: BTreeMap<i64, u64>,
    /// The turns each campaign reported losing members, by plan.
    loss_turns: BTreeMap<i64, std::collections::BTreeSet<i32>>,
    unmatched_ends: u64,
}

impl Campaigns {
    /// The ended campaigns that brought no unit home: none alive at the
    /// end and none released to another job before it. `piecemeal` says
    /// whether its losses came on two or more turns (it stayed in the field
    /// while they mounted) rather than all at once.
    fn destroyed(&self) -> Vec<Value> {
        self.ended
            .iter()
            .filter(|(plan, _, _, _, survivors, _)| {
                *survivors == 0 && self.released.get(plan).copied().unwrap_or(0) == 0
            })
            .map(|(plan, launched, turn, kind, _, detail)| {
                let loss_turns = self.loss_turns.get(plan).map_or(0, |turns| turns.len());
                json!({
                    "plan": plan,
                    "launched": launched,
                    "turn": turn,
                    "end": kind,
                    "detail": detail,
                    "loss_turns": loss_turns,
                    "piecemeal": loss_turns >= 2,
                })
            })
            .collect()
    }
}

impl Seat {
    /// Reads the agent reports behind the wave-11 checks.
    fn report(&mut self, turn: i32, kind: &str, detail: &str) {
        match kind {
            "expansion" => self.expansion_review(turn, detail),
            "campaign_launched" => {
                let Some(plan) = field(detail, "plan") else {
                    return;
                };
                self.campaigns.launched += 1;
                self.campaigns
                    .running
                    .insert(plan, (turn, field(detail, "expiry")));
            }
            kind if CAMPAIGN_ENDS.contains(&kind) => {
                let Some(plan) = field(detail, "plan") else {
                    return;
                };
                let campaigns = &mut self.campaigns;
                let Some((launched, _)) = campaigns.running.remove(&plan) else {
                    campaigns.unmatched_ends += 1;
                    return;
                };
                if kind == "campaign_captured" {
                    campaigns.captured += 1;
                } else {
                    campaigns.ended.push((
                        plan,
                        launched,
                        turn,
                        kind.to_owned(),
                        field(detail, "survivors").unwrap_or(0),
                        detail.to_owned(),
                    ));
                }
            }
            "campaign_losses" => {
                if let Some(plan) = field(detail, "plan") {
                    self.campaigns
                        .loss_turns
                        .entry(plan)
                        .or_default()
                        .insert(turn);
                }
            }
            "campaign_released" => {
                if let Some(plan) = field(detail, "plan") {
                    *self.campaigns.released.entry(plan).or_default() += 1;
                }
            }
            "city_threat" => {
                let Some(city) = field(detail, "city").and_then(|id| u32::try_from(id).ok()) else {
                    return;
                };
                let defended = field(detail, "defended") == Some(1);
                let reports = self.threats.entry(CityId::new(city)).or_default();
                // Only the latest run of reports matters.
                if reports
                    .last()
                    .is_some_and(|last| turn - last.turn > WARNING_TURNS)
                {
                    reports.clear();
                }
                let count = |name| field(detail, name).and_then(|n| u32::try_from(n).ok());
                reports.push(Warning {
                    turn,
                    attempted: defended,
                    capable: count("capable"),
                    timely: count("timely"),
                    production_in_time: match count("production_in_time") {
                        Some(0) => Some(false),
                        Some(1) => Some(true),
                        _ => None,
                    },
                });
            }
            _ => {}
        }
    }

    fn expansion_review(&mut self, turn: i32, detail: &str) {
        let posture = word(detail, "posture").unwrap_or_default().to_owned();
        let sites = field(detail, "sites") == Some(1);
        // Cities able to build a Settler now; an agent that does not say
        // is held to the rule as if one could.
        let able = field(detail, "able").unwrap_or(1);
        let pipeline =
            field(detail, "settlers").unwrap_or(0) + field(detail, "building").unwrap_or(0);
        let expansion = &mut self.expansion;
        expansion.reviews += 1;
        if posture == "Expand" {
            expansion.expand_reviews += 1;
            if expansion.last_posture.as_deref() == Some("Expand")
                && pipeline == 0
                && able > 0
                && expansion.last_able > 0
                && expansion.founded_since_review == 0
            {
                expansion.stalled_reviews += 1;
                expansion.first_stall_turn.get_or_insert(turn);
                expansion.stalled_review_turns += turn - expansion.last_review_turn;
                if field(detail, "on_wonders") == Some(able) {
                    expansion.stalled_on_wonders += 1;
                }
            }
            let since = *expansion.expand_clock.get_or_insert(turn);
            expansion.longest_expand_gap = expansion.longest_expand_gap.max(turn - since);
        } else {
            expansion.expand_clock = None;
            if sites {
                expansion.other_reviews_with_sites += 1;
            }
        }
        expansion.founded_since_review = 0;
        expansion.last_posture = Some(posture);
        expansion.last_able = able;
        expansion.last_review_turn = turn;
    }

    /// Records city `city` lost at `turn` (to `owner`, or destroyed) with
    /// what the agent reported of the threat to it.
    fn record_loss(&mut self, city: CityId, turn: i32, owner: Option<usize>) {
        let reports = self.threats.remove(&city).unwrap_or_default();
        let latest = reports
            .last()
            .filter(|last| last.turn <= turn && turn - last.turn <= WARNING_TURNS);
        let seen = latest.is_some();
        let warned_from = reports.first().map(|first| first.turn).filter(|_| seen);
        // Keep the historical effort measure separate from last-warning readiness.
        let defended = seen && reports.iter().any(|report| report.attempted);
        self.city_losses.push(json!({
            "city": city,
            "turn": turn,
            "new_owner": owner,
            "seen": seen,
            "warned_from": warned_from,
            "defended": defended,
            "last_warning": latest.map(|report|report.turn),
            "defenders_present": latest.and_then(|report|report.capable),
            "timely_relief": latest.and_then(|report|report.timely),
            "production_in_time": latest.and_then(|report|report.production_in_time),
        }));
    }
}

/// One city's history under its current owner.
struct Holding {
    owner: usize,
    since: i32,
    disorder_streak: u32,
    aged: bool,
}

#[derive(Default)]
pub struct Seats {
    seats: BTreeMap<usize, Seat>,
    holdings: BTreeMap<CityId, Holding>,
    /// The turn of the last snapshot.
    last_turn: i32,
}

/// The first self-reports kept per seat as examples.
const TRACE_EXAMPLES: usize = 16;

impl Seats {
    fn seat(&mut self, id: usize) -> &mut Seat {
        self.seats.entry(id).or_insert_with(|| Seat {
            name: format!("Civilization {id}"),
            alive: true,
            ..Default::default()
        })
    }

    fn publish(&self, out: &mut AnalysisOutput) {
        let civilizations: Vec<Value> = self
            .seats
            .iter()
            .map(|(id, seat)| {
                let destroyed = seat.campaigns.destroyed();
                json!({
                    "id": id,
                    "name": seat.name,
                    "alive": seat.alive,
                    "eliminated_turn": seat.eliminated_turn,
                    "cities": seat.cities,
                    "units": seat.units,
                    "score": seat.score,
                    "gold": seat.gold,
                    "techs": seat.techs,
                    "forced_upkeep_losses": seat.forced_upkeep_losses,
                    "treasury_writeoffs": seat.treasury_writeoffs,
                    "longest_disorder_streak": seat.longest_disorder_streak,
                    "longest_disorder_city": seat.longest_disorder_city,
                    "research_stalled_turns": seat.research_stalled_turns,
                    "first_research_stall_turn": seat.first_research_stall_turn,
                    "science": {
                        "observed_turns": seat.science.observed,
                        "total": seat.science.total,
                        "zero_turns": seat.science.zero,
                        "longest_zero_streak": seat.science.longest,
                        "longest_zero_start": seat.science.longest_start,
                    },
                    "cities_lost": seat.cities_lost,
                    "growth_cities": seat.growth_cities,
                    "growth_size_total": seat.growth_size_total,
                    "growth_average_size": (seat.growth_cities > 0)
                        .then(|| seat.growth_size_total as f64 / seat.growth_cities as f64),
                    "aged_cities": seat.aged_cities,
                    "agent_traces": seat.agent_traces,
                    "first_traces": seat.first_traces,
                    "trace_limit_turns": seat.trace_limit_turns,
                    "expansion": {
                        "reviews": seat.expansion.reviews,
                        "expand_reviews": seat.expansion.expand_reviews,
                        "stalled_reviews": seat.expansion.stalled_reviews,
                        "first_stall_turn": seat.expansion.first_stall_turn,
                        "stalled_review_turns": seat.expansion.stalled_review_turns,
                        "stalled_on_wonders": seat.expansion.stalled_on_wonders,
                        "other_reviews_with_sites": seat.expansion.other_reviews_with_sites,
                        "cities_founded": seat.expansion.cities_founded,
                        "longest_expand_gap": seat.expansion.longest_expand_gap,
                    },
                    "campaigns": {
                        "launched": seat.campaigns.launched,
                        "captured": seat.campaigns.captured,
                        "withdrawn": seat.campaigns.ended.len() - destroyed.len(),
                        "destroyed": destroyed.len(),
                        "destroyed_piecemeal": destroyed.iter().filter(|d| d["piecemeal"] == true).count(),
                        "destroyed_detail": destroyed,
                        "running": seat.campaigns.running.len(),
                        "dangling": seat.campaigns.running.iter()
                            .filter(|(_, (_, expiry))| expiry.is_some_and(|e| e < i64::from(self.last_turn)))
                            .map(|(plan, (launched, expiry))| json!({"plan": plan, "launched": launched, "expiry": expiry}))
                            .collect::<Vec<_>>(),
                        "unmatched_ends": seat.campaigns.unmatched_ends,
                    },
                    "city_losses": seat.city_losses,
                    "cities_lost_seen": seat.city_losses.iter().filter(|loss| loss["seen"] == true).count(),
                    "cities_lost_without_timely_response": seat.city_losses.iter()
                        .filter(|loss| loss["defenders_present"] == 0 && loss["timely_relief"] == 0 && loss["production_in_time"] == false).count(),
                    "cities_lost_undefended": seat.city_losses.iter()
                        .filter(|loss| loss["seen"] == true && loss["defended"] == false).count(),
                })
            })
            .collect();
        out.metric("civilizations", civilizations);
    }
}

impl Analyzer for Seats {
    fn descriptor(&self) -> Descriptor {
        Descriptor {
            id: "seats",
            version: 5,
            events: vec![
                "economy.upkeep_shortfall",
                "agent.trace",
                "agent.trace_limit",
                "settlement.city_founded",
            ],
            providers: vec!["cities", "civilizations", "research"],
            configuration: json!({
                "growth_turns": GROWTH_TURNS,
                "land_limit_size": LAND_LIMIT_SIZE,
                "forced_loss_actions": FORCED_LOSSES,
                "warning_turns": WARNING_TURNS,
            }),
        }
    }

    fn on_start(&mut self, snapshot: &Snapshot, out: &mut AnalysisOutput) {
        self.on_boundary(snapshot, out);
    }

    fn on_event(&mut self, event: &Event, out: &mut AnalysisOutput) {
        let payload = &event.payload;
        match event.kind.as_str() {
            "economy.upkeep_shortfall" => {
                let Some(owner) = payload["owner"].as_u64() else {
                    return;
                };
                let action = payload["action"].as_str().unwrap_or_default();
                let seat = self.seat(owner as usize);
                if FORCED_LOSSES.contains(&action) {
                    seat.forced_upkeep_losses += 1;
                } else if action == "treasury_writeoff" {
                    seat.treasury_writeoffs += 1;
                }
            }
            "agent.trace" => {
                let Some(owner) = payload["seat"].as_u64() else {
                    return;
                };
                let kind = payload["kind"].as_str().unwrap_or_default().to_owned();
                let detail = payload["detail"].as_str().unwrap_or_default();
                let seat = self.seat(owner as usize);
                seat.report(event.turn, &kind, detail);
                *seat.agent_traces.entry(kind.clone()).or_default() += 1;
                if seat.first_traces.len() < TRACE_EXAMPLES {
                    seat.first_traces.push(json!({
                        "turn": event.turn,
                        "kind": kind,
                        "detail": payload["detail"],
                    }));
                }
            }
            "agent.trace_limit" => {
                let Some(owner) = payload["seat"].as_u64() else {
                    return;
                };
                self.seat(owner as usize).trace_limit_turns += 1;
            }
            "settlement.city_founded" => {
                let Some(owner) = event.entities.iter().find_map(|entity| match entity {
                    Entity::Civilization(id) => Some(*id),
                    _ => None,
                }) else {
                    return;
                };
                let expansion = &mut self.seat(owner).expansion;
                expansion.cities_founded += 1;
                expansion.founded_since_review += 1;
                if expansion.expand_clock.is_some() {
                    expansion.expand_clock = Some(event.turn);
                }
            }
            _ => return,
        }
        self.publish(out);
    }

    fn on_boundary(&mut self, snapshot: &Snapshot, out: &mut AnalysisOutput) {
        let turn = snapshot.turn;
        self.last_turn = turn;
        if let Some(civilizations) = snapshot.civilizations() {
            for civ in civilizations {
                let seat = self.seat(civ.id);
                seat.name.clone_from(&civ.name);
                if seat.alive && !civ.alive {
                    seat.eliminated_turn = Some(turn);
                }
                seat.alive = civ.alive;
                seat.cities = civ.cities;
                seat.units = civ.units;
                seat.score = civ.score;
                seat.gold = civ.gold;
            }
        }
        if let Some(research) = snapshot.research() {
            for civ in &research.civilizations {
                let has_cities = self.seats.get(&civ.owner).is_some_and(|s| s.cities > 0);
                let seat = self.seat(civ.owner);
                seat.techs = civ.known_count;
                if let Some(output) = &civ.science_output {
                    seat.science
                        .record(output.turn, output.science, civ.alive && has_cities);
                }
                if civ.alive && has_cities && civ.current_technology_id.is_none() {
                    seat.research_stalled_turns += 1;
                    seat.first_research_stall_turn.get_or_insert(turn);
                }
            }
        }
        let Some(cities) = snapshot.cities() else {
            self.publish(out);
            return;
        };
        let mut present = BTreeMap::new();
        for city in cities {
            present.insert(city.id, city.owner);
            let holding = match self.holdings.get_mut(&city.id) {
                Some(holding) if holding.owner == city.owner => holding,
                previous => {
                    if let Some(previous) = previous {
                        let lost = previous.owner;
                        let seat = self.seats.entry(lost).or_default();
                        seat.cities_lost += 1;
                        seat.record_loss(city.id, turn, Some(city.owner));
                    }
                    self.holdings.insert(
                        city.id,
                        Holding {
                            owner: city.owner,
                            since: turn,
                            disorder_streak: 0,
                            aged: false,
                        },
                    );
                    self.holdings.get_mut(&city.id).expect("just inserted")
                }
            };
            holding.disorder_streak = if city.disorder {
                holding.disorder_streak + 1
            } else {
                0
            };
            let (streak, owner, since) = (holding.disorder_streak, holding.owner, holding.since);
            let mut aged = None;
            if !holding.aged && turn - since >= GROWTH_TURNS {
                holding.aged = true;
                // Land that cannot feed the city: every citizen works a tile
                // and the food still does not grow it, or the city may not
                // grow past a small limit at all.
                let specialists = city.specialists.scientists
                    + city.specialists.taxmen
                    + city.specialists.entertainers
                    + city.specialists.policemen
                    + city.specialists.civil_engineers;
                let land_limited = city.size_limit < LAND_LIMIT_SIZE
                    || (city.food_surplus <= 0 && specialists == 0);
                aged = Some((
                    city.population,
                    land_limited,
                    json!({
                        "city": city.id,
                        "name": city.name,
                        "since_turn": since,
                        "turn": turn,
                        "size": city.population,
                        "food_surplus": city.food_surplus,
                        "specialists": specialists,
                        "land_limited": land_limited,
                    }),
                ));
            }
            let seat = self.seat(owner);
            if streak > seat.longest_disorder_streak {
                seat.longest_disorder_streak = streak;
                seat.longest_disorder_city = Some(city.id);
            }
            if let Some((size, land_limited, record)) = aged {
                if !land_limited {
                    seat.growth_cities += 1;
                    seat.growth_size_total += i64::from(size);
                }
                seat.aged_cities.push(record);
            }
        }
        // A city gone from the map (razed or destroyed) is lost to its holder.
        let gone: Vec<_> = self
            .holdings
            .keys()
            .filter(|id| !present.contains_key(id))
            .copied()
            .collect();
        for id in gone {
            if let Some(holding) = self.holdings.remove(&id) {
                let seat = self.seat(holding.owner);
                seat.cities_lost += 1;
                seat.record_loss(id, turn, None);
            }
        }
        self.publish(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{
        observation::{CitySnapshot, CivilizationSnapshot, Specialists},
        trace::{Entity, Phase},
    };

    #[test]
    fn science_counts_distinct_active_accounting_turns_and_breaks_on_gaps() {
        let mut science = Science::default();
        science.record(8, 12, true);
        science.record(8, 12, true);
        assert_eq!(science.longest_start, None);
        science.record(9, 0, true);
        science.record(9, 0, true);
        science.record(10, 0, true);
        science.record(12, 0, true);
        science.record(13, 0, false);
        science.record(13, 0, true);
        science.record(14, 0, true);
        science.record(15, 3, true);
        assert_eq!((science.observed, science.total, science.zero), (6, 15, 4));
        assert_eq!((science.longest, science.longest_start), (2, Some(9)));
        for turn in 16..=18 {
            science.record(turn, 0, true);
        }
        assert_eq!((science.longest, science.longest_start), (3, Some(16)));
    }

    fn city(id: u32, owner: usize, population: i32, disorder: bool) -> CitySnapshot {
        CitySnapshot {
            id: CityId::new(id),
            owner,
            name: format!("City {id}"),
            x: 0,
            y: 0,
            population,
            food: 0,
            food_output: 4,
            food_surplus: 2,
            growth_threshold: 20,
            food_to_growth: 20,
            projected_growth_turns: Some(10),
            size_limit: 12,
            production: "Warrior".into(),
            production_population_cost: 0,
            support_food: 0,
            disorder,
            specialists: Specialists {
                scientists: 0,
                taxmen: 0,
                entertainers: 0,
                policemen: 0,
                civil_engineers: 0,
            },
            worked_tiles: vec![],
            growth_status: "food_accumulating",
        }
    }

    fn snapshot(turn: i32, cities: Vec<CitySnapshot>) -> Snapshot {
        let mut snapshot = Snapshot::new(turn, Phase::TurnEnd, cities.len());
        let civilizations: Vec<_> = (0..2)
            .map(|id| CivilizationSnapshot {
                id,
                name: format!("Civ {id}"),
                alive: true,
                cities: cities.iter().filter(|c| c.owner == id).count(),
                units: 0,
                gold: 0,
                score: 10 * id as i32,
                culture: 0,
                culture_per_turn: 0,
                culture_paused_by_anarchy: false,
                strategy: None,
            })
            .collect();
        snapshot.insert("cities", cities);
        snapshot.insert("civilizations", civilizations);
        snapshot
    }

    fn event(turn: i32, kind: &str, payload: Value) -> Event {
        Event {
            sequence: 0,
            turn,
            phase: Phase::TurnEnd,
            source: kind.split('.').next().unwrap().into(),
            kind: kind.into(),
            schema_version: 1,
            entities: vec![Entity::Civilization(1)],
            cause: None,
            payload,
        }
    }

    fn record(out: &AnalysisOutput, id: usize) -> Value {
        out.metrics["seats.civilizations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|civ| civ["id"] == id)
            .unwrap()
            .clone()
    }

    #[test]
    fn counts_forced_losses_disorder_runs_growth_losses_and_self_reports() {
        let mut seats = Seats::default();
        let mut out = AnalysisOutput::default();
        out.context("seats", 0, Some(0), None);
        seats.on_start(&snapshot(0, vec![]), &mut out);
        // City 1 (seat 1, size 3) riots three turns running; city 2 (seat 1)
        // stays size 2; city 3 (seat 0) is size 6 at age 60, 7 later.
        for turn in 1..=70 {
            let disorder = (10..13).contains(&turn);
            let size = match turn {
                66.. => 7,
                31.. => 6,
                _ => 3,
            };
            let mut cities = vec![city(1, 1, 3, disorder), city(2, 1, 2, false)];
            cities.push(city(3, 0, size, false));
            // City 4 is taken from seat 0 by seat 1 at turn 50.
            cities.push(city(4, if turn >= 50 { 1 } else { 0 }, 3, false));
            seats.on_boundary(&snapshot(turn, cities), &mut out);
        }
        for action in ["building_sale", "unit_upkeep_action", "treasury_writeoff"] {
            seats.on_event(
                &event(
                    70,
                    "economy.upkeep_shortfall",
                    json!({"owner": 1, "action": action}),
                ),
                &mut out,
            );
        }
        for kind in ["fault_unassigned_unit", "fault_unassigned_unit", "note"] {
            seats.on_event(
                &event(
                    70,
                    "agent.trace",
                    json!({"seat": 1, "kind": kind, "detail": "x"}),
                ),
                &mut out,
            );
        }
        let one = record(&out, 1);
        assert_eq!(one["forced_upkeep_losses"], 2);
        assert_eq!(one["treasury_writeoffs"], 1);
        assert_eq!(one["longest_disorder_streak"], 3);
        assert_eq!(one["longest_disorder_city"], 1);
        assert_eq!(one["agent_traces"]["fault_unassigned_unit"], 2);
        assert_eq!(one["agent_traces"]["note"], 1);
        assert_eq!(one["first_traces"][0]["kind"], "fault_unassigned_unit");
        // Cities 1 and 2 are sized at age 60 (turn 61); city 4 joined seat 1
        // at turn 50 and is not 60 turns old yet.
        let aged: Vec<_> = one["aged_cities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["city"].as_u64().unwrap(), c["size"].as_i64().unwrap()))
            .collect();
        assert_eq!(aged, vec![(1, 3), (2, 2)]);
        assert_eq!(one["aged_cities"][0]["turn"], 61);
        assert_eq!(one["growth_cities"], 2);
        assert_eq!(one["growth_size_total"], 5);
        assert_eq!(one["growth_average_size"], 2.5);
        let zero = record(&out, 0);
        // City 3's size at age 60, not its later size; city 4 left seat 0
        // before it was 60 turns old.
        assert_eq!(zero["growth_cities"], 1);
        assert_eq!(zero["growth_size_total"], 6);
        assert_eq!(zero["cities_lost"], 1);
        assert_eq!(zero["longest_disorder_streak"], 0);
    }

    #[test]
    fn a_city_its_land_cannot_feed_is_left_out_and_a_razed_city_is_lost() {
        let mut seats = Seats::default();
        let mut out = AnalysisOutput::default();
        out.context("seats", 0, Some(0), None);
        for turn in 0..=GROWTH_TURNS {
            let mut starving = city(1, 1, 2, false);
            starving.food_surplus = 0;
            let mut cities = vec![starving];
            if turn < 5 {
                cities.push(city(2, 1, 1, false));
            }
            seats.on_boundary(&snapshot(turn, cities), &mut out);
        }
        let one = record(&out, 1);
        assert_eq!(one["aged_cities"][0]["land_limited"], true);
        assert_eq!(one["growth_cities"], 0);
        assert_eq!(one["growth_average_size"], Value::Null);
        assert_eq!(one["cities_lost"], 1);
    }

    fn trace(seats: &mut Seats, out: &mut AnalysisOutput, turn: i32, kind: &str, detail: &str) {
        seats.on_event(
            &event(
                turn,
                "agent.trace",
                json!({"seat": 1, "kind": kind, "detail": detail}),
            ),
            out,
        );
    }

    #[test]
    fn a_report_overflow_marks_the_evidence_incomplete_even_when_a_fault_follows() {
        let mut seats = Seats::default();
        let mut out = AnalysisOutput::default();
        out.context("seats", 0, Some(0), None);
        // A turn of 256 reports, then the limit event; the fault the agent
        // made after it never reached the trace.
        for _ in 0..256 {
            trace(&mut seats, &mut out, 5, "note", "x");
        }
        seats.on_event(&event(5, "agent.trace_limit", json!({"seat": 1})), &mut out);
        // A fault in a later turn is still counted.
        trace(&mut seats, &mut out, 6, "fault_unassigned_unit", "unit 9");
        let one = record(&out, 1);
        assert_eq!(one["trace_limit_turns"], 1);
        assert_eq!(one["agent_traces"]["note"], 256);
        assert_eq!(one["agent_traces"]["fault_unassigned_unit"], 1);
        // Another seat's evidence stays complete.
        seats.on_event(
            &event(
                6,
                "agent.trace",
                json!({"seat": 0, "kind": "note", "detail": ""}),
            ),
            &mut out,
        );
        assert_eq!(record(&out, 0)["trace_limit_turns"], 0);
    }

    #[test]
    fn campaigns_are_captured_withdrawn_destroyed_or_dangling() {
        let mut seats = Seats::default();
        let mut out = AnalysisOutput::default();
        out.context("seats", 0, Some(0), None);
        for (plan, expiry) in [(1, 40), (2, 40), (3, 40), (4, 40), (5, 30), (6, 90)] {
            trace(
                &mut seats,
                &mut out,
                10,
                "campaign_launched",
                &format!("plan {plan} target 9 of 3 at (3, 42) expiry {expiry} units 4"),
            );
        }
        trace(
            &mut seats,
            &mut out,
            20,
            "campaign_captured",
            "plan 1 took city 9 of 3, survivors 3, turn 20",
        );
        trace(
            &mut seats,
            &mut out,
            21,
            "campaign_aborted",
            "plan 2 losses: strength 1.00 of 4.00, survivors 1, turn 21",
        );
        trace(
            &mut seats,
            &mut out,
            22,
            "campaign_dissolved",
            "plan 3 no units left, survivors 0, turn 22",
        );
        // Plan 4's members were all recalled home, then it ended empty.
        trace(
            &mut seats,
            &mut out,
            23,
            "campaign_aborted",
            "plan 4 losses: strength 0.00 of 4.00, survivors 0, turn 23",
        );
        trace(
            &mut seats,
            &mut out,
            23,
            "campaign_released",
            "plan 4 unit 17",
        );
        trace(
            &mut seats,
            &mut out,
            24,
            "campaign_ended",
            "plan 8 peace with 3, survivors 2, turn 24",
        );
        trace(&mut seats, &mut out, 22, "campaign_losses", "plan 3 lost 4");
        // Plan 7 loses its members on two turns and is dissolved.
        trace(
            &mut seats,
            &mut out,
            10,
            "campaign_launched",
            "plan 7 target 9 of 3 expiry 90",
        );
        trace(&mut seats, &mut out, 15, "campaign_losses", "plan 7 lost 2");
        trace(&mut seats, &mut out, 16, "campaign_losses", "plan 7 lost 2");
        trace(
            &mut seats,
            &mut out,
            16,
            "campaign_dissolved",
            "plan 7 no units left, survivors 0, turn 16",
        );
        seats.on_boundary(&snapshot(50, vec![]), &mut out);
        let campaigns = record(&out, 1)["campaigns"].clone();
        assert_eq!(campaigns["launched"], 7);
        assert_eq!(campaigns["captured"], 1);
        assert_eq!(campaigns["withdrawn"], 2);
        assert_eq!(campaigns["destroyed"], 2);
        assert_eq!(campaigns["destroyed_piecemeal"], 1);
        assert_eq!(campaigns["destroyed_detail"][0]["piecemeal"], false);
        assert_eq!(campaigns["destroyed_detail"][1]["plan"], 7);
        assert_eq!(campaigns["destroyed_detail"][0]["plan"], 3);
        assert_eq!(campaigns["running"], 2);
        // Plan 5 ran past its expiry; plan 6 has time left.
        assert_eq!(campaigns["dangling"].as_array().unwrap().len(), 1);
        assert_eq!(campaigns["dangling"][0]["plan"], 5);
        assert_eq!(campaigns["unmatched_ends"], 1);
    }

    #[test]
    fn last_warning_separates_defence_attempts_from_timely_help() {
        let mut seat = Seat::default();
        for (city, extra) in [
            (1, "capable 0 timely 0 production_in_time 0"),
            (2, "capable 1 timely 0 production_in_time 0"),
            (3, ""),
        ] {
            seat.report(
                9,
                "city_threat",
                &format!("city {city} defended 1 capable 0 timely 1 production_in_time 0"),
            );
            seat.report(
                10,
                "city_threat",
                &format!("city {city} defended 0 {extra}"),
            );
            seat.record_loss(CityId::new(city), 11, None);
        }
        let losses = &seat.city_losses;
        assert_eq!(losses[0]["defended"], true);
        assert_eq!(losses[0]["timely_relief"], 0);
        assert_eq!(losses[0]["defenders_present"], 0);
        assert_eq!(losses[0]["production_in_time"], false);
        assert_eq!(losses[1]["defenders_present"], 1);
        assert!(losses[2]["timely_relief"].is_null());
    }

    #[test]
    fn a_city_lost_after_a_seen_threat_must_have_been_defended() {
        let mut seats = Seats::default();
        let mut out = AnalysisOutput::default();
        out.context("seats", 0, Some(0), None);
        let held = |turn| {
            snapshot(
                turn,
                vec![
                    city(1, 1, 3, false),
                    city(2, 1, 3, false),
                    city(3, 1, 3, false),
                ],
            )
        };
        for turn in 0..=10 {
            seats.on_boundary(&held(turn), &mut out);
        }
        // City 1: threatened turns 8-10, a defender stood there on turn 9.
        // City 2: threatened turns 9-10, never defended. City 3: last
        // report on turn 5, long before its loss.
        for (turn, city, defended) in [
            (8, 1, 0),
            (9, 1, 1),
            (10, 1, 0),
            (9, 2, 0),
            (10, 2, 0),
            (5, 3, 0),
        ] {
            trace(
                &mut seats,
                &mut out,
                turn,
                "city_threat",
                &format!(
                    "city {city} arrival 1 need 2 standing 0 coming 0 building other defended {defended}"
                ),
            );
        }
        seats.on_boundary(
            &snapshot(
                11,
                vec![
                    city(1, 0, 3, false),
                    city(2, 0, 3, false),
                    city(3, 0, 3, false),
                ],
            ),
            &mut out,
        );
        let one = record(&out, 1);
        assert_eq!(one["cities_lost"], 3);
        assert_eq!(one["cities_lost_seen"], 2);
        assert_eq!(one["cities_lost_undefended"], 1);
        let undefended: Vec<_> = one["city_losses"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|loss| loss["seen"] == true && loss["defended"] == false)
            .map(|loss| loss["city"].as_u64().unwrap())
            .collect();
        assert_eq!(undefended, vec![2]);
    }

    #[test]
    fn an_expand_review_with_no_settler_and_no_new_city_is_a_stall() {
        let mut seats = Seats::default();
        let mut out = AnalysisOutput::default();
        out.context("seats", 0, Some(0), None);
        let founded = |turn| Event {
            entities: vec![
                Entity::Unit(crate::sim::UnitId::new(3)),
                Entity::City(CityId::new(1)),
                Entity::Civilization(1),
            ],
            ..event(turn, "settlement.city_founded", json!({"name": "x"}))
        };
        let review =
            |seats: &mut Seats, out: &mut AnalysisOutput, turn, posture: &str, settlers| {
                trace(
                    seats,
                    out,
                    turn,
                    "expansion",
                    &format!("posture {posture} sites 1 settlers {settlers} building 0 cities 2"),
                );
            };
        // The first Expand review cannot stall; the second, with a city
        // founded since, does not; the third does; a War review between
        // stretches resets the rule.
        review(&mut seats, &mut out, 10, "Expand", 0);
        seats.on_event(&founded(12), &mut out);
        review(&mut seats, &mut out, 18, "Expand", 0);
        review(&mut seats, &mut out, 26, "Expand", 0);
        review(&mut seats, &mut out, 34, "War", 0);
        review(&mut seats, &mut out, 42, "Expand", 0);
        review(&mut seats, &mut out, 50, "Expand", 1);
        // No city could build one: not a stall.
        trace(
            &mut seats,
            &mut out,
            58,
            "expansion",
            "posture Expand sites 1 settlers 0 building 0 able 0 cities 2",
        );
        // A city became able only now: not a stall until it has been able
        // for a whole review period.
        for turn in [66, 74] {
            trace(
                &mut seats,
                &mut out,
                turn,
                "expansion",
                "posture Expand sites 1 settlers 0 building 0 able 1 cities 2",
            );
        }
        let expansion = record(&out, 1)["expansion"].clone();
        assert_eq!(expansion["reviews"], 9);
        assert_eq!(expansion["expand_reviews"], 8);
        assert_eq!(expansion["stalled_reviews"], 2);
        assert_eq!(expansion["first_stall_turn"], 26);
        assert_eq!(expansion["stalled_review_turns"], 16);
        assert_eq!(expansion["stalled_on_wonders"], 0);
        assert_eq!(expansion["cities_founded"], 1);
        assert_eq!(expansion["other_reviews_with_sites"], 1);
        assert_eq!(expansion["longest_expand_gap"], 32);
    }

    #[test]
    fn expansion_stalls_keep_the_review_interval_and_wonder_context() {
        let mut seat = Seat::default();
        for turn in [90, 92, 93] {
            seat.expansion_review(turn, "posture Expand sites 1 settlers 0 building 0 able 1 cities 1 switchable 0 on_wonders 1");
        }
        assert_eq!(seat.expansion.stalled_reviews, 2);
        assert_eq!(seat.expansion.stalled_review_turns, 3);
        assert_eq!(seat.expansion.stalled_on_wonders, 2);
    }
}
