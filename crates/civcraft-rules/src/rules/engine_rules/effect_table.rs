//! The campaign's effect graph.
//!
//! An effect adds `value` to its `kind` whenever every requirement holds.
//! Effects of one kind are summed in the order they appear here, which is the
//! order Freeciv evaluates them in. A `multiplier` scales the value by the
//! player's setting for that multiplier.

use super::EffectKind::{
    ActionOddsPct, ActionSuccessActorMoveCost, Airlift, BuildingBuyCostPct,
    BuildingSaboteurResistant, CapitalCity, CasusBelliCaught, CasusBelliSuccess, CityImage,
    CityUnhappySize, CivilWarChance, CivilWarCityBonus, ConquestTechPct, DefendBonus,
    EmpireSizeBase, EmpireSizeStep, EnableNuke, EnableSpace, FortifyDefenseBonus, GainAiLove,
    GiveImmTech, GovCenter, HpRegen, HpRegen2, InciteCostPct, InspirePartisans, IrrigationPct,
    MakeContent, MakeContentMil, MartialLawByUnit, MartialLawMax, MaxRates, MaxTradeRoutes,
    MinHpPct, MiningPct, MoveBonus, NoDiplomacy, NukeBlastRadius1Sq, NukeProof, OutputAddTile,
    OutputBonus, OutputBonus2, OutputIncTile, OutputIncTileCelebrate, OutputPenaltyTile,
    OutputPerTile, OutputTilePunishPct, RetirePct, RevolutionUnhappiness, Shield2GoldPct,
    SlowDownTimeline, SpecialistOutput, SpyResistant, TechCostPct, TechLeakage, TileWorkable,
    TradeRevenueBonus, TurnYears, UnhappyFactor, UnitBribeCostPct, UnitNoLosePop,
    UnitShieldValuePct, UnitUpkeepFreePerCity, UnitVisionRadiusSq, UpgradePricePct, UpgradeUnit,
    UpkeepFree, UpkeepPct, VeteranCombat, VisibleWalls,
};
use super::RequirementKind::{
    Action, Activity, Age, Ai, Building, BuildingFlag, BuildingGenus, CityStatus, CityTile,
    DiplRel, Extra, ExtraFlag, Gov, GovFlag, MaxUnitsOnTile, MinCulture, MinSize, MinYear, Nation,
    NationGroup, OutputType, Specialist, Tech, Terrain, TerrainAlter, TerrainClass, UnitClass,
    UnitClassFlag, UnitState, UnitType, UnitTypeFlag,
};
use super::RequirementRange::{Adjacent, City, Continent, Local, Player, Tile, World};
use super::action_enablers::{Req, is, not, requirements};
use super::{EffectKind, EffectRecord};
use crate::rules::native::military_police_limit_of;

struct Effect {
    rule_name: &'static str,
    kind: EffectKind,
    value: i64,
    multiplier: Option<&'static str>,
    requirements: &'static [Req],
}

const fn effect(
    rule_name: &'static str,
    kind: EffectKind,
    value: i64,
    multiplier: Option<&'static str>,
    requirements: &'static [Req],
) -> Effect {
    Effect {
        rule_name,
        kind,
        value,
        multiplier,
        requirements,
    }
}

