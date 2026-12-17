//! [`ImaginedGame`]: a private game an agent builds from what its seat knows
//! and plays forward to try out plans (spec, "Planning ahead").
//!
//! It is built up field by field from the seat's knowledge, never copied
//! from the real game with things removed: the seat's own state in full;
//! tiles as its view shows them (live in sight, remembered elsewhere, a
//! resource it cannot see yet left out), and [`Assumptions`] where it knows
//! nothing; rival cities as it knows them (position, name, size, owner, and
//! the buildings shown on the map and great wonders, live in sight or as last
//! seen) and rival units it sees now (position, kind, hit points, rank and
//! fortification), both inert. Every
//! `Simulation` field is named in [`imagined_world`]'s literal, so a new
//! field does not compile until someone decides how to fill it.
//!
//! It runs the real rules with no AI inside. Its brain table is
//! [`ImaginedBrain`] for both entries: the imagined seat stays an agent seat
//! (it keeps the computer cost factor) but no agent is asked, and its
//! decisions wait in its view or take the neutral default. Rivals and
//! barbarians are inert: they move only through [`ImaginedGame::apply_as`].
//! Victory checks and barbarian uprisings are off, so an imagined game ends
//! only by the turn limit or the seat's own loss.
//!
//! Rivals it has met keep their name, civilization and starting advances
//! and count as alive though nothing of them is in sight; a rival it has not
//! met is a nameless nation with no civilization or advances. Diplomacy
//! carries the public side of the seat's own contacted relations, its own
//! standing deals and vassal links, and the last United Nations vote.
//!
//! Left out, by design or for now (also listed in the spec): relations and
//! deals between others; what a rival keeps to itself in its relation with
//! the seat (trust, offers, grievance clocks, its embassy and spy, military
//! plans); rivals' research, treasury, government and spaceship (the space
//! race starts empty); rivals' trade routes, governors, colonies and wonder
//! clocks; a rival religion's founder and holy city; the seat's governors
//! and automation (an agent seat uses neither); when the next United
//! Nations vote is due (diplomatic victory is off, so none is held);
//! barbarian camps, outbreaks, volcano clocks, climate and notifications.
//!
//! One budget per agent seat per turn processed (each `end_turn` call),
//! shared by the seat's turn, its answers and every imagined game and copy
//! made in them, bounds the work: [`IMAGINED_TURNS_PER_TURN`] turns
//! advanced, [`IMAGINED_GAMES_PER_TURN`] games built and
//! [`IMAGINED_COMMANDS_PER_TURN`] commands sent. It closes when the turn or
//! answer ends, and what was spent is forgotten when the next `end_turn`
//! starts. It is not saved: answers asked between those calls share it, so
//! after a load they start from a full budget. It counts work,
//! never time, so games stay repeatable. Imagining can be switched off
//! ([`Simulation::set_imagining`]); it is not saved.

use super::MAX_COMMANDS_PER_TURN;
use super::brain::{ImaginedBrain, settle_left_pending};
use super::view::{Planning, SeatView};
use crate::random::GameRng;
use crate::rules::Genus;
use crate::rules::game_rules::{Barbarians, Victories};
use crate::sim::{
    BARBARIANS, BrainTable, Building, City, CityId, ClimateState, Command, ControlMode, Government,
    NationScore, PLAYER_SLOTS, Player, Simulation, SpaceRace, Tech, Terrain, Tile, Unit, UnitId,
    trace,
};
use crate::world::TerrainBase;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[cfg(test)]
mod tests;

/// Imagined turns each agent seat may advance per real turn, over all its
/// imagined games and copies. Set from the Task 3 trial: 10 cost up to about
/// 0.85 of a real all-computer turn in the slowest late position
/// (`docs/superpowers/plans/2026-12-12-imagined-trial.md`).
pub const IMAGINED_TURNS_PER_TURN: u32 = 10;

/// Imagined games each agent seat may build per real turn, copies included.
/// Building one costs about a hundredth of a real turn late in a game; the
/// cap keeps a loop of builds from running unbounded.
pub const IMAGINED_GAMES_PER_TURN: u32 = 32;

