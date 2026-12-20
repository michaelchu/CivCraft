//! What a computer city's choice of buildings reads from `conquests.biq`
//! (`0x430eaa`, LAT-19): the BLDG effect flags, in record order, which
//! settles ties.

use super::Building;

/// A BLDG flag or field that the choice of production scores. Flags it never
/// reads are left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Palace,
    VeteranUnits,
    Research,
    Taxes,
    PopulationPollution,
    BuildingPollution,
    Bribery,
    Corruption,
    Granary,
    LuxuryTrade,
    CityLevel2,
    CityLevel3,
    PowerPlant,
    Meltdown,
    VeteranShips,
    VeteranAircraft,
    Wealth,
    WaterTrade,
    AirTrade,
    WarWeariness,
    WaterShields,
    WaterFood,
    WaterCommerce,
    SafeSeaTravel,
    SharedAdvances,
    BarbarianCombat,
    ShipMovement,
    DoubledResearch,
    Commerce,
    CheaperUpgrades,
    PaidMaintenance,
    NuclearWeapons,
    CityGrowth,
    FreeAdvances,
    NationalWarWeariness,
    DiplomaticVictory,
    LeaderChance,
    Armies,
    LargerArmies,
    Interest,
    SpaceshipParts,
    SecondPalace,
    MissileDefense,
    SpyMissions,
    FieldHealing,
    ContinentalMood,
    SpaceshipPart,
    Walls,
    CivilDefense,
    CoastalDefense,
    CoastalGuns,
    AirDefense,
}

/// A BLDG record as the choice of production reads it.
#[derive(Clone, Copy, Debug)]
pub struct BuildRecord {
    pub building: Building,
    pub effects: &'static [Effect],
    /// Happy faces in the city, and in every city.
    pub happy: i32,
    pub happy_all: i32,
    /// Production bonus, in steps of 25%.
    pub production: i32,
}

impl BuildRecord {
    pub fn has(&self, effect: Effect) -> bool {
        self.effects.contains(&effect)
    }
}

/// The governor categories an effect belongs to, as RACE "build often" numbers
/// them (`0x4450d0`).
pub fn effect_categories(effect: Effect) -> u32 {
    match effect {
        Effect::Palace | Effect::PowerPlant | Effect::Meltdown | Effect::ContinentalMood => 0,
        Effect::VeteranUnits | Effect::BarbarianCombat | Effect::SpyMissions => 0x3,
        Effect::Research
        | Effect::SharedAdvances
        | Effect::DoubledResearch
        | Effect::FreeAdvances => 0x400,
        Effect::Taxes | Effect::Wealth | Effect::Interest => 0x800,
        Effect::PopulationPollution
        | Effect::CityLevel2
        | Effect::CityLevel3
        | Effect::WaterFood => 0x80,
        Effect::BuildingPollution => 0xd80,
        Effect::Bribery | Effect::MissileDefense | Effect::Walls | Effect::CivilDefense => 0x2,
        Effect::Corruption | Effect::SecondPalace => 0xd00,
        Effect::Granary | Effect::CityGrowth => 0x98,
        Effect::LuxuryTrade => 0x1200,
        Effect::VeteranShips => 0x20,
        Effect::VeteranAircraft => 0x40,
        Effect::WaterTrade | Effect::AirTrade | Effect::DiplomaticVictory => 0x1000,
        Effect::WarWeariness | Effect::NationalWarWeariness => 0x200,
        Effect::WaterShields => 0x100,
        Effect::WaterCommerce => 0xe00,
        Effect::SafeSeaTravel => 0x3020,
        Effect::ShipMovement => 0x2020,
        Effect::Commerce => 0xc00,
        Effect::CheaperUpgrades => 0x67,
        Effect::PaidMaintenance => 0x1800,
        Effect::NuclearWeapons => 0x4,
        Effect::LeaderChance | Effect::Armies | Effect::LargerArmies => 0x1,
        Effect::SpaceshipParts => 0x2000,
        Effect::FieldHealing => 0x23,
        Effect::SpaceshipPart => 0x2480,
        Effect::CoastalDefense | Effect::CoastalGuns => 0x22,
        Effect::AirDefense => 0x42,
    }
}

/// The categories of culture, of happy faces and of a production bonus.
pub const CULTURE: u32 = 0x4000;
pub const HAPPINESS: u32 = 0x200;
pub const PRODUCTION: u32 = 0x100;

