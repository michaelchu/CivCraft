//! Civilization catalog schema, validation and accessor.

use super::{OnceLock, validate_ids};
use serde::Deserialize;

#[allow(
    dead_code,
    reason = "schema_version and source are required for strict TOML decoding but not read at runtime"
)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CivilizationCatalog {
    pub schema_version: u32,
    pub source: String,
    /// The tribes villages belong to (Civ III's `$BARBARIAN`): conquests.biq
    /// RACE 0, the Barbarian Chiefdom's city names.
    #[serde(default)]
    pub barbarian_tribes: Vec<String>,
    pub civilizations: Vec<NativeCivilization>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeCivilization {
    pub id: String,
    pub name: String,
    pub noun: String,
    pub adjective: String,
    pub leader: String,
    /// conquests.biq RACE `leaderGender`.
    #[serde(default)]
    pub leader_gender: LeaderGender,
    #[serde(skip)]
    pub primary_color_index: u8,
    #[serde(skip)]
    pub secondary_color_index: u8,
    #[serde(skip)]
    pub city_style: u8,
    pub starting_techs: Vec<String>,
    pub cities: Vec<String>,
    /// Names for its Great Leaders, in the order they appear: conquests.biq
    /// RACE `militaryLeaders` and `scientificLeaders`. An empty name leaves
    /// the Leader unnamed, as in the original.
    pub military_leaders: Vec<String>,
    pub scientific_leaders: Vec<String>,
    #[serde(skip)]
    pub culture_group_index: i32,
    #[serde(default)]
    pub agricultural: bool,
    #[serde(default)]
    pub commercial: bool,
    #[serde(default)]
    pub expansionist: bool,
    #[serde(default)]
    pub industrious: bool,
    #[serde(default)]
    pub militaristic: bool,
    #[serde(default)]
    pub religious: bool,
    #[serde(default)]
    pub scientific: bool,
    #[serde(default)]
    pub seafaring: bool,
    pub starting_units: Vec<NativeUnitStack>,
    #[serde(default)]
    pub bonus_units: Vec<NativeUnitStack>,
}

/// A leader's gender, which picks the form of address (BIQ RACE `leaderGender`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeaderGender {
    #[default]
    Male,
    Female,
}

#[derive(Debug, Deserialize)]
pub struct NativeUnitStack {
    pub id: String,
    pub count: i32,
}

pub fn parse_civilizations(source: &str) -> Result<CivilizationCatalog, String> {
    let mut catalog: CivilizationCatalog =
        toml::from_str(source).map_err(|error| error.to_string())?;
    for civilization in &mut catalog.civilizations {
        let art = super::bindings::civilization_art(&civilization.id)
            .ok_or_else(|| format!("civilization {} has no art binding", civilization.id))?;
        civilization.primary_color_index = art.primary_color_index;
        civilization.secondary_color_index = art.secondary_color_index;
        civilization.city_style = art.city_style;
        civilization.culture_group_index = art.culture_group_index;
    }
    validate_ids(
        catalog.civilizations.iter().map(|c| c.id.as_str()),
        "civilization",
    )?;
    Ok(catalog)
}

/// The civilization with this exact `id`, using a map built once.
pub fn civilization(id: &str) -> Option<&'static NativeCivilization> {
    static BY_ID: OnceLock<std::collections::HashMap<&'static str, usize>> = OnceLock::new();
    let by_id = BY_ID.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for (index, civ) in civilizations().civilizations.iter().enumerate() {
            map.entry(civ.id.as_str()).or_insert(index);
        }
        map
    });
    by_id
        .get(id)
        .map(|&index| &civilizations().civilizations[index])
}

pub fn civilizations() -> &'static CivilizationCatalog {
    static CATALOG: OnceLock<CivilizationCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        parse_civilizations(include_str!(
            "../../../../../data/rulesets/civcraft/content/civilizations.toml"
        ))
        .unwrap_or_else(|error| panic!("invalid native civilizations TOML: {error}"))
    })
}

/// The eight Conquests civilization traits, named as in `civilizations.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CivTrait {
    Agricultural,
    Commercial,
    Expansionist,
    Industrious,
    Militaristic,
    Religious,
    Scientific,
    Seafaring,
}