/// Commands each agent seat may send to its imagined games per real turn,
/// over all of them and refused ones included: as many as one real turn
/// takes ([`MAX_COMMANDS_PER_TURN`]).
pub const IMAGINED_COMMANDS_PER_TURN: u32 = 10_000;

/// What an imagined game takes for what the seat does not know. Facts the
/// seat knows are always used; these add to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assumptions {
    /// The terrain of every tile the seat has never seen.
    pub unseen_terrain: Terrain,
    /// Seeds the imagined game's dice and its world and map seeds.
    pub seed: u64,
    /// Advances taken as already discovered somewhere, beyond the seat's
    /// own and every rival's starting advances.
    pub advances_known_elsewhere: Vec<Tech>,
    /// Great wonders taken as built, beyond those the seat's build menus
    /// already rule out.
    pub wonders_built_elsewhere: Vec<Building>,
    /// Faiths (religion catalog ids) taken as founded, beyond those its
    /// Religion screen shows.
    pub religions_founded_elsewhere: Vec<u32>,
}

impl Default for Assumptions {
    fn default() -> Self {
        Self {
            unseen_terrain: Terrain::Grassland,
            seed: 0,
            advances_known_elsewhere: Vec::new(),
            wonders_built_elsewhere: Vec::new(),
            religions_founded_elsewhere: Vec::new(),
        }
    }
}

/// Whether agents may imagine, what each agent seat has spent of its budget
/// since the current `end_turn` call started, and the rivals an imagined
/// game takes as alive though it sees nothing of them. Kept on
/// `Simulation`, not saved: the spending is cleared when each `end_turn`
/// starts. Answers asked between those calls spend it too, unsaved.
#[derive(Clone, Debug, Default)]
pub(in crate::sim) struct Imagining {
    off: bool,
    spent: BTreeMap<usize, Spent>,
    /// Empty in a real game.
    assumed_alive: BTreeSet<usize>,
}

impl Imagining {
    /// Whether an imagined game takes `owner` as alive with nothing of it in
    /// the game: a rival its seat has met.
    pub(in crate::sim) fn assumes_alive(&self, owner: usize) -> bool {
        self.assumed_alive.contains(&owner)
    }
}

/// What one seat has spent of a turn's budget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spent {
    turns: u32,
    games: u32,
    commands: u32,
}

/// What one seat may still imagine in a turn or answer, shared by every view
/// and imagined game made in it (see `SeatView::imagine`). Closed when the
/// turn or answer ends.
#[derive(Debug)]
pub(in crate::sim) struct Budget {
    turns: Cell<u32>,
    games: Cell<u32>,
    commands: Cell<u32>,
}

impl Budget {
    fn left(spent: Spent) -> Self {
        Self {
            turns: Cell::new(IMAGINED_TURNS_PER_TURN.saturating_sub(spent.turns)),
            games: Cell::new(IMAGINED_GAMES_PER_TURN.saturating_sub(spent.games)),
            commands: Cell::new(IMAGINED_COMMANDS_PER_TURN.saturating_sub(spent.commands)),
        }
    }

    /// A budget of `turns` imagined turns and the full games and commands.
    #[cfg(test)]
    pub(in crate::sim) fn with_turns(turns: u32) -> Self {
        let budget = Self::left(Spent::default());
        budget.turns.set(turns);
        budget
    }

    fn spend(cell: &Cell<u32>) -> bool {
        let left = cell.get();
        cell.set(left.saturating_sub(1));
        left > 0
    }

    /// Takes one game, which needs a turn left to play as well.
    pub(in crate::sim) fn spend_game(&self) -> bool {
        self.turns.get() > 0 && Self::spend(&self.games)
    }

    fn spend_turn(&self) -> bool {
        Self::spend(&self.turns)
    }

    fn spend_command(&self) -> bool {
        Self::spend(&self.commands)
    }

    /// Imagined turns left.
    #[cfg(test)]
    pub(in crate::sim) fn turns(&self) -> u32 {
        self.turns.get()
    }

    /// Spends what is left of the budget, so nothing kept from it builds,
    /// copies, advances or takes a command, and says what had been spent.
    fn close(&self) -> Spent {
        Spent {
            turns: IMAGINED_TURNS_PER_TURN.saturating_sub(self.turns.replace(0)),
            games: IMAGINED_GAMES_PER_TURN.saturating_sub(self.games.replace(0)),
            commands: IMAGINED_COMMANDS_PER_TURN.saturating_sub(self.commands.replace(0)),
        }
    }
}

