//! Stable building identifiers backed by the native TOML ruleset.
//!
//! Building identifiers backed by the native TOML ruleset, an exact clone of the
//! Civilization III: Conquests building roster. Constants below are positions in
//! `buildings.toml`; `index_constants_name_the_catalog_entry_at_their_index`
//! guards them. Saves are disposable during development.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Building(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Genus {
    Improvement,
    SmallWonder,
    GreatWonder,
    Special,
    Convert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    Tech(usize),
    Improvement(usize),
    River,
    FreshWater,
    Sea,
    Water,
    MinSize(i32),
    /// Half the map size's optimal number of cities.
    OwnerHalfOptimalCities,
    /// An index of the government catalogue.
    Government(usize),
    OwnerArmyCount(usize),
    OwnerBuildingCount(usize, usize),
    Resource(usize),
    /// A source of the resource lies in the city radius.
    ResourceInCityRadius(usize),
    /// The owner has won a battle with an Army, attacking or defending.
    OwnerArmyVictory,
}

#[derive(Clone)]
pub struct BuildingData {
    pub id: &'static str,
    pub name: &'static str,
    pub genus: Genus,
    pub cost: i32,
    pub upkeep: i32,
    pub culture_per_turn: i32,
    /// BIQ BLDG `pollution`: pollution points this improvement adds to its city.
    pub pollution: i32,
    /// BIQ BLDG flag `tradeInstallation` (Smith's Trading Company pays its upkeep).
    pub trade_installation: bool,
    /// BIQ BLDG flag `touristAttraction`: it earns commerce with age.
    pub tourist_attraction: bool,
    /// BIQ BLDG `gainOnContinent`: the improvement this wonder gives its owner's
    /// cities on its landmass.
    pub gain_on_continent: Option<Building>,
    pub requirements: &'static [(Requirement, bool)],
    pub obsolete: &'static [(Requirement, bool)],
    /// Trait flags of the Conquests `BLDG` record.
    pub traits: &'static [crate::rules::native::CivTrait],
}

#[allow(dead_code)] // The catalog includes entries reserved for the Civ III ruleset.
impl Building {
    pub const HARBOR: Self = Self(10);
    pub const FACTORY: Self = Self(8);
    pub const HYDRO_PLANT: Self = Self(11);
    pub const MASS_TRANSIT: Self = Self(14);
    pub const MFG_PLANT: Self = Self(15);
    pub const NUCLEAR_PLANT: Self = Self(16);
    pub const OFFSHORE_PLATFORM: Self = Self(17);
    pub const RECYCLING_CENTER: Self = Self(21);
    pub const SOLAR_PLANT: Self = Self(25);
    pub const HOOVER_DAM: Self = Self(37);
    pub const LEONARDOS_WORKSHOP: Self = Self(40);
    pub const LIGHTHOUSE: Self = Self(41);
    pub const MAGELLANS_EXPEDITION: Self = Self(42);
    pub const POWER_PLANT: Self = Self(20);
    pub const AIRPORT: Self = Self(0);
    pub const PALACE: Self = Self(18);

