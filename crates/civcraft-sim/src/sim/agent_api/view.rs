//! [`SeatView`]: one seat's read-only view of the game, limited to what a
//! person in that seat could know.
//!
//! The seat's own state (treasury, research, cities, units) is read whole.
//! Everything else comes from the seat's knowledge: units under its live
//! sight, cities it sees or remembers, and tiles as it last saw them. A
//! resource whose reveal advance the seat lacks is never shown, on a live or
//! a remembered tile (`Simulation::resource_visible_to`).
//!
//! Forecasts ([`SeatView::can_found_at`], [`SeatView::move_path`],
//! [`SeatView::worker_jobs`]) are computed from that knowledge too, never by
//! calling the real rule on the full game, so hidden state cannot change
//! their answers. A command may still be refused or turn out differently,
//! as it would for a person.
//!
//! The queries that take a position accept any: a column wraps, and a row off
//! the map is unknown ([`SeatView::map_size`] gives the size).
//!
//! Live sight must be current when a view is read: it is kept for the viewer
//! and for every agent seat (`environment/observed_map/seat_view.rs`).

use super::imagined::{Assumptions, Budget, ImaginedGame};
use crate::sim::{
    ACTIVITY_FACTOR, Base, Building, CityId, Contamination, Government, Production, Resource,
    Simulation, Tech, Terrain, Tile, Unit, UnitId, UnitKind, WorkKind, trace,
};
use std::collections::BTreeMap;
use std::rc::Rc;

mod air;
mod cities;
mod combat;
mod diplomacy;
mod map;
mod sea;
mod upgrades;
mod victory;

#[cfg(test)]
mod tests;

pub use crate::sim::calendar::{Turn, TurnDuration};
pub use cities::{
    BudgetForecast, CityDetails, CityMood, GovernmentEstimate, GrowthRules,
    PublishedBuildingEffects, UnitSupport, allocate_trade, published_building_effects,
};
pub use combat::{BombardCityOdds, BombardOdds, CombatOdds};
pub use diplomacy::{
    Attitude, NationalPreferences, Relation, RivalCivilization, SeatDeal, TradeTable,
};
pub use map::{
    Departure, EIGHT_WAY_DIRS, EightWayDirection, ImprovementYield, MapOffset, MapSize, TilePos,
    TileYield, eight_way_direction_between, staggered_fat_cross, staggered_offset, staggered_ring,
    unwrapped_step_distance, wrapped_step_distance,
};
pub use sea::SeaSafety;
pub use victory::{CityRace, Election, VictoryRaces, spaceship_component};

/// One of the seat's own cities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnCity {
    pub id: CityId,
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub production: Production,
    /// What the city may switch to now, as its build menu offers.
    pub build_choices: Vec<Production>,
}

/// One of the seat's own units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnUnit {
    pub id: UnitId,
    pub kind: UnitKind,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub moves_left: i32,
    /// Working a tile, following a goto or standing order, or automated.
    pub busy: bool,
    /// Whether it counts towards the seat's unit upkeep: a captured unit does not.
    pub uses_support: bool,
    /// Whether it may still attack this turn: once, unless it has Blitz.
    pub can_attack: bool,
}

/// Another nation's unit under the seat's live sight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenUnit {
    pub id: UnitId,
    pub owner: usize,
    pub kind: UnitKind,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
}

/// A city the seat owns, sees or remembers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenCity {
    pub id: CityId,
    /// The owner as last seen.
    pub owner: usize,
    pub x: i32,
    pub y: i32,
    /// The size as last seen.
    pub size: i32,
    /// Seen now (or the seat's own); otherwise remembered.
    pub in_sight: bool,
    /// City Walls stand in it, as the walls drawn on the map show them: live
    /// while the city is in sight, otherwise as last seen.
    pub walls: bool,
}

/// A tile as the seat knows it: live under its sight, otherwise as it last
/// saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenTile {
    pub terrain: Terrain,
    pub river: bool,
    /// Only a resource the seat can see (it has the reveal advance).
    pub resource: Option<Resource>,
    pub hut: bool,
    pub road: bool,
    pub railroad: bool,
    pub irrigation: bool,
    pub mine: bool,
    pub pollution: bool,
    pub fallout: bool,
    pub craters: bool,
    pub base: Option<Base>,
    /// The border owner the seat is shown.
    pub owner: Option<usize>,
    /// Under the seat's live sight now.
    pub visible: bool,
}

