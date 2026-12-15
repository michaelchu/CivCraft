//! C2C3 data adapters for city output and economy inputs.
//!
//! Gameplay transitions remain in the city, mood, and production modules.
//! This adapter supplies rule names, settings, and active effects so those
//! transitions share Freeciv's ruleset model without changing Civ III IDs.

use crate::sim::CityId;
use std::sync::OnceLock;

use super::{Building, City, EffectKind, Government, Simulation, Tech};
use crate::rules::Genus;
use crate::rules::native::{CONQUESTS_WASTE, CorruptionClassWaste};
use crate::rules::terrain_catalog::{self, RoadYields, TerrainYields};
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::{Production, Terrain, Tile};
use crate::world::Resource;

#[derive(Clone, Copy)]
pub(in crate::sim) struct CityOutputRuleCache {
    bonuses: [i32; 3],
    waste_fraction: [f64; 3],
    /// The government's corruption class lets waste take a city's last point
    /// of an output (`CorruptionClassWaste::wastes_everything`, the
    /// Catastrophic class); not a test for Anarchy itself.
    wastes_everything: bool,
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
            wastes_everything: class_waste(government).wastes_everything,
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
                cache.wastes_everything,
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
            // A Golden Age adds a shield or commerce to each worked tile that
            // already gives one; the Despotism penalty still applies to it.
            let golden =
                i32::from(index > 0 && !is_center && base > 0 && self.in_golden_age(city.owner));
            let base = base + golden;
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

    /// Civ III Conquests corruption (trade) and waste (shields) fraction.
    ///
    /// Definite inputs: the GOVT corruption class, the WSIZ optimal city
    /// counts (`map_optimal_city_number`) and the DIFF optimal-city
    /// percentage. Every other term (distance factors, the rank curve, the
    /// Forbidden Palace/Secret Police HQ terms, the Courthouse/Police
    /// multipliers, the cap and the WLTKD factor) is **provisional** and lives
    /// in `civcraft_rules::rules::native::waste`, keyed by the corruption
    /// class. See AGENTS.md, "Recorded exceptions: Conquests mechanics without
    /// a definite number (2026-12-10)", Corruption and waste; do not tune these
    /// without asking the owner.
    fn conquests_waste_fraction(
        &self,
        city: &City,
        output_type: &str,
        government: Government,
    ) -> f64 {
        self.waste_fraction_at(city, output_type, government, false)
    }

    /// Score a hypothetical new city from caller-supplied potential yields.
    /// No real tile or owner of the site is consulted here. There are no
    /// policemen or celebrations, so both outputs share the same fraction.
    pub(in crate::sim) fn site_output_after_waste(
        &self,
        city: &City,
        shields: i32,
        trade: i32,
    ) -> (i32, i32) {
        let government = self.players[city.owner].government;
        let fraction = self.waste_fraction_at(city, "Trade", government, true);
        let all = class_waste(government).wastes_everything;
        (
            self.apply_conquests_waste(city, shields, 1, fraction, all),
            self.apply_conquests_waste(city, trade, 2, fraction, all),
        )
    }

    fn waste_fraction_at(
        &self,
        city: &City,
        output_type: &str,
        government: Government,
        founding: bool,
    ) -> f64 {
        if output_type.eq_ignore_ascii_case("Food") {
            return 0.0;
        }
        let class = class_waste(government);
        let rules = &CONQUESTS_WASTE;
        if class.wastes_everything {
            return 1.0;
        }
        if city.has_building(Building::PALACE) {
            return 0.0;
        }

        let mut owner_cities: Vec<&City> = self.cities_owned_by(city.owner).collect();
        if founding {
            // The prospective city's virtual id sorts after existing ties.
            // Include it in both the rank and the communal city count.
            owner_cities.push(city);
        }
        let palace = owner_cities
            .iter()
            .copied()
            .find(|candidate| candidate.has_building(Building::PALACE));
        let has_fp = owner_cities
            .iter()
            .any(|candidate| candidate.has_building(Building::FORBIDDEN_PALACE));
        let has_sphq = class.secret_police_hq_counts
            && owner_cities
                .iter()
                .any(|candidate| candidate.has_building(Building::SECRET_POLICE_HQ));

        // Definite: conquests.biq DIFF `PercentageOfOptimalCities` for the
        // game's difficulty. AI players use the same game difficulty as the
        // human (AGENTS.md, "Recorded exceptions: Conquests mechanics without
        // a definite number", Corruption and waste).
        let diff_pct = f64::from(self.game_rules.difficulty.optimal_city_percent());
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
            n_opt += base_ocn * rules.forbidden_palace_optimal_bonus;
        }
        if has_sphq {
            n_opt += base_ocn * rules.secret_police_hq_optimal_bonus;
        }
        n_opt *= class.optimal_cities_multiplier;
        n_opt = n_opt.max(rules.minimum_optimal_cities);

