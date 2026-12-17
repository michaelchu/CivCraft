//! C2C3 data adapters for city output and economy inputs.
//!
//! Gameplay transitions remain in the city, mood, and production modules.
//! This adapter supplies rule names, settings, and active effects so those
//! transitions share Freeciv's ruleset model without changing Civ III IDs.

use std::sync::OnceLock;

use super::{Building, City, EffectKind, Government, Simulation, Tech};
use crate::rules::game_rules::Civ3WorldSize;
use crate::rules::native::{CityWaste, CorruptionClass, OptimalCities, OutputLoss};
use crate::rules::terrain_catalog::{self, RoadYields, TerrainYields};
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::{Terrain, Tile};

#[derive(Clone, Copy)]
pub(in crate::sim) struct CityOutputRuleCache {
    bonuses: [i32; 3],
    losses: CityLosses,
    tourism: i32,
    pub(in crate::sim) trade: CityTradeRuleCache,
}

/// What a city loses to corruption and waste. Food is never lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct CityLosses {
    shields: OutputLoss,
    trade: OutputLoss,
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct CityTradeRuleCache {
    pub(in crate::sim) output_additions: [i32; 3],
    pub(in crate::sim) output_bonuses: [i32; 3],
    pub(in crate::sim) happiness_to_gold: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sim) struct CityEconomySettings {
    pub(in crate::sim) city_min_distance: i32,
    pub(in crate::sim) food_cost: i32,
    pub(in crate::sim) happy_cost: i32,
    pub(in crate::sim) granary_food_initial: Vec<i32>,
    pub(in crate::sim) granary_food_increment: i32,
    pub(in crate::sim) foodbox_percent: i32,
    pub(in crate::sim) output_granularity: i32,
    pub(in crate::sim) city_center_minimum: [i32; 3],
    pub(in crate::sim) no_trade_size: i32,
    pub(in crate::sim) full_trade_size: i32,
    pub(in crate::sim) celebrate_size_limit: i32,
}

impl CityEconomySettings {
    pub(in crate::sim) fn campaign() -> &'static Self {
        static SETTINGS: OnceLock<CityEconomySettings> = OnceLock::new();
        SETTINGS.get_or_init(|| {
            let native = &crate::rules::native::economy().city;
            assert!(!native.granary_food_initial.is_empty());
            Self {
                city_min_distance: native.city_min_distance,
                food_cost: native.food_cost,
                happy_cost: native.happy_cost,
                granary_food_initial: native.granary_food_initial.clone(),
                granary_food_increment: native.granary_food_increment,
                foodbox_percent: native.foodbox_percent,
                output_granularity: native.output_granularity,
                city_center_minimum: native.city_center_minimum,
                no_trade_size: native.no_trade_size,
                full_trade_size: native.full_trade_size,
                celebrate_size_limit: native.celebrate_size_limit,
            }
        })
    }
}

struct TileYieldRules {
    /// Indexed by `Terrain as usize`: the Conquests terrain records.
    terrains: [TerrainYields; Terrain::ALL.len()],
    roads: [RoadYields; 3],
}

impl TileYieldRules {
    fn campaign() -> &'static Self {
        static RULES: OnceLock<TileYieldRules> = OnceLock::new();
        RULES.get_or_init(|| Self {
            terrains: Terrain::ALL.map(Terrain::tile_yield_rules),
            roads: ["Road", "Railroad", "River"]
                .map(|name| terrain_catalog::road_yields(name).expect("valid road yields")),
        })
    }
}

impl Simulation {
    pub(super) fn city_output_rule_cache(
        &self,
        city: &City,
        government: Government,
        granted_tech: Option<Tech>,
    ) -> CityOutputRuleCache {
        let output_types = ["Food", "Shield", "Trade"];
        let bonuses = output_types
            .map(|output| self.city_output_bonus_percent(city, output, government, granted_tech));
        let trade_output_types = ["Science", "Gold", "Luxury"];
        let trade = CityTradeRuleCache {
            output_additions: trade_output_types
                .map(|output| self.city_output_additions(city, output, government)),
            output_bonuses: trade_output_types.map(|output| {
                self.city_output_bonus_percent(city, output, government, granted_tech)
            }),
            happiness_to_gold: if self.city_rule_effect(
                city,
                EffectKind::HappinessToGold,
                None,
                None,
                None,
                false,
                government,
                granted_tech,
            ) > 0
            {
                self.city_rule_effect(
                    city,
                    EffectKind::MakeContent,
                    None,
                    None,
                    None,
                    false,
                    government,
                    granted_tech,
                ) + self.city_rule_effect(
                    city,
                    EffectKind::ForceContent,
                    None,
                    None,
                    None,
                    false,
                    government,
                    granted_tech,
                )
            } else {
                0
            },
        };
        CityOutputRuleCache {
            bonuses,
            losses: self.city_losses(city, government),
            tourism: self.tourist_commerce(city),
            trade,
        }
    }