    pub const A_SMITHS_TRADING_CO: Self = Self(30);
    pub const COPERNICUS_OBSERVATORY: Self = Self(32);
    pub const GREAT_LIBRARY: Self = Self(34);
    pub const ISAAC_NEWTONS_COLLEGE: Self = Self(38);
    pub const INTERNET: Self = Self(48);
    pub const APOLLO_PROGRAM: Self = Self(29);
    pub const AQUEDUCT: Self = Self(1);
    pub const BANK: Self = Self(2);
    pub const BARRACKS: Self = Self(3);
    pub const SUN_TZUS_WAR_ACADEMY: Self = Self(50);
    pub const CATHEDRAL: Self = Self(4);
    pub const COLOSSUS: Self = Self(31);
    pub const JS_BACHS_CATHEDRAL: Self = Self(39);
    pub const HANGING_GARDENS: Self = Self(36);
    pub const MAUSOLEUM_OF_MAUSOLOS: Self = Self(44);
    pub const TEMPLE_OF_ARTEMIS: Self = Self(46);
    pub const CITY_WALLS: Self = Self(5);
    pub const COASTAL_DEFENSE: Self = Self(6);
    pub const SAM_BATTERY: Self = Self(23);
    pub const SDI_DEFENSE: Self = Self(24);
    pub const GREAT_WALL: Self = Self(35);
    pub const COURTHOUSE: Self = Self(7);
    pub const CURE_FOR_CANCER: Self = Self(33);
    pub const GRANARY: Self = Self(9);
    pub const LIBRARY: Self = Self(12);
    pub const MANHATTAN_PROJECT: Self = Self(43);
    pub const MARKETPLACE: Self = Self(13);
    pub const POLICE_STATION: Self = Self(19);
    pub const PYRAMIDS: Self = Self(47);
    pub const RESEARCH_LAB: Self = Self(22);
    pub const SHAKESPEARES_THEATER: Self = Self(49);
    pub const STATUE_OF_ZEUS: Self = Self(45);
    pub const STOCK_EXCHANGE: Self = Self(26);
    pub const TEMPLE: Self = Self(27);
    pub const COINAGE: Self = Self(52);
    pub const UNITED_NATIONS: Self = Self(51);
    pub const UNIVERSITY: Self = Self(28);
    pub const COLOSSEUM: Self = Self(53);
    pub const HOSPITAL: Self = Self(54);
    pub const LONGEVITY: Self = Self(55);
    pub const ORACLE: Self = Self(56);
    pub const THEORY_OF_EVOLUTION: Self = Self(57);
    pub const UNIVERSAL_SUFFRAGE: Self = Self(58);
    pub const SETI_PROGRAM: Self = Self(59);
    pub const FORBIDDEN_PALACE: Self = Self(60);
    pub const HEROIC_EPIC: Self = Self(61);
    pub const IRON_WORKS: Self = Self(62);
    pub const MILITARY_ACADEMY: Self = Self(63);
    pub const PENTAGON: Self = Self(64);
    pub const WALL_STREET: Self = Self(65);
    pub const INTELLIGENCE_AGENCY: Self = Self(66);
    pub const BATTLEFIELD_MEDICINE: Self = Self(67);
    pub const SISTINE_CHAPEL: Self = Self(68);
    pub const KNIGHTS_TEMPLAR: Self = Self(69);
    // Conquests BLDG[82], included because its headquarters counts as a culture-flip capital.
    pub const SECRET_POLICE_HQ: Self = Self(70);
    pub const SS_THRUSTERS: Self = Self(71);
    pub const SS_ENGINE: Self = Self(72);
    pub const SS_DOCKING_BAY: Self = Self(73);
    pub const SS_COCKPIT: Self = Self(74);
    pub const SS_FUEL_CELLS: Self = Self(75);
    pub const SS_LIFE_SUPPORT_SYSTEM: Self = Self(76);
    pub const SS_STASIS_CHAMBER: Self = Self(77);
    pub const SS_STORAGE_SUPPLY: Self = Self(78);
    pub const SS_PLANETARY_PARTY_LOUNGE: Self = Self(79);
    pub const SS_EXTERIOR_CASING: Self = Self(80);
    pub const CIVIL_DEFENSE: Self = Self(81);
    pub const COMMERCIAL_DOCK: Self = Self(82);

    pub fn count() -> usize {
        crate::rules::native::buildings().rules.len()
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::count()).map(Self)
    }

    pub fn id(self) -> &'static str {
        self.data().id
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::all().find(|building| building.data().id == id)
    }

    /// Whether bombardment can destroy it: a city improvement, but never an
    /// Aqueduct or Hospital (nor a wonder, a small wonder or the Palace).
    pub fn can_be_bombarded(self) -> bool {
        self.data().genus == Genus::Improvement && self != Self::AQUEDUCT && self != Self::HOSPITAL
    }

    pub fn data(self) -> &'static BuildingData {
        static DATA: OnceLock<Vec<BuildingData>> = OnceLock::new();
        DATA.get_or_init(|| {
            crate::rules::native::buildings()
                .rules
                .iter()
                .map(native_building_data)
                .collect()
        })
        .get(self.0)
        .expect("building runtime ID is present in native TOML")
    }
}

