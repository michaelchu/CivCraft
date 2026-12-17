//! The campaign's effect graph.
//!
//! An effect adds `value` to its `kind` whenever every requirement holds.
//! Effects of one kind are summed in the order they appear here, which is the
//! order Freeciv evaluates them in. A `multiplier` scales the value by the
//! player's setting for that multiplier.

use super::EffectKind::{
    ActionSuccessActorMoveCost, Airlift, DefendBonus, EmpireSizeBase, FortifyDefenseBonus,
    IrrigationPct, MakeContent, MartialLawByUnit, MartialLawMax, MaxRates, MiningPct, MoveBonus,
    NoDiplomacy, NukeProof, OutputAddTile, OutputBonus, OutputIncTile, OutputPenaltyTile,
    RevolutionUnhappiness, SpecialistOutput, UnitNoLosePop, UpgradeUnit, UpkeepFree,
};
use super::RequirementKind::{
    Action, Activity, Building, CityTile, DiplRel, Extra, Gov, MinSize, NationGroup, OutputType,
    Specialist, Tech, Terrain, TerrainAlter, TerrainClass, UnitType,
};
use super::RequirementRange::{City, Continent, Local, Player, Tile};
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
    effect("barb1", NoDiplomacy, 1, None, &[is(NationGroup, "Barbarian", Player)]),
    effect("elvis", SpecialistOutput, 1, None, &[is(Specialist, "Elvis", Local), is(OutputType, "Luxury", Local)]),
    effect("scientist", SpecialistOutput, 3, None, &[is(Specialist, "Scientist", Local), is(OutputType, "Science", Local)]),
    effect("taxman", SpecialistOutput, 2, None, &[is(Specialist, "Taxman", Local), is(OutputType, "Gold", Local)]),
    effect("fortress_defense", DefendBonus, 50, None, &[is(Extra, "Fortress", Tile)]),
    // With the Fortress under it, the Civilopedia's 100%.
    effect("barricade_defense", DefendBonus, 50, None, &[is(Extra, "Barricade", Tile)]),
    effect("fortified", FortifyDefenseBonus, 25, None, &[is(Activity, "Fortified", Local)]),
    effect("nuclear_bomber", MoveBonus, 8, None, &[is(Tech, "Advanced Flight", Player), is(UnitType, "Nuclear", Local)]),
    effect("nuclear_missile", MoveBonus, 8, None, &[is(Tech, "Rocketry", Player), is(UnitType, "Nuclear", Local)]),
    effect("satellites_map", EffectKind::RevealMap, 1, None, &[is(Tech, "Satellites", Player)]),
    effect("building_upkeep_anarchy", UpkeepFree, 99, None, &[is(Gov, "Anarchy", Player).quietly()]),
    effect("empire_size_base_despotism", EmpireSizeBase, 10, None, &[is(Gov, "Despotism", Player)]),
    effect("empire_size_base_monarchy", EmpireSizeBase, 14, None, &[is(Gov, "Monarchy", Player)]),
    effect("empire_size_base_communism", EmpireSizeBase, 28, None, &[is(Gov, "Communism", Player)]),
    effect("empire_size_base_republic", EmpireSizeBase, 16, None, &[is(Gov, "Republic", Player)]),
    effect("empire_size_base_democracy", EmpireSizeBase, 32, None, &[is(Gov, "Democracy", Player)]),
    effect("max_rates_anarchy", MaxRates, 100, None, &[is(Gov, "Anarchy", Player).quietly()]),
    effect("max_rates_despotism", MaxRates, 100, None, &[is(Gov, "Despotism", Player)]),
    effect("max_rates_monarchy", MaxRates, 100, None, &[is(Gov, "Monarchy", Player)]),
    effect("max_rates_communism", MaxRates, 100, None, &[is(Gov, "Communism", Player)]),
    effect("max_rates_republic", MaxRates, 100, None, &[is(Gov, "Republic", Player)]),
    effect("max_rates_democracy", MaxRates, 100, None, &[is(Gov, "Democracy", Player)]),
    effect("empire_size_base_fascism", EmpireSizeBase, 20, None, &[is(Gov, "Fascism", Player)]),
    effect("max_rates_fascism", MaxRates, 100, None, &[is(Gov, "Fascism", Player)]),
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
    effect("revolution_republic", RevolutionUnhappiness, 2, None, &[is(Gov, "Republic", Player)]),
    effect("revolution_democracy", RevolutionUnhappiness, 2, None, &[is(Gov, "Democracy", Player)]),
    effect("bad_lux_anarchy", OutputBonus, -50, None, &[is(Gov, "Anarchy", Player).quietly(), is(OutputType, "Luxury", Local)]),
    effect("airport_2", Airlift, 1, None, &[is(Building, "Airport", City)]),
    effect("bank", OutputBonus, 50, None, &[is(Building, "Bank", City), is(OutputType, "Gold", Local)]),
    effect("bank_1", OutputBonus, 50, None, &[is(Building, "Bank", City), is(OutputType, "Luxury", Local)]),
    effect("cathedral", MakeContent, 3, None, &[is(Building, "Cathedral", City)]),
    // Civ III city size defense: Town (<=6) 0%, City (7..=12) +50%, Metropolis (>=13) +100%.
    // City Walls and Civil Defense: conquests.biq BLDG defence_bonus 50 against any
    // attacker, aircraft included. Walls count only in a Town (Civilopedia BLDG_Walls), and
    // of two defensive buildings only one counts: Civil Defense leaves the Walls out.
    effect("city_defense_city", DefendBonus, 50, None, &[is(MinSize, "7", City), is(CityTile, "Center", Tile)]),
    effect("city_defense_metropolis", DefendBonus, 50, None, &[is(MinSize, "13", City), is(CityTile, "Center", Tile)]),
    effect("city_walls_0", DefendBonus, 50, None, &[is(Building, "City Walls", City), not(MinSize, "7", City), not(Building, "Civil Defense", City)]),
    effect("city_walls_1", UnitNoLosePop, 1, None, &[is(Building, "City Walls", City)]),
    effect("civil_defense", DefendBonus, 50, None, &[is(Building, "Civil Defense", City)]),
    effect("commercial_dock", OutputIncTile, 1, None, &[is(Building, "Commercial Dock", City), is(OutputType, "Trade", Local), is(TerrainClass, "Oceanic", Tile)]),
    // A Coastal Fortress gives its city's units no defense: it guards against naval
    // bombardment and fires at ships (conquests.biq BLDG navalBombardDefence 8).
    // Civilopedia BLDG_Colosseum (https://civfanatics.com/civ3/civilopedia/improvements):
    // content 2 at every tech level; the Freeciv Electricity bonus is gone.
    effect("colosseum", MakeContent, 2, None, &[is(Building, "Colosseum", City)]),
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
    effect("palace_despotism", OutputBonus, 75, None, &[is(Gov, "Despotism", Player).quietly(), is(Building, "Palace", City), is(OutputType, "Gold", Local)]),
    effect("palace_monarchy", OutputBonus, 50, None, &[is(Gov, "Monarchy", Player).quietly(), is(Building, "Palace", City), is(OutputType, "Gold", Local)]),
    effect("forbidden_palace_despotism", OutputBonus, 75, None, &[is(Gov, "Despotism", Player).quietly(), is(Building, "Forbidden Palace", City), is(OutputType, "Gold", Local), not(Building, "Palace", City)]),
    effect("forbidden_palace_monarchy", OutputBonus, 50, None, &[is(Gov, "Monarchy", Player).quietly(), is(Building, "Forbidden Palace", City), is(OutputType, "Gold", Local), not(Building, "Palace", City)]),
    effect("power_plant", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Power Plant", City), is(OutputType, "Shield", Local), not(Building, "Nuclear Plant", City), not(Building, "Hydro Plant", City), not(Building, "Solar Plant", City)]),
    effect("research_lab", OutputBonus, 50, None, &[is(Building, "Research Lab", City), is(OutputType, "Science", Local)]),
    // No SAM Battery DefendBonus rows (owner decision 2026-12-11, AGENTS.md
    // aircraft exception): conquests.biq BLDG "SAM Missile Battery" has no
    // defence_bonus (tests/fixtures/civ3_building_records.json) and the
    // Civilopedia (BLDG_SAM_Missile_Battery) gives it only an attack on enemy
    // air units; that shot lives in mobility/aviation.rs. civ2civ3's +100%
    // vs aircraft is dropped.
    effect("sdi_defense", NukeProof, 100, None, &[is(Building, "SDI Defense", City), is(DiplRel, "Foreign", Local), not(DiplRel, "Team", Local)]),
    effect("solar_plant", OutputBonus, 50, None, &[is(Building, "Factory", City), is(Building, "Solar Plant", City), is(OutputType, "Shield", Local), not(Building, "Nuclear Plant", City)]),
    effect("stock_exchange", OutputBonus, 50, None, &[is(Building, "Stock Exchange", City), is(OutputType, "Gold", Local)]),
    effect("stock_exchange_1", OutputBonus, 50, None, &[is(Building, "Stock Exchange", City), is(OutputType, "Luxury", Local)]),
    // Civilopedia BLDG_Temple: one content citizen; the Freeciv Mysticism bonus is gone.
    effect("temple", MakeContent, 1, None, &[is(Building, "Temple", City)]),
    effect("university", OutputBonus, 50, None, &[is(Building, "University", City), is(OutputType, "Science", Local)]),
    effect("colossus", OutputIncTile, 1, None, &[is(Building, "Colossus", City), is(OutputType, "Trade", Local)]),
    // conquests.biq BLDG "Cure for Cancer" happyAll 1, and the Civilopedia: one content in every city.
    effect("cure_for_cancer", MakeContent, 1, None, &[is(Building, "Cure For Cancer", Player)]),
    // conquests.biq BLDG "The Great Wall" gainOnContinent = Walls (Civilopedia BLDG_Great_Wall:
    // "Places a Wall in each city of the continent on which it is built"): each of the owner's
    // cities on that continent defends as if it had City Walls (city_walls_0), but never twice.
    // Its doubleCombatVsBarbarians flag is applied in the simulation's combat powers.
    effect("great_wall", DefendBonus, 50, None, &[is(CityTile, "Center", Tile), not(MinSize, "7", City), not(Building, "Civil Defense", City), not(Building, "City Walls", City), is(Building, "Great Wall", Continent)]),
    effect("great_wall_1", UnitNoLosePop, 1, None, &[is(Building, "Great Wall", Continent)]),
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
    effect("isaac_newtons_college", OutputBonus, 100, None, &[is(Building, "Isaac Newton's College", City), is(OutputType, "Science", Local)]),
    effect("copernicus_observatory", OutputBonus, 100, None, &[is(Building, "Copernicus' Observatory", City), is(OutputType, "Science", Local)]),
    effect("seti_program", OutputBonus, 100, None, &[is(Building, "SETI Program", City), is(OutputType, "Science", Local)]),
    // conquests.biq BLDG "Iron Works" production 4 (four quarters more) and the Civilopedia.
    effect("iron_works", OutputBonus, 100, None, &[is(Building, "Iron Works", City), is(OutputType, "Shield", Local)]),
    effect("leonardos_workshop", UpgradeUnit, 1, None, &[is(Building, "Leonardo's Workshop", Player)]),
    effect("sistine_chapel", MakeContent, 3, None, &[is(Building, "Cathedral", City), is(Building, "Sistine Chapel", Player)]),
    // The Mausoleum of Mausollos: 3 content in its own city (Conquests manual and
    // community text, owner decision 2026-12-11; no definite source). The Freeciv
    // Walls/Courthouse rows and the Statue of Zeus's military-content and upkeep
    // rows are gone. Zeus's free Ancient Cavalry is `urban/wonder_gifts.rs`.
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
    effect("mine", MiningPct, 100, None, &[is(Extra, "Mine", Tile)]),
    effect("irrigation", IrrigationPct, 100, None, &[is(Extra, "Irrigation", Tile)]),
    effect("irrigation_center", IrrigationPct, 100, None, &[is(CityTile, "Center", Tile), not(Extra, "Irrigation", Tile), is(TerrainAlter, "CanIrrigate", Tile), not(Extra, "Mine", Tile)]),
    effect("irrigation_2", IrrigationPct, 100, None, &[is(Terrain, "Desert", Tile), is(Extra, "River", Tile), not(Extra, "Oasis", Tile), is(Extra, "Irrigation", Tile)]),
    effect("irrigation_3", IrrigationPct, 100, None, &[is(Terrain, "Desert", Tile), is(Extra, "River", Tile), not(Extra, "Oasis", Tile), is(CityTile, "Center", Tile), not(Extra, "Irrigation", Tile), is(TerrainAlter, "CanIrrigate", Tile), not(Extra, "Mine", Tile)]),
    effect("attack_bombard_no_city_destruction", UnitNoLosePop, 1, None, &[not(MinSize, "2", City)]),
    effect("action_success_move_cost_capture", ActionSuccessActorMoveCost, 6, None, &[is(Action, "Capture Units", Local)]),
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