/// A job a worker can start on its tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkOption {
    pub kind: WorkKind,
    /// Turns for this worker alone.
    pub turns: i32,
    /// Food, shields and trade the tile would yield once the job is done,
    /// worked by the seat's nearest city (the Terrain Info reading).
    pub yields: (i32, i32, i32),
}

/// A decision waiting for the seat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    /// Keep or raze a city the seat has just taken: it waits until the seat
    /// answers (`Command::AnswerCapture`).
    Capture(CityId),
    /// A first-discovery free advance to choose, among these. An agent seat's
    /// choice is left pending when it makes the discovery, as a person's is,
    /// and taken with `Command::ChooseFreeAdvance`; one still unmade at its
    /// next research turn is settled by its brain.
    FreeAdvance(Vec<Tech>),
}

/// Jobs a worker may be offered, in menu order. Pillage is destruction, not
/// a worker job, and is not offered.
const WORK_KINDS: [WorkKind; 14] = [
    WorkKind::Road,
    WorkKind::Railroad,
    WorkKind::Irrigation,
    WorkKind::Mine,
    WorkKind::Cultivate,
    WorkKind::Plant,
    WorkKind::BuildBase(Base::Fortress),
    WorkKind::BuildBase(Base::Airfield),
    WorkKind::BuildBase(Base::Barricade),
    WorkKind::BuildBase(Base::RadarTower),
    WorkKind::BuildBase(Base::Outpost),
    WorkKind::Clean(Contamination::Pollution),
    WorkKind::Clean(Contamination::Fallout),
    WorkKind::Clean(Contamination::Craters),
];

/// What a view handed to an agent carries besides the game: the imagined
/// turns it may still spend this turn, shared by every view and imagined game
/// of the seat's turn or answer, and the real game's profiler, which records
/// the agent's view queries and imagined games (`agent.view`,
/// `agent.imagine`).
#[derive(Clone, Copy)]
pub(super) struct Planning<'a> {
    pub(super) budget: &'a Rc<Budget>,
    pub(super) profiler: &'a trace::ProfileHandle,
}

/// One seat's view of the game. It holds the game only to answer questions
/// and exposes nothing the seat could not see.
#[derive(Clone, Copy)]
pub struct SeatView<'a> {
    sim: &'a Simulation,
    seat: usize,
    /// Shared only by reads of this seat between commands, or in one answer.
    cities: Option<&'a std::cell::OnceCell<Vec<OwnCity>>>,
    /// Set for the views an agent is handed; a view the game reads for
    /// itself has none and cannot imagine.
    planning: Option<Planning<'a>>,
    report: Option<&'a std::cell::OnceCell<String>>,
}

/// Aggregate races from the public victory screen. Disabled races are absent.
#[derive(Clone, Copy, Debug, Default)]
pub struct VictoryProgress {
    /// Running scores (us, strongest living rival).
    pub scores: (i64, i64),
    /// Empire culture (us, strongest rival, target).
    pub culture: Option<(i64, i64, i64)>,
    /// Our land and population percentages and the required percentage.
    pub domination: Option<(i64, i64, i64)>,
}

impl<'a> SeatView<'a> {
    pub fn victory_progress(&self) -> VictoryProgress {
        use crate::rules::engine_rules::VictoryCondition::{Culture, Domination};
        let sim = self.sim;
        let seat = self.seat();
        let standings = sim.score_standings();
        let rivals = standings
            .iter()
            .filter(|(other, _)| *other != seat && sim.player_alive(*other));
        VictoryProgress {
            scores: (
                i64::from(sim.civilization_score(seat)),
                rivals
                    .clone()
                    .map(|(_, score)| i64::from(*score))
                    .max()
                    .unwrap_or_default(),
            ),
            culture: sim.victory_enabled(Culture).then(|| {
                (
                    sim.civilization_culture(seat),
                    rivals
                        .map(|(other, _)| sim.civilization_culture(*other))
                        .max()
                        .unwrap_or_default(),
                    sim.culture_empire_target(),
                )
            }),
            domination: sim.victory_enabled(Domination).then(|| {
                let (land, people) = sim.world_shares(seat);
                (land, people, crate::sim::score::DOMINATION_PERCENT)
            }),
        }
    }

