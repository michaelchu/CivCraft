//! Direct serde schema for the current CivCraft campaign save format.

use crate::rules::game_rules::GameRules;
use crate::sim::military::war_weariness::WarWeariness;
use crate::sim::{
    Building, CityGovernor, ClimateState, GameRng, Government, GovernorSheet, MapWrap, NationScore,
    Player, ProductionOrders, Simulation, SpaceRace, Spaceship, Tech, Tile, Unit, diplomacy,
    government, guards, list_order, notifications, observed_map, settlement,
};
use crate::sim::{CitizenAge, urban::conversion::Conversions};
use crate::sim::{CityId, Leadership, UnitId};
use crate::sim::{
    ai::AiState, diplomacy::DiplomacyState, governor::Governors, ids::Ids,
    random_state::RandomState,
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

type PairMemory<T> = BTreeMap<(usize, usize), T>;

/// Each ship's owner and passenger, and each passenger's owner and ship.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct RetiredFerries([BTreeMap<UnitId, (usize, RetiredFerryState)>; 2]);

#[derive(Serialize, Deserialize)]
enum RetiredFerryState {
    Free,
    Assigned(UnitId),
}

/// A city's influence, dominant faith and announced faiths.
type RetiredCityFaith = (BTreeMap<u32, i32>, Option<u32>, BTreeSet<u32>);

/// Was our religion system: the founded faiths, each city's influence,
/// dominant faith and announced faiths, and each nation's declaration. Read
/// from old saves and dropped, so that the positional layout stays frozen.
#[derive(Default, Serialize, Deserialize)]
struct RetiredReligion {
    religions: Vec<(u32, String, u8, usize, CityId)>,
    cities: BTreeMap<CityId, RetiredCityFaith>,
    nations: BTreeMap<usize, (Option<u32>, RetiredFaithPolicy, Option<i32>)>,
}

#[derive(Serialize, Deserialize)]
enum RetiredFaithPolicy {
    Tolerant,
    Devout,
    Missionary,
}

/// The game rules of the frozen layouts. Later ones are saved beside them
/// (`SavedCampaign`).
#[derive(Serialize, Deserialize)]
struct SavedGameRules {
    difficulty: crate::rules::game_rules::Difficulty,
    barbarians: crate::rules::game_rules::Barbarians,
    aggression: crate::rules::game_rules::Aggression,
    victories: crate::rules::game_rules::Victories,
}

impl SavedGameRules {
    fn new(rules: GameRules) -> Self {
        let GameRules {
            difficulty,
            barbarians,
            aggression,
            victories,
            cultural_conversions: _,
        } = rules;
        Self {
            difficulty,
            barbarians,
            aggression,
            victories,
        }
    }

    fn into_rules(self) -> GameRules {
        GameRules {
            difficulty: self.difficulty,
            barbarians: self.barbarians,
            aggression: self.aggression,
            victories: self.victories,
            ..GameRules::default()
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedCore<'a> {
    world_seed: u64,
    map_seed: u32,
    civilization_count: usize,
    game_rules: SavedGameRules,
    map_wrap: MapWrap,
    tiles: Cow<'a, [Tile]>,
    units: Cow<'a, [Unit]>,
    cities: Vec<super::city_record::SavedCity<'a>>,
    /// Retired trade routes retain their positional save slot.
    retired_trade_routes: Vec<(CityId, CityId, String)>,
    completed_wonders: Cow<'a, [Building]>,
    spaceships: Cow<'a, [Spaceship]>,
    nation_scores: Cow<'a, [NationScore]>,
    united_nations: Cow<'a, crate::sim::united_nations::UnitedNations>,
    // Retired pursuit state. Keep both slots for existing campaign saves.
    hunter_targets: BTreeMap<UnitId, UnitId>,
    previous_naval_positions: BTreeMap<UnitId, (i32, i32)>,
    diplomacy: Cow<'a, BTreeMap<(usize, usize), diplomacy::Relation>>,
    vassalage: Cow<'a, diplomacy::vassalage::VassalState>,
    deals: Cow<'a, diplomacy::DealState>,
    retired_religion: RetiredReligion,
    /// Was one Apollo Program for the world; each nation needs its own now.
    retired_apollo_completed: bool,
    global_advances: Cow<'a, [Tech]>,
    players: Cow<'a, [Player]>,
    government_adoptions: Cow<'a, [i32]>,
    turn: i32,
    year: i32,
    // Positional save slot. Only older writers encoded zero as (1, true).
    legacy_zero: bool,
    next_unit_id: UnitId,
    next_city_id: CityId,
    rng: u64,
    notifications: Cow<'a, [notifications::Notification]>,
    next_notification_id: u64,
    game_over: Cow<'a, Option<String>>,
    game_result: Option<crate::sim::GameResult>,
    conquests: Cow<'a, crate::sim::raze::Conquests>,
    outbreaks: Cow<'a, [crate::sim::Outbreak]>,
    /// Retired climate pressure retains its positional save slot.
    retired_climate_pressure: [(i32, i32); 2],
    zeus_completed_turn: Option<i32>,
    templar_completed_turn: Option<i32>,
}

/// A war plan as saves have held it since they carried a countdown, a reason
/// and a place to muster. A plan is now only there or not.
#[derive(Serialize, Deserialize)]
struct SavedWarPlan {
    /// Zero or more while the war is still to come.
    countdown: i32,
    reason: SavedWarReason,
    objective: Option<SavedWarObjective>,
    readiness_waited: u16,
}

#[derive(Serialize, Deserialize)]
enum SavedWarReason {
    Spoils,
    Hatred,
    Excuse,
    Alliance,
    Space,
    Behavior,
}

#[derive(Serialize, Deserialize)]
struct SavedWarObjective {
    city: CityId,
    muster_city: CityId,
    staging: (i32, i32),
    kind: SavedObjectiveKind,
}

#[derive(Serialize, Deserialize)]
enum SavedObjectiveKind {
    Land,
    Naval,
}

impl SavedWarPlan {
    fn standing() -> Self {
        Self {
            countdown: 0,
            reason: SavedWarReason::Hatred,
            objective: None,
            readiness_waited: 0,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedAi<'a> {
    /// Retired: gold put aside for upgrades. Kept so saves still load.
    ai_purchase_reserve: Cow<'a, BTreeMap<usize, i32>>,
    city_founders: Cow<'a, BTreeMap<CityId, usize>>,
    ai_war_plans: PairMemory<SavedWarPlan>,
    /// Retired: turns until the next warning about a spaceship.
    retired_space_warnings: PairMemory<i32>,
    /// Was `ai_free_bulbs`, which no rule keeps any more: always empty, kept so
    /// that the positional layout stays frozen.
    retired_free_bulbs: BTreeMap<usize, i32>,
    ai_ground_targets: Cow<'a, BTreeMap<UnitId, CityId>>,
    ai_settlement_targets: Cow<'a, BTreeMap<UnitId, settlement::SettlementReservation>>,
    ai_diplomatic_memory: Cow<'a, PairMemory<diplomacy::DiplomaticMemory>>,
    /// Retired: commerce, loyalty and grievance, and when each last moved.
    retired_relationship_memory: PairMemory<([i32; 4], [Option<i32>; 3])>,
    /// Retired: which ship was to fetch whom. Read and dropped.
    ai_ferries: RetiredFerries,
    ai_government_cache: Cow<'a, BTreeMap<usize, government::GovernmentAdvisorCache>>,
    ai_air_raid_turn: Cow<'a, PairMemory<i32>>,
    ai_city_bombed_turn: Cow<'a, BTreeMap<CityId, i32>>,
}

#[derive(Serialize, Deserialize)]
struct SavedWorld<'a> {
    climate_current: [i32; 2],
    ai_guard_targets: Cow<'a, BTreeMap<UnitId, guards::GuardTarget>>,
    ai_unit_guards: Cow<'a, BTreeMap<UnitId, guards::GuardState>>,
    city_governors: Cow<'a, BTreeMap<CityId, CityGovernor>>,
    production_governors: Cow<'a, BTreeMap<CityId, ProductionOrders>>,
    governor_default: Option<GovernorSheet>,
    city_rapture: Cow<'a, BTreeMap<CityId, i32>>,
    smoking_volcanoes: Cow<'a, BTreeMap<(i32, i32), i32>>,
    unit_goto_tiles: Cow<'a, BTreeMap<UnitId, (i32, i32)>>,
    list_order: list_order::ListOrder,
    native_random: Option<GameRng>,
    cargo_order: BTreeMap<UnitId, Vec<UnitId>>,
    observed_map: Cow<'a, observed_map::ObservedMap>,
    viewer: usize,
    play_seconds: u64,
    colonies: Cow<'a, [crate::sim::urban::colonies::Colony]>,
    /// Always empty now: see [`SavedCampaign::camps`].
    old_camps: Vec<SavedUnplacedCamp>,
    seat_views: Cow<'a, observed_map::SeatViews>,
}

/// A camp as saves up to 0x40 knew it: its units, not its tile. It cannot be
/// placed, so loading one drops it.
#[derive(Serialize, Deserialize)]
struct SavedUnplacedCamp {
    tribe: String,
    units: Vec<UnitId>,
}

/// The 0x3E layout, still readable as a complete save. Keep the old
/// positional fields together so decoding does not rely on a missing tail
/// being distinguishable from a truncated file.
#[derive(Serialize, Deserialize)]
pub(super) struct SavedCampaignV62<'a> {
    core: SavedCore<'a>,
    ai: SavedAi<'a>,
    world: SavedWorld<'a>,
}

/// The 0x3F layout, readable for the same reason.
#[derive(Serialize, Deserialize)]
pub(super) struct SavedCampaignV63<'a> {
    state: SavedCampaignV62<'a>,
    // Whether the worker has already entered automation changes its next
    // order, even when the previous task had no destination.
    worker_tasks: Cow<'a, BTreeSet<UnitId>>,
}

/// The 0x40 layout, readable for the same reason.
#[derive(Serialize, Deserialize)]
pub(super) struct SavedCampaignV64<'a> {
    state: SavedCampaignV63<'a>,
    /// `City::engineer_shields` of the cities that have any.
    engineer_shields: BTreeMap<CityId, i32>,
}

impl<'a> SavedCampaignV64<'a> {
    pub(super) fn from_game(game: &'a Simulation) -> Self {
        Self {
            state: SavedCampaignV63::from_game(game),
            engineer_shields: game
                .cities
                .iter()
                .filter(|city| city.engineer_shields != 0)
                .map(|city| (city.id, city.engineer_shields))
                .collect(),
        }
    }

    fn into_game(self) -> Result<Simulation, &'static str> {
        let mut game = self.state.into_game()?;
        for (id, shields) in self.engineer_shields {
            match game.cities.iter_mut().find(|city| city.id == id) {
                Some(city) if shields > 0 => city.engineer_shields = shields,
                _ => return Err("Invalid Civil Engineer store"),
            }
        }
        Ok(game)
    }
}