static IMAGINED_BRAINS: BrainTable = BrainTable {
    classic: &ImaginedBrain,
    agent: &ImaginedBrain,
};

impl Simulation {
    /// Switches imagining on or off for every agent seat. While it is off,
    /// `SeatView::imagine` returns `None` and nothing is built or spent.
    /// On by default and after a load; not saved.
    pub fn set_imagining(&mut self, on: bool) {
        self.imagining.off = !on;
    }

    /// Whether agents may imagine games.
    pub fn imagining(&self) -> bool {
        !self.imagining.off
    }

    /// Gives every agent seat its full budget again. Called when each
    /// `end_turn` starts, so the budget is per `end_turn` call: the answers
    /// given before the clock advances, the seat's turn after it, and the
    /// answers that follow share one budget, so a loaded game plays its next
    /// `end_turn` the same. Answers asked between calls are not saved.
    pub(in crate::sim) fn renew_imagining(&mut self) {
        self.imagining.spent.clear();
    }

    /// What `seat` has left of this `end_turn` call's budget, shared by its
    /// views and imagined games until [`Self::close_imagining`].
    pub(super) fn open_imagining(&self, seat: usize) -> Rc<Budget> {
        let spent = self.imagining.spent.get(&seat).copied().unwrap_or_default();
        Rc::new(Budget::left(spent))
    }

    /// Records what `budget` spent for `seat` since the budget was renewed,
    /// then closes it, so an imagined game kept past its turn or answer does
    /// nothing more.
    pub(super) fn close_imagining(&mut self, seat: usize, budget: &Budget) {
        let spent = budget.close();
        if spent == Spent::default() {
            return;
        }
        self.imagining.spent.insert(seat, spent);
    }
}

/// A private game built from one seat's knowledge (see the module notes).
/// It takes the same commands and gives the same view as a real turn, and
/// copies with [`Self::copy`] to compare choices; copies share the seat's
/// budget. Nothing in it touches the real game.
pub struct ImaginedGame {
    sim: Simulation,
    seat: usize,
    budget: Rc<Budget>,
    profiler: trace::ProfileHandle,
    /// Commands sent since the last advance, for the per-turn limit.
    commands: usize,
}

impl ImaginedGame {
    pub(super) fn build(
        view: &SeatView<'_>,
        assumptions: &Assumptions,
        planning: Planning<'_>,
    ) -> Self {
        Self {
            sim: imagined_world(view, assumptions),
            seat: view.seat(),
            budget: Rc::clone(planning.budget),
            profiler: planning.profiler.clone(),
            commands: 0,
        }
    }

    /// A copy of the game as it stands, to try another choice. It takes one
    /// of the seat's imagined games for the turn (see `SeatView::imagine`)
    /// and shares the budget; `None` when no game or no imagined turn is
    /// left. Not `Clone`, which
    /// could not refuse.
    pub fn copy(&self) -> Option<Self> {
        if !self.budget.spend_game() {
            return None;
        }
        Some(Self {
            sim: self.sim.clone(),
            seat: self.seat,
            budget: Rc::clone(&self.budget),
            profiler: self.profiler.clone(),
            commands: self.commands,
        })
    }