    /// The view of `seat`, a campaign civilization.
    pub(in crate::sim) fn new(sim: &'a Simulation, seat: usize) -> Self {
        debug_assert!(seat < sim.players.len());
        Self {
            sim,
            seat,
            cities: None,
            planning: None,
            report: None,
        }
    }

    /// The view an agent is handed: it may imagine, within `planning`'s
    /// budget.
    pub(super) fn planning(sim: &'a Simulation, seat: usize, planning: Planning<'a>) -> Self {
        Self {
            planning: Some(planning),
            ..Self::new(sim, seat)
        }
    }

    pub(super) fn with_report(mut self, report: &'a std::cell::OnceCell<String>) -> Self {
        self.report = Some(report);
        self
    }
    /// One bounded, write-only diagnostic per production prompt.
    pub fn report_production(&self, detail: &str) {
        if let Some(report) = self.report {
            let end = detail
                .floor_char_boundary(detail.len().min(super::session::MAX_TRACE_DETAIL_BYTES));
            let _ = report.set(detail[..end].to_owned());
        }
    }
    pub(super) fn with_city_cache(mut self, cache: &'a std::cell::OnceCell<Vec<OwnCity>>) -> Self {
        self.cities = Some(cache);
        self
    }

    /// Times a view query as `agent.view`, on the real game's profiler.
    fn profile(&self) -> Option<trace::ProfileSpan> {
        match self.planning {
            Some(planning) => planning.profiler.scope("agent.view"),
            None => self.sim.trace.profiler().scope("agent.view"),
        }
    }

    /// A private game built only from what the seat knows, to play forward:
    /// its own state in full, tiles as it knows them (`assumptions` fills
    /// the rest), rivals' cities and units as it knows them, inert. Nothing
    /// in it touches this game or its dice. See [`ImaginedGame`].
    ///
    /// `None` when imagining is switched off (`Simulation::set_imagining`),
    /// when the seat's imagined turns or games for this turn are spent or
    /// its budget is closed, or for a view the game reads for itself rather
    /// than one handed to an agent.
    ///
    /// The budget is per agent seat per turn processed (one `end_turn`
    /// call: the answers given while the turn ends, the seat's next turn and
    /// the answers after it), shared by every imagined game and copy made in
    /// them, and renewed when the next `end_turn` starts:
    /// - [`super::IMAGINED_TURNS_PER_TURN`] (10) imagined turns advanced;
    /// - [`super::IMAGINED_GAMES_PER_TURN`] (32) games built, each call here
    ///   and each [`ImaginedGame::copy`] taking one;
    /// - [`super::IMAGINED_COMMANDS_PER_TURN`] (10,000) commands sent to
    ///   imagined games, refused ones included.
    ///
    /// It closes when the turn or answer ends; after that nothing kept from
    /// it builds, copies, advances or takes a command. So a loop such as
    /// `while let Some(game) = view.imagine(&assumptions)` ends.
    pub fn imagine(&self, assumptions: &Assumptions) -> Option<ImaginedGame> {
        let planning = self.planning?;
        if !self.sim.imagining() || !planning.budget.spend_game() {
            return None;
        }
        let _profile = planning.profiler.scope("agent.imagine");
        Some(ImaginedGame::build(self, assumptions, planning))
    }