/// What a city remembers of its nations (`City::former_culture`,
/// `conversion_immunity` and `citizen_ages`).
#[derive(Serialize, Deserialize)]
struct SavedCityCulture {
    former: Vec<(usize, i32)>,
    immunity: i32,
    ages: Vec<CitizenAge>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedCampaign<'a> {
    state: SavedCampaignV64<'a>,
    /// `City::whip_turns` of the cities that have any.
    whip_turns: BTreeMap<CityId, i32>,
    /// None for a campaign loaded from an older layout.
    city_culture: Option<BTreeMap<CityId, SavedCityCulture>>,
    conversions: Cow<'a, Conversions>,
    cultural_conversions: bool,
    /// The units with `Unit::attacked`, then those with `Unit::promotion_due`.
    attacked: BTreeSet<UnitId>,
    promotion_due: BTreeSet<UnitId>,
    camps: Cow<'a, [crate::sim::environment::camps::Camp]>,
    /// `City::draft_turns` of the cities that have any. None in an older
    /// save, whose drafts each kept their own 20 turns.
    draft_turns: Option<BTreeMap<CityId, i32>>,
    weariness: Cow<'a, WarWeariness>,
    structures: Cow<'a, BTreeMap<(i32, i32), usize>>,
    /// `Player::leadership` of every player; empty from an older layout.
    leadership: Vec<Leadership>,
    /// `Unit::leader_name` of the Leaders that have one.
    leader_names: BTreeMap<UnitId, String>,
}