        let rank_corruption = if class.rank_by_city_count {
            owner_cities.len() as f64 / (2.0 * n_opt)
        } else {
            let mut ranked: Vec<(i32, CityId)> = owner_cities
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

        // Governments in the same conquests.biq GOVT `corruption` class share
        // a distance factor (Monarchy and Feudalism are both Problematic).
        let gov_dist_factor = class.distance_factor;

        let has_courthouse = city.has_building(Building::COURTHOUSE);
        let has_police = city.has_building(Building::POLICE_STATION);
        let building_dist_mult = if has_courthouse {
            rules.courthouse_distance_multiplier
        } else {
            1.0
        } * if has_police {
            rules.police_distance_multiplier
        } else {
            1.0
        };

        let max_d = ((self.map_wrap.width() + self.map_wrap.height()) as f64
            / rules.reference_distance_divisor)
            .max(1.0);
        let dist_corruption = if gov_dist_factor == 0.0 {
            0.0
        } else if let Some(dist) = self.government_center_distance(city) {
            (f64::from(dist) / (2.0 * max_d)) * gov_dist_factor * building_dist_mult
        } else {
            rules.unconnected_distance_term * gov_dist_factor
        };

        let mut rank_mult = if has_courthouse {
            rules.courthouse_rank_multiplier
        } else {
            1.0
        } * if has_police {
            rules.police_rank_multiplier
        } else {
            1.0
        };
        if output_type.eq_ignore_ascii_case("Shield")
            && (self.city_records.rapture_turns(city.id) > 0 || self.base_city_celebrating(city))
        {
            rank_mult *= rules.celebration_shield_rank_multiplier;
        }

        let max_cap = rules.cap
            - if has_courthouse {
                rules.cap_reduction_per_building
            } else {
                0.0
            }
            - if has_police {
                rules.cap_reduction_per_building
            } else {
                0.0
            };
        (dist_corruption + rank_corruption * rank_mult).clamp(0.0, max_cap)
    }

    fn apply_conquests_waste(
        &self,
        city: &City,
        produced: i32,
        output_index: usize,
        waste_fraction: f64,
        wastes_everything: bool,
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
            let max_waste = if wastes_everything {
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
            class_waste(government).wastes_everything,
        )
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
}

/// The provisional waste terms for `government`'s conquests.biq GOVT
/// `corruption` class.
fn class_waste(government: Government) -> CorruptionClassWaste {
    crate::rules::native::governments()
        .governments
        .get(government.index())
        .expect("campaign government has a native record")
        .corruption
        .waste()
}

#[cfg(test)]
mod waste_tests {
    use super::*;
    use crate::rules::game_rules::Difficulty;

    /// Player 1 with a Palace capital and one distant city; returns the
    /// distant city's index.
    fn two_city_nation() -> (Simulation, usize) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(1, 10, 24);
        game.create_city(1, 22, 24);
        assert!(game.cities[0].has_building(Building::PALACE));
        assert!(!game.cities[1].has_building(Building::PALACE));
        (game, 1)
    }

    /// AI players use the game difficulty's conquests.biq DIFF
    /// `PercentageOfOptimalCities`, exactly like the human, not a fixed 90%.
    #[test]
    fn ai_corruption_uses_the_game_difficulty_like_the_human() {
        let (mut game, far) = two_city_nation();
        let fraction = |game: &Simulation| {
            game.conquests_waste_fraction(&game.cities[far], "Trade", Government::MONARCHY)
        };
        for difficulty in [Difficulty::Chieftain, Difficulty::Regent, Difficulty::Sid] {
            game.game_rules.difficulty = difficulty;
            game.players[1].control = crate::sim::ControlMode::Ai;
            let ai = fraction(&game);
            game.players[1].control = crate::sim::ControlMode::Inert;
            let human = fraction(&game);
            assert_eq!(ai, human, "{difficulty:?}");
        }
        game.players[1].control = crate::sim::ControlMode::Ai;
        game.game_rules.difficulty = Difficulty::Chieftain;
        let chieftain = fraction(&game);
        game.game_rules.difficulty = Difficulty::Sid;
        let sid = fraction(&game);
        assert!(
            sid > chieftain,
            "fewer optimal cities on Sid (50%) than Chieftain (100%) raise AI corruption"
        );
    }