    pub(super) fn sim(&self) -> &'a Simulation {
        self.sim
    }

    /// The roster slot of this observer. This reveals no other seats.
    pub fn player_slot(&self) -> crate::sim::PlayerSlot {
        self.sim
            .player_slot(self.seat)
            .expect("seat views have a valid observer")
    }

    pub fn seat(&self) -> usize {
        self.seat
    }

    pub fn campaign_turn(&self) -> Turn {
        Turn::from_counter(self.sim.turn)
    }

    pub fn turn(&self) -> u32 {
        self.campaign_turn().get()
    }

    /// The last turn of the game, after which the score decides it (the
    /// standings screen shows it to a person).
    pub fn turn_limit(&self) -> u32 {
        u32::try_from(crate::sim::score::TURN_LIMIT).unwrap_or(0)
    }

    pub fn treasury(&self) -> i32 {
        self.sim.players[self.player_slot().index()].gold
    }

    pub fn government(&self) -> Government {
        self.sim.players[self.seat].government
    }

    /// Governments the seat may change to now.
    pub fn available_governments(&self) -> Vec<Government> {
        let _profile = self.profile();
        Government::targets()
            .iter()
            .copied()
            .filter(|&government| self.sim.can_change_government(self.seat, government))
            .collect()
    }

    pub fn researching(&self) -> Tech {
        self.sim.players[self.seat].researching
    }

    /// Advances on our science screen, including ones gained through trade.
    /// A missing research choice alone does not imply knowledge across eras.
    pub fn knows_advance(&self, tech: Tech) -> bool {
        self.sim.has_tech(self.seat, tech)
    }

    /// The seat's science-screen route, including mandatory earlier eras.
    pub fn research_path(&self, goal: Tech) -> std::sync::Arc<[Tech]> {
        let _profile = self.profile();
        self.sim.shared_research_path(self.seat, goal)
    }

    /// Project completion at a given science output using this seat's
    /// stored progress, minimum research duration and maximum duration.
    pub fn research_turns_left(&self, tech: Tech, science: i32) -> Option<i32> {
        if !tech.is_researchable_advance() || self.knows_advance(tech) {
            return None;
        }
        self.sim
            .research_turns_left(self.seat, tech, science.min(self.tech_cost(tech).max(1)))
    }

    /// Public unit pair from our civilization sheet, plus whether the
    /// once-per-game Golden Age is still available. No other seats queried.
    pub fn signature_unit(&self) -> Option<(UnitKind, UnitKind, bool)> {
        let civ = self.sim.ai_civilization(self.seat)?;
        let special = UnitKind::all().find(|k| {
            let rule = k.conquests_rule();
            rule.category == "unique" && rule.unique_civilization == civ.noun
        })?;
        let id = special.conquests_rule().replacement_id()?;
        let base = UnitKind::all().find(|k| k.conquests_rule().id == id)?;
        Some((special, base, !self.sim.players[self.seat].had_golden_age))
    }

    /// Published strategic inputs for a unit. Their locations remain
    /// subject to the normal reveal rules.
    pub fn unit_inputs(&self, kind: UnitKind) -> Vec<Resource> {
        kind.required_resources()
    }

    /// Revealed resources available at our capital, including active imports.
    /// This exposes the supply result, never the network through foreign land.
    pub fn has_resource(&self, resource: Resource) -> bool {
        let _profile = self.profile();
        self.sim.resource_visible_to(self.seat, resource)
            && self
                .sim
                .capital_of(self.seat)
                .is_some_and(|capital| self.sim.resource_connected_to_city(capital, resource))
    }

    /// Advances the seat may research now.
    pub fn research_choices(&self) -> Vec<Tech> {
        let _profile = self.profile();
        Tech::all()
            .filter(|&tech| self.sim.tech_available(self.seat, tech))
            .collect()
    }

    /// What the advance costs the seat, as its science screen shows. As in
    /// Civ III, the cost falls with each nation the seat has met that knows it.
    pub fn tech_cost(&self, tech: Tech) -> i32 {
        let _profile = self.profile();
        self.sim.target_cost(self.seat, tech)
    }

    pub fn cities(&self) -> Vec<OwnCity> {
        let _profile = self.profile();
        match self.cities {
            Some(cache) => cache.get_or_init(|| self.read_cities()).clone(),
            None => self.read_cities(),
        }
    }

    fn read_cities(&self) -> Vec<OwnCity> {
        let _profile = self
            .planning
            .and_then(|p| p.profiler.scope("agent.view.cities"));
        let started_memos = self.sim.ai.advisor_cache.begin_memos();
        let result = self
            .sim
            .cities
            .iter()
            .filter(|city| city.owner == self.seat)
            .map(|city| OwnCity {
                id: city.id,
                x: city.x,
                y: city.y,
                size: city.size,
                production: city.production,
                build_choices: UnitKind::all()
                    .map(Production::Unit)
                    .chain(
                        Building::all()
                            .filter(|&building| !self.sim.building_excluded(building))
                            .map(Production::Building),
                    )
                    .filter(|&choice| {
                        self.sim.can_produce(city, choice)
                            && self.sim.can_change_production(city, choice)
                    })
                    .collect(),
            })
            .collect();
        if started_memos {
            self.sim.ai.advisor_cache.finish_memos();
        }
        result
    }

    /// Whether the seat's own `unit`, a Scientific Leader in the capital, can
    /// start an Age of Science now ([`Command::StartAgeOfScience`]).
    pub fn can_start_age_of_science(&self, unit: UnitId) -> bool {
        let _profile = self.profile();
        self.own_unit(unit)
            .is_some_and(|unit| self.sim.can_start_age_of_science(unit))
    }

    /// A sentry must wake before it can take a step. A standing watch is
    /// separate from work or an order in progress (OwnUnit::busy).
    pub fn is_sentry(&self, unit: UnitId) -> bool {
        self.own_unit(unit)
            .is_some_and(|u| u.state == crate::sim::UnitState::Sentry)
    }

    pub fn units(&self) -> Vec<OwnUnit> {
        let _profile = self.profile();
        self.sim
            .units
            .iter()
            .filter(|unit| unit.owner == self.seat)
            .map(|unit| OwnUnit {
                id: unit.id,
                kind: unit.kind,
                x: unit.x,
                y: unit.y,
                hp: unit.hp,
                moves_left: unit.moves_left,
                busy: unit.work_left > 0
                    || unit.automated
                    || unit.order.is_some()
                    || self.sim.goto_orders.has(unit.id),
                uses_support: unit.uses_support(),
                can_attack: Simulation::may_attack_again(unit),
            })
            .collect()
    }

    /// Other nations' units the seat sees now: not carried, and on a stealth
    /// layer only where its sight detects them.
    pub fn seen_units(&self) -> Vec<SeenUnit> {
        let _profile = self.profile();
        self.sim
            .units
            .iter()
            .filter(|unit| {
                unit.owner != self.seat && self.sim.unit_visible_to_seat(self.seat, unit)
            })
            .map(|unit| SeenUnit {
                id: unit.id,
                owner: unit.owner,
                kind: unit.kind,
                x: unit.x,
                y: unit.y,
                hp: unit.hp,
            })
            .collect()
    }

    /// The seat's own cities, cities it sees now, and cities it remembers as
    /// it last saw them, by id.
    pub fn known_cities(&self) -> Vec<SeenCity> {
        let _profile = self.profile();
        let (sim, seat) = (self.sim, self.seat);
        let seen_at = |x: i32, y: i32| sim.seat_has_seen(seat, sim.map_wrap.index(x, y));
        let mut cities: BTreeMap<CityId, SeenCity> = sim
            .observed_map
            .cities
            .iter()
            .filter(|((observer, _), _)| *observer == seat)
            .map(|(_, (_, observed))| &observed.city)
            .filter(|city| seen_at(city.x, city.y) && !sim.seat_sees_at(seat, city.x, city.y))
            .map(|city| {
                let record = SeenCity {
                    id: city.id,
                    owner: city.owner,
                    x: city.x,
                    y: city.y,
                    size: city.size,
                    in_sight: false,
                    walls: city.buildings.contains(&Building::CITY_WALLS),
                };
                (city.id, record)
            })
            .collect();
        for city in &sim.cities {
            let in_sight = city.owner == seat || sim.seat_sees_at(seat, city.x, city.y);
            if in_sight {
                let record = SeenCity {
                    id: city.id,
                    owner: city.owner,
                    x: city.x,
                    y: city.y,
                    size: city.size,
                    in_sight,
                    walls: city.buildings.contains(&Building::CITY_WALLS),
                };
                cities.insert(city.id, record);
            }
        }
        cities.into_values().collect()
    }

    /// The tile as the seat knows it; `None` where it has no record of it.
    pub fn tile(&self, x: i32, y: i32) -> Option<SeenTile> {
        let _profile = self.profile();
        let (x, y) = self.on_map(x, y)?;
        let tile = self.known_tile(x, y)?;
        Some(SeenTile {
            terrain: tile.terrain,
            river: tile.river,
            resource: tile.active_resource(),
            hut: tile.hut,
            road: tile.road,
            railroad: tile.railroad,
            irrigation: tile.irrigation,
            mine: tile.mine,
            pollution: tile.pollution,
            fallout: tile.fallout,
            craters: tile.craters,
            base: tile.base,
            owner: self.sim.displayed_tile_owner_for(self.seat, x, y),
            visible: self.sim.seat_sees_at(self.seat, x, y),
        })
    }

    /// Whether a city here would never need an Aqueduct, as far as the seat
    /// knows the waters around it.
    pub fn has_fresh_water(&self, x: i32, y: i32) -> bool {
        crate::world::has_fresh_water(self.sim.map_wrap, (x, y), |x, y| {
            self.known_tile(x, y).as_ref().map(Into::into)
        })
    }

    /// Minimum map distance between two cities under the campaign rules.
    pub fn minimum_city_distance(&self) -> i32 {
        crate::sim::economy::ruleset::CityEconomySettings::campaign().city_min_distance
    }

    /// Whether the seat may found a city here as far as it knows: a known
    /// tile that takes a city, no city it knows of too near, and no border
    /// of a nation it is not at war with.
    pub fn can_found_at(&self, x: i32, y: i32) -> bool {
        let _profile = self.profile();
        let Some((x, y)) = self.on_map(x, y) else {
            return false;
        };
        let Some(tile) = self.known_tile(x, y) else {
            return false;
        };
        if !tile.terrain.allows_city() {
            return false;
        }
        if self
            .sim
            .displayed_tile_owner_for(self.seat, x, y)
            .is_some_and(|owner| owner != self.seat && !self.sim.at_war(owner, self.seat))
        {
            return false;
        }
        let min_distance = self.minimum_city_distance();
        let too_near = |(cx, cy): (i32, i32)| self.sim.map_distance(x, y, cx, cy) < min_distance;
        // A site whose owner it knows without a city record counts too.
        let remembered_sites = self
            .sim
            .observed_map
            .city_owners
            .range((self.seat, 0)..=(self.seat, usize::MAX))
            .map(|(&(_, index), _)| self.sim.map_wrap.position(index));
        !self
            .known_cities()
            .iter()
            .map(|city| (city.x, city.y))
            .chain(remembered_sites)
            .any(too_near)
    }

    /// The steps the seat's unit would take to reach (x, y), planned over the
    /// map as the seat knows it, as a goto order plans them. Each step is a
    /// move on the doubled grid, `(dx, dy)` with `dx` counted in half tiles
    /// (`(2, 0)` is east, `(1, 1)` south-east), not a tile. Empty when the
    /// unit is already there; `None` for another seat's unit or no route.
    pub fn move_path(&self, unit: UnitId, x: i32, y: i32) -> Option<Vec<(i32, i32)>> {
        let _profile = self.profile();
        let unit = self.own_unit(unit)?;
        let (x, y) = self.on_map(x, y)?;
        if (unit.x, unit.y) == (x, y) {
            return Some(Vec::new());
        }
        let path = self.sim.plan_route(unit, x, y, Some(self.seat));
        (!path.is_empty()).then_some(path)
    }

    /// The jobs the seat's worker could start on its own tile, how long each
    /// takes it alone, and what the tile would yield after. Empty for another
    /// seat's unit, a unit that is not a worker or a tile out of sight.
    pub fn worker_jobs(&self, unit: UnitId) -> Vec<WorkOption> {
        let _profile = self.profile();
        let Some(unit) = self.own_unit(unit) else {
            return Vec::new();
        };
        let (x, y) = (unit.x, unit.y);
        if !unit.kind.is_worker() || !self.sim.seat_sees_at(self.seat, x, y) {
            return Vec::new();
        }
        let Some(tile) = self.known_tile(x, y) else {
            return Vec::new();
        };
        let rate = self.sim.activity_rate(unit).max(1);
        WORK_KINDS
            .into_iter()
            .chain(std::iter::once(WorkKind::Colony))
            .filter_map(|kind| {
                let (after, time) = self.work_projection(unit, &tile, kind)?;
                Some(WorkOption {
                    kind,
                    turns: (time * ACTIVITY_FACTOR + rate - 1) / rate,
                    yields: self.tile_yields(x, y, &after),
                })
            })
            .collect()
    }

    /// Decisions waiting for the seat.
    pub fn pending(&self) -> Vec<Pending> {
        let _profile = self.profile();
        let mut pending = Vec::new();
        if let Some(capture) = self.sim.capture_decision_for(self.seat) {
            pending.push(Pending::Capture(capture.city_id));
        }
        let choices = self.sim.free_advance_choices(self.seat);
        if !choices.is_empty() {
            pending.push(Pending::FreeAdvance(choices));
        }
        pending
    }

    /// The position with its column wrapped; `None` for a row off the map.
    fn on_map(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        self.sim.map_wrap.normalize(x, y)
    }

    fn own_unit(&self, id: UnitId) -> Option<&'a Unit> {
        self.sim
            .unit_by_id(id)
            .filter(|unit| unit.owner == self.seat)
    }

    /// The tile as the seat knows it, with a resource it cannot see removed.
    pub(super) fn known_tile(&self, x: i32, y: i32) -> Option<Tile> {
        let mut tile = self.sim.known_tile_for(self.seat, x, y)?.clone();
        if tile
            .resource
            .is_some_and(|resource| !self.sim.resource_visible_to(self.seat, resource))
        {
            tile.resource = None;
        }
        Some(tile)
    }

    /// The tile after `kind` is done on it and the job's base time in turns,
    /// judged on the seat's copy of the tile. `None` when the job cannot
    /// start. Mirrors `begin_work`'s conditions.
    fn work_projection(&self, unit: &Unit, tile: &Tile, kind: WorkKind) -> Option<(Tile, i32)> {
        let sim = self.sim;
        let position = (unit.x, unit.y);
        if unit.transport.is_some() {
            return None;
        }
        if kind == WorkKind::Colony {
            // A colony has no action enabler: its site is checked directly.
            let site = sim.city_at(unit.x, unit.y).is_none()
                && !sim.has_colony_at(unit.x, unit.y)
                && tile.owner.is_none()
                && tile.active_resource().is_some_and(|resource| {
                    (resource.is_luxury() || resource.is_strategic())
                        && sim.resource_visible_to(unit.owner, resource)
                });
            return (site && unit.moves_left > 0).then(|| (tile.clone(), 0));
        }
        if !sim
            .work_action_available_for_unit_with_tile(unit, kind, position, Some(tile))
            .unwrap_or(false)
        {
            return None;
        }
        let mut after = tile.clone();
        match kind {
            WorkKind::Road if !tile.road => {}
            WorkKind::Railroad if !tile.railroad => {}
            WorkKind::Irrigation if !tile.irrigation => {}
            WorkKind::Mine if !tile.mine => {}
            WorkKind::BuildBase(base)
                if tile.base != Some(base) && sim.city_at(unit.x, unit.y).is_none() => {}
            WorkKind::Clean(target) if tile.has_contamination(target) => {
                match target {
                    Contamination::Pollution => after.pollution = false,
                    Contamination::Fallout => after.fallout = false,
                    Contamination::Craters => after.craters = false,
                }
                let time = sim.work_activity_time(kind, tile.terrain).ok()?;
                return (time > 0).then_some((after, time));
            }
            WorkKind::Cultivate | WorkKind::Plant => {
                // Reads the unit's tile and its neighbours' terrain, all
                // under the worker's own sight.
                let (terrain, _) = sim.terrain_work(unit, kind)?;
                let time = sim.work_activity_time(kind, tile.terrain).ok()?;
                after.apply_terrain_change(terrain);
                return (time > 0).then_some((after, time));
            }
            _ => return None,
        }
        if !crate::sim::action_rules::apply_work_extra(&mut after, kind) {
            return None;
        }
        let time = sim.work_activity_time(kind, tile.terrain).ok()?;
        (time > 0).then_some((after, time))
    }
}