impl<'a> SavedCampaign<'a> {
    #[cfg(test)]
    pub(super) fn with_old_positions(game: &'a Simulation) -> Self {
        let mut old = Self::from_game(game);
        old.state.state.state.core.previous_naval_positions =
            game.units.iter().map(|u| (u.id, (u.x, u.y))).collect();
        old
    }

    pub(super) fn from_game(game: &'a Simulation) -> Self {
        let ids = |flag: fn(&crate::sim::Unit) -> bool| {
            game.units
                .iter()
                .filter(|unit| flag(unit))
                .map(|unit| unit.id)
                .collect()
        };
        Self {
            state: SavedCampaignV64::from_game(game),
            whip_turns: game
                .cities
                .iter()
                .filter(|city| city.whip_turns != 0)
                .map(|city| (city.id, city.whip_turns))
                .collect(),
            city_culture: Some(
                game.cities
                    .iter()
                    .map(|city| {
                        let culture = SavedCityCulture {
                            former: city.former_culture.clone(),
                            immunity: city.conversion_immunity,
                            ages: city.citizen_ages.clone(),
                        };
                        (city.id, culture)
                    })
                    .collect(),
            ),
            conversions: Cow::Borrowed(&game.conversions),
            cultural_conversions: game.game_rules.cultural_conversions,
            attacked: ids(|unit| unit.attacked),
            promotion_due: ids(|unit| unit.promotion_due),
            camps: Cow::Borrowed(&game.camps),
            draft_turns: Some(
                game.cities
                    .iter()
                    .filter(|city| city.draft_turns != 0)
                    .map(|city| (city.id, city.draft_turns))
                    .collect(),
            ),
            weariness: Cow::Borrowed(&game.diplomacy.weariness),
            structures: Cow::Borrowed(&game.structures),
            leadership: game
                .players
                .iter()
                .map(|player| player.leadership.clone())
                .collect(),
            leader_names: game
                .units
                .iter()
                .filter_map(|unit| Some((unit.id, unit.leader_name?.to_owned())))
                .collect(),
        }
    }