    /// A spread-out nation exercising every term of the provisional formula:
    /// rank, distance, Courthouse, Police Station, Forbidden Palace and Secret
    /// Police HQ.
    fn waste_pin_nation() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        for (x, y) in [(10, 24), (14, 24), (22, 24), (30, 20), (40, 30), (6, 10)] {
            game.create_city(1, x, y);
        }
        game.cities[2].buildings.push(Building::COURTHOUSE);
        game.cities[3].buildings.push(Building::POLICE_STATION);
        game.cities[4].buildings.push(Building::COURTHOUSE);
        game.cities[4].buildings.push(Building::POLICE_STATION);
        game.cities[5].buildings.push(Building::FORBIDDEN_PALACE);
        game.cities[1].buildings.push(Building::SECRET_POLICE_HQ);
        game
    }

    fn waste_pin_values(game: &Simulation) -> Vec<u64> {
        let mut values = Vec::new();
        for government in Government::all() {
            for city in game.cities_owned_by(1) {
                for output in ["Food", "Shield", "Trade"] {
                    values.push(
                        game.conquests_waste_fraction(city, output, government)
                            .to_bits(),
                    );
                }
            }
        }
        values
    }

    /// Pins the provisional corruption/waste fractions bit for bit, so moving
    /// their parameters between crates cannot change them.
    #[test]
    fn conquests_waste_fractions_are_pinned() {
        let game = waste_pin_nation();
        let values = waste_pin_values(&game);
        assert_eq!(values, PINNED_WASTE_FRACTIONS);
    }

    /// `f64::to_bits` of each fraction, by government (catalog order), city
    /// and output (Food, Shield, Trade); recorded before the parameters moved
    /// to `civcraft_rules::rules::native::waste`.
    #[rustfmt::skip]
    const PINNED_WASTE_FRACTIONS: &[u64] = &[
        0, 4607182418800017408, 4607182418800017408, 0, 4607182418800017408, 4607182418800017408,
        0, 4607182418800017408, 4607182418800017408, 0, 4607182418800017408, 4607182418800017408,
        0, 4607182418800017408, 4607182418800017408, 0, 4607182418800017408, 4607182418800017408,
        0, 0, 0, 0, 4595354783415003984, 4595354783415003984,
        0, 4599091536352576906, 4599091536352576906, 0, 4601089886836583296, 4601089886836583296,
        0, 4592794295315171407, 4592794295315171407, 0, 4590903173393721460, 4590903173393721460,
        0, 0, 0, 0, 4593606632910295956, 4593606632910295956,
        0, 4597434367658522828, 4597434367658522828, 0, 4599267001273123809, 4599267001273123809,
        0, 4590864181189155480, 4590864181189155480, 0, 4590903173393721460, 4590903173393721460,
        0, 0, 0, 0, 4589566297808602203, 4589566297808602203,
        0, 4587513636753950344, 4587513636753950344, 0, 4587513636753950344, 4587513636753950344,
        0, 4585675432824411366, 4585675432824411366, 0, 4589566297808602203, 4589566297808602203,
        0, 0, 0, 0, 4593606632910295956, 4593606632910295956,
        0, 4597434367658522828, 4597434367658522828, 0, 4599267001273123809, 4599267001273123809,
        0, 4590864181189155480, 4590864181189155480, 0, 4590903173393721460, 4590903173393721460,
        0, 0, 0, 0, 4590175318908489864, 4590175318908489864,
        0, 4594860882157168258, 4594860882157168258, 0, 4596713011874052230, 4596713011874052230,
        0, 4588700113835743684, 4588700113835743684, 0, 4590903173393721460, 4590903173393721460,
        0, 0, 0, 0, 4593606632910295956, 4593606632910295956,
        0, 4597434367658522828, 4597434367658522828, 0, 4599267001273123809, 4599267001273123809,
        0, 4590864181189155480, 4590864181189155480, 0, 4590903173393721460, 4590903173393721460,
        0, 0, 0, 0, 4593606632910295956, 4593606632910295956,
        0, 4597434367658522828, 4597434367658522828, 0, 4599267001273123809, 4599267001273123809,
        0, 4590864181189155480, 4590864181189155480, 0, 4590903173393721460, 4590903173393721460,
    ];

    /// Feudalism and Monarchy share the conquests.biq GOVT `corruption` class
    /// Problematic (2), so they share the distance factor.
    #[test]
    fn feudalism_corruption_matches_monarchy() {
        let (game, far) = two_city_nation();
        let city = &game.cities[far];
        for output in ["Shield", "Trade"] {
            assert_eq!(
                game.conquests_waste_fraction(city, output, Government::FEUDALISM),
                game.conquests_waste_fraction(city, output, Government::MONARCHY),
                "{output}"
            );
        }
        assert!(game.conquests_waste_fraction(city, "Trade", Government::MONARCHY) > 0.0);
    }
}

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
