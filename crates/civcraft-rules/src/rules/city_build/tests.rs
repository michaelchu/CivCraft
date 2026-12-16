use super::*;

/// BLDG flags by their name in the BIQ.
const FLAGS: &[(&str, Effect)] = &[
    ("centerOfEmpire", Effect::Palace),
    ("veteranUnits", Effect::VeteranUnits),
    ("increasedResearch", Effect::Research),
    ("increasedTaxes", Effect::Taxes),
    ("removePopPollution", Effect::PopulationPollution),
    ("reduceBldgPollution", Effect::BuildingPollution),
    ("resistantToBribery", Effect::Bribery),
    ("reducesCorruption", Effect::Corruption),
    ("doublesCityGrowthRate", Effect::Granary),
    ("increasesLuxuryTrade", Effect::LuxuryTrade),
    ("allowCityLevel2", Effect::CityLevel2),
    ("allowCityLevel3", Effect::CityLevel3),
    ("replacesOtherWithThisTag", Effect::PowerPlant),
    ("mayExplodeOrMeltdown", Effect::Meltdown),
    ("veteranSeaUnits", Effect::VeteranShips),
    ("veteranAirUnits", Effect::VeteranAircraft),
    ("capitalization", Effect::Wealth),
    ("allowWaterTrade", Effect::WaterTrade),
    ("allowAirTrade", Effect::AirTrade),
    ("reducesWarWeariness", Effect::WarWeariness),
    ("increasesShieldsInWater", Effect::WaterShields),
    ("increasesFoodInWater", Effect::WaterFood),
    ("increasesTradeInWater", Effect::WaterCommerce),
    ("safeSeaTravel", Effect::SafeSeaTravel),
    ("gainAnyTechsKnownByTwoCivs", Effect::SharedAdvances),
    ("doubleCombatVsBarbarians", Effect::BarbarianCombat),
    ("increasedShipMovement", Effect::ShipMovement),
    ("doublesResearchOutput", Effect::DoubledResearch),
    ("increasedTrade", Effect::Commerce),
    ("cheaperUpgrades", Effect::CheaperUpgrades),
    ("paysTradeMaintenance", Effect::PaidMaintenance),
    ("allowsNuclearWeapons", Effect::NuclearWeapons),
    ("doubleCityGrowth", Effect::CityGrowth),
    ("twoFreeAdvances", Effect::FreeAdvances),
    ("empireReducesWarWeariness", Effect::NationalWarWeariness),
    ("allowDiplomaticVictory", Effect::DiplomaticVictory),
    ("increasesChanceOfLeaderAppearance", Effect::LeaderChance),
    ("buildArmiesWithoutLeader", Effect::Armies),
    ("buildLargerArmies", Effect::LargerArmies),
    ("treasuryEarnsInterest", Effect::Interest),
    ("buildSpaceshipParts", Effect::SpaceshipParts),
    ("forbiddenPalace", Effect::SecondPalace),
    ("decreasesSuccessOfMissiles", Effect::MissileDefense),
    ("allowSpyMissions", Effect::SpyMissions),
    ("allowsHealingInEnemyTerritory", Effect::FieldHealing),
    ("continentalMoodEffects", Effect::ContinentalMood),
];

/// tests/fixtures/civ3_building_records.json, written from conquests.biq by
/// scripts/civ3_biq_extract.py.
#[test]
fn records_follow_the_civ3_biq_in_order() {
    let source: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/civ3_building_records.json"
    ))
    .unwrap();
    assert_eq!(source.len(), RECORDS.len());
    for (record, source) in RECORDS.iter().zip(&source) {
        let name = source["name"].as_str().unwrap();
        let data = record.building.data();
        assert_eq!(data.culture_per_turn, source["culture"], "{name}");
        assert_eq!(data.pollution, source["pollution"], "{name}");
        assert_eq!(record.happy, source["happy"], "{name}");
        assert_eq!(record.happy_all, source["happy_all"], "{name}");
        assert_eq!(record.production, source["production"], "{name}");
        let flags = source["flags"].as_array().unwrap();
        for &(flag, effect) in FLAGS {
            let set = flags.iter().any(|value| value == flag);
            assert_eq!(record.has(effect), set, "{name} {flag}");
        }
        let above = |field: &str| source[field].as_i64().unwrap() > 0;
        for (effect, set) in [
            (Effect::SpaceshipPart, source["spaceship_part"] == true),
            (Effect::Walls, above("bombard_defence")),
            (
                Effect::CivilDefense,
                above("defence_bonus") && !above("bombard_defence"),
            ),
            (Effect::CoastalDefense, above("naval_bombard_defence")),
            (
                Effect::CoastalGuns,
                above("naval_power") && !above("naval_bombard_defence"),
            ),
            (Effect::AirDefense, above("air_power")),
        ] {
            assert_eq!(record.has(effect), set, "{name} {effect:?}");
        }
    }
}

#[test]
fn every_building_has_one_record() {
    for building in Building::all() {
        let count = RECORDS.iter().filter(|r| r.building == building).count();
        assert_eq!(count, 1, "{}", building.data().name);
    }
}