    pub(super) fn into_game(self) -> Result<Simulation, &'static str> {
        const INVALID: &str = "Invalid city culture record";
        let mut game = self.state.into_game()?;
        for unit in &mut game.units {
            unit.attacked = self.attacked.contains(&unit.id);
            unit.promotion_due = self.promotion_due.contains(&unit.id);
            unit.leader_name = self
                .leader_names
                .get(&unit.id)
                .and_then(|name| catalog_leader_name(name));
        }
        for (player, leadership) in game.players.iter_mut().zip(self.leadership) {
            player.leadership = leadership;
        }
        game.camps = self.camps.into_owned();
        for (id, turns) in self.whip_turns {
            match game.cities.iter_mut().find(|city| city.id == id) {
                Some(city) if turns > 0 => city.whip_turns = turns,
                _ => return Err("Invalid forced labor timer"),
            }
        }
        match self.draft_turns {
            Some(timers) => {
                for (id, turns) in timers {
                    match game.cities.iter_mut().find(|city| city.id == id) {
                        Some(city) if turns > 0 => city.draft_turns = turns,
                        _ => return Err("Invalid draft timer"),
                    }
                }
            }
            None => {
                let turn = game.turn;
                for city in &mut game.cities {
                    city.join_draft_timers(turn);
                }
            }
        }
        if !self.weariness.valid(game.players.len()) {
            return Err("Invalid war weariness");
        }
        game.diplomacy.weariness = self.weariness.into_owned();
        let players = game.players.len();
        let map = game.map_wrap;
        if self.structures.iter().any(|(&(x, y), &owner)| {
            owner >= players || !(0..map.width()).contains(&x) || !(0..map.height()).contains(&y)
        }) {
            return Err("Invalid structure");
        }
        game.structures = self.structures.into_owned();
        game.give_airfields_owners();
        game.game_rules.cultural_conversions = self.cultural_conversions;
        game.conversions = self.conversions.into_owned();
        if !game.conversions.is_valid(players, game.ids.city_bound()) {
            return Err(INVALID);
        }
        let turn = game.turn;
        let Some(mut saved) = self.city_culture else {
            // Older saves kept no dates: count the citizens as born with the
            // city, and the foreign ones as taken now.
            for city in &mut game.cities {
                city.record_citizen_ages(city.size, city.founded_turn);
                for age in &mut city.citizen_ages {
                    age.taken = (age.nation != city.owner).then_some(turn);
                }
            }
            return Ok(game);
        };
        for city in &mut game.cities {
            let culture = saved.remove(&city.id).ok_or(INVALID)?;
            if culture.immunity < 0
                || culture
                    .former
                    .iter()
                    .any(|&(nation, points)| nation >= players || points <= 0)
                || culture.ages.iter().any(|age| {
                    age.nation >= players
                        || !(1..=city.size).contains(&age.count)
                        || age.born > turn
                        || age.taken.is_some_and(|taken| taken > turn)
                })
            {
                return Err(INVALID);
            }
            city.former_culture = culture.former;
            city.conversion_immunity = culture.immunity;
            city.citizen_ages = culture.ages;
        }
        Ok(game)
    }
}