    /// [`Self::finalize_city_outputs`] with the city's rules already read.
    pub(super) fn finalize_city_outputs_cached(
        &self,
        city: &City,
        mut gross: (i32, i32, i32),
        cache: &CityOutputRuleCache,
    ) -> (i32, i32, i32) {
        gross.2 += cache.tourism;
        net_city_outputs(city, gross, cache.bonuses, cache.losses)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Effect evaluation needs the explicit city, tile, output, and hypothetical government context."
    )]
    pub(in crate::sim) fn city_rule_effect(
        &self,
        city: &City,
        kind: EffectKind,
        tile: Option<(i32, i32)>,
        output_type: Option<&str>,
        specialist: Option<&str>,
        celebrating: bool,
        government: Government,
        granted_tech: Option<Tech>,
    ) -> i32 {
        let mut context = SimulationRequirementContext::for_city_at(self, city, tile)
            .with_government(government)
            .with_granted_tech(granted_tech)
            .with_celebrating(celebrating);
        if let Some(output_type) = output_type {
            context = context.with_output_type(output_type);
        }
        if let Some(specialist) = specialist {
            context = context.with_specialist(specialist);
        }
        context.effect_i32(kind)
    }

    pub(in crate::sim) fn city_rule_effect_for_unit(
        &self,
        city: &City,
        unit: &crate::sim::Unit,
        kind: EffectKind,
        government: Government,
    ) -> i32 {
        let context = SimulationRequirementContext::for_city_at(self, city, Some((city.x, city.y)))
            .with_unit(unit)
            .with_government(government);
        context.effect_i32(kind)
    }

    /// The player-wide facts tile-yield effects read: known technologies, the
    /// owner's buildings across all cities and the world's completed wonders.
    /// `None` when an id is too large for the fixed bitsets.
    fn player_yield_state(&self, owner: usize) -> Option<PlayerYieldState> {
        let mut state = PlayerYieldState::default();
        for tech in &self.players[owner].known {
            state.techs.set(tech.0)?;
        }
        for city in self.cities_owned_by(owner) {
            for building in &city.buildings {
                state.buildings.set(building.0)?;
            }
        }
        for building in &self.completed_wonders {
            state.wonders.set(building.0)?;
        }
        state.golden_age = self.in_golden_age(owner);
        state.mobilized = self.players[owner].mobilized;
        Some(state)
    }

    /// A city tile's food, shield and trade, reused within one advisor pass.
    ///
    /// The AI asks for the same tile under the same inputs many times while
    /// planning. During a pass the player's technologies, other cities and
    /// wonders do not change (the other advisor memos rely on the same), so the
    /// answer is reused when the city's own facts and the tile's state match
    /// exactly. What-if cities and tiles differ in those facts and miss.
    #[expect(
        clippy::too_many_arguments,
        reason = "Tile yield evaluation takes independent location, celebration, and hypothetical technology inputs."
    )]
    pub(in crate::sim) fn ruleset_city_tile_yields(
        &self,
        city: &City,
        tile_xy: (i32, i32),
        tile: &Tile,
        is_center: bool,
        celebrating: bool,
        granted: Option<Tech>,
        government: Government,
    ) -> (i32, i32, i32) {
        if !self.ai.advisor_cache.active() {
            return self.ruleset_city_tile_yields_uncached(
                city,
                tile_xy,
                tile,
                is_center,
                celebrating,
                granted,
                government,
            );
        }
        let memos = self.ai.advisor_cache.memos();
        let key = (
            city.id,
            tile_xy.0,
            tile_xy.1,
            // A centre tile's Seafaring commerce depends on its neighbours.
            u8::from(is_center)
                | (u8::from(celebrating) << 1)
                | (u8::from(is_center && self.city_on_sea_coast(city)) << 2)
                | (u8::from(is_center && self.has_fresh_water(city.x, city.y)) << 3),
            granted.map(|tech| tech.0),
            government.0,
        );
        let state = tile.yield_state();
        let Some(player) = self.player_yield_state(city.owner) else {
            return self.ruleset_city_tile_yields_uncached(
                city,
                tile_xy,
                tile,
                is_center,
                celebrating,
                granted,
                government,
            );
        };
        static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        // Debug switch: recompute every hit and assert it matches the memo.
        let verify =
            *VERIFY.get_or_init(|| std::env::var_os("CIVCRAFT_VERIFY_TILE_YIELD_MEMO").is_some());
        if let Some(yields) = memos.tile_yield(key, city, state, &player) {
            if verify {
                let fresh = self.ruleset_city_tile_yields_uncached(
                    city,
                    tile_xy,
                    tile,
                    is_center,
                    celebrating,
                    granted,
                    government,
                );
                assert_eq!(
                    fresh, yields,
                    "stale tile yield memo for city {} at {tile_xy:?}",
                    city.id
                );
            }
            return yields;
        }
        let yields = self.ruleset_city_tile_yields_uncached(
            city,
            tile_xy,
            tile,
            is_center,
            celebrating,
            granted,
            government,
        );
        memos.remember_tile_yield(key, city, state, player, yields);
        yields
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Tile yield evaluation takes independent location, celebration, and hypothetical technology inputs."
    )]
    fn ruleset_city_tile_yields_uncached(
        &self,
        city: &City,
        tile_xy: (i32, i32),
        tile: &Tile,
        is_center: bool,
        celebrating: bool,
        granted: Option<Tech>,
        government: Government,
    ) -> (i32, i32, i32) {
        let mut context = SimulationRequirementContext::for_city_at(self, city, Some(tile_xy))
            .with_government(government)
            .with_granted_tech(granted)
            .with_celebrating(celebrating)
            .with_tile_override(tile_xy, tile);
        let rules = TileYieldRules::campaign();
        let terrain = rules.terrains[tile.terrain as usize];
        let mut output = terrain.base;
        if let Some(resource) = tile.active_resource() {
            let (food, shields, commerce) = resource.bonus();
            output[0] += food;
            output[1] += shields;
            output[2] += commerce;
        }
        let irrigation_percent = if terrain.irrigation != 0 {
            context.effect_i32(EffectKind::IrrigationPct)
        } else {
            0
        };
        output[0] += terrain.irrigation * irrigation_percent / 100;
        if terrain.mining != 0 {
            output[1] += terrain.mining * context.effect_i32(EffectKind::MiningPct) / 100;
        }

        // Trait yields join the tile's own output, so the Despotism penalty
        // and the city-centre minimum apply to them as in Civ III.
        let irrigated_desert = tile.terrain == Terrain::Desert && irrigation_percent > 0;
        let trait_yields = self.trait_tile_yields(city, is_center, irrigated_desert);

        let mobilized = self.players[city.owner].mobilized
            && matches!(city.production, crate::sim::Production::Unit(kind) if kind.is_mobilization_unit());

        // Railroads remain independent extras in CivCraft's tile state.
        let roads = [tile.road, tile.railroad, tile.river];
        for (index, output_type) in ["Food", "Shield", "Trade"].into_iter().enumerate() {
            let (mut increment, mut constant, mut bonus) = (0, 0, 0);
            for (present, road) in roads.into_iter().zip(rules.roads) {
                if present {
                    increment += road.increment[index];
                    constant += road.constant[index];
                    bonus += road.bonus[index];
                }
            }
            let base = output[index] + constant + increment * terrain.road_percent[index] / 100;
            let base = base + base * bonus / 100 + trait_yields[index];
            // A Golden Age adds a shield or commerce to each worked tile that
            // already gives one; the Despotism penalty still applies to it.
            let golden =
                i32::from(index > 0 && !is_center && base > 0 && self.in_golden_age(city.owner));
            let mut base = base + golden;
            // So does mobilization while the city builds a fighting unit
            // (`0x5e6e9b`), the city centre with its minimum included.
            if index == 1 && mobilized {
                if is_center {
                    base = base.max(CityEconomySettings::campaign().city_center_minimum[index]);
                }
                base += i32::from(base > 0);
            }
            context = context.with_output_type(output_type);
            let effect = |kind| context.effect_i32(kind);
            let mut value = base + effect(EffectKind::OutputAddTile);
            if value > 0 {
                let penalty_threshold = effect(EffectKind::OutputPenaltyTile);
                if value >= CityEconomySettings::campaign().output_granularity {
                    value += effect(EffectKind::OutputIncTile);
                }
                value += value * effect(EffectKind::OutputPerTile) / 100;
                // 0x5e69a2: the Agricultural center keeps its food beside fresh water.
                if penalty_threshold > 0
                    && value > penalty_threshold
                    && !(index == 0
                        && is_center
                        && trait_yields[0] > 0
                        && self.has_fresh_water(city.x, city.y))
                {
                    value = if value <= CityEconomySettings::campaign().output_granularity {
                        0
                    } else {
                        value - CityEconomySettings::campaign().output_granularity
                    };
                }
            }
            value -= tile.contamination_loss();
            if is_center {
                value = value.max(CityEconomySettings::campaign().city_center_minimum[index]);
            }
            output[index] = value.max(0);
        }

        (output[0], output[1], output[2])
    }

    /// Civ III trait yields (Conquests Civilopedia `GCON_Strengths`), as
    /// food, shields and commerce: an Agricultural city centre and irrigated
    /// desert give one more food (once, for a desert city centre); Commercial
    /// and Industrious city centres give commerce and shields per size tier
    /// above a town; a coastal Seafaring city centre gives commerce.
    fn trait_tile_yields(&self, city: &City, is_center: bool, irrigated_desert: bool) -> [i32; 3] {
        let mut yields = [0; 3];
        let Some(civ) = self.ai_civilization(city.owner) else {
            return yields;
        };
        let amounts = crate::rules::native::TRAIT_ADVANTAGES;
        if civ.agricultural && (is_center || irrigated_desert) {
            yields[0] += amounts.agricultural_food;
        }
        if !is_center {
            return yields;
        }
        let tier = crate::rules::native::city_size_tier(city.size);
        if civ.commercial {
            yields[2] += amounts.commercial_center_commerce_per_tier * tier;
        }
        if civ.industrious {
            yields[1] += amounts.industrious_center_shields_per_tier * tier;
        }
        if civ.seafaring && self.city_on_sea_coast(city) {
            yields[2] += amounts.seafaring_center_commerce;
        }
        yields
    }

    /// A city beside Coast, Sea or Ocean (the Harbor's coastal test).
    pub(in crate::sim) fn city_on_sea_coast(&self, city: &City) -> bool {
        std::iter::once((city.x, city.y))
            .chain(self.map_wrap.eight_way_neighbors(city.x, city.y))
            .any(|(x, y)| {
                matches!(
                    self.tile(x, y).terrain,
                    Terrain::Coast | Terrain::Sea | Terrain::Ocean
                )
            })
    }

    /// Science, gold, and luxury are assigned from trade, but C2C3 may add
    /// output directly to the city center or any worked tile. Freeciv's
    /// `city_tile_output()` evaluates those effects per tile before bonuses.
    pub(in crate::sim) fn city_output_additions(
        &self,
        city: &City,
        output_type: &str,
        government: Government,
    ) -> i32 {
        std::iter::once((city.x, city.y))
            .chain(
                city.worked_tiles
                    .iter()
                    .copied()
                    .filter(|&tile| tile != (city.x, city.y)),
            )
            .map(|tile| {
                self.city_rule_effect(
                    city,
                    EffectKind::OutputAddTile,
                    Some(tile),
                    Some(output_type),
                    None,
                    false,
                    government,
                    None,
                )
            })
            .sum()
    }

    pub(in crate::sim) fn city_output_bonus_percent(
        &self,
        city: &City,
        output_type: &str,
        government: Government,
        granted_tech: Option<Tech>,
    ) -> i32 {
        let first = 100_i64
            + i64::from(self.city_rule_effect(
                city,
                EffectKind::OutputBonus,
                None,
                Some(output_type),
                None,
                false,
                government,
                granted_tech,
            ));
        let second = 100_i64
            + i64::from(self.city_rule_effect(
                city,
                EffectKind::OutputBonus2,
                None,
                Some(output_type),
                None,
                false,
                government,
                granted_tech,
            ));
        ((first * second / 100).max(0)).min(i64::from(i32::MAX)) as i32
    }

    /// The city's food, shields and trade from what its tiles and routes make.
    /// As in Civ III, waste comes off the base shields before factories
    /// multiply them, and corruption off the trade before it is split.
    pub(in crate::sim) fn finalize_city_outputs(
        &self,
        city: &City,
        mut gross: (i32, i32, i32),
        government: Government,
        granted_tech: Option<Tech>,
    ) -> (i32, i32, i32) {
        gross.2 += self.tourist_commerce(city);
        let bonuses = ["Food", "Shield", "Trade"]
            .map(|output| self.city_output_bonus_percent(city, output, government, granted_tech));
        net_city_outputs(city, gross, bonuses, self.city_losses(city, government))
    }

    /// The commerce a city's Great Wonders draw as tourist attractions, by
    /// their age in years (`0x4b76c0`, Civilopedia `GCON_Tourist_Attraction`).
    /// An obsolete wonder still draws it.
    pub(in crate::sim) fn tourist_commerce(&self, city: &City) -> i32 {
        city.culture_buildings
            .iter()
            .filter(|record| {
                record.building.data().tourist_attraction
                    && city.buildings.contains(&record.building)
            })
            .map(|record| tourist_draw(self.year - record.active_since_year))
            .sum()
    }

    /// The cities a nation needs for a Forbidden Palace.
    pub(in crate::sim) fn half_optimal_cities(&self) -> i32 {
        Civ3WorldSize::closest_to_area(self.tiles.len()).optimal_cities / 2
    }

    /// The shields and trade a city keeps of `shields` and `trade`, before any
    /// building multiplies them.
    pub(in crate::sim) fn city_output_after_waste(
        &self,
        city: &City,
        shields: i32,
        trade: i32,
        government: Government,
    ) -> (i32, i32) {
        kept_outputs(city, shields, trade, self.city_losses(city, government))
    }

    /// Civ III corruption and waste for one city; `rules::native::waste` has
    /// the formula. `city` may be a hypothetical one, or one of the nation's
    /// with changes: it stands in for the real city with its id.
    fn city_losses(&self, city: &City, government: Government) -> CityLosses {
        let owner = city.owner;
        let others = || {
            self.cities_owned_by(owner)
                .filter(|other| other.id != city.id)
        };
        let is_capital = city.has_building(Building::PALACE);
        let capital = if is_capital {
            city
        } else if let Some(capital) = others().find(|city| city.has_building(Building::PALACE)) {
            capital
        } else {
            // The original's check for a valid capital (0x4b81b7) comes before
            // Anarchy's total loss.
            return CityLosses {
                shields: OutputLoss::Nothing,
                trade: OutputLoss::Nothing,
            };
        };
        let class = corruption_class(government);
        if class == CorruptionClass::Catastrophic {
            return CityLosses {
                shields: OutputLoss::Everything,
                trade: OutputLoss::Everything,
            };
        }

        let small_wonders = |city: &City| waste_wonders(city, government);
        let distance_to = |to: &City, from: &City| self.civ3_distance(from.x, from.y, to.x, to.y);
        // Equally distant cities rank by age, which ids follow.
        let rank_key = |city: &City| (distance_to(capital, city), city.id);
        let own_rank = rank_key(city);
        let own_wonders = small_wonders(city);
        let mut wonders = own_wonders;
        let mut distance = if own_wonders > 0 { 0 } else { own_rank.0 };
        let (mut cities, mut closer_cities) = (1, 0);
        for other in others() {
            cities += 1;
            closer_cities += i32::from(rank_key(other) < own_rank);
            let here = small_wonders(other);
            if here > 0 {
                wonders += here;
                distance = distance.min(distance_to(other, city));
            }
        }

        let base_optimal = Civ3WorldSize::closest_to_area(self.tiles.len()).optimal_cities;
        let optimal = self.optimal_cities_with(owner, class, wonders);
        let trade = CityWaste {
            class,
            base_optimal,
            optimal,
            // The map stores one column of every staggered pair.
            reference_distance: (2 * self.map_wrap.width() + self.map_wrap.height()) / 4,
            distance,
            linked: is_capital || self.trade_network_joins(capital, city),
            closer_cities,
            cities,
            reducers: i32::from(city.has_building(Building::COURTHOUSE))
                + i32::from(city.has_building(Building::POLICE_STATION)),
            capital: is_capital,
            small_wonder: own_wonders > 0,
            celebrating: false,
        };
        let shields = CityWaste {
            celebrating: self.city_records.is_celebrating(city.id),
            ..trade
        };
        CityLosses {
            shields: shields.loss(),
            trade: trade.loss(),
        }
    }

    fn optimal_cities_with(&self, owner: usize, class: CorruptionClass, wonders: i32) -> i32 {
        OptimalCities {
            base: Civ3WorldSize::closest_to_area(self.tiles.len()).optimal_cities,
            class,
            small_wonders: wonders,
            commercial: self
                .ai_civilization(owner)
                .is_some_and(|civ| civ.commercial),
            computer: self.is_computer_controlled(owner),
            difficulty: self.game_rules.difficulty,
        }
        .count()
    }

    /// `owner`'s optimal number of cities under its present government.
    pub(in crate::sim) fn optimal_cities(&self, owner: usize) -> i32 {
        self.optimal_cities_under(owner, self.players[owner].government)
    }

    pub(in crate::sim) fn optimal_cities_under(&self, owner: usize, government: Government) -> i32 {
        let wonders = self
            .cities_owned_by(owner)
            .map(|city| waste_wonders(city, government))
            .sum();
        self.optimal_cities_with(owner, corruption_class(government), wonders)
    }

    pub(in crate::sim) fn building_upkeep_free_limit(
        &self,
        city: &City,
        government: Government,
    ) -> i32 {
        self.city_rule_effect(
            city,
            EffectKind::UpkeepFree,
            None,
            None,
            None,
            false,
            government,
            None,
        )
        .max(0)
    }
}