fn native_building_data(rule: &crate::rules::native::NativeBuildingRule) -> BuildingData {
    BuildingData {
        id: Box::leak(rule.id.clone().into_boxed_str()),
        name: Box::leak(rule.name.clone().into_boxed_str()),
        genus: rule.genus,
        cost: rule.cost,
        upkeep: rule.upkeep,
        culture_per_turn: rule.culture_per_turn,
        pollution: rule.pollution,
        trade_installation: rule.trade_installation,
        tourist_attraction: rule.tourist_attraction,
        gain_on_continent: rule.gain_on_continent.as_ref().map(|id| {
            Building(
                crate::rules::native::buildings()
                    .rules
                    .iter()
                    .position(|gained| &gained.id == id)
                    .expect("native gain_on_continent targets are validated"),
            )
        }),
        requirements: Box::leak(
            rule.requirements
                .iter()
                .map(native_building_requirement)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ),
        obsolete: Box::leak(
            rule.obsolete
                .iter()
                .map(native_building_requirement)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ),
        traits: Box::leak(rule.traits.clone().into_boxed_slice()),
    }
}

fn native_building_requirement(
    requirement: &crate::rules::native::NativeBuildingRequirement,
) -> (Requirement, bool) {
    let value = usize::try_from(requirement.value)
        .unwrap_or_else(|_| panic!("native building requirement value is negative"));
    use crate::rules::native::NativeRequirementKind as Kind;
    let parsed = match requirement.kind {
        Kind::Tech => Requirement::Tech(value),
        Kind::Improvement => Requirement::Improvement(value),
        Kind::River => Requirement::River,
        Kind::FreshWater => Requirement::FreshWater,
        Kind::Sea => Requirement::Sea,
        Kind::Water => Requirement::Water,
        Kind::MinSize => Requirement::MinSize(requirement.value),
        Kind::OwnerHalfOptimalCities => Requirement::OwnerHalfOptimalCities,
        Kind::Government => Requirement::Government(value),
        Kind::OwnerArmyCount => Requirement::OwnerArmyCount(value),
        Kind::OwnerBuildingCount => Requirement::OwnerBuildingCount(
            value,
            usize::try_from(requirement.second_value)
                .unwrap_or_else(|_| panic!("native building count is negative")),
        ),
        Kind::Resource => Requirement::Resource(value),
        Kind::ResourceInCityRadius => Requirement::ResourceInCityRadius(value),
        Kind::OwnerArmyVictory => Requirement::OwnerArmyVictory,
    };
    (parsed, requirement.present)
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    #[test]
    fn building_ids_and_well_known_handles_roundtrip_with_catalog() {
        assert_eq!(Building::all().count(), Building::count());
        for building in Building::all() {
            assert_eq!(Building::from_id(building.id()), Some(building));
        }
        assert_eq!(Building::from_id("building_palace"), Some(Building::PALACE));
        assert_eq!(
            Building::from_id("building_pentagon"),
            Some(Building::PENTAGON)
        );
        assert_eq!(
            Building::from_id("building_secret_police_hq"),
            Some(Building::SECRET_POLICE_HQ)
        );
        assert_eq!(Building::from_id("building_nonexistent"), None);
    }
}

#[cfg(test)]
mod constant_tests {
    use super::*;

    fn normalized(text: &str) -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    }

    /// Every `const NAME: Self = Self(N);` must still name the entry that the
    /// native catalog holds at index N, so reordering the TOML cannot silently
    /// retarget a hand-written constant.
    #[test]
    fn index_constants_name_the_catalog_entry_at_their_index() {
        let source = include_str!("buildings.rs");
        let mut checked = 0;
        for line in source.lines() {
            let Some(rest) = line.trim().strip_prefix("pub const ") else {
                continue;
            };
            let Some((name, tail)) = rest.split_once(": Self = Self(") else {
                continue;
            };
            let Some(index) = tail
                .strip_suffix(");")
                .and_then(|n| n.parse::<usize>().ok())
            else {
                continue;
            };
            let data = Building(index).data();
            let id = data.id.strip_prefix("building_").unwrap_or(data.id);
            let expected = normalized(name);
            assert!(
                expected == normalized(data.name) || expected == normalized(id),
                "{name} = Self({index}) but index {index} is {} ({})",
                data.name,
                data.id
            );
            checked += 1;
        }
        assert!(checked >= 80, "only checked {checked} building constants");
    }
}