/// `name` as the civilizations' lists of Great Leaders hold it.
fn catalog_leader_name(name: &str) -> Option<&'static str> {
    crate::rules::native::civilizations()
        .civilizations
        .iter()
        .flat_map(|civ| civ.military_leaders.iter().chain(&civ.scientific_leaders))
        .find(|listed| *listed == name)
        .map(String::as_str)
}

impl<'a> From<SavedCampaignV64<'a>> for SavedCampaign<'a> {
    fn from(state: SavedCampaignV64<'a>) -> Self {
        Self {
            state,
            whip_turns: BTreeMap::new(),
            city_culture: None,
            conversions: Cow::default(),
            cultural_conversions: GameRules::default().cultural_conversions,
            attacked: BTreeSet::new(),
            promotion_due: BTreeSet::new(),
            camps: Cow::default(),
            draft_turns: None,
            weariness: Cow::default(),
            structures: Cow::default(),
            leadership: Vec::new(),
            leader_names: BTreeMap::new(),
        }
    }
}

impl<'a> From<SavedCampaignV63<'a>> for SavedCampaign<'a> {
    fn from(state: SavedCampaignV63<'a>) -> Self {
        Self::from(SavedCampaignV64 {
            state,
            engineer_shields: BTreeMap::new(),
        })
    }
}

impl<'a> From<SavedCampaignV62<'a>> for SavedCampaign<'a> {
    fn from(state: SavedCampaignV62<'a>) -> Self {
        Self::from(SavedCampaignV63 {
            state,
            worker_tasks: Cow::default(),
        })
    }
}

impl<'a> SavedCampaignV63<'a> {
    pub(super) fn from_game(game: &'a Simulation) -> Self {
        Self {
            state: SavedCampaignV62::from_game(game),
            worker_tasks: Cow::Borrowed(&game.ai.memory.worker_tasks),
        }
    }

    fn into_game(self) -> Result<Simulation, &'static str> {
        let mut game = self.state.into_game()?;
        game.ai.memory.worker_tasks = self.worker_tasks.into_owned();
        Ok(game)
    }
}

