//! Per-seat play checks for judging a computer player over a whole game
//! (the "Full games" checks of the Sonata design,
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`).
//!
//! It publishes one record per civilization under `seats.civilizations`:
//! forced upkeep losses, the longest run of disorder in any of its cities,
//! turns ended with nothing being researched, each city's size when it has
//! been held [`GROWTH_TURNS`] (for comparing growth with the classic seats in
//! the same game), cities lost,
//! and the agent's own `agent.trace` reports counted by kind. It raises no
//! findings: the harness (`scripts/check-sonata.sh`) decides what fails.
use crate::analytics::{AnalysisOutput, Analyzer, Descriptor};
use crate::sim::{CityId, observation::Snapshot, trace::Event};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The age, in turns held by its nation, at which a city's size is taken
/// (the design's `GROWTH_TURNS`).
pub const GROWTH_TURNS: i32 = 60;
/// A city whose size limit is below this cannot show its growth, so it is
/// left out of the comparison (the Aqueduct-free limit).
pub const LAND_LIMIT_SIZE: i32 = 6;

/// Upkeep shortfall actions that cost the nation a building or a unit.
const FORCED_LOSSES: &[&str] = &["building_sale", "unit_upkeep_action"];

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
    cities_lost: u64,
    /// Every city that reached [`GROWTH_TURNS`] under this nation.
    aged_cities: Vec<Value>,
    /// Count and summed size of those its land could feed.
    growth_cities: u64,
    growth_size_total: i64,
    agent_traces: BTreeMap<String, u64>,
    first_traces: Vec<Value>,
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
                    "cities_lost": seat.cities_lost,
                    "growth_cities": seat.growth_cities,
                    "growth_size_total": seat.growth_size_total,
                    "growth_average_size": (seat.growth_cities > 0)
                        .then(|| seat.growth_size_total as f64 / seat.growth_cities as f64),
                    "aged_cities": seat.aged_cities,
                    "agent_traces": seat.agent_traces,
                    "first_traces": seat.first_traces,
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
            version: 1,
            events: vec!["economy.upkeep_shortfall", "agent.trace"],
            providers: vec!["cities", "civilizations", "research"],
            configuration: json!({
                "growth_turns": GROWTH_TURNS,
                "land_limit_size": LAND_LIMIT_SIZE,
                "forced_loss_actions": FORCED_LOSSES,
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
                let seat = self.seat(owner as usize);
                *seat.agent_traces.entry(kind.clone()).or_default() += 1;
                if seat.first_traces.len() < TRACE_EXAMPLES {
                    seat.first_traces.push(json!({
                        "turn": event.turn,
                        "kind": kind,
                        "detail": payload["detail"],
                    }));
                }
            }
            _ => return,
        }
        self.publish(out);
    }

    fn on_boundary(&mut self, snapshot: &Snapshot, out: &mut AnalysisOutput) {
        let turn = snapshot.turn;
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
                        self.seats.entry(lost).or_default().cities_lost += 1;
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
                self.seat(holding.owner).cities_lost += 1;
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
}
