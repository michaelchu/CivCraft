//! C2C3 data adapters for city output and economy inputs.
//!
//! Gameplay transitions remain in the city, mood, and production modules.
//! This adapter supplies rule names, settings, and active effects so those
//! transitions share Freeciv's ruleset model without changing Civ III IDs.

use std::sync::OnceLock;

use super::super::{Production, Terrain, Tile};
use super::{Building, City, EffectKind, Government, Simulation, Tech};
use crate::rules::Genus;
use crate::rules::terrain_catalog::{self, RoadYields, TerrainYields};
use crate::sim::action_rules::SimulationRequirementContext;
use crate::world::Resource;

#[derive(Clone, Copy)]
pub(in crate::sim) struct CityOutputRuleCache {
    bonuses: [i32; 3],
    waste_fraction: [f64; 3],
    is_anarchy: bool,
    pub(in crate::sim) trade: CityTradeRuleCache,
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct CityTradeRuleCache {
    pub(in crate::sim) output_additions: [i32; 3],
    pub(in crate::sim) output_bonuses: [i32; 3],
    pub(in crate::sim) happiness_to_gold: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum GoldUpkeepStyle {
    City,
    Mixed,
    Nation,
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
    pub(in crate::sim) gold_upkeep_style: GoldUpkeepStyle,
    pub(in crate::sim) celebrate_size_limit: i32,
}

impl CityEconomySettings {
    pub(in crate::sim) fn campaign() -> &'static Self {
        static SETTINGS: OnceLock<CityEconomySettings> = OnceLock::new();
        SETTINGS.get_or_init(|| {
            let native = &crate::rules::native::economy().city;
            use crate::rules::native::NativeGoldUpkeepStyle as Native;
            let gold_upkeep_style = match native.gold_upkeep_style {
                Native::City => GoldUpkeepStyle::City,
                Native::Mixed => GoldUpkeepStyle::Mixed,
                Native::Nation => GoldUpkeepStyle::Nation,
            };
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
                gold_upkeep_style,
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

fn resource_name(resource: Resource) -> Option<&'static str> {
    Some(match resource {
        Resource::Gold => "Gold",
        Resource::Iron => "Iron",
        Resource::Game => "Game",
        Resource::Furs => "Furs",
        Resource::Coal => "Coal",
        Resource::Fish => "Fish",
        Resource::TropicalFruit => "Fruit",
        Resource::Gems => "Gems",
        Resource::Cattle => "Buffalo",
        Resource::Wheat => "Wheat",
        Resource::Oasis => "Oasis",
        Resource::Ivory => "icy_ivory",
        Resource::Silk => "Silk",
        Resource::Spice => "Spice",
        Resource::Whales => "Whales",
        Resource::Wine => "Wine",
        Resource::Oil => "Oil",
        // Civ III-only resources stay visible and retain their Civ III IDs.
        // The selected ruleset has no corresponding resource records.
        Resource::Aluminum
        | Resource::Horses
        | Resource::Rubber
        | Resource::Saltpeter
        | Resource::Uranium
        | Resource::Dyes
        | Resource::Incense
        | Resource::Sugar
        | Resource::Tobacco => return None,
    })
}

fn native_resource(name: &str) -> &'static crate::rules::native::NativeResource {
    crate::rules::native::economy()
        .resources
        .iter()
        .find(|resource| resource.id.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("native catalog has no resource {name:?}"))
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
        let waste_fraction = [
            0.0,
            self.conquests_waste_fraction(city, "Shield", government),
            self.conquests_waste_fraction(city, "Trade", government),
        ];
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
            waste_fraction,
            is_anarchy: government == Government::ANARCHY,
            trade,
        }
    }

    /// Applies Civ III: Conquests city output finalization (corruption, waste,
    /// Policemen, and Civil Engineers).
    pub(super) fn finalize_city_outputs_cached(
        &self,
        city: &City,
        gross: (i32, i32, i32),
        cache: &CityOutputRuleCache,
    ) -> (i32, i32, i32) {
        let values = [gross.0, gross.1, gross.2];
        let result: [i32; 3] = std::array::from_fn(|index| {
            let bonus = cache.bonuses[index];
            let produced = values[index].wrapping_mul(bonus) / 100;
            self.apply_conquests_waste(
                city,
                produced,
                index,
                cache.waste_fraction[index],
                cache.is_anarchy,
            )
        });
        (result[0], result[1], result[2])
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
        unit: &super::super::Unit,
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
                | (u8::from(is_center && self.city_on_sea_coast(city)) << 2),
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
        if let Some(resource) = tile.active_resource().and_then(resource_name) {
            let resource = native_resource(resource);
            output[0] += resource.food;
            output[1] += resource.shield;
            output[2] += resource.trade;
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
            context = context.with_output_type(output_type);
            let effect = |kind| context.effect_i32(kind);
            let mut value = base + effect(EffectKind::OutputAddTile);
            if value > 0 {
                let penalty_threshold = effect(EffectKind::OutputPenaltyTile);
                if value >= CityEconomySettings::campaign().output_granularity {
                    value += effect(EffectKind::OutputIncTile);
                    if celebrating {
                        value += effect(EffectKind::OutputIncTileCelebrate);
                    }
                }
                value += value * effect(EffectKind::OutputPerTile) / 100;
                if penalty_threshold > 0 && value > penalty_threshold {
                    value = if value <= CityEconomySettings::campaign().output_granularity {
                        0
                    } else {
                        value - CityEconomySettings::campaign().output_granularity
                    };
                }
            }
            value -= value * effect(EffectKind::OutputTilePunishPct) / 100;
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

    /// Apply Freeciv's city-wide bonus-before-waste ordering to the three
    /// worked-tile outputs after route trade has joined gross trade. C2C3's
    /// size penalty and local tax split are retained.
    ///
    /// Applies civ2civ3 city output finalization.
    pub(in crate::sim) fn finalize_city_outputs(
        &self,
        city: &City,
        gross: (i32, i32, i32),
        government: Government,
        granted_tech: Option<Tech>,
    ) -> (i32, i32, i32) {
        let food = self.apply_city_output(city, gross.0, "Food", government, granted_tech);
        let shield = self.apply_city_output(city, gross.1, "Shield", government, granted_tech);
        let trade = self.apply_city_output(city, gross.2, "Trade", government, granted_tech);
        (food, shield, trade)
    }

    fn apply_city_output(
        &self,
        city: &City,
        gross: i32,
        output_type: &str,
        government: Government,
        granted_tech: Option<Tech>,
    ) -> i32 {
        let bonus = self.city_output_bonus_percent(city, output_type, government, granted_tech);
        // city.c keeps these outputs in native C `int` arithmetic. Wrapping
        // before division matches the pinned build for the city-manager's
        // synthetic sentinel values and is identical for ordinary outputs.
        let produced = gross.wrapping_mul(bonus) / 100;
        self.city_output_after_bonus(city, produced, output_type, government, granted_tech)
    }

    fn map_optimal_city_number(&self) -> f64 {
        let tiles = self.map_wrap.width() * self.map_wrap.height();
        if tiles <= 3600 {
            14.0
        } else if tiles <= 6400 {
            17.0
        } else if tiles <= 10000 {
            20.0
        } else if tiles <= 16900 {
            28.0
        } else {
            36.0
        }
    }

    fn conquests_waste_fraction(
        &self,
        city: &City,
        output_type: &str,
        government: Government,
    ) -> f64 {
        if output_type.eq_ignore_ascii_case("Food") {
            return 0.0;
        }
        if government == Government::ANARCHY {
            return 1.0;
        }
        if city.has_building(Building::PALACE) {
            return 0.0;
        }

        let owner_cities: Vec<&City> = self.cities_owned_by(city.owner).collect();
        let palace = owner_cities
            .iter()
            .copied()
            .find(|candidate| candidate.has_building(Building::PALACE));
        let has_fp = owner_cities
            .iter()
            .any(|candidate| candidate.has_building(Building::FORBIDDEN_PALACE));
        let has_sphq = government == Government::COMMUNISM
            && owner_cities
                .iter()
                .any(|candidate| candidate.has_building(Building::SECRET_POLICE_HQ));

        let diff_pct = if self.players[city.owner].ai {
            90.0
        } else {
            f64::from(self.game_rules.difficulty.optimal_city_percent())
        };
        // Civ III: Commercial civilizations experience less corruption
        // (Civilopedia `GCON_Strengths`); the trait adds to the percentage of
        // optimal cities (an owner decision from community testing).
        let commercial_pct = if self
            .ai_civilization(city.owner)
            .is_some_and(|civ| civ.commercial)
        {
            f64::from(crate::rules::native::TRAIT_ADVANTAGES.commercial_optimal_city_percent)
        } else {
            0.0
        };
        let base_ocn = self.map_optimal_city_number() * (diff_pct + commercial_pct) / 100.0;
        let mut n_opt = base_ocn;
        if has_fp {
            n_opt += base_ocn * 0.375;
        }
        if has_sphq {
            n_opt += base_ocn * 0.375;
        }
        if government == Government::COMMUNISM {
            n_opt *= 2.0;
        }
        n_opt = n_opt.max(1.0);

        let rank_corruption = if government == Government::COMMUNISM {
            owner_cities.len() as f64 / (2.0 * n_opt)
        } else {
            let mut ranked: Vec<(i32, u32)> = owner_cities
                .iter()
                .map(|candidate| {
                    let dist = palace.map_or(0, |cap| {
                        self.map_distance(candidate.x, candidate.y, cap.x, cap.y)
                    });
                    (dist, candidate.id)
                })
                .collect();
            ranked.sort_unstable();
            let rank = ranked
                .iter()
                .position(|&(_, id)| id == city.id)
                .unwrap_or(0) as f64;
            if rank < n_opt {
                rank / (2.0 * n_opt)
            } else {
                (2.0 * rank - n_opt) / (2.0 * n_opt)
            }
        };

        let gov_dist_factor = if government == Government::DEMOCRACY {
            0.5
        } else if government == Government::FEUDALISM {
            1.25
        } else if government == Government::DESPOTISM {
            1.5
        } else if government == Government::COMMUNISM {
            0.0
        } else {
            1.0
        };

        let has_courthouse = city.has_building(Building::COURTHOUSE);
        let has_police = city.has_building(Building::POLICE_STATION);
        let building_dist_mult =
            if has_courthouse { 0.5 } else { 1.0 } * if has_police { 0.5 } else { 1.0 };

        let max_d = ((self.map_wrap.width() + self.map_wrap.height()) as f64 / 4.0).max(1.0);
        let dist_corruption = if gov_dist_factor == 0.0 {
            0.0
        } else if let Some(dist) = self.government_center_distance(city) {
            (f64::from(dist) / (2.0 * max_d)) * gov_dist_factor * building_dist_mult
        } else {
            0.5 * gov_dist_factor
        };

        let mut rank_mult =
            if has_courthouse { 0.75 } else { 1.0 } * if has_police { 0.75 } else { 1.0 };
        if output_type.eq_ignore_ascii_case("Shield")
            && (self.city_records.rapture_turns(city.id) > 0 || self.base_city_celebrating(city))
        {
            rank_mult *= 0.75;
        }

        let max_cap =
            0.90 - if has_courthouse { 0.10 } else { 0.0 } - if has_police { 0.10 } else { 0.0 };
        (dist_corruption + rank_corruption * rank_mult).clamp(0.0, max_cap)
    }

    fn apply_conquests_waste(
        &self,
        city: &City,
        produced: i32,
        output_index: usize,
        waste_fraction: f64,
        is_anarchy: bool,
    ) -> i32 {
        let settings = CityEconomySettings::campaign();
        let (size_penalty, remaining) = if output_index == 2 {
            let no_trade = settings.no_trade_size.min(settings.full_trade_size);
            let full_trade = settings.no_trade_size.max(settings.full_trade_size);
            let penalty = if city.size <= no_trade {
                produced
            } else if city.size >= full_trade || full_trade == no_trade {
                0
            } else {
                produced * (full_trade - city.size) / (full_trade - no_trade)
            };
            (penalty, produced - penalty)
        } else {
            (0, produced)
        };

        let mut net = if output_index == 0 {
            (produced - size_penalty).max(0)
        } else if remaining <= 0 {
            0
        } else {
            let raw_waste =
                ((f64::from(remaining) * waste_fraction).round() as i32).clamp(0, remaining);
            let reduced_waste = (raw_waste - city.policemen()).max(0);
            let max_waste = if is_anarchy {
                remaining
            } else {
                (remaining - 1).max(0)
            };
            let waste = reduced_waste.min(max_waste);
            (produced - size_penalty - waste).max(0)
        };

        if output_index == 1
            && matches!(
                city.production,
                Production::Building(building) if building.data().genus != Genus::Convert
            )
        {
            net += city.civil_engineers() * 2;
        }
        net
    }

    pub(in crate::sim) fn city_output_after_bonus(
        &self,
        city: &City,
        produced: i32,
        output_type: &str,
        government: Government,
        _granted_tech: Option<Tech>,
    ) -> i32 {
        let output_index = if output_type.eq_ignore_ascii_case("Food") {
            0
        } else if output_type.eq_ignore_ascii_case("Shield") {
            1
        } else {
            2
        };
        let waste_fraction = self.conquests_waste_fraction(city, output_type, government);
        self.apply_conquests_waste(
            city,
            produced,
            output_index,
            waste_fraction,
            government == Government::ANARCHY,
        )
    }

    pub(in crate::sim) fn city_growth_retention(&self, city: &City, shrinking: bool) -> i32 {
        let government = self.players[city.owner].government;
        self.city_rule_effect(
            city,
            if shrinking {
                EffectKind::ShrinkFood
            } else {
                EffectKind::GrowthFood
            },
            None,
            None,
            None,
            false,
            government,
            None,
        )
        .clamp(0, 100)
    }

    /// Civ III city size caps: 6 without an Aqueduct, 12 with one (a city beside
    /// fresh water, a river or lake, never needs it), and 16 with a Hospital or
    /// Shakespeare's Theater (Conquests Civilopedia).
    pub(in crate::sim) fn city_size_limit_from_ruleset(&self, city: &City) -> i32 {
        if city.has_building(Building::HOSPITAL)
            || city.has_building(Building::SHAKESPEARES_THEATER)
        {
            return 16;
        }
        let fresh_water = std::iter::once((city.x, city.y))
            .chain(self.map_wrap.eight_way_neighbors(city.x, city.y))
            .any(|(x, y)| {
                let tile = self.tile(x, y);
                tile.river || tile.terrain == Terrain::Lake
            });
        if fresh_water || city.has_building(Building::AQUEDUCT) {
            12
        } else {
            6
        }
    }

    pub(in crate::sim) fn building_upkeep_free_limit(&self, city: &City) -> i32 {
        self.city_rule_effect(
            city,
            EffectKind::UpkeepFree,
            None,
            None,
            None,
            false,
            self.players[city.owner].government,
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
}