    /// The seat's view of the imagined game, which may imagine in turn
    /// within the same budget.
    pub fn view(&self) -> SeatView<'_> {
        let planning = Planning {
            budget: &self.budget,
            profiler: &self.profiler,
        };
        SeatView::planning(&self.sim, self.seat, planning)
    }

    /// Applies `command` for the seat, as `SeatTurn::apply` does in a real
    /// turn: the same commands are refused, as is anything naming another
    /// seat's unit or city. True when accepted.
    pub fn apply(&mut self, command: Command) -> bool {
        self.apply_as(self.seat, command)
    }

    /// Applies `command` for `seat`, which may be a rival: the only way a
    /// rival moves in an imagined game. The commands an agent may not send
    /// are refused for every seat, every command past
    /// [`MAX_COMMANDS_PER_TURN`] since the last advance, and every command
    /// once the seat's [`IMAGINED_COMMANDS_PER_TURN`] are spent or its
    /// budget is closed. Each call, refused or not, spends one of those.
    pub fn apply_as(&mut self, seat: usize, command: Command) -> bool {
        self.commands += 1;
        if !self.budget.spend_command()
            || self.commands > MAX_COMMANDS_PER_TURN
            || seat >= self.sim.players.len()
            || crate::sim::commands::refused_for_agents(&command)
        {
            return false;
        }
        let _profile = self.profiler.scope("agent.imagine");
        let applied = self.sim.apply_for(seat, command);
        self.sim.flush_deferred_visibility();
        applied
    }

    /// Advances the imagined game one turn under the real rules. What the
    /// seat left waiting takes the default first, as at the end of a real
    /// turn. False, changing nothing, when the seat's imagined turns for
    /// this turn are spent or the imagined game is over.
    pub fn advance_turn(&mut self) -> bool {
        if self.sim.game_over.is_some() || !self.budget.spend_turn() {
            return false;
        }
        let _profile = self.profiler.scope("agent.imagine");
        settle_left_pending(&mut self.sim, self.seat);
        self.sim.agent_turn = None;
        self.sim.simulate_turn();
        self.sim.agent_turn = Some(self.seat);
        self.sim.flush_deferred_visibility();
        self.commands = 0;
        true
    }
}

/// A tile the seat has never seen, as `terrain` assumes it.
fn unseen_tile(terrain: Terrain) -> Tile {
    let base_terrain = match terrain {
        Terrain::Plains => TerrainBase::Plains,
        Terrain::Desert => TerrainBase::Desert,
        Terrain::Tundra => TerrainBase::Tundra,
        Terrain::Coast | Terrain::Lake => TerrainBase::Coast,
        Terrain::Sea => TerrainBase::Sea,
        Terrain::Ocean => TerrainBase::Ocean,
        Terrain::Glacier => TerrainBase::Ice,
        _ => TerrainBase::Grassland,
    };
    Tile {
        terrain,
        base_terrain,
        altitude: 0,
        hut: false,
        river: false,
        river_edges: 0,
        resource: None,
        road: false,
        railroad: false,
        irrigation: false,
        farmland: false,
        pollution: false,
        fallout: false,
        craters: false,
        base: None,
        mine: false,
        oil_well: false,
        oil_platform: false,
        owner: None,
        border_city: None,
        known_by: [false; PLAYER_SLOTS].into(),
    }
}

/// What the seat may assume of a rival, inert, in Despotism with an empty
/// treasury. One it has met keeps its name, civilization and starting
/// advances and counts as alive; one it has not met is a nameless nation
/// with no civilization or advances, counted as already destroyed so the
/// rules do not announce its fall.
fn assumed_rival(real: &Player, owner: usize, met: bool) -> Player {
    let starting = real
        .civilization_id
        .as_deref()
        .filter(|_| met)
        .and_then(crate::rules::civilizations::by_id)
        .map(|civilization| civilization.starting_techs.to_vec())
        .unwrap_or_default();
    Player {
        name: if met {
            real.name.clone()
        } else {
            format!("Nation {owner}")
        },
        civilization_id: real.civilization_id.clone().filter(|_| met),
        gold: 0,
        rates: [60, 40, 0],
        government: Government::DESPOTISM,
        history: 0,
        revolution_target: None,
        revolution_turn: None,
        mobilized: false,
        resources_reached: None,
        treasury_warned: false,
        upkeep_loss_turn: None,
        small_wonders_open: None,
        destroyed: Some(!met),
        wonders_heard_of: None,
        golden_age_ends: None,
        had_golden_age: false,
        known: starting,
        researching: Tech::UNSET,
        retired_researching_saved: None,
        research_turns: 0,
        research_goal: Tech::UNSET,
        future_techs: 0,
        pending_free_advance: None,
        research: 0,
        last_science: 0,
        control: ControlMode::Inert,
        agent_memory: Vec::new(),
        diplomatic_news: Vec::new(),
        leadership: Default::default(),
    }
}