impl<'a> SavedCampaignV62<'a> {
    pub(super) fn from_game(game: &'a Simulation) -> Self {
        let mut list_order = game.list_order.clone();
        list_order.synchronize(&game.units, &game.cities);
        let cargo_order = game.cargo_order_snapshot();
        let city_records = game.city_records.snapshot();
        Self {
            core: SavedCore {
                world_seed: game.world_seed,
                map_seed: game.map_seed,
                civilization_count: game.civilization_count,
                game_rules: SavedGameRules::new(game.game_rules),
                map_wrap: game.map_wrap,
                tiles: Cow::Borrowed(&game.tiles),
                units: Cow::Borrowed(&game.units),
                cities: game
                    .cities
                    .iter()
                    .map(super::city_record::SavedCity::new)
                    .collect(),
                retired_trade_routes: Vec::new(),
                completed_wonders: Cow::Borrowed(&game.completed_wonders),
                spaceships: Cow::Borrowed(game.space_race.ships()),
                nation_scores: Cow::Borrowed(&game.nation_scores),
                united_nations: Cow::Borrowed(&game.diplomacy.united_nations),
                hunter_targets: BTreeMap::new(),
                previous_naval_positions: BTreeMap::new(),
                diplomacy: Cow::Borrowed(&game.diplomacy.relations),
                vassalage: Cow::Borrowed(&game.diplomacy.vassalage),
                deals: Cow::Borrowed(&game.diplomacy.deals),
                retired_religion: RetiredReligion::default(),
                retired_apollo_completed: false,
                global_advances: Cow::Borrowed(&game.global_advances),
                players: Cow::Borrowed(&game.players),
                government_adoptions: Cow::Borrowed(&game.government_adoptions),
                turn: game.turn,
                year: game.year,
                legacy_zero: false,
                next_unit_id: game.ids.unit_bound(),
                next_city_id: game.ids.city_bound(),
                rng: game.random.legacy,
                notifications: Cow::Borrowed(&game.notifications),
                next_notification_id: game.ids.notification_bound(),
                game_over: Cow::Borrowed(&game.game_over),
                game_result: game.game_result,
                conquests: Cow::Borrowed(&game.conquests),
                outbreaks: Cow::Borrowed(game.outbreaks.unread()),
                retired_climate_pressure: [(0, 1), (0, (game.tiles.len() as i32 + 499) / 500)],
                zeus_completed_turn: game.wonder_gifts.since(Building::STATUE_OF_ZEUS),
                templar_completed_turn: game.wonder_gifts.since(Building::KNIGHTS_TEMPLAR),
            },
            ai: SavedAi {
                ai_purchase_reserve: Cow::default(),
                city_founders: Cow::Borrowed(city_records.founders),
                ai_war_plans: game
                    .ai
                    .memory
                    .war_plans
                    .iter()
                    .map(|&pair| (pair, SavedWarPlan::standing()))
                    .collect(),
                retired_space_warnings: BTreeMap::new(),
                retired_free_bulbs: BTreeMap::new(),
                ai_ground_targets: Cow::Borrowed(&game.ai.memory.ground_targets),
                ai_settlement_targets: Cow::Borrowed(&game.ai.memory.settlement_targets),
                ai_diplomatic_memory: Cow::Borrowed(&game.ai.memory.diplomatic_memory),
                retired_relationship_memory: BTreeMap::new(),
                ai_ferries: RetiredFerries::default(),
                ai_government_cache: Cow::Borrowed(&game.ai.memory.government_cache),
                ai_air_raid_turn: Cow::Borrowed(&game.ai.memory.air_raid_turn),
                ai_city_bombed_turn: Cow::Borrowed(&game.ai.memory.city_bombed_turn),
            },
            world: SavedWorld {
                climate_current: game.climate.current(),
                ai_guard_targets: Cow::Borrowed(&game.ai.memory.guard_targets),
                // Preserve the wire layout. Assignments live only on the escort.
                ai_unit_guards: Cow::Owned(
                    game.ai
                        .memory
                        .guard_requests
                        .iter()
                        .map(|&id| (id, guards::GuardState::Wanted))
                        .collect(),
                ),
                city_governors: Cow::Borrowed(&game.governors.cities),
                production_governors: Cow::Borrowed(&game.governors.production),
                governor_default: game.governors.default,
                city_rapture: Cow::Borrowed(city_records.rapture),
                smoking_volcanoes: Cow::Borrowed(game.volcanoes.warnings()),
                unit_goto_tiles: Cow::Borrowed(game.goto_orders.as_map()),
                list_order,
                native_random: game.random.native.clone(),
                cargo_order,
                observed_map: Cow::Borrowed(&game.observed_map),
                viewer: game.viewer,
                play_seconds: game.play_seconds,
                colonies: Cow::Borrowed(&game.colonies),
                old_camps: Vec::new(),
                seat_views: Cow::Borrowed(&game.seat_views),
            },
        }
    }