/// A fixed 256-bit set of ids.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::sim) struct IdBits([u64; 4]);

impl IdBits {
    fn set(&mut self, id: usize) -> Option<()> {
        *self.0.get_mut(id / 64)? |= 1 << (id % 64);
        Some(())
    }
}

/// Exact player-wide inputs of a tile yield.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::sim) struct PlayerYieldState {
    techs: IdBits,
    buildings: IdBits,
    wonders: IdBits,
    /// In its Golden Age, which adds to tile yields.
    golden_age: bool,
    /// Mobilized for war, which does too.
    mobilized: bool,
}

/// The small wonders of `city` that raise the optimal number of cities, which
/// count only under a government that supports them.
fn waste_wonders(city: &City, government: Government) -> i32 {
    i32::from(city.has_building(Building::FORBIDDEN_PALACE))
        + i32::from(
            government == Government::COMMUNISM && city.has_building(Building::SECRET_POLICE_HQ),
        )
}

/// `government`'s conquests.biq GOVT `corruption` class.
fn corruption_class(government: Government) -> CorruptionClass {
    crate::rules::native::governments()
        .governments
        .get(government.index())
        .expect("campaign government has a native record")
        .corruption
}

/// Use the inclusive ages in Civilopedia GCON_Tourist_Attraction.
/// The executable at 0x4b76c0 differs at each exact boundary year.
fn tourist_draw(years: i32) -> i32 {
    match years {
        ..=999 => 0,
        1000..=1500 => 2,
        1501..=1750 => 4,
        1751..=1875 => 6,
        1876..=2000 => 8,
        2001..=2250 => 10,
        2251..=2500 => 12,
        2501.. => 14,
    }
}