/// The name the seat knows a rival city by: the live one in sight, its
/// remembered record otherwise.
fn known_city_name(real: &Simulation, seat: usize, id: CityId, in_sight: bool) -> String {
    let live = in_sight.then(|| real.city_by_id(id)).flatten();
    live.map(|city| city.name.clone())
        .or_else(|| {
            real.observed_map
                .cities
                .get(&(seat, id))
                .map(|(_, observed)| observed.city.name.clone())
        })
        .unwrap_or_default()
}

/// Builds the imagined game for `view`'s seat (see the module notes).
fn imagined_world(view: &SeatView<'_>, assumptions: &Assumptions) -> Simulation {
    let real = view.sim();
    let seat = view.seat();
    let map_wrap = real.map_wrap;
    let tile_count = map_wrap.tile_count();

    // Tiles as the seat knows them; borders are recomputed from the
    // imagined cities.
    let mut known = vec![false; tile_count];
    let tiles: Vec<Tile> = (0..tile_count)
        .map(|index| {
            let (x, y) = map_wrap.position(index);
            let mut tile = match view.known_tile(x, y) {
                Some(tile) => {
                    known[index] = true;
                    tile
                }
                None => unseen_tile(assumptions.unseen_terrain),
            };
            tile.owner = None;
            tile.border_city = None;
            tile.known_by.fill(false);
            tile.known_by.set(seat, known[index]);
            tile
        })
        .collect();

    // The seat's own cities and units in full; automation is the game's
    // helper, which an agent seat does not use.
    let mut cities: Vec<City> = real
        .cities
        .iter()
        .filter(|city| city.owner == seat)
        .cloned()
        .collect();
    let own_cities: Vec<CityId> = cities.iter().map(|city| city.id).collect();
    let mut units: Vec<Unit> = real
        .units
        .iter()
        .filter(|unit| unit.owner == seat)
        .cloned()
        .collect();
    for unit in &mut units {
        unit.automated = false;
    }
    let own_units: BTreeSet<UnitId> = units.iter().map(|unit| unit.id).collect();

    // Rivals' cities and units as the view shows them.
    for seen in view.known_cities() {
        if seen.owner == seat {
            continue;
        }
        let name = known_city_name(real, seat, seen.id, seen.in_sight);
        // Nobody told the seat when it was founded, and the older city wins a
        // contested tile: ids follow age, so date it by the seat's own.
        let founded = cities
            .iter()
            .filter(|own| own.owner == seat && own.id < seen.id)
            .map(|own| own.founded_turn)
            .max()
            .unwrap_or(0);
        let mut city = City::new(seen.id, seen.owner, seen.x, seen.y, name, founded);
        city.size = seen.size;
        // The buildings a person sees in it (Walls, a Harbor, a Palace, its
        // great wonders...), as the seat's combat forecast reads them.
        city.buildings = view.known_buildings(seen.id);
        cities.push(city);
    }
    for seen in view.seen_units() {
        let mut unit = Unit::new(seen.id, seen.owner, seen.kind, seen.x, seen.y);
        unit.hp = seen.hp;
        // Its rank and whether it is fortified show on the map, and the
        // seat's combat forecast reads them.
        if let Some(real) = real.unit_by_id(seen.id) {
            unit.set_experience_rank(real.veteran);
            unit.state = real.state;
        }
        units.push(unit);
    }
    let present: BTreeSet<UnitId> = units.iter().map(|unit| unit.id).collect();
    for unit in &mut units {
        if unit
            .transport
            .is_some_and(|transport| !present.contains(&transport))
        {
            unit.transport = None;
        }
    }

    // The seat's own record; assumptions for every rival and the barbarians.
    // A rival counts as met when the seat has contact with it or sees any of
    // it; the barbarians' record is the same in every game.
    let met = |owner: usize| {
        owner == BARBARIANS
            || real.contacted_pact(seat, owner).is_some()
            || cities.iter().any(|city| city.owner == owner)
            || units.iter().any(|unit| unit.owner == owner)
    };
    let met_rivals: BTreeSet<usize> = (0..real.players.len())
        .filter(|&owner| owner != seat && owner != BARBARIANS && met(owner))
        .collect();
    let players: Vec<Player> = real
        .players
        .iter()
        .enumerate()
        .map(|(owner, player)| {
            if owner == seat {
                // Its memory is the agent's, taken out of the game during
                // its turn: leave it out always, so a copy taken mid-turn
                // matches one taken between turns.
                let mut own = player.clone();
                own.agent_memory = Vec::new();
                own.diplomatic_news = Vec::new();
                own
            } else {
                assumed_rival(player, owner, met(owner))
            }
        })
        .collect();

    // Diplomacy: the seat's own contacted pairs, public fields only, its
    // own deals and vassal links, and the last United Nations vote.
    let mut diplomacy = crate::sim::diplomacy::DiplomacyState {
        relations: BTreeMap::new(),
        deals: real.diplomacy.deals.known_to(seat),
        vassalage: real.diplomacy.vassalage.known_to(seat),
        united_nations: real.diplomacy.united_nations.public(),
        weariness: real.diplomacy.weariness.known_to(seat),
        // Only a person and a computer count each other's trespassers.
        trespasses: BTreeMap::new(),
        records: real.diplomacy.records_known_to(seat),
        // Only computers keep these.
        dealings: Default::default(),
    };
    for (&(a, b), relation) in &real.diplomacy.relations {
        if (a == seat || b == seat) && relation.first_contact.is_some() {
            let other = if a == seat { b } else { a };
            diplomacy
                .relations
                .insert((a, b), relation.public_to(seat, other));
        }
    }

    // World-wide facts: what the seat knows, plus what it assumes. An
    // assumed advance, wonder or faith outside the catalogs is ignored.
    let mut global_advances: Vec<Tech> = Vec::new();
    let assumed_advances = assumptions
        .advances_known_elsewhere
        .iter()
        .copied()
        .filter(|&tech| tech.is_researchable_advance());
    for tech in players
        .iter()
        .flat_map(|player| player.known.iter().copied())
        .chain(assumed_advances)
    {
        if !global_advances.contains(&tech) {
            global_advances.push(tech);
        }
    }
    // Every build menu already rules out a great wonder built anywhere.
    let mut completed_wonders = real.completed_wonders.clone();
    for &wonder in &assumptions.wonders_built_elsewhere {
        if Building::all().any(|building| building == wonder)
            && wonder.data().genus == Genus::GreatWonder
            && !completed_wonders.contains(&wonder)
        {
            completed_wonders.push(wonder);
        }
    }
    let religion =
        real.religion
            .known_to(seat, &own_cities, &assumptions.religions_founded_elsewhere);

    // The seat's own records.
    let trade_routes = real
        .trade_routes
        .iter()
        .filter(|route| {
            own_cities.contains(&route.from_city_id) && own_cities.contains(&route.to_city_id)
        })
        .cloned()
        .collect();
    let goto_orders: BTreeMap<_, _> = real
        .goto_orders
        .iter()
        .filter(|(id, _)| own_units.contains(id))
        .collect();
    let records = real.city_records.snapshot();
    let founders = records
        .founders
        .iter()
        .filter(|(city, _)| own_cities.contains(city))
        .map(|(&city, &founder)| (city, founder))
        .collect();
    let rapture = records
        .rapture
        .iter()
        .filter(|(city, _)| own_cities.contains(city))
        .map(|(&city, &turns)| (city, turns))
        .collect();
    let owns = |wonder: Building| {
        cities
            .iter()
            .any(|city| city.owner == seat && city.has_building(wonder))
    };
    let zeus_completed_turn = real
        .zeus_completed_turn
        .filter(|_| owns(Building::STATUE_OF_ZEUS));
    let templar_completed_turn = real
        .templar_completed_turn
        .filter(|_| owns(Building::KNIGHTS_TEMPLAR));
    let colonies = real
        .colonies
        .iter()
        .filter(|colony| colony.owner == seat)
        .cloned()
        .collect();
    let structures = real
        .structures
        .iter()
        .filter(|&(&(x, y), &owner)| {
            owner == seat
                || real
                    .known_tile_for(seat, x, y)
                    .is_some_and(|tile| tile.base.is_some() && tile.base == real.tile(x, y).base)
        })
        .map(|(&at, &owner)| (at, owner))
        .collect();
    let airfields_used = real
        .airfields_used
        .iter()
        .copied()
        .filter(|at| real.structures.get(at) == Some(&seat))
        .collect();
    let conquests = real.conquests.waiting_for(&own_cities);

    // Known units and cities keep their ids; new ones count on from the
    // highest known, the seat's units' home orders included (they are drawn
    // from the unit-id sequence).
    let next_unit = units
        .iter()
        .flat_map(|unit| [unit.id.get(), unit.home_order])
        .max()
        .unwrap_or(0)
        + 1;
    let next_city = cities.iter().map(|city| city.id.get()).max().unwrap_or(0) + 1;

    let game_rules = crate::rules::game_rules::GameRules {
        barbarians: Barbarians::None,
        // It does not know the rivals' culture, which decides a conversion.
        cultural_conversions: false,
        victories: Victories {
            space_race: false,
            culture: false,
            conquest: false,
            domination: false,
            diplomatic: false,
        },
        ..real.game_rules
    };
    let seed = assumptions.seed;
    let player_count = players.len();

    let mut game = Simulation {
        trace: Default::default(),
        world_seed: seed,
        map_seed: (seed >> 32) as u32,
        civilization_count: real.civilization_count,
        game_rules,
        map_wrap,
        tiles,
        units,
        cities,
        caches: Default::default(),
        research_cache: Default::default(),
        trade_routes,
        completed_wonders,
        built_units_for_human: Vec::new(),
        built_wonders_for_human: Vec::new(),
        built_improvements_for_human: Vec::new(),
        population_limits_for_human: Vec::new(),
        advances_gained_for_human: Vec::new(),
        order_threats: Default::default(),
        human_build_preferences: Default::default(),
        space_race: SpaceRace::new(player_count),
        nation_scores: vec![NationScore::default(); player_count],
        diplomacy,
        global_advances,
        players,
        government_adoptions: vec![0; Government::count()],
        turn: real.turn,
        year: real.year,
        year_0_hack: real.year_0_hack,
        ids: crate::sim::ids::Ids::restore(UnitId::new(next_unit), CityId::new(next_city), 1),
        random: crate::sim::random_state::RandomState {
            legacy: seed | 1,
            native: Some(GameRng::new(seed as u32)),
        },
        #[cfg(test)]
        events: Vec::new(),
        notifications: Vec::new(),
        religion,
        visual_events: Default::default(),
        game_over: None,
        game_result: None,
        conquests,
        conversions: Default::default(),
        outbreaks: Default::default(),
        zeus_completed_turn,
        templar_completed_turn,
        climate: ClimateState::default(),
        observed_map: Default::default(),
        viewer: seat,
        play_seconds: 0,
        colonies,
        // Historical cuts are not part of the seat observation.
        forests: Default::default(),
        structures,
        airfields_used,
        camps: Vec::new(),
        seat_views: Default::default(),
        city_records: crate::sim::city_records::CityRecords::restore(founders, rapture),
        recon_revealed_tiles: Default::default(),
        governors: Default::default(),
        volcanoes: Default::default(),
        goto_orders: crate::sim::goto_orders::GotoOrders::restore(goto_orders),
        list_order: Default::default(),
        ai: Default::default(),
        visibility_refresh: Default::default(),
        brains: &IMAGINED_BRAINS,
        acting_seat: None,
        agents: Default::default(),
        agent_turn: Some(seat),
        imagining: Imagining {
            off: real.imagining.off,
            spent: BTreeMap::new(),
            assumed_alive: met_rivals,
        },
    };
    // The rebuilds a loaded save runs; then the seat's map memory of every
    // tile it knows and the cities on them, its sight, and the score.
    // A rival's moves left are hidden: take them as full.
    for index in 0..game.units.len() {
        if game.units[index].owner != seat {
            game.units[index].moves_left = game.unit_move_rate(&game.units[index]);
        }
    }
    game.sync_list_order();
    game.rebuild_armies();
    game.rebuild_city_ownership();
    let mut remembered = vec![vec![false; tile_count]; player_count];
    remembered[seat] = known;
    game.remember_render_map(&remembered);
    game.rebuild_observed_city_index();
    game.clear_query_caches();
    game.refresh_visibility();
    game.refresh_score_snapshot();
    game
}