    pub(super) fn into_game(self) -> Result<Simulation, &'static str> {
        let Self {
            mut core,
            ai,
            world,
        } = self;
        if core.legacy_zero {
            if core.year != 1 {
                return Err("invalid legacy calendar date");
            }
            core.year = 0;
        }
        let cities = std::mem::take(&mut core.cities)
            .into_iter()
            .map(super::city_record::SavedCity::into_city)
            .collect();
        let game = Simulation {
            world_seed: core.world_seed,
            map_seed: core.map_seed,
            civilization_count: core.civilization_count,
            game_rules: core.game_rules.into_rules(),
            map_wrap: core.map_wrap,
            tiles: core.tiles.into_owned().into(),
            units: core.units.into_owned().into(),
            cities,
            completed_wonders: core.completed_wonders.into_owned(),
            space_race: SpaceRace::restore(core.spaceships.into_owned()),
            nation_scores: core.nation_scores.into_owned(),
            diplomacy: DiplomacyState {
                relations: core.diplomacy.into_owned().into(),
                deals: core.deals.into_owned(),
                vassalage: core.vassalage.into_owned(),
                united_nations: core.united_nations.into_owned(),
                weariness: WarWeariness::default(),
                trespasses: BTreeMap::new(),
                records: BTreeMap::new(),
                dealings: Default::default(),
            },
            global_advances: core.global_advances.into_owned(),
            players: core.players.into_owned(),
            government_adoptions: {
                let mut adoptions = core.government_adoptions.into_owned();
                adoptions.resize(Government::count(), 0);
                adoptions
            },
            turn: core.turn,
            year: core.year,
            ids: Ids::restore(
                core.next_unit_id,
                core.next_city_id,
                core.next_notification_id,
            ),
            random: RandomState {
                legacy: core.rng,
                native: world.native_random,
            },
            #[cfg(test)]
            events: core
                .notifications
                .iter()
                .map(|item| item.text.clone())
                .collect(),
            notifications: core.notifications.into_owned(),
            game_over: core.game_over.into_owned(),
            game_result: core.game_result,
            conquests: core.conquests.into_owned(),
            outbreaks: crate::sim::disease::OutbreakReports::restore(core.outbreaks.into_owned()),
            wonder_gifts: crate::sim::wonder_gifts::WonderGifts::restore([
                (Building::STATUE_OF_ZEUS, core.zeus_completed_turn),
                (Building::KNIGHTS_TEMPLAR, core.templar_completed_turn),
            ]),
            // The nuclear events are saved beside this layout.
            climate: ClimateState::restore(0, world.climate_current),
            city_records: crate::sim::city_records::CityRecords::restore(
                ai.city_founders.into_owned(),
                world.city_rapture.into_owned(),
            ),
            governors: Governors {
                cities: world.city_governors.into_owned(),
                production: world.production_governors.into_owned(),
                default: world.governor_default,
            },
            volcanoes: crate::sim::volcanoes::VolcanoState::restore(
                world.smoking_volcanoes.into_owned(),
            ),
            goto_orders: crate::sim::goto_orders::GotoOrders::restore(
                world.unit_goto_tiles.into_owned(),
            ),
            list_order: {
                let mut list_order = world.list_order;
                list_order.restore_cargo(world.cargo_order);
                list_order
            },
            observed_map: world.observed_map.into_owned(),
            viewer: world.viewer,
            play_seconds: world.play_seconds,
            colonies: world.colonies.into_owned(),
            camps: Vec::new(),
            seat_views: world.seat_views.into_owned(),
            explorer_paths: Default::default(),
            turnless: None,
            ai: AiState {
                memory: crate::sim::ai_memory::AiMemory {
                    war_plans: ai
                        .ai_war_plans
                        .into_iter()
                        .filter(|(_, plan)| plan.countdown >= 0)
                        .map(|(pair, _)| pair)
                        .collect(),
                    ground_targets: ai.ai_ground_targets.into_owned(),
                    settlement_targets: ai.ai_settlement_targets.into_owned(),
                    diplomatic_memory: ai.ai_diplomatic_memory.into_owned(),
                    // Older saves hold a retired advisor's scores, with a date that
                    // must not hold back reviews.
                    government_cache: ai
                        .ai_government_cache
                        .into_owned()
                        .into_iter()
                        .filter(|(_, cache)| cache.scores.is_empty())
                        .collect(),
                    air_raid_turn: ai.ai_air_raid_turn.into_owned(),
                    city_bombed_turn: ai.ai_city_bombed_turn.into_owned(),
                    guard_targets: world.ai_guard_targets.into_owned(),
                    guard_requests: world
                        .ai_unit_guards
                        .into_owned()
                        .into_iter()
                        .filter_map(|(id, state)| {
                            (state == guards::GuardState::Wanted).then_some(id)
                        })
                        .collect(),
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Simulation::default()
        };
        game.validate_vassal_offers()?;
        Ok(game)
    }
}

#[test]
fn legacy_zero_is_decoded_once_and_invalid_pairs_are_rejected() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.year = 1;
    let mut old = SavedCampaignV62::from_game(&game);
    old.core.legacy_zero = true;
    let restored = old.into_game().unwrap();
    assert_eq!(restored.year, 0);
    let current = SavedCampaignV62::from_game(&restored);
    assert!(!current.core.legacy_zero);
    assert_eq!(current.core.year, 0);

    let mut invalid = SavedCampaignV62::from_game(&game);
    invalid.core.legacy_zero = true;
    invalid.core.year = 2;
    assert!(invalid.into_game().is_err());
}