/// The shields and trade left after a small city's trade penalty, waste and
/// corruption.
fn kept_outputs(city: &City, shields: i32, trade: i32, losses: CityLosses) -> (i32, i32) {
    let settings = CityEconomySettings::campaign();
    let no_trade = settings.no_trade_size.min(settings.full_trade_size);
    let full_trade = settings.no_trade_size.max(settings.full_trade_size);
    let trade = if city.size <= no_trade {
        0
    } else if city.size >= full_trade {
        trade
    } else {
        trade - trade * (full_trade - city.size) / (full_trade - no_trade)
    };
    let policemen = city.policemen();
    (
        shields - losses.shields.of(shields, policemen),
        trade - losses.trade.of(trade, policemen),
    )
}

fn net_city_outputs(
    city: &City,
    (food, shields, trade): (i32, i32, i32),
    bonuses: [i32; 3],
    losses: CityLosses,
) -> (i32, i32, i32) {
    let (shields, trade) = kept_outputs(city, shields, trade, losses);
    // city.c keeps these outputs in native C `int` arithmetic. Wrapping
    // before division matches the pinned build for the city-manager's
    // synthetic sentinel values and is identical for ordinary outputs.
    let multiplied = |output: i32, bonus: i32| (output.wrapping_mul(bonus) / 100).max(0);
    (
        multiplied(food, bonuses[0]),
        multiplied(shields, bonuses[1]),
        multiplied(trade, bonuses[2]),
    )
}