#[rustfmt::skip]
static EFFECTS: &[Effect] = &[
    effect("ai_cheat_food", UpkeepPct, -100, None, &[is(Ai, "Cheating", Player), is(OutputType, "Food", Local)]),
    effect("ai_cheat_love", GainAiLove, 40, None, &[is(Ai, "Cheating", Player)]),
    effect("ai_cheat_sci", OutputBonus2, 40, None, &[is(Ai, "Cheating", Player), is(OutputType, "Science", Local)]),
    effect("ai_cheat_lux", OutputBonus2, 40, None, &[is(Ai, "Cheating", Player), is(OutputType, "Luxury", Local)]),
    effect("ai_cheat_gold", OutputBonus2, 40, None, &[is(Ai, "Cheating", Player), is(OutputType, "Gold", Local)]),
    effect("ai_cheat_shield", OutputBonus2, 40, None, &[is(Ai, "Cheating", Player), is(OutputType, "Shield", Local)]),
    effect("ai_cheat_happiness", MakeContent, 1, None, &[is(Ai, "Cheating", Player)]),
    effect("ai_cheat_veteran", VeteranCombat, 40, None, &[is(Ai, "Cheating", Player)]),
    effect("ai_cheat_bribe_cost", UnitBribeCostPct, 40, None, &[is(Ai, "Cheating", Player)]),
    effect("ai_cheat_incite_cost", InciteCostPct, 40, None, &[is(Ai, "Cheating", Player)]),
    effect("ai_restricted_trade", OutputBonus, -25, None, &[is(Ai, "Restricted", Player), is(OutputType, "Trade", Local)]),
    effect("ai_restricted_shield", OutputBonus, -25, None, &[is(Ai, "Restricted", Player), is(OutputType, "Shield", Local)]),
    effect("unhappysize", CityUnhappySize, 4, None, &[]),
    effect("barb1", NoDiplomacy, 1, None, &[is(NationGroup, "Barbarian", Player)]),
    effect("barb_disappear", RetirePct, 10, None, &[is(NationGroup, "Barbarian", Player), not(Nation, "Animal Kingdom", Player), is(Age, "5", Local), not(CityTile, "Center", Tile)]),
    effect("leader_escape", RetirePct, 31, None, &[is(UnitType, "Barbarian Leader", Local), is(Age, "5", Local), is(TerrainClass, "Oceanic", Adjacent), is(MaxUnitsOnTile, "1", Tile)]),
    effect("elvis", SpecialistOutput, 1, None, &[is(Specialist, "Elvis", Local), is(OutputType, "Luxury", Local)]),
    effect("scientist", SpecialistOutput, 3, None, &[is(Specialist, "Scientist", Local), is(OutputType, "Science", Local)]),
    effect("taxman", SpecialistOutput, 2, None, &[is(Specialist, "Taxman", Local), is(OutputType, "Gold", Local)]),
    effect("fortress_vision", UnitVisionRadiusSq, 8, None, &[is(Extra, "Fortress", Tile), is(Tech, "Astronomy", Player)]),
    effect("airbase_vision", UnitVisionRadiusSq, 8, None, &[is(Extra, "Airbase", Tile)]),
    effect("fortress_hp_regen", HpRegen, 25, None, &[is(UnitClassFlag, "Ground", Local), is(Extra, "Fortress", Tile)]),
    effect("fort_defense", DefendBonus, 50, None, &[is(Extra, "Fort", Tile), not(Extra, "Fortress", Tile), not(UnitClassFlag, "Aerial", Local)]),
    effect("fortress_defense", DefendBonus, 50, None, &[is(Extra, "Fortress", Tile)]),
    effect("airstrip_hp_regen", HpRegen, 10, None, &[is(Extra, "Airstrip", Tile), is(UnitClassFlag, "Aerial", Local), not(UnitClassFlag, "Missile", Local)]),
    effect("airbase_hp_regen", HpRegen, 24, None, &[is(Extra, "Airbase", Tile), is(UnitClassFlag, "Aerial", Local), not(UnitClassFlag, "Missile", Local)]),
    effect("airstrip_defense", DefendBonus, 50, None, &[is(Extra, "Airstrip", Tile), is(UnitClassFlag, "Aerial", Local)]),
    effect("airbase_defense", DefendBonus, 50, None, &[is(Extra, "Airbase", Tile)]),
    effect("fortified", FortifyDefenseBonus, 25, None, &[is(Activity, "Fortified", Local)]),
    effect("city_min_hp", MinHpPct, 33, None, &[is(CityTile, "Center", Tile)]),
    effect("fortified_regen", HpRegen2, 10, None, &[is(Activity, "Fortified", Local)]),
    effect("base_regen", HpRegen2, 10, None, &[not(UnitClass, "Helicopter", Local), not(UnitClass, "Air", Local)]),
    effect("trade_routes", MaxTradeRoutes, 2, None, &[]),
    effect("conquest_tech", ConquestTechPct, 100, None, &[]),
    effect("mountains_vision", UnitVisionRadiusSq, 4, None, &[is(Terrain, "Mountains", Tile), is(UnitClassFlag, "Ground", Local)]),
    effect("mountains_movement", MoveBonus, -1, None, &[is(Terrain, "Mountains", Tile), is(UnitClassFlag, "Ground", Local), not(Extra, "Road", Tile), not(Extra, "River", Tile)]),
    effect("mountains_movement_big_on_river", MoveBonus, -1, None, &[is(Terrain, "Mountains", Tile), is(UnitClass, "Big Land", Local), not(Extra, "Road", Tile), is(Extra, "River", Tile)]),
    effect("nuclear_powered_boats", MoveBonus, 1, None, &[is(Tech, "Nuclear Power", Player), is(UnitClass, "Sea", Local)]),
    effect("nuclear_bomber", MoveBonus, 8, None, &[is(Tech, "Advanced Flight", Player), is(UnitType, "Nuclear", Local)]),
    effect("nuclear_missile", MoveBonus, 8, None, &[is(Tech, "Rocketry", Player), is(UnitType, "Nuclear", Local)]),
    effect("upgrade_price_halfed", UpgradePricePct, -50, None, &[is(Tech, "Invention", Player)]),
    effect("building_upkeep_anarchy", UpkeepFree, 99, None, &[is(Gov, "Anarchy", Player).quietly()]),
    effect("building_upkeep_communism", UpkeepFree, 1, None, &[is(Gov, "Communism", Player).quietly()]),
    effect("upkeep_shield2gold", Shield2GoldPct, 100, None, &[is(UnitTypeFlag, "ShieldToGold", Local), is(GovFlag, "ShieldToGold", Player)]),
    effect("base_unit_upkeep_gold_1", UpkeepPct, 100, None, &[is(OutputType, "Gold", Local), not(Gov, "Anarchy", Player), not(Gov, "Communism", Player), not(Gov, "Republic", Player), is(UnitState, "HasHomeCity", Local)]),
    effect("base_unit_upkeep_gold_2", UpkeepPct, 100, None, &[is(OutputType, "Gold", Local), not(Gov, "Anarchy", Player), not(Gov, "Communism", Player), not(Gov, "Despotism", Player), not(Gov, "Monarchy", Player), not(Gov, "Republic", Player), is(UnitState, "HasHomeCity", Local)]),
    effect("base_unit_upkeep_shield", UpkeepPct, 100, None, &[is(OutputType, "Shield", Local), not(Gov, "Despotism", Player), not(Gov, "Monarchy", Player), not(Gov, "Democracy", Player)]),
    effect("base_unit_upkeep_food", UpkeepPct, 100, None, &[is(OutputType, "Food", Local)]),
    effect("unit_unhappiness", UnhappyFactor, 1, None, &[not(Gov, "Anarchy", Player), not(Gov, "Despotism", Player), not(Gov, "Democracy", Player)]),
    effect("unit_unhappiness_democracy", UnhappyFactor, 2, None, &[is(Gov, "Democracy", Player).quietly()]),
    effect("universal_suffrage_1", UnhappyFactor, -1, None, &[is(Building, "Universal Suffrage", Player), is(Gov, "Democracy", Player)]),
    effect("upkeep_free_mil_1", MakeContentMil, 1, None, &[not(Gov, "Anarchy", Player), not(Gov, "Communism", Player), not(Gov, "Despotism", Player), not(Gov, "Monarchy", Player), not(Gov, "Democracy", Player)]),
    effect("upkeep_free_mil_2", MakeContentMil, 2, None, &[not(Gov, "Communism", Player), not(Gov, "Monarchy", Player), not(Gov, "Republic", Player)]),
    effect("upkeep_free_mil_3", MakeContentMil, 3, None, &[not(Gov, "Anarchy", Player), not(Gov, "Despotism", Player), not(Gov, "Republic", Player), not(Gov, "Democracy", Player)]),
    effect("universal_suffrage_2", MakeContentMil, -1, None, &[is(Building, "Universal Suffrage", Player), is(Gov, "Democracy", Player)]),
    effect("upkeep_free_units_anarchy", UnitUpkeepFreePerCity, 2, None, &[is(Gov, "Anarchy", Player).quietly(), is(OutputType, "Shield", Local)]),
    effect("upkeep_free_units_despotism", UnitUpkeepFreePerCity, 2, None, &[is(Gov, "Despotism", Player).quietly(), is(OutputType, "Gold", Local)]),
    effect("upkeep_free_units_monarchy", UnitUpkeepFreePerCity, 3, None, &[is(Gov, "Monarchy", Player).quietly(), is(OutputType, "Gold", Local)]),
    effect("upkeep_free_units_republic", UnitUpkeepFreePerCity, 1, None, &[is(Gov, "Republic", Player).quietly(), is(OutputType, "Shield", Local)]),
    effect("upkeep_free_units_democracy", UnitUpkeepFreePerCity, 2, None, &[is(Gov, "Democracy", Player).quietly(), is(OutputType, "Gold", Local)]),
    effect("upkeep_free_units_communism", UnitUpkeepFreePerCity, 3, None, &[is(Gov, "Communism", Player).quietly(), is(OutputType, "Shield", Local)]),
    effect("upkeep_free_units_food_base", UnitUpkeepFreePerCity, 4, None, &[is(OutputType, "Food", Local)]),
    effect("upkeep_free_units_food_5", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "5", City)]),
    effect("upkeep_free_units_food_6", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "6", City)]),
    effect("upkeep_free_units_food_7", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "7", City)]),
    effect("upkeep_free_units_food_8", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "8", City)]),
    effect("upkeep_free_units_food_9", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "9", City)]),
    effect("upkeep_free_units_food_10", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "10", City)]),
    effect("upkeep_free_units_food_11", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "11", City)]),
    effect("upkeep_free_units_food_12", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "12", City)]),
    effect("upkeep_free_units_food_13", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "13", City)]),
    effect("upkeep_free_units_food_14", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "14", City)]),
    effect("upkeep_free_units_food_15", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "15", City)]),
    effect("upkeep_free_units_food_16", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "16", City)]),
    effect("upkeep_free_units_food_17", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "17", City)]),
    effect("upkeep_free_units_food_18", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "18", City)]),
    effect("upkeep_free_units_food_19", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "19", City)]),
    effect("upkeep_free_units_food_20", UnitUpkeepFreePerCity, 1, None, &[is(OutputType, "Food", Local), is(MinSize, "20", City)]),
    effect("civil_war_anarchy", CivilWarChance, 99, None, &[is(Gov, "Anarchy", Player)]),
    effect("civil_war_despotism", CivilWarChance, 80, None, &[is(Gov, "Despotism", Player)]),
    effect("civil_war_monarchy", CivilWarChance, 70, None, &[is(Gov, "Monarchy", Player)]),
    effect("civil_war_communism", CivilWarChance, 50, None, &[is(Gov, "Communism", Player)]),
    effect("civil_war_republic", CivilWarChance, 40, None, &[is(Gov, "Republic", Player)]),
    effect("civil_war_democracy", CivilWarChance, 30, None, &[is(Gov, "Democracy", Player)]),
    effect("empire_size_base_despotism", EmpireSizeBase, 10, None, &[is(Gov, "Despotism", Player)]),
    effect("empire_size_base_monarchy", EmpireSizeBase, 14, None, &[is(Gov, "Monarchy", Player)]),
    effect("empire_size_base_communism", EmpireSizeBase, 28, None, &[is(Gov, "Communism", Player)]),
    effect("empire_size_base_republic", EmpireSizeBase, 16, None, &[is(Gov, "Republic", Player)]),
    effect("empire_size_base_democracy", EmpireSizeBase, 32, None, &[is(Gov, "Democracy", Player)]),
    effect("empire_size_step_despotism", EmpireSizeStep, 10, None, &[is(Gov, "Despotism", Player)]),
    effect("empire_size_step_monarchy", EmpireSizeStep, 14, None, &[is(Gov, "Monarchy", Player)]),
    effect("empire_size_step_communism", EmpireSizeStep, 28, None, &[is(Gov, "Communism", Player)]),
    effect("empire_size_step_republic", EmpireSizeStep, 16, None, &[is(Gov, "Republic", Player)]),
    effect("empire_size_step_democracy", EmpireSizeStep, 32, None, &[is(Gov, "Democracy", Player)]),
    effect("max_rates_anarchy", MaxRates, 100, None, &[is(Gov, "Anarchy", Player).quietly()]),
    effect("max_rates_despotism", MaxRates, 100, None, &[is(Gov, "Despotism", Player)]),
    effect("max_rates_monarchy", MaxRates, 100, None, &[is(Gov, "Monarchy", Player)]),
    effect("max_rates_communism", MaxRates, 100, None, &[is(Gov, "Communism", Player)]),
    effect("max_rates_republic", MaxRates, 100, None, &[is(Gov, "Republic", Player)]),
    effect("max_rates_democracy", MaxRates, 100, None, &[is(Gov, "Democracy", Player)]),
    effect("civil_war_chance_fascism", CivilWarChance, 60, None, &[is(Gov, "Fascism", Player)]),
    effect("empire_size_base_fascism", EmpireSizeBase, 20, None, &[is(Gov, "Fascism", Player)]),
    effect("max_rates_fascism", MaxRates, 100, None, &[is(Gov, "Fascism", Player)]),
    effect("civil_war_chance_feudalism", CivilWarChance, 20, None, &[is(Gov, "Feudalism", Player)]),
    effect("empire_size_base_feudalism", EmpireSizeBase, 14, None, &[is(Gov, "Feudalism", Player)]),
    effect("max_rates_feudalism", MaxRates, 100, None, &[is(Gov, "Feudalism", Player)]),
    effect("martial_law_each_despotism", MartialLawByUnit, 1, None, &[is(Gov, "Despotism", Player).quietly()]),
    effect("martial_law_each_monarchy", MartialLawByUnit, 1, None, &[is(Gov, "Monarchy", Player).quietly()]),
    effect("martial_law_each_communism", MartialLawByUnit, 1, None, &[is(Gov, "Communism", Player).quietly()]),
    effect("martial_law_each_fascism", MartialLawByUnit, 1, None, &[is(Gov, "Fascism", Player).quietly()]),
    effect("martial_law_each_feudalism", MartialLawByUnit, 1, None, &[is(Gov, "Feudalism", Player).quietly()]),
    effect("martial_law_max_despotism", MartialLawMax, military_police_limit_of("Despotism"), None, &[is(Gov, "Despotism", Player).quietly()]),
    effect("martial_law_max_monarchy", MartialLawMax, military_police_limit_of("Monarchy"), None, &[is(Gov, "Monarchy", Player).quietly()]),
    effect("martial_law_max_communism", MartialLawMax, military_police_limit_of("Communism"), None, &[is(Gov, "Communism", Player).quietly()]),
    effect("martial_law_max_fascism", MartialLawMax, military_police_limit_of("Fascism"), None, &[is(Gov, "Fascism", Player).quietly()]),
    effect("martial_law_max_feudalism", MartialLawMax, military_police_limit_of("Feudalism"), None, &[is(Gov, "Feudalism", Player).quietly()]),
    effect("gov_tile_penalty_anarchy", OutputPenaltyTile, 2, None, &[is(Gov, "Anarchy", Player).quietly(), not(OutputType, "Gold", Local).quietly(), not(OutputType, "Luxury", Local).quietly(), not(OutputType, "Science", Local).quietly()]),
    effect("gov_tile_penalty_despotism", OutputPenaltyTile, 2, None, &[is(Gov, "Despotism", Player).quietly(), not(OutputType, "Gold", Local).quietly(), not(OutputType, "Luxury", Local).quietly(), not(OutputType, "Science", Local).quietly()]),
    effect("gov_tile_bonus_republic", OutputIncTile, 1, None, &[is(Gov, "Republic", Player).quietly(), is(OutputType, "Trade", Local)]),
    effect("gov_tile_bonus_democracy", OutputIncTile, 1, None, &[is(Gov, "Democracy", Player).quietly(), is(OutputType, "Trade", Local)]),
    effect("gov_tile_bonus_celebrate", OutputIncTileCelebrate, 1, None, &[is(OutputType, "Trade", Local).quietly(), is(GovFlag, "CommerceBonus", Player)]),
    effect("revolution_republic", RevolutionUnhappiness, 2, None, &[is(Gov, "Republic", Player)]),
    effect("revolution_democracy", RevolutionUnhappiness, 2, None, &[is(Gov, "Democracy", Player)]),
    effect("partisan_communism", InspirePartisans, 1, None, &[is(Gov, "Communism", Player), is(Tech, "Communism", Player), is(Tech, "Gunpowder", Player), is(Tech, "Nationalism", World), not(NationGroup, "Barbarian", Player)]),
    effect("partisan_democracy", InspirePartisans, 1, None, &[is(Gov, "Democracy", Player), is(Tech, "Communism", Player), is(Tech, "Gunpowder", Player), is(Tech, "Nationalism", World), not(NationGroup, "Barbarian", Player)]),
    effect("bad_lux_anarchy", OutputBonus, -50, None, &[is(Gov, "Anarchy", Player).quietly(), is(OutputType, "Luxury", Local)]),
    effect("airport_1", HpRegen, 100, None, &[is(Building, "Airport", City), is(UnitClass, "Air", Local)]),
    effect("airport_1a", HpRegen, 100, None, &[is(Building, "Airport", City), is(UnitClass, "Helicopter", Local)]),
    effect("airport_2", Airlift, 1, None, &[is(Building, "Airport", City)]),
    effect("farmland", OutputPerTile, 50, None, &[is(Extra, "Farmland", Tile), is(OutputType, "Food", Local)]),
    effect("bank", OutputBonus, 50, None, &[is(Building, "Bank", City), is(OutputType, "Gold", Local)]),
    effect("bank_1", OutputBonus, 50, None, &[is(Building, "Bank", City), is(OutputType, "Luxury", Local)]),
    effect("barracks_regen", HpRegen, 100, None, &[is(BuildingFlag, "Barracks", City), is(UnitClassFlag, "Barracks", Local)]),
    effect("cathedral", MakeContent, 3, None, &[is(Building, "Cathedral", City)]),
    // Civ III city size defense: Town (<=6) 0%, City (7..=12) +50%, Metropolis (>=13) +100%.
    // City Walls: conquests.biq BLDG "Walls" defence_bonus 50 against land attackers
    // at every city size (owner decision 2026-12-11, AGENTS.md). Like every other
    // defense modifier it adds to the size bonus above (town 0, city 50, metropolis
    // 100), so a walled Metropolis defends at +150%.
    effect("city_defense_city", DefendBonus, 50, None, &[is(MinSize, "7", City), is(CityTile, "Center", Tile), not(UnitClassFlag, "Aerial", Local)]),
    effect("city_defense_metropolis", DefendBonus, 50, None, &[is(MinSize, "13", City), is(CityTile, "Center", Tile), not(UnitClassFlag, "Aerial", Local)]),
    effect("city_walls_0", DefendBonus, 50, None, &[is(Building, "City Walls", City), is(UnitClassFlag, "Ground", Local)]),
    effect("city_walls_1", UnitNoLosePop, 1, None, &[is(Building, "City Walls", City)]),
    effect("city_walls_visible", VisibleWalls, 1, None, &[is(Building, "City Walls", City)]),
    // conquests.biq BLDG "Civil Defense" defence_bonus 50, naval_defence_bonus 0
    // (tests/fixtures/civ3_building_records.json): like City Walls, the land
    // field, so Ground attackers only, at any city size (owner decision
    // 2026-12-11, AGENTS.md; civ2civ3 applies it to every attacker).
    effect("civil_defense", DefendBonus, 50, None, &[is(Building, "Civil Defense", City), is(UnitClassFlag, "Ground", Local)]),
    effect("commercial_dock", OutputIncTile, 1, None, &[is(Building, "Commercial Dock", City), is(OutputType, "Trade", Local), is(TerrainClass, "Oceanic", Tile)]),
    // conquests.biq BLDG "Coastal Fortress" navalDefenceBonus 50 (tests/fixtures/civ3_building_records.json).
    effect("coastal_defense", DefendBonus, 50, None, &[is(Building, "Coastal Defense", City), is(UnitClass, "Sea", Local)]),
    effect("coastal_defense_trireme", DefendBonus, 50, None, &[is(Building, "Coastal Defense", City), is(UnitClass, "Trireme", Local)]),
    // Civilopedia BLDG_Colosseum (https://civfanatics.com/civ3/civilopedia/improvements):
    // content 2 at every tech level; the Freeciv Electricity bonus is gone.
    effect("colosseum", MakeContent, 2, None, &[is(Building, "Colosseum", City)]),
    effect("incite_cost_not_empty", InciteCostPct, 100, None, &[not(MaxUnitsOnTile, "0", Tile)]),
    // Factory and power plant shield bonuses (owner decision 2026-12-12, AGENTS.md):
    // Civilopedia https://civfanatics.com/civ3/civilopedia/improvements and the CivFanatics
    // power plant guide https://civfanatics.com/civ3/strategy/game-mechanics/everything-you-wanted-to-know-about-power-plants/.
    // Factory +50%, Manufacturing Plant +50%, Coal/Hydro/Solar Plant +50%, Nuclear Plant
    // +100%. `OutputBonus` rows are summed on the city's base shields (never compounded).
    // A power plant gives its bonus only with a Factory and only once, to the Factory (the
    // Manufacturing Plant gets no second one); a Manufacturing Plant needs a Factory (BIQ
    // `required_building`) but no plant. Real plants replace one another (`replacesOtherWithThisTag`),
    // so the `not` terms only keep a hand-built extra from counting twice. Hoover Dam's
    // `gain_on_continent` Hydro Plant is a virtual one: it needs the city's Factory and steps
    // aside for any real plant.
    effect("factory", OutputBonus, 50, None, &[is(Building, "Factory", City), is(OutputType, "Shield", Local)]),
    effect("harbor_regen", HpRegen, 100, None, &[is(Building, "Harbour", City), is(UnitClass, "Sea", Local)]),
    effect("harbor_trireme_regen", HpRegen, 100, None, &[is(Building, "Harbour", City), is(UnitClass, "Trireme", Local)]),
    // Conquests Civilopedia (BLDG_Harbor): coastal, sea and ocean squares
    // all gain a food, so the Harbor covers every Oceanic tile, Coast and
    // Lake included (C2C3 limits it to its "Sea"-flagged terrains).
    effect("harbor", OutputAddTile, 1, None, &[is(TerrainClass, "Oceanic", Tile), is(Building, "Harbour", City), is(OutputType, "Food", Local)]),
    effect("hydro_plant", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Hydro Plant", City), is(OutputType, "Shield", Local), not(Building, "Solar Plant", City), not(Building, "Nuclear Plant", City)]),
    effect("library", OutputBonus, 50, None, &[is(Building, "Library", City), is(OutputType, "Science", Local)]),
    effect("marketplace", OutputBonus, 50, None, &[is(Building, "Marketplace", City), is(OutputType, "Gold", Local)]),
    effect("marketplace_1", OutputBonus, 50, None, &[is(Building, "Marketplace", City), is(OutputType, "Luxury", Local)]),
    effect("mfg_plant", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Mfg. Plant", City), is(OutputType, "Shield", Local)]),
    effect("nuclear_plant", OutputBonus, 100, None, &[is(Building, "Factory", City), is(Building, "Nuclear Plant", City), is(OutputType, "Shield", Local)]),
    effect("offshore_platform", OutputAddTile, 1, None, &[is(TerrainClass, "Oceanic", Tile), is(Building, "Offshore Platform", City), is(OutputType, "Shield", Local)]),
    effect("offshore_platform_1", OutputAddTile, -1, None, &[is(Terrain, "Deep Ocean", Tile), is(Building, "Offshore Platform", City), not(Extra, "Oil Platform", Tile), is(OutputType, "Shield", Local)]),
    effect("palace_2", SpyResistant, 50, None, &[is(Building, "Palace", City)]),
    effect("palace_2_sabotage", BuildingSaboteurResistant, 50, None, &[is(Building, "Palace", City)]),
    effect("palace_3", CapitalCity, 2, None, &[is(Building, "Palace", City)]),
    effect("palace_gov_center", GovCenter, 1, None, &[is(Building, "Palace", City)]),
    effect("palace_despotism", OutputBonus, 75, None, &[is(Gov, "Despotism", Player).quietly(), is(Building, "Palace", City), is(OutputType, "Gold", Local)]),
    effect("palace_monarchy", OutputBonus, 50, None, &[is(Gov, "Monarchy", Player).quietly(), is(Building, "Palace", City), is(OutputType, "Gold", Local)]),
    effect("forbidden_palace_2", SpyResistant, 50, None, &[is(Building, "Forbidden Palace", City), not(Building, "Palace", City)]),
    effect("forbidden_palace_2_sabotage", BuildingSaboteurResistant, 50, None, &[is(Building, "Forbidden Palace", City), not(Building, "Palace", City)]),
    effect("forbidden_palace_gov_center", GovCenter, 1, None, &[is(Building, "Forbidden Palace", City), not(Building, "Palace", City)]),
    effect("forbidden_palace_secondary_capital", CapitalCity, 1, None, &[is(Building, "Forbidden Palace", City), not(Building, "Palace", City)]),
    effect("forbidden_palace_despotism", OutputBonus, 75, None, &[is(Gov, "Despotism", Player).quietly(), is(Building, "Forbidden Palace", City), is(OutputType, "Gold", Local), not(Building, "Palace", City)]),
    effect("forbidden_palace_monarchy", OutputBonus, 50, None, &[is(Gov, "Monarchy", Player).quietly(), is(Building, "Forbidden Palace", City), is(OutputType, "Gold", Local), not(Building, "Palace", City)]),
    effect("police_station_1", MakeContentMil, 1, None, &[is(Building, "Police Station", City)]),
    effect("police_station_democracy", MakeContentMil, 1, None, &[is(Gov, "Democracy", Player), is(Building, "Police Station", City), not(Building, "Universal Suffrage", Player)]),
    effect("power_plant", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Power Plant", City), is(OutputType, "Shield", Local), not(Building, "Nuclear Plant", City), not(Building, "Hydro Plant", City), not(Building, "Solar Plant", City)]),
    effect("research_lab", OutputBonus, 50, None, &[is(Building, "Research Lab", City), is(OutputType, "Science", Local)]),
    // No SAM Battery DefendBonus rows (owner decision 2026-12-11, AGENTS.md
    // aircraft exception): conquests.biq BLDG "SAM Missile Battery" has no
    // defence_bonus (tests/fixtures/civ3_building_records.json) and the
    // Civilopedia (BLDG_SAM_Missile_Battery) gives it only an attack on enemy
    // air units; that shot lives in mobility/aviation.rs. civ2civ3's +100%
    // vs Air and Helicopter is dropped.
    effect("sdi_defense", NukeProof, 100, None, &[is(Building, "SDI Defense", City), is(DiplRel, "Foreign", Local), not(DiplRel, "Team", Local)]),
    effect("sdi_defense_1", DefendBonus, 100, None, &[is(Building, "SDI Defense", City), is(UnitClass, "Missile", Local)]),
    effect("solar_plant", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Solar Plant", City), is(OutputType, "Shield", Local), not(Building, "Nuclear Plant", City)]),
    effect("superconductor_slowdown", SlowDownTimeline, 1, None, &[is(Tech, "Superconductor", World).surviving()]),
    effect("spaceflight_slowdown", SlowDownTimeline, 1, None, &[is(Tech, "Space Flight", World).surviving()]),
    effect("stock_exchange", OutputBonus, 50, None, &[is(Building, "Stock Exchange", City), is(OutputType, "Gold", Local)]),
    effect("stock_exchange_1", OutputBonus, 50, None, &[is(Building, "Stock Exchange", City), is(OutputType, "Luxury", Local)]),
    // Civilopedia BLDG_Temple: one content citizen; the Freeciv Mysticism bonus is gone.
    effect("temple", MakeContent, 1, None, &[is(Building, "Temple", City)]),
    effect("university", OutputBonus, 50, None, &[is(Building, "University", City), is(OutputType, "Science", Local)]),
    effect("apollo_program_1", EnableSpace, 1, None, &[is(Building, "Apollo Program", World).surviving()]),
    effect("asmiths_trading_co_1", SpecialistOutput, 1, None, &[is(Building, "A.Smith's Trading Co.", World).surviving(), is(Specialist, "Taxman", Local), is(OutputType, "Gold", Local)]),
    effect("colossus", OutputIncTile, 1, None, &[is(Building, "Colossus", City), is(OutputType, "Trade", Local)]),
    effect("cure_for_cancer", OutputAddTile, 2, None, &[is(Building, "Cure For Cancer", Player), is(CityTile, "Center", Tile), is(OutputType, "Luxury", Local)]),
    effect("great_library_2", GiveImmTech, 1, None, &[is(Building, "Great Library", Player)]),
    // conquests.biq BLDG "The Great Wall" gainOnContinent = Walls (Civilopedia BLDG_Great_Wall:
    // "Places a Wall in each city of the continent on which it is built"): each of the owner's
    // cities on that continent defends as if it had City Walls (city_walls_0), but never twice.
    // Its doubleCombatVsBarbarians flag is applied in the simulation's combat powers.
    effect("great_wall", DefendBonus, 50, None, &[is(CityTile, "Center", Tile), is(UnitClassFlag, "Ground", Local), not(Building, "City Walls", City), is(Building, "Great Wall", Continent)]),
    effect("great_wall_1", UnitNoLosePop, 1, None, &[is(Building, "Great Wall", Player)]),
    // Civilopedia BLDG_Hanging_Gardens (https://civfanatics.com/civ3/civilopedia/wonders):
    // +1 content in every city of the owner and +3 in the city that has it (1 + 2 here).
    effect("hanging_gardens", MakeContent, 1, None, &[is(Building, "Hanging Gardens", Player)]),
    effect("hanging_gardens_1", MakeContent, 2, None, &[is(Building, "Hanging Gardens", City)]),
    // conquests.biq BLDG "Hoover Dam" gainOnContinent = Hydro Plant: every city of the
    // owner on the wonder's continent acts as having a Hydro Plant (the wonder itself
    // must be near a river, `mustBeNearRiver`). The real Hydro Plant rows step aside so
    // the bonus never counts twice; a Solar Plant still outranks it, as it does Hydro.
    effect("hoover_dam", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Hoover Dam", Continent), is(OutputType, "Shield", Local), not(Building, "Power Plant", City), not(Building, "Hydro Plant", City), not(Building, "Solar Plant", City), not(Building, "Nuclear Plant", City)]),
    // conquests.biq BLDG "Newton's University" flag doublesResearchOutput (Copernicus'
    // Observatory has it too): +100% science in the wonder's own city.
    // conquests.biq BLDG "JS Bach's Cathedral" flag continentalMoodEffects; Civilopedia
    // (https://civfanatics.com/civ3/civilopedia/wonders): two unhappy citizens made
    // content in every city on the continent (the owner's cities).
    effect("js_bachs_cathedral", MakeContent, 2, None, &[is(Building, "J.S. Bach's Cathedral", Continent)]),
    // Civilopedia BLDG_Shakespeare's_Theater: all unhappiness ends in its city (8 content,
    // enough for the city size limit of 16 only in practice), nothing empire-wide.
    effect("shakespeares_theatre", MakeContent, 8, None, &[is(Building, "Shakespeare's Theater", City)]),
    effect("shakespeares_theatre_2", SpecialistOutput, 1, None, &[is(Building, "Shakespeare's Theater", World).surviving(), is(Specialist, "Elvis", Local), is(OutputType, "Luxury", Local)]),
    effect("isaac_newtons_college", OutputBonus, 100, None, &[is(Building, "Isaac Newton's College", City), is(OutputType, "Science", Local)]),
    effect("copernicus_observatory", OutputBonus, 100, None, &[is(Building, "Copernicus' Observatory", City), is(OutputType, "Science", Local)]),
    effect("leonardos_workshop", UpgradeUnit, 1, None, &[is(Building, "Leonardo's Workshop", Player)]),
    effect("lighthouse_move", MoveBonus, 1, None, &[is(Building, "Lighthouse", Player), is(UnitClass, "Sea", Local)]),
    effect("lighthouse_trireme_move", MoveBonus, 1, None, &[is(Building, "Lighthouse", Player), is(UnitClass, "Trireme", Local), not(Extra, "River", Tile), not(CityTile, "Center", Tile)]),
    effect("lighthouse_trireme_move_2", MoveBonus, 1, None, &[is(Building, "Lighthouse", Player), is(UnitClass, "Trireme", Local), is(CityTile, "Center", Tile), is(TerrainClass, "Oceanic", Adjacent)]),
    effect("magellans_expedition_move", MoveBonus, 1, None, &[is(Building, "Magellan's Expedition", Player), is(UnitClass, "Sea", Local)]),
    effect("manhattan_project", EnableNuke, 1, None, &[is(Building, "Manhattan Project", World).surviving()]),
    effect("sistine_chapel", MakeContent, 3, None, &[is(Building, "Cathedral", City), is(Building, "Sistine Chapel", Player)]),
    // The Mausoleum of Mausollos: 3 content in its own city (Conquests manual and
    // community text, owner decision 2026-12-11; no definite source). The Freeciv
    // Walls/Courthouse rows and the Statue of Zeus's military-content and upkeep
    // rows are gone. Zeus's free Ancient Cavalry is `urban/statue_of_zeus.rs`.
    effect("mausoleum_of_mausolos", MakeContent, 3, None, &[is(Building, "Mausoleum of Mausolos", City)]),
    // Continental wonders (conquests.biq BLDG `gainOnContinent`,
    // tests/fixtures/civ3_building_records.json; owner decision 2026-12-11): the wonder
    // acts as the named building in each of its owner's cities on its continent, never
    // on top of a real one. Pyramids: Granary (`Simulation::city_has_granary`); Temple of
    // Artemis: Temple; Internet: Research Lab; Hoover Dam: Hydro Plant (above); Sun
    // Tzu's: Barracks (veteran builds and healing, `Simulation::active_barracks`).
    effect("temple_of_artemis", MakeContent, 1, None, &[is(Building, "Temple of Artemis", Continent), not(Building, "Temple", City)]),
    // Civilopedia BLDG_Oracle: doubles the content made by Temples (real or Artemis').
    effect("oracle", MakeContent, 1, None, &[is(Building, "Oracle", Player), is(Building, "Temple", City)]),
    effect("oracle_artemis", MakeContent, 1, None, &[is(Building, "Oracle", Player), is(Building, "Temple of Artemis", Continent), not(Building, "Temple", City)]),
    effect("internet", OutputBonus, 50, None, &[is(Building, "Internet", Continent), not(Building, "Research Lab", City), is(OutputType, "Science", Local)]),
    effect("universal_suffrage", MakeContentMil, 1, None, &[is(Building, "Universal Suffrage", Player)]),
    effect("base_trade_revenue_reduce", TradeRevenueBonus, -1000, None, &[]),
    effect("railroad_trade_revenue_reduce", TradeRevenueBonus, -1000, None, &[is(Tech, "Steam Power", Player)]),
    effect("bonus_fudge_factor", TradeRevenueBonus, 1585, None, &[]),
    effect("calendar_base", TurnYears, 50, None, &[]),
    effect("calendar_1", TurnYears, -25, None, &[is(MinYear, "-1000", World)]),
    effect("calendar_2", TurnYears, -5, None, &[is(MinYear, "0", World)]),
    effect("calendar_3", TurnYears, -10, None, &[is(MinYear, "1000", World)]),
    effect("calendar_4", TurnYears, -5, None, &[is(MinYear, "1500", World)]),
    effect("calendar_5", TurnYears, -3, None, &[is(MinYear, "1750", World)]),
    effect("calendar_6", TurnYears, -1, None, &[is(MinYear, "1900", World)]),
    effect("tech_cost_base", TechCostPct, 300, None, &[]),
    effect("tech_leakage", TechLeakage, 1, None, &[]),
    effect("tile_workable", TileWorkable, 1, None, &[not(Terrain, "Inaccessible", Tile)]),
    effect("city_image_1", CityImage, 1, None, &[is(MinSize, "5", City)]),
    effect("city_image_2", CityImage, 1, None, &[is(MinSize, "9", City)]),
    effect("city_image_3", CityImage, 1, None, &[is(MinSize, "13", City)]),
    effect("city_image_4", CityImage, 1, None, &[is(MinSize, "17", City)]),
    effect("mine", MiningPct, 100, None, &[is(Extra, "Mine", Tile)]),
    effect("oil_well", MiningPct, 100, None, &[is(Extra, "Oil Well", Tile)]),
    effect("irrigation", IrrigationPct, 100, None, &[is(Extra, "Irrigation", Tile)]),
    effect("irrigation_center", IrrigationPct, 100, None, &[is(CityTile, "Center", Tile), not(Extra, "Irrigation", Tile), is(TerrainAlter, "CanIrrigate", Tile), not(Extra, "Mine", Tile)]),
    effect("irrigation_2", IrrigationPct, 100, None, &[is(Terrain, "Desert", Tile), is(Extra, "River", Tile), not(Extra, "Oasis", Tile), is(Extra, "Irrigation", Tile)]),
    effect("irrigation_3", IrrigationPct, 100, None, &[is(Terrain, "Desert", Tile), is(Extra, "River", Tile), not(Extra, "Oasis", Tile), is(CityTile, "Center", Tile), not(Extra, "Irrigation", Tile), is(TerrainAlter, "CanIrrigate", Tile), not(Extra, "Mine", Tile)]),
    effect("pollution", OutputTilePunishPct, 50, None, &[is(Extra, "Pollution", Tile), not(Extra, "Fallout", Tile), not(OutputType, "Gold", Local).quietly(), not(OutputType, "Luxury", Local).quietly(), not(OutputType, "Science", Local).quietly()]),
    effect("fallout", OutputTilePunishPct, 50, None, &[is(Extra, "Fallout", Tile), not(Extra, "Pollution", Tile), not(OutputType, "Gold", Local).quietly(), not(OutputType, "Luxury", Local).quietly(), not(OutputType, "Science", Local).quietly()]),
    effect("pollution_fallout", OutputTilePunishPct, 75, None, &[is(Extra, "Fallout", Tile), is(Extra, "Pollution", Tile), not(OutputType, "Gold", Local).quietly(), not(OutputType, "Luxury", Local).quietly(), not(OutputType, "Science", Local).quietly()]),
    effect("attack_bombard_no_city_destruction", UnitNoLosePop, 1, None, &[not(MinSize, "2", City)]),
    effect("incident_caught_steal_tech", CasusBelliCaught, 1, None, &[is(Action, "Steal Tech", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_steal_tech", CasusBelliSuccess, 1, None, &[is(Action, "Steal Tech", Local), not(DiplRel, "War", Local)]),
    effect("incident_caught_steal_tech_esc", CasusBelliCaught, 1, None, &[is(Action, "Steal Tech Escape Expected", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_steal_tech_esc", CasusBelliSuccess, 1, None, &[is(Action, "Steal Tech Escape Expected", Local), not(DiplRel, "War", Local)]),
    effect("incident_caught_tgt_steal_tech", CasusBelliCaught, 1, None, &[is(Action, "Targeted Steal Tech Escape Expected", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_tgt_steal_tech", CasusBelliSuccess, 1, None, &[is(Action, "Targeted Steal Tech Escape Expected", Local), not(DiplRel, "War", Local)]),
    effect("incident_caught_bribe_unit", CasusBelliCaught, 1, None, &[is(Action, "Bribe Unit", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_bribe_unit", CasusBelliSuccess, 1, None, &[is(Action, "Bribe Unit", Local), not(DiplRel, "War", Local)]),
    effect("incident_caught_spy_attack", CasusBelliCaught, 1, None, &[is(Action, "Spy Attack", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_spy_attack", CasusBelliSuccess, 1, None, &[is(Action, "Spy Attack", Local), not(DiplRel, "War", Local)]),
    effect("incident_caught_incite", CasusBelliCaught, 1, None, &[is(Action, "Incite City", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_incite", CasusBelliSuccess, 1, None, &[is(Action, "Incite City", Local), not(DiplRel, "War", Local)]),
    effect("incident_caught_incite_esc", CasusBelliCaught, 1, None, &[is(Action, "Incite City Escape", Local), not(DiplRel, "War", Local)]),
    effect("incident_success_incite_esc", CasusBelliSuccess, 1, None, &[is(Action, "Incite City Escape", Local), not(DiplRel, "War", Local)]),
    effect("tgt_sabotage_city_half_chance", ActionOddsPct, -50, None, &[is(Action, "Targeted Sabotage City Escape", Local)]),
    effect("sabotage_city_production_city_half_chance", ActionOddsPct, -50, None, &[is(Action, "Sabotage City Production Escape", Local)]),
    effect("incident_success_explode_nuke", CasusBelliSuccess, 1, None, &[is(Action, "Explode Nuclear", Local)]),
    effect("explode_nuke_blast_radius", NukeBlastRadius1Sq, 2, None, &[is(Action, "Explode Nuclear", Local)]),
    effect("incident_success_explode_nuke_city", CasusBelliSuccess, 1, None, &[is(Action, "Nuke City", Local)]),
    effect("nuke_city_blast_radius", NukeBlastRadius1Sq, 2, None, &[is(Action, "Nuke City", Local)]),
    effect("incident_success_explode_nuke_units", CasusBelliSuccess, 1, None, &[is(Action, "Nuke Units", Local)]),
    effect("nuke_units_blast_radius", NukeBlastRadius1Sq, 2, None, &[is(Action, "Nuke Units", Local)]),
    effect("diplomat_defense_extra", SpyResistant, 25, None, &[is(ExtraFlag, "DiplomatDefense", Tile)]),
    effect("culture_spy_resistant_1", SpyResistant, 5, None, &[is(MinCulture, "100", City)]),
    effect("culture_spy_resistant_2", SpyResistant, 5, None, &[is(MinCulture, "200", City)]),
    effect("culture_spy_resistant_3", SpyResistant, 5, None, &[is(MinCulture, "300", City)]),
    effect("culture_spy_resistant_4", SpyResistant, 5, None, &[is(MinCulture, "400", City)]),
    effect("culture_spy_resistant_5", SpyResistant, 5, None, &[is(MinCulture, "500", City)]),
    effect("culture_spy_resistant_6", SpyResistant, 5, None, &[is(MinCulture, "600", City)]),
    effect("culture_spy_resistant_7", SpyResistant, 5, None, &[is(MinCulture, "700", City)]),
    effect("culture_spy_resistant_8", SpyResistant, 5, None, &[is(MinCulture, "800", City)]),
    effect("culture_spy_resistant_9", SpyResistant, 5, None, &[is(MinCulture, "900", City)]),
    effect("culture_spy_resistant_10", SpyResistant, 5, None, &[is(MinCulture, "1000", City)]),
    effect("culture_bribe_1", UnitBribeCostPct, 50, None, &[is(MinCulture, "1000", Player)]),
    effect("culture_bribe_2", UnitBribeCostPct, 50, None, &[is(MinCulture, "2000", Player)]),
    effect("culture_bribe_3", UnitBribeCostPct, 50, None, &[is(MinCulture, "3000", Player)]),
    effect("culture_bribe_4", UnitBribeCostPct, 50, None, &[is(MinCulture, "4000", Player)]),
    effect("culture_bribe_5", UnitBribeCostPct, 50, None, &[is(MinCulture, "5000", Player)]),
    effect("culture_bribe_6", UnitBribeCostPct, 50, None, &[is(MinCulture, "6000", Player)]),
    effect("culture_bribe_7", UnitBribeCostPct, 50, None, &[is(MinCulture, "7000", Player)]),
    effect("culture_bribe_8", UnitBribeCostPct, 50, None, &[is(MinCulture, "8000", Player)]),
    effect("culture_bribe_9", UnitBribeCostPct, 50, None, &[is(MinCulture, "9000", Player)]),
    effect("culture_bribe_10", UnitBribeCostPct, 50, None, &[is(MinCulture, "10000", Player)]),
    effect("culture_incite_1", InciteCostPct, 50, None, &[is(MinCulture, "1000", Player)]),
    effect("culture_incite_2", InciteCostPct, 50, None, &[is(MinCulture, "2000", Player)]),
    effect("culture_incite_3", InciteCostPct, 50, None, &[is(MinCulture, "3000", Player)]),
    effect("culture_incite_4", InciteCostPct, 50, None, &[is(MinCulture, "4000", Player)]),
    effect("culture_incite_5", InciteCostPct, 50, None, &[is(MinCulture, "5000", Player)]),
    effect("culture_incite_6", InciteCostPct, 50, None, &[is(MinCulture, "6000", Player)]),
    effect("culture_incite_7", InciteCostPct, 50, None, &[is(MinCulture, "7000", Player)]),
    effect("culture_incite_8", InciteCostPct, 50, None, &[is(MinCulture, "8000", Player)]),
    effect("culture_incite_9", InciteCostPct, 50, None, &[is(MinCulture, "9000", Player)]),
    effect("culture_incite_10", InciteCostPct, 50, None, &[is(MinCulture, "10000", Player)]),
    effect("great_wonder_buy_cost", BuildingBuyCostPct, 100, None, &[is(BuildingGenus, "GreatWonder", Local)]),
    effect("action_establish_embassy_success_move_cost", ActionSuccessActorMoveCost, 1, None, &[is(Action, "Establish Embassy", Local).quietly()]),
    effect("action_success_poison_city_escape", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Poison City Escape", Local).quietly()]),
    effect("action_success_sabotage_city_escape", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Sabotage City Escape", Local).quietly()]),
    effect("action_success_targeted_sabotage_city_escape", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Targeted Sabotage City Escape", Local).quietly()]),
    effect("action_success_sabotage_city_production_escape", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Sabotage City Production Escape", Local).quietly()]),
    effect("action_success_steal_tech_escape_expected", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Steal Tech Escape Expected", Local).quietly()]),
    effect("action_success_targeted_steal_tech_escape_expected", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Targeted Steal Tech Escape Expected", Local).quietly()]),
    effect("action_success_incite_city_escape", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Incite City Escape", Local).quietly()]),
    effect("action_success_sabotage_unit_escape", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Sabotage Unit Escape", Local).quietly()]),
    effect("action_success_move_cost_investigate", ActionSuccessActorMoveCost, 1, None, &[is(Action, "Investigate City", Local)]),
    effect("action_success_move_cost_capture", ActionSuccessActorMoveCost, 6, None, &[is(Action, "Capture Units", Local)]),
    effect("action_success_move_cost_bombard", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Bombard", Local)]),
    effect("action_success_move_cost_from_non_native", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Transport Disembark 2", Local), is(UnitState, "OnNativeTile", Local), is(UnitClassFlag, "TerrainSpeed", Local)]),
    effect("action_success_conquer_cost_from_non_native", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Conquer City Shrink 2", Local), is(UnitState, "OnNativeTile", Local), is(UnitClassFlag, "TerrainSpeed", Local)]),
    effect("action_success_move_cost_hut_entry_from_non_native", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Enter Hut 2", Local), is(UnitState, "OnNativeTile", Local), is(UnitClassFlag, "TerrainSpeed", Local)]),
    effect("action_success_move_cost_hut_frighten_from_non_native", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Frighten Hut 2", Local), is(UnitState, "OnNativeTile", Local), is(UnitClassFlag, "TerrainSpeed", Local)]),
    effect("action_success_attack_one_attack", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Attack", Local).quietly(), is(UnitTypeFlag, "OneAttack", Local).quietly()]),
    effect("action_success_attack_normal", ActionSuccessActorMoveCost, 6, None, &[is(Action, "Attack", Local), not(UnitTypeFlag, "OneAttack", Local)]),
    effect("action_success_ransom_one_attack", ActionSuccessActorMoveCost, 65535, None, &[is(Action, "Collect Ransom", Local).quietly(), is(UnitTypeFlag, "OneAttack", Local).quietly()]),
    effect("action_success_ransom", ActionSuccessActorMoveCost, 6, None, &[is(Action, "Collect Ransom", Local), not(UnitTypeFlag, "OneAttack", Local)]),
    effect("unit_shield_value_recycle", UnitShieldValuePct, -50, None, &[is(Action, "Disband Unit Recover", Local)]),
    effect("unit_shield_value_in_upgrade_price_calc", UnitShieldValuePct, -50, None, &[is(Action, "Upgrade Unit", Local)]),
    effect("civil_war_city_celebration", CivilWarCityBonus, 5, None, &[is(CityStatus, "Celebration", City)]),
    effect("civil_war_city_disorder", CivilWarCityBonus, -5, None, &[is(CityStatus, "Disorder", City)]),
];

/// The campaign's effects, in evaluation order.
pub(super) fn campaign_effects() -> Vec<EffectRecord> {
    EFFECTS
        .iter()
        .map(|effect| EffectRecord {
            rule_name: effect.rule_name.to_owned(),
            kind: effect.kind,
            value: effect.value,
            multiplier: effect.multiplier.map(str::to_owned),
            requirements: requirements(
                &format!("effect_{}", effect.rule_name),
                "reqs",
                effect.requirements,
            ),
        })
        .collect()
}
