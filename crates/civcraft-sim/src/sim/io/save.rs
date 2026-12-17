//! Current campaign persistence, input validation, and runtime restoration.
//!
//! Saves encode the durable part of [`Simulation`] with the current binary
//! format (`HEADER`). Runtime caches are excluded and reconstructed on load.

use crate::sim::UnitId;
use crate::sim::{
    BARBARIANS, Building, MAX_CIVILIZATIONS, MAX_MEMORY_BYTES, MapWrap, PLAYER_COUNT, PLAYER_SLOTS,
    Production, Simulation, Tech, UnitKind,
};
use bincode::Options;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub(in crate::sim) mod city_record;
mod schema;
use schema::{SavedCampaign, SavedCampaignV62, SavedCampaignV63, SavedCampaignV64};

// 0x4D appends queued Explore directions and the optional Turnless clock.
const HEADER: &[u8] = b"CIVCRAFT\0\x4D";
const HEADER_V76: &[u8] = b"CIVCRAFT\0\x4C";
const HEADER_V75: &[u8] = b"CIVCRAFT\0\x4B";
const HEADER_V74: &[u8] = b"CIVCRAFT\0\x4A";
const HEADER_V73: &[u8] = b"CIVCRAFT\0\x49";
const HEADER_V72: &[u8] = b"CIVCRAFT\0\x48";
const HEADER_V71: &[u8] = b"CIVCRAFT\0\x47";
const HEADER_V70: &[u8] = b"CIVCRAFT\0\x46";
const HEADER_V69: &[u8] = b"CIVCRAFT\0\x45";
const HEADER_V68: &[u8] = b"CIVCRAFT\0\x44";
const HEADER_V67: &[u8] = b"CIVCRAFT\0\x43";
const HEADER_V66: &[u8] = b"CIVCRAFT\0\x42";
const HEADER_V65: &[u8] = b"CIVCRAFT\0\x41";
const HEADER_V64: &[u8] = b"CIVCRAFT\0\x40";
const HEADER_V63: &[u8] = b"CIVCRAFT\0\x3F";
const HEADER_V62: &[u8] = b"CIVCRAFT\0\x3E";
const MAX_PAYLOAD: u64 =
    16 * 1024 * 1024 + MapWrap::MAX_TILES * (256 + MAX_CIVILIZATIONS as u64 * 128);

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// What the load popup tells about a saved game.
pub struct SaveSummary {
    pub difficulty: &'static str,
    pub leader: String,
    pub noun: String,
    pub date: String,
}