#[cfg(test)]
mod waste_tests;

/// Civ III wonder and building effects of the 2026-12-11 evidence pass (AGENTS.md).
/// Sources: conquests.biq BLDG records in tests/fixtures/civ3_building_records.json
/// (`gain_on_continent`, flags) and the Civilopedia mirror,
/// https://civfanatics.com/civ3/civilopedia/improvements and /wonders.
#[cfg(test)]
mod wonder_rule_tests {
    use super::*;
    use crate::sim::EffectKind;

    const HOME: usize = crate::sim::HUMAN;

    /// Two cities of player `HOME` on one landmass, plus a third on a separate island.
    fn world() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Ocean);
        for (x0, x1) in [(2, 14), (20, 30)] {
            for x in x0..=x1 {
                for y in 20..=28 {
                    let tile = game.tile_mut(x, y);
                    tile.terrain = Terrain::Grassland;
                    tile.river = false;
                    tile.base = None;
                }
            }
        }
        game.create_city(HOME, 4, 24);
        game.create_city(HOME, 10, 24);
        game.create_city(HOME, 24, 24);
        for city in &mut game.cities {
            city.buildings.clear();
            city.size = 4;
        }
        game
    }

    fn effect(game: &Simulation, city: usize, kind: EffectKind, output: Option<&str>) -> i32 {
        let government = game.players[HOME].government;
        game.city_rule_effect(
            &game.cities[city],
            kind,
            None,
            output,
            None,
            false,
            government,
            None,
        )
    }

    fn content(game: &Simulation, city: usize) -> i32 {
        effect(game, city, EffectKind::MakeContent, None)
    }

    #[test]
    fn temples_colosseums_and_courthouses_follow_civ3() {
        let mut game = world();
        game.cities[0].buildings.push(Building::TEMPLE);
        // No Mysticism bonus.
        game.players[HOME].known.push(Tech::MYSTICISM);
        assert_eq!(content(&game, 0), 1);
        // Colosseum: 2 content with no Electricity bonus; Cathedral 3 without Theology.
        game.cities[1].buildings.push(Building::COLOSSEUM);
        game.players[HOME].known.push(Tech::ELECTRICITY);
        assert_eq!(content(&game, 1), 2);
        game.cities[1].buildings = vec![Building::CATHEDRAL];
        game.players[HOME].known.push(Tech::THEOLOGY);
        assert_eq!(content(&game, 1), 3);
        // Courthouse and Police Station make nobody content.
        game.cities[1].buildings = vec![Building::COURTHOUSE, Building::POLICE_STATION];
        assert_eq!(content(&game, 1), 0);
    }

    /// Mausoleum of Mausollos: 3 content in its own city, nothing elsewhere, no
    /// interaction with City Walls or Courthouse, and never obsolete (owner
    /// decision 2026-12-11; conquests.biq BLDG record: no obsolescence).
    #[test]
    fn the_mausoleum_makes_three_content_in_its_own_city_only() {
        let mut game = world();
        game.cities[0]
            .buildings
            .push(Building::MAUSOLEUM_OF_MAUSOLOS);
        assert_eq!(content(&game, 0), 3);
        assert_eq!(content(&game, 1), 0, "nothing empire-wide");
        assert_eq!(content(&game, 2), 0, "nothing overseas");
        // Walls and Courthouse gain nothing from it, here or elsewhere.
        game.cities[1].buildings = vec![Building::CITY_WALLS, Building::COURTHOUSE];
        assert_eq!(content(&game, 1), 0);
        game.cities[0].buildings = vec![
            Building::MAUSOLEUM_OF_MAUSOLOS,
            Building::CITY_WALLS,
            Building::COURTHOUSE,
        ];
        assert_eq!(content(&game, 0), 3);
        for tech in Tech::all() {
            game.players[HOME].known.push(tech);
        }
        assert!(!game.building_is_obsolete(&game.cities[0], Building::MAUSOLEUM_OF_MAUSOLOS, None));
        assert_eq!(content(&game, 0), 3);
    }

    #[test]
    fn oracle_doubles_temples_and_artemis_is_a_temple_on_its_continent() {
        let mut game = world();
        game.cities[1].buildings.push(Building::TEMPLE);
        game.cities[0].buildings.push(Building::ORACLE);
        assert_eq!(content(&game, 1), 2);
        game.cities[0].buildings = vec![Building::TEMPLE_OF_ARTEMIS];
        // A temple in the wonder's own city and on its continent, none overseas;
        // a real Temple is not counted twice.
        assert_eq!(content(&game, 0), 1);
        assert_eq!(content(&game, 1), 1);
        game.cities[1].buildings.clear();
        assert_eq!(content(&game, 1), 1);
        assert_eq!(content(&game, 2), 0, "another continent");
        game.cities[0].buildings.push(Building::ORACLE);
        assert_eq!(content(&game, 1), 2);
    }

    #[test]
    fn hanging_gardens_shakespeare_and_bach_follow_the_pedia() {
        let mut game = world();
        game.cities[0].buildings.push(Building::HANGING_GARDENS);
        assert_eq!(content(&game, 0), 3, "+3 in its own city");
        assert_eq!(content(&game, 1), 1, "+1 elsewhere");
        assert_eq!(content(&game, 2), 1, "+1 overseas too");
        game.cities[0].buildings = vec![Building::SHAKESPEARES_THEATER];
        assert_eq!(content(&game, 0), 8);
        assert_eq!(content(&game, 1), 0, "nothing empire-wide");
        game.cities[0].buildings = vec![Building::JS_BACHS_CATHEDRAL];
        assert_eq!(content(&game, 1), 2, "two per city on its continent");
        assert_eq!(content(&game, 2), 0, "none overseas");
    }

    #[test]
    fn pyramids_internet_and_newton_follow_the_biq() {
        let mut game = world();
        let granary = |game: &Simulation, city| game.city_has_granary(&game.cities[city]);
        assert!(!granary(&game, 1));
        game.cities[1].buildings.push(Building::GRANARY);
        assert!(granary(&game, 1));
        game.cities[1].buildings.clear();
        game.cities[0].buildings.push(Building::PYRAMIDS);
        assert!(granary(&game, 1), "Granary on the continent");
        assert!(!granary(&game, 2), "not overseas");

        let science =
            |game: &Simulation, city| effect(game, city, EffectKind::OutputBonus, Some("Science"));
        game.cities[0].buildings = vec![Building::INTERNET];
        assert_eq!(science(&game, 1), 50, "Research Lab on the continent");
        assert_eq!(science(&game, 2), 0);
        game.cities[0].buildings = vec![Building::ISAAC_NEWTONS_COLLEGE];
        assert_eq!(science(&game, 0), 100, "doublesResearchOutput, own city");
        assert_eq!(science(&game, 1), 0);
    }

    /// BLDG "Smith's Trading Company": pays the upkeep of `tradeInstallation`
    /// improvements (Marketplace, Bank, Harbor, Airport, Stock Exchange,
    /// Commercial Dock) and nothing else.
    #[test]
    fn smiths_pays_for_trade_installations_only() {
        let mut game = world();
        game.cities[1].buildings = vec![Building::MARKETPLACE, Building::BANK, Building::LIBRARY];
        let before = game.building_upkeep(&game.cities[1]);
        assert_eq!(
            before,
            Building::MARKETPLACE.data().upkeep
                + Building::BANK.data().upkeep
                + Building::LIBRARY.data().upkeep
        );
        game.cities[0].buildings.push(Building::A_SMITHS_TRADING_CO);
        assert_eq!(
            game.building_upkeep(&game.cities[1]),
            Building::LIBRARY.data().upkeep
        );
    }
}