impl CivTrait {
    pub const ALL: [Self; 8] = [
        Self::Agricultural,
        Self::Commercial,
        Self::Expansionist,
        Self::Industrious,
        Self::Militaristic,
        Self::Religious,
        Self::Scientific,
        Self::Seafaring,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Agricultural => "agricultural",
            Self::Commercial => "commercial",
            Self::Expansionist => "expansionist",
            Self::Industrious => "industrious",
            Self::Militaristic => "militaristic",
            Self::Religious => "religious",
            Self::Scientific => "scientific",
            Self::Seafaring => "seafaring",
        }
    }

    /// Exact lowercase trait name; unknown names are not traits.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.name() == name)
    }
}

/// Rules advantages of the civilization traits (Conquests Civilopedia
/// `GCON_Strengths`). The Civilopedia states the Agricultural food and the
/// Scientific era advance but gives no amount for the rest, which Civ III
/// hardcodes. The amounts are owner decisions of 2026-12-10, taken from
/// community testing (CivFanatics: the Civ III FAQ, "The exact meaning of
/// commercial and industrial", "Everything About Corruption: C3C Edition").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraitAdvantages {
    /// Percent of the normal cost a civilization pays for a regular
    /// improvement flagged with one of its building-discount traits.
    pub building_cost_percent: i32,
    /// Agricultural: extra food on the city-centre tile and on irrigated
    /// desert (Civilopedia: "one more food").
    pub agricultural_food: i32,
    /// Commercial: extra city-centre commerce per size tier above a town
    /// (Civilopedia: "all cities and metros"), so +1 for a city, +2 for a
    /// metropolis.
    pub commercial_center_commerce_per_tier: i32,
    /// Industrious: extra city-centre shields per size tier above a town.
    pub industrious_center_shields_per_tier: i32,
    /// Seafaring: extra commerce on the centre tile of a coastal city of any
    /// size.
    pub seafaring_center_commerce: i32,
    /// Seafaring: extra moves for every ship.
    pub seafaring_ship_moves: i32,
}

pub const TRAIT_ADVANTAGES: TraitAdvantages = TraitAdvantages {
    building_cost_percent: 50,
    agricultural_food: 1,
    commercial_center_commerce_per_tier: 1,
    industrious_center_shields_per_tier: 1,
    seafaring_center_commerce: 1,
    seafaring_ship_moves: 1,
};

/// Conquests `RULE` section: the largest town is size 6 (`maxCity1Size`) and
/// the largest city size 12 (`maxCity2Size`); anything bigger is a
/// metropolis.
pub const TOWN_MAX_SIZE: i32 = 6;
pub const CITY_MAX_SIZE: i32 = 12;

/// 0 for a town, 1 for a city, 2 for a metropolis.
pub const fn city_size_tier(size: i32) -> i32 {
    if size <= TOWN_MAX_SIZE {
        0
    } else if size <= CITY_MAX_SIZE {
        1
    } else {
        2
    }
}

impl CivTrait {
    /// Whether this trait makes its flagged improvements "easier to build".
    /// The Civilopedia says so for these five traits only, so Commercial,
    /// Expansionist and Industrious flags on a building do not discount it.
    pub fn discounts_buildings(self) -> bool {
        matches!(
            self,
            Self::Agricultural
                | Self::Militaristic
                | Self::Religious
                | Self::Scientific
                | Self::Seafaring
        )
    }
}

impl NativeCivilization {
    /// Whether this civilization pays the trait price for a building with
    /// these `BLDG` trait flags.
    pub fn builds_cheaply(&self, building_traits: &[CivTrait]) -> bool {
        building_traits
            .iter()
            .any(|&civ_trait| civ_trait.discounts_buildings() && self.has_trait(civ_trait))
    }

    pub fn has_trait(&self, civ_trait: CivTrait) -> bool {
        match civ_trait {
            CivTrait::Agricultural => self.agricultural,
            CivTrait::Commercial => self.commercial,
            CivTrait::Expansionist => self.expansionist,
            CivTrait::Industrious => self.industrious,
            CivTrait::Militaristic => self.militaristic,
            CivTrait::Religious => self.religious,
            CivTrait::Scientific => self.scientific,
            CivTrait::Seafaring => self.seafaring,
        }
    }
}