/// Reads a saved field no rule keeps any more. It still has its place in the
/// positional layout, and is empty from then on.
pub(in crate::sim) fn retired<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de> + Default,
{
    T::deserialize(deserializer).map(|_| T::default())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TurnState {
    explorers: std::collections::BTreeSet<UnitId>,
    culture_income: Vec<i64>,
    peace_deals: std::collections::BTreeSet<crate::sim::DealId>,
}

impl Simulation {
    pub fn save_summary(&self) -> SaveSummary {
        let player = &self.players[self.viewer()];
        SaveSummary {
            difficulty: self.game_rules.difficulty.name(),
            leader: player.leader_name(),
            noun: player
                .civilization_id
                .as_deref()
                .and_then(crate::rules::civilizations::by_id)
                .map_or_else(|| player.name.clone(), |civ| civ.noun.clone()),
            date: crate::sim::year_label(self.year),
        }
    }

    pub fn save_campaign(&self, path: &Path) -> io::Result<()> {
        let payload = self.encode_campaign()?;
        Self::write_campaign_payload(path, &payload)
    }

    /// Write an immutable encoded snapshot; safe to call from a save worker.
    pub fn write_campaign_payload(path: &Path, payload: &[u8]) -> io::Result<()> {
        let filename = path
            .file_name()
            .ok_or_else(|| invalid("Missing save filename"))?;
        let mut temp_name = filename.to_os_string();
        temp_name.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let temp = path.with_file_name(temp_name);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let result = (|| {
            file.write_all(HEADER)?;
            file.write_all(payload)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }

    pub fn encode_campaign(&self) -> io::Result<Vec<u8>> {
        codec(MAX_PAYLOAD)
            .serialize(&(
                SavedCampaign::from_game(self),
                &self.forests,
                self.climate.nuclear_events(),
                &self.airfields_used,
                &self.diplomacy.trespasses,
                &self.ai.memory.land_targets,
                &self.diplomacy.records,
                &self.diplomacy.dealings,
                (
                    &self.ai.memory.second_role_orders,
                    &self.ai.memory.second_role_ships,
                ),
                &self.ai.memory.raiders,
                (
                    &self.ai.memory.exhausted_land,
                    &self.ai.memory.exhausted_seas,
                ),
                TurnState {
                    explorers: self.ai.memory.explorers.clone(),
                    culture_income: self
                        .nation_scores
                        .iter()
                        .map(|s| s.culture_income)
                        .collect(),
                    peace_deals: self
                        .diplomacy
                        .deals
                        .deals
                        .iter()
                        .filter(|deal| deal.peace)
                        .map(|deal| deal.id)
                        .collect(),
                },
                (&self.explorer_paths, &self.turnless),
            ))
            .map_err(io::Error::other)
    }

    /// Reads and checks a saved campaign, not yet bound to any agents; see
    /// `Simulation::load_campaign_with_agents` (`agent_api/registry.rs`).
    pub(in crate::sim) fn decode_campaign_file(path: &Path) -> io::Result<Self> {
        let mut file = fs::File::open(path)?;
        let mut header = [0; HEADER.len()];
        file.read_exact(&mut header)?;
        if ![
            HEADER, HEADER_V76, HEADER_V75, HEADER_V74, HEADER_V73, HEADER_V72, HEADER_V71,
            HEADER_V70, HEADER_V69, HEADER_V68, HEADER_V67, HEADER_V66, HEADER_V65, HEADER_V64,
            HEADER_V63, HEADER_V62,
        ]
        .contains(&header.as_slice())
        {
            return Err(invalid("Unsupported CivCraft save format"));
        }
        let mut payload = Vec::new();
        file.take(MAX_PAYLOAD + 1).read_to_end(&mut payload)?;
        if payload.len() as u64 > MAX_PAYLOAD {
            return Err(invalid("CivCraft save exceeds the size limit"));
        }
        let codec = codec(MAX_PAYLOAD);
        let mut forests = crate::sim::terrain_work::ForestHistory::default();
        let mut nuclear_events = 0;
        let mut airfields_used = std::collections::BTreeSet::new();
        let mut trespasses =
            std::collections::BTreeMap::<(usize, usize), crate::sim::diplomacy::Trespass>::new();
        let mut land_targets = std::collections::BTreeSet::new();
        let mut records = crate::sim::diplomacy::record::Records::new();
        let mut dealings = crate::sim::diplomacy::demands::Dealings::default();
        let mut second_roles = Default::default();
        let mut raiders = std::collections::BTreeSet::new();
        let mut exhausted = Default::default();
        let mut turn_state: Option<TurnState> = None;
        let mut schedules = Default::default();
        let saved: SavedCampaign<'_> = match header.as_slice() {
            HEADER | HEADER_V76 | HEADER_V75 | HEADER_V74 | HEADER_V73 => {
                // Bincode encodes tuples consecutively, so the prefix is the complete V74 payload.
                let prefix = if header == HEADER {
                    codec
                        .deserialize(&payload)
                        .map(|(prefix, regions, state, extra)| {
                            exhausted = regions;
                            turn_state = Some(state);
                            schedules = extra;
                            prefix
                        })
                } else if header == HEADER_V76 {
                    codec.deserialize(&payload).map(|(prefix, regions, state)| {
                        exhausted = regions;
                        turn_state = Some(state);
                        prefix
                    })
                } else if header == HEADER_V75 {
                    codec.deserialize(&payload).map(|(prefix, regions)| {
                        exhausted = regions;
                        prefix
                    })
                } else {
                    codec.deserialize(&payload)
                };
                prefix.map(|fields| {
                    let saved;
                    (
                        saved,
                        forests,
                        nuclear_events,
                        airfields_used,
                        trespasses,
                        land_targets,
                        records,
                        dealings,
                        second_roles,
                        raiders,
                    ) = fields;
                    saved
                })
            }
            HEADER_V72 => codec.deserialize(&payload).map(
                |(saved, history, events, used, guests, targets, held, between, roles)| {
                    forests = history;
                    nuclear_events = events;
                    airfields_used = used;
                    trespasses = guests;
                    land_targets = targets;
                    records = held;
                    dealings = between;
                    second_roles = roles;
                    saved
                },
            ),
            HEADER_V71 => codec.deserialize(&payload).map(
                |(saved, history, events, used, guests, targets, held, between)| {
                    forests = history;
                    nuclear_events = events;
                    airfields_used = used;
                    trespasses = guests;
                    land_targets = targets;
                    records = held;
                    dealings = between;
                    saved
                },
            ),
            HEADER_V70 => codec.deserialize(&payload).map(
                |(saved, history, events, used, guests, targets)| {
                    forests = history;
                    nuclear_events = events;
                    airfields_used = used;
                    trespasses = guests;
                    land_targets = targets;
                    saved
                },
            ),
            HEADER_V69 => {
                codec
                    .deserialize(&payload)
                    .map(|(saved, history, events, used, records)| {
                        forests = history;
                        nuclear_events = events;
                        airfields_used = used;
                        trespasses = records;
                        saved
                    })
            }
            HEADER_V68 => codec
                .deserialize(&payload)
                .map(|(saved, history, events, used)| {
                    forests = history;
                    nuclear_events = events;
                    airfields_used = used;
                    saved
                }),
            HEADER_V67 => codec.deserialize(&payload).map(|(saved, history, events)| {
                forests = history;
                nuclear_events = events;
                saved
            }),
            HEADER_V66 => codec.deserialize(&payload).map(|(saved, history)| {
                forests = history;
                saved
            }),
            HEADER_V62 => codec
                .deserialize::<SavedCampaignV62<'_>>(&payload)
                .map(Into::into),
            HEADER_V63 => codec
                .deserialize::<SavedCampaignV63<'_>>(&payload)
                .map(Into::into),
            HEADER_V64 => codec
                .deserialize::<SavedCampaignV64<'_>>(&payload)
                .map(Into::into),
            _ => codec.deserialize(&payload),
        }
        .map_err(|error| invalid(error.to_string()))?;
        let mut game = saved.into_game().map_err(invalid)?;
        // Saves written before rank and level shared one mapping stored the
        // level one step below the rank; the rank is the source of truth.
        for unit in &mut game.units {
            unit.normalize_veteran_level();
        }

        let map = game.map_wrap;
        if airfields_used
            .iter()
            .any(|&(x, y)| map.normalize(x, y) != Some((x, y)))
        {
            return Err(invalid("Invalid airlift record"));
        }
        game.airfields_used = airfields_used;
        let players = game.players.len();
        if trespasses
            .keys()
            .any(|&(owner, guest)| owner >= players || guest >= players)
        {
            return Err(invalid("Invalid border record"));
        }
        game.diplomacy.trespasses = trespasses;
        game.diplomacy.records = records;
        game.diplomacy.dealings = dealings;
        if !game.diplomacy.records_valid(players) || !game.diplomacy.dealings.valid(players) {
            return Err(invalid("Invalid record of another nation"));
        }
        if land_targets
            .iter()
            .any(|&(owner, city)| owner >= players || game.city_by_id(city).is_none())
        {
            return Err(invalid("Invalid city to march on"));
        }
        game.ai.memory.land_targets = land_targets;
        let (mut orders, mut ships): (
            std::collections::BTreeSet<_>,
            std::collections::BTreeSet<_>,
        ) = second_roles;
        orders.retain(|&city| game.city_by_id(city).is_some());
        ships.retain(|&ship| game.unit_by_id(ship).is_some());
        game.ai.memory.second_role_orders = orders;
        game.ai.memory.second_role_ships = ships;
        raiders.retain(|&raider| game.unit_by_id(raider).is_some());
        game.ai.memory.raiders = raiders;
        if forests
            .cleared
            .iter()
            .chain(forests.planted.keys())
            .any(|&(x, y)| map.normalize(x, y) != Some((x, y)))
            || forests.planted.values().any(|t| {
                !matches!(
                    t,
                    crate::sim::Terrain::Grassland
                        | crate::sim::Terrain::Plains
                        | crate::sim::Terrain::Tundra
                )
            })
        {
            return Err(invalid("Invalid forest history"));
        }
        game.forests = forests;
        if nuclear_events < 0 {
            return Err(invalid("Invalid nuclear event count"));
        }
        game.climate =
            crate::sim::climate::ClimateState::restore(nuclear_events, game.climate.current());
        game.validate_campaign()?;
        if let Some(mut state) = turn_state {
            if state.culture_income.len() != players
                || state
                    .culture_income
                    .iter()
                    .any(|&n| !(0..=i64::from(i32::MAX)).contains(&n))
            {
                return Err(invalid("Invalid power income"));
            }
            for (nation, income) in game.nation_scores.iter_mut().zip(state.culture_income) {
                nation.culture_income = income;
            }
            if state
                .explorers
                .iter()
                .any(|id| !game.units.iter().any(|unit| unit.id == *id))
            {
                return Err(invalid("Unknown exploring unit"));
            }
            game.ai.memory.explorers = state.explorers;
            for deal in &mut game.diplomacy.deals.deals {
                deal.peace = state.peace_deals.remove(&deal.id);
            }
            if !state.peace_deals.is_empty() {
                return Err(invalid("Unknown peace deal"));
            }
        }
        (game.explorer_paths, game.turnless) = schedules;
        for (id, path) in &game.explorer_paths {
            if path.is_empty()
                || path.len() > 256
                || path.iter().any(|n| !(1..=8).contains(n))
                || !game
                    .unit_by_id(*id)
                    .is_some_and(|unit| unit.automated || game.ai.memory.explorers.contains(id))
            {
                return Err(invalid("Invalid Explore route"));
            }
        }
        if game.turnless.as_ref().is_some_and(|clock| !clock.valid()) {
            return Err(invalid("Invalid Turnless clock"));
        }
        (game.ai.memory.exhausted_land, game.ai.memory.exhausted_seas) = exhausted;
        // Both flood fills number connected components consecutively from one.
        let memory = &game.ai.memory;
        if !memory.exhausted_land.is_empty() {
            let last = game.continent_labels().iter().copied().max().unwrap_or(0);
            if memory
                .exhausted_land
                .iter()
                .any(|&(owner, label)| owner >= players || !(1..=last).contains(&label))
            {
                return Err(invalid("Invalid exhausted continent"));
            }
        }
        if !memory.exhausted_seas.is_empty() {
            let last = game.ocean_labels().iter().copied().max().unwrap_or(0);
            if memory
                .exhausted_seas
                .iter()
                .any(|(&(owner, label), &mask)| {
                    owner >= players
                        || !(1..=last).contains(&label)
                        || !matches!(mask, 1 | 3 | 5 | 7)
                })
            {
                return Err(invalid("Invalid exhausted sea"));
            }
        }
        for index in 0..game.cities.len() {
            game.release_unavailable_specialists(index);
            // Saves from before city tiles had roads of their own.
            game.lay_city_road(index);
        }
        if !game.valid_vassalage() {
            return Err(invalid("Invalid vassalage state"));
        }
        if game.governors.cities.iter().any(|(&id, state)| {
            !state.settings.valid()
                || !game
                    .cities
                    .iter()
                    .any(|city| city.id == id && game.is_viewer(city.owner))
        }) {
            return Err(invalid("Invalid city governor settings"));
        }
        if !game.valid_render_memory() {
            return Err(invalid("Invalid observed rendering map"));
        }
        game.rebuild_observed_city_index();
        if game.ai.memory.worker_tasks.iter().any(|&id| {
            game.unit_by_id(id)
                .is_none_or(|unit| !unit.kind.is_worker() && !unit.kind.stats().can_found)
        }) {
            return Err(invalid("Invalid worker task"));
        }
        if !game
            .city_records
            .valid_founders(game.ids.city_bound(), game.players.len())
        {
            return Err(invalid("Invalid city founder"));
        }
        if game.ai.memory.war_plans.iter().any(|&(owner, rival)| {
            owner >= game.players.len()
                || rival >= game.players.len()
                || owner == rival
                || owner == BARBARIANS
                || rival == BARBARIANS
        }) {
            return Err(invalid("Invalid AI war plan"));
        }
        if game.ai.memory.ground_targets.iter().any(|(&unit, &city)| {
            !game.units.iter().any(|actor| actor.id == unit)
                || !game.cities.iter().any(|target| target.id == city)
        }) {
            return Err(invalid("Invalid AI ground mission"));
        }
        if game
            .ai
            .memory
            .settlement_targets
            .iter()
            .any(|(&unit, reservation)| {
                let (x, y) = reservation.destination;
                !game.units.iter().any(|actor| {
                    actor.id == unit
                        && actor.kind == UnitKind::Settler
                        && actor.owner == reservation.owner
                }) || !(0..game.map_wrap.width()).contains(&x)
                    || !(0..game.map_wrap.height()).contains(&y)
                    || reservation.worker.is_some_and(|(x, y)| {
                        !(0..game.map_wrap.width()).contains(&x)
                            || !(0..game.map_wrap.height()).contains(&y)
                    })
            })
        {
            return Err(invalid("Invalid AI settlement reservation"));
        }
        if game
            .ai
            .memory
            .diplomatic_memory
            .keys()
            .any(|&(owner, rival)| {
                owner >= game.players.len()
                    || rival >= game.players.len()
                    || owner == rival
                    || owner == BARBARIANS
                    || rival == BARBARIANS
            })
        {
            return Err(invalid("Invalid AI diplomatic memory"));
        }
        // Raids and bombings are remembered by the turn they happened, so a
        // future turn or an unissued city ID cannot be genuine.
        if game
            .ai
            .memory
            .air_raid_turn
            .iter()
            .any(|(&(victim, attacker), &turn)| {
                victim >= game.players.len()
                    || attacker >= game.players.len()
                    || victim == attacker
                    || !(0..=game.turn).contains(&turn)
            })
            || game
                .ai
                .memory
                .city_bombed_turn
                .iter()
                .any(|(&city, &turn)| {
                    city.get() == 0
                        || city >= game.ids.city_bound()
                        || !(0..=game.turn).contains(&turn)
                })
        {
            return Err(invalid("Invalid AI air threat memory"));
        }
        if game
            .ai
            .memory
            .government_cache
            .iter()
            .any(|(&owner, cache)| {
                owner >= game.players.len()
                    || cache.evaluated_turn > game.turn
                    || cache.next_evaluation < cache.evaluated_turn
                    || !cache.scores.is_empty()
            })
        {
            return Err(invalid("Invalid AI government cache"));
        }
        if !game.list_order.valid(&game.units, &game.cities) {
            return Err(invalid("Invalid native entity list order"));
        }
        if !game.valid_cargo_order() {
            return Err(invalid("Invalid transport cargo order"));
        }
        if !game.validate_ai_guards() {
            return Err(invalid("Invalid AI bodyguard assignments"));
        }
        if !game
            .city_records
            .valid_rapture(|id| game.cities.iter().any(|city| city.id == id))
        {
            return Err(invalid("Invalid city celebration history"));
        }
        // Older village losses left destinations for dead units. Accept only
        // previously issued IDs and valid tiles, then drop orphaned orders.
        if let Some((id, (x, y))) = game.goto_orders.iter().find(|&(id, (x, y))| {
            id == UnitId::VIRTUAL
                || id >= game.ids.unit_bound()
                || !(0..game.map_wrap.width()).contains(&x)
                || !(0..game.map_wrap.height()).contains(&y)
        }) {
            return Err(invalid(format!(
                "Invalid unit movement destination for {id}: ({x}, {y})"
            )));
        }
        if game
            .campaign_civilizations()
            .all(|seat| game.is_computer_controlled(seat))
        {
            // A headless checkpoint must resume the orders in progress. Replanning
            // them on load can change even an unrelated seat's later decisions.
            let stale: Vec<_> = game
                .goto_orders
                .iter()
                .filter_map(|(id, _)| game.unit_by_id(id).is_none().then_some(id))
                .collect();
            for id in stale {
                game.goto_orders.cancel(id);
            }
        } else {
            // Interactive campaigns have always cancelled routes on load.
            game.goto_orders.cancel_all();
        }
        game.rebuild_armies();
        game.rebuild_city_ownership();
        game.rebuild_observed_city_index();
        game.clear_query_caches();
        Ok(game)
    }

    fn validate_campaign(&self) -> io::Result<()> {
        let players = self.players.len();
        let topology = MapWrap::with_dimensions(self.map_wrap.width(), self.map_wrap.height())
            .map_err(invalid)?;
        let position = |x, y| {
            (0..self.map_wrap.width()).contains(&x) && (0..self.map_wrap.height()).contains(&y)
        };
        let tech = |tech: Tech| tech == Tech::FUTURE || tech.data().is_some();
        let building = |building| Building::all().any(|known| known == building);
        let notification_ids: std::collections::BTreeSet<_> =
            self.notifications.iter().map(|item| item.id).collect();
        let max_notification_id = notification_ids.iter().next_back().copied().unwrap_or(0);
        let production = |item| match item {
            Production::Building(item) => building(item),
            Production::Unit(_) => true,
        };
        if !(PLAYER_COUNT + 1..=PLAYER_SLOTS).contains(&players)
            || self.tiles.len() != topology.tile_count()
            || self.nation_scores.len() != players
            || self.space_race.ships().len() != players
            || self.turn < 1
            || notification_ids.len() != self.notifications.len()
            || notification_ids.contains(&0)
            || self.ids.notification_bound() <= max_notification_id
            || self.notifications.len() > 500
            || (self.year_0_hack && self.year != 1)
            || self
                .global_advances
                .iter()
                .enumerate()
                .any(|(index, tech)| {
                    tech.data().is_none() || self.global_advances[..index].contains(tech)
                })
            || self
                .random
                .native
                .as_ref()
                .map_or(self.random.legacy == 0, |random| !random.is_initialized())
            || self.climate.current().iter().any(|&count| {
                !(0..=self.map_wrap.width() * self.map_wrap.height()).contains(&count)
            })
            || self
                .tiles
                .iter()
                .any(|tile| tile.owner.is_some_and(|owner| owner >= players))
            || self.viewer >= self.civilization_count
            || !self.seat_views.is_valid(self.tiles.len(), players)
            || self.units.iter().any(|unit| {
                unit.owner >= players
                    || unit.nationality >= players
                    || !position(unit.x, unit.y)
                    || unit.id >= self.ids.unit_bound()
            })
            || self.cities.iter().any(|city| {
                let mut seen_culture = Vec::new();
                let invalid_culture = city.culture_buildings.iter().any(|record| {
                    record.builder >= players
                        || record.active_since_year > self.year
                        || !city.buildings.contains(&record.building)
                        || seen_culture.contains(&record.building)
                        || {
                            seen_culture.push(record.building);
                            false
                        }
                });
                city.owner >= players
                    || !position(city.x, city.y)
                    || city.size <= 0
                    || city.history < 0
                    || invalid_culture
                    || city.specialists.iter().any(|&count| count < 0)
                    || city.extra_specialists.iter().any(|&count| count < 0)
                    || city.total_specialists() > city.size
                    || city
                        .foreign_citizens
                        .iter()
                        .map(|&(_, count)| count)
                        .sum::<i32>()
                        > city.size
                    || city.id >= self.ids.city_bound()
                    || city
                        .foreign_citizens
                        .iter()
                        .any(|&(owner, count)| owner >= players || count <= 0)
                    || !production(city.production)
                    || city.worklist.iter().any(|&item| !production(item))
                    || city.buildings.iter().any(|&item| !building(item))
            })
            || self.completed_wonders.iter().any(|&item| !building(item))
            || self.players.iter().any(|player| {
                (player.researching != Tech::UNSET && !tech(player.researching))
                    || (player.research_goal != Tech::UNSET && !tech(player.research_goal))
                    || player.known.iter().any(|&item| !tech(item))
                    || player.history < 0
                    || player.agent_memory.len() > MAX_MEMORY_BYTES
                    || player.diplomatic_news.len() > crate::sim::MAX_DIPLOMATIC_NEWS
            })
            || self
                .diplomacy
                .relations
                .keys()
                .any(|&(a, b)| a >= b || b >= players)
            || self
                .diplomacy
                .relations
                .values()
                .filter_map(|r| r.offer.as_ref())
                .any(|offer| {
                    offer.terms.iter().any(|terms| {
                        !terms.technologies_are_unique()
                            || terms.technologies().any(|technology| !tech(technology))
                    })
                })
        {
            return Err(invalid("Invalid CivCraft campaign state"));
        }
        Ok(())
    }
}

fn codec(max_payload: u64) -> impl Options {
    bincode::DefaultOptions::new()
        .with_limit(max_payload)
        .reject_trailing_bytes()
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
pub(in crate::sim) mod tests;