#[cfg(test)]
mod mobilization_tests {
    use super::*;
    use crate::sim::{HUMAN, Terrain};

    /// Tiles of 3, 1 and 0 shields under Monarchy while the city builds a
    /// Knight: 4, 2 and 0. A Settler, a Galley and a Cannon add nothing.
    /// Despotism takes the fourth shield back.
    #[test]
    fn mobilization_adds_a_shield_to_producing_tiles_for_fighting_units() {
        use crate::sim::{Production, UnitKind};
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        let shields = |game: &Simulation, government: Government| {
            [
                (Terrain::Hills, true),
                (Terrain::Plains, false),
                (Terrain::Grassland, false),
            ]
            .map(|(terrain, mine)| {
                let mut tile = game.tile(11, 21).clone();
                tile.terrain = terrain;
                tile.mine = mine;
                let city = &game.cities[0];
                game.ruleset_city_tile_yields(city, (11, 21), &tile, false, false, None, government)
                    .1
            })
        };
        game.cities[0].production = Production::Unit(UnitKind::Knight);
        let peace = shields(&game, Government::MONARCHY);
        assert_eq!(peace, [3, 1, 0]);
        game.players[HUMAN].mobilized = true;
        assert_eq!(shields(&game, Government::MONARCHY), [4, 2, 0]);
        assert_eq!(shields(&game, Government::DESPOTISM), [3, 2, 0]);
        for kind in [UnitKind::Settler, UnitKind::Galley, UnitKind::Cannon] {
            game.cities[0].production = Production::Unit(kind);
            assert_eq!(shields(&game, Government::MONARCHY), peace, "{kind:?}");
        }
    }
}