/// Every BLDG record, in the order of the BIQ.
pub static RECORDS: [BuildRecord; 83] = [
    record(Building::PALACE, &[Effect::Palace], 0, 0, 0),
    record(Building::BARRACKS, &[Effect::VeteranUnits], 0, 0, 0),
    record(Building::GRANARY, &[Effect::Granary], 0, 0, 0),
    record(Building::TEMPLE, &[], 1, 0, 0),
    record(
        Building::MARKETPLACE,
        &[Effect::Taxes, Effect::LuxuryTrade],
        0,
        0,
        0,
    ),
    record(Building::LIBRARY, &[Effect::Research], 0, 0, 0),
    record(
        Building::COURTHOUSE,
        &[Effect::Bribery, Effect::Corruption],
        0,
        0,
        0,
    ),
    record(Building::CITY_WALLS, &[Effect::Walls], 0, 0, 0),
    record(Building::AQUEDUCT, &[Effect::CityLevel2], 0, 0, 0),
    record(Building::BANK, &[Effect::Taxes], 0, 0, 0),
    record(Building::CATHEDRAL, &[], 3, 0, 0),
    record(Building::UNIVERSITY, &[Effect::Research], 0, 0, 0),
    record(Building::COLOSSEUM, &[], 2, 0, 0),
    record(Building::FACTORY, &[], 0, 0, 2),
    record(Building::MFG_PLANT, &[], 0, 0, 2),
    record(
        Building::RECYCLING_CENTER,
        &[Effect::BuildingPollution],
        0,
        0,
        0,
    ),
    record(Building::POWER_PLANT, &[Effect::PowerPlant], 0, 0, 2),
    record(Building::HYDRO_PLANT, &[Effect::PowerPlant], 0, 0, 2),
    record(
        Building::NUCLEAR_PLANT,
        &[Effect::PowerPlant, Effect::Meltdown],
        0,
        0,
        4,
    ),
    record(Building::HOSPITAL, &[Effect::CityLevel3], 0, 0, 0),
    record(Building::RESEARCH_LAB, &[Effect::Research], 0, 0, 0),
    record(
        Building::MASS_TRANSIT,
        &[Effect::PopulationPollution],
        0,
        0,
        0,
    ),
    record(Building::SAM_BATTERY, &[Effect::AirDefense], 0, 0, 0),
    record(
        Building::COASTAL_DEFENSE,
        &[Effect::CoastalDefense],
        0,
        0,
        0,
    ),
    record(Building::SOLAR_PLANT, &[Effect::PowerPlant], 0, 0, 2),
    record(
        Building::HARBOR,
        &[Effect::VeteranShips, Effect::WaterTrade, Effect::WaterFood],
        0,
        0,
        0,
    ),
    record(
        Building::OFFSHORE_PLATFORM,
        &[Effect::WaterShields],
        0,
        0,
        0,
    ),
    record(
        Building::AIRPORT,
        &[Effect::VeteranAircraft, Effect::AirTrade],
        0,
        0,
        0,
    ),
    record(
        Building::POLICE_STATION,
        &[Effect::Corruption, Effect::WarWeariness],
        0,
        0,
        0,
    ),
    record(Building::COINAGE, &[Effect::Wealth], 0, 0, 0),
    record(Building::PYRAMIDS, &[], 0, 0, 0),
    record(Building::HANGING_GARDENS, &[], 3, 1, 0),
    record(Building::COLOSSUS, &[Effect::Commerce], 0, 0, 0),
    record(
        Building::LIGHTHOUSE,
        &[Effect::SafeSeaTravel, Effect::ShipMovement],
        0,
        0,
        0,
    ),
    record(Building::GREAT_LIBRARY, &[Effect::SharedAdvances], 0, 0, 0),
    record(Building::ORACLE, &[], 0, 0, 0),
    record(Building::GREAT_WALL, &[Effect::BarbarianCombat], 0, 0, 0),
    record(Building::SUN_TZUS_WAR_ACADEMY, &[], 0, 0, 0),
    record(Building::SISTINE_CHAPEL, &[], 0, 0, 0),
    record(
        Building::MAGELLANS_EXPEDITION,
        &[Effect::ShipMovement],
        0,
        0,
        0,
    ),
    record(
        Building::COPERNICUS_OBSERVATORY,
        &[Effect::DoubledResearch],
        0,
        0,
        0,
    ),
    record(
        Building::SHAKESPEARES_THEATER,
        &[Effect::CityLevel3],
        8,
        0,
        0,
    ),
    record(
        Building::LEONARDOS_WORKSHOP,
        &[Effect::CheaperUpgrades],
        0,
        0,
        0,
    ),
    record(
        Building::JS_BACHS_CATHEDRAL,
        &[Effect::ContinentalMood],
        2,
        2,
        0,
    ),
    record(
        Building::ISAAC_NEWTONS_COLLEGE,
        &[Effect::DoubledResearch],
        0,
        0,
        0,
    ),
    record(
        Building::A_SMITHS_TRADING_CO,
        &[Effect::PaidMaintenance],
        0,
        0,
        0,
    ),
    record(
        Building::UNIVERSAL_SUFFRAGE,
        &[Effect::NationalWarWeariness],
        0,
        0,
        0,
    ),
    record(Building::HOOVER_DAM, &[], 0, 0, 0),
    record(
        Building::THEORY_OF_EVOLUTION,
        &[Effect::FreeAdvances],
        0,
        0,
        0,
    ),
    record(
        Building::UNITED_NATIONS,
        &[Effect::DiplomaticVictory],
        0,
        0,
        0,
    ),
    record(
        Building::MANHATTAN_PROJECT,
        &[Effect::NuclearWeapons],
        0,
        0,
        0,
    ),
    record(Building::CURE_FOR_CANCER, &[], 1, 1, 0),
    record(Building::LONGEVITY, &[Effect::CityGrowth], 0, 0, 0),
    record(Building::SETI_PROGRAM, &[Effect::DoubledResearch], 0, 0, 0),
    record(Building::HEROIC_EPIC, &[Effect::LeaderChance], 0, 0, 0),
    record(Building::IRON_WORKS, &[], 0, 0, 4),
    record(Building::FORBIDDEN_PALACE, &[Effect::SecondPalace], 0, 0, 0),
    record(Building::MILITARY_ACADEMY, &[Effect::Armies], 0, 0, 0),
    record(Building::PENTAGON, &[Effect::LargerArmies], 0, 0, 0),
    record(Building::WALL_STREET, &[Effect::Interest], 0, 0, 0),
    record(Building::APOLLO_PROGRAM, &[Effect::SpaceshipParts], 0, 0, 0),
    record(Building::SDI_DEFENSE, &[Effect::MissileDefense], 0, 0, 0),
    record(
        Building::INTELLIGENCE_AGENCY,
        &[Effect::SpyMissions],
        0,
        0,
        0,
    ),
    record(
        Building::BATTLEFIELD_MEDICINE,
        &[Effect::FieldHealing],
        0,
        0,
        0,
    ),
    record(Building::SS_THRUSTERS, &[Effect::SpaceshipPart], 0, 0, 0),
    record(Building::SS_ENGINE, &[Effect::SpaceshipPart], 0, 0, 0),
    record(Building::SS_DOCKING_BAY, &[Effect::SpaceshipPart], 0, 0, 0),
    record(Building::SS_COCKPIT, &[Effect::SpaceshipPart], 0, 0, 0),
    record(Building::SS_FUEL_CELLS, &[Effect::SpaceshipPart], 0, 0, 0),
    record(
        Building::SS_LIFE_SUPPORT_SYSTEM,
        &[Effect::SpaceshipPart],
        0,
        0,
        0,
    ),
    record(
        Building::SS_STASIS_CHAMBER,
        &[Effect::SpaceshipPart],
        0,
        0,
        0,
    ),
    record(
        Building::SS_STORAGE_SUPPLY,
        &[Effect::SpaceshipPart],
        0,
        0,
        0,
    ),
    record(
        Building::SS_PLANETARY_PARTY_LOUNGE,
        &[Effect::SpaceshipPart],
        0,
        0,
        0,
    ),
    record(
        Building::SS_EXTERIOR_CASING,
        &[Effect::SpaceshipPart],
        0,
        0,
        0,
    ),
    record(Building::INTERNET, &[], 0, 0, 0),
    record(Building::CIVIL_DEFENSE, &[Effect::CivilDefense], 0, 0, 0),
    record(Building::STOCK_EXCHANGE, &[Effect::Taxes], 0, 0, 0),
    record(Building::COMMERCIAL_DOCK, &[Effect::WaterCommerce], 0, 0, 0),
    record(Building::TEMPLE_OF_ARTEMIS, &[], 0, 0, 0),
    record(Building::STATUE_OF_ZEUS, &[], 0, 0, 0),
    record(Building::MAUSOLEUM_OF_MAUSOLOS, &[], 3, 0, 0),
    record(Building::KNIGHTS_TEMPLAR, &[], 0, 0, 0),
    record(Building::SECRET_POLICE_HQ, &[Effect::SecondPalace], 0, 0, 0),
];

const fn record(
    building: Building,
    effects: &'static [Effect],
    happy: i32,
    happy_all: i32,
    production: i32,
) -> BuildRecord {
    BuildRecord {
        building,
        effects,
        happy,
        happy_all,
        production,
    }
}

pub fn build_record(building: Building) -> &'static BuildRecord {
    RECORDS
        .iter()
        .find(|record| record.building == building)
        .unwrap_or_else(|| panic!("no BIQ record for {}", building.data().name))
}

#[cfg(test)]
mod tests;
