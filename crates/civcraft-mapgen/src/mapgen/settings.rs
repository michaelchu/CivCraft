//! Named map sizes and world controls shared by clients and both generators.
use super::MapWrap;

/// What draws the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapGenerator {
    /// Our own, from plates, erosion and climate.
    #[default]
    Genesis,
    /// Civ III Conquests' own.
    Civ3,
}

impl MapGenerator {
    const ALL: [Self; 2] = [Self::Genesis, Self::Civ3];

    /// Stable name for command lines, replays and reports.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Genesis => "genesis",
            Self::Civ3 => "civ3",
        }
    }
}

impl std::str::FromStr for MapGenerator {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|generator| generator.name() == value)
            .ok_or_else(|| {
                let names = Self::ALL.map(Self::name).join(" or ");
                format!("{value:?}; expected {names}")
            })
    }
}

/// Named world sizes and custom dimensions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MapSize {
    Tiny,
    Small,
    #[default]
    Standard,
    Large,
    Huge,
    Custom(i32, i32),
}

impl MapSize {
    pub fn topology(self) -> Result<MapWrap, String> {
        // Conquests WSIZ counts both x parities. Each staggered row stores
        // half that width. Custom dimensions already count playable tiles.
        let (width, height) = match self {
            Self::Tiny => (30, 60),
            Self::Small => (40, 80),
            Self::Standard => (50, 100),
            Self::Large => (65, 130),
            Self::Huge => (80, 160),
            Self::Custom(width, height) => (width, height),
        };
        MapWrap::with_dimensions(width, height)
    }

    pub const fn civilization_count(self) -> usize {
        match self {
            Self::Tiny => 4,
            Self::Small => 6,
            Self::Standard => 8,
            Self::Large => 12,
            Self::Huge => 16,
            // Custom dimensions have no fixed Civ III preset count; use the
            // Standard roster until the UI exposes an explicit civilization
            // selector for custom maps.
            Self::Custom(_, _) => 8,
        }
    }
}

impl std::str::FromStr for MapSize {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "tiny" => Ok(Self::Tiny),
            "small" => Ok(Self::Small),
            "standard" => Ok(Self::Standard),
            "large" => Ok(Self::Large),
            "huge" => Ok(Self::Huge),
            dimensions => {
                let (width, height) = dimensions
                    .split_once('x')
                    .and_then(|(width, height)| {
                        Some((width.parse::<i32>().ok()?, height.parse::<i32>().ok()?))
                    })
                    .ok_or_else(|| {
                        "map size must be tiny, small, standard, large, huge, or WIDTHxHEIGHT"
                            .to_owned()
                    })?;
                MapWrap::with_dimensions(width, height)?;
                Ok(Self::Custom(width, height))
            }
        }
    }
}

impl std::fmt::Display for MapSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tiny => f.write_str("tiny"),
            Self::Small => f.write_str("small"),
            Self::Standard => f.write_str("standard"),
            Self::Large => f.write_str("large"),
            Self::Huge => f.write_str("huge"),
            Self::Custom(width, height) => write!(f, "{width}x{height}"),
        }
    }
}

/// Ocean coverage percentage choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum OceanCoverage {
    Percent60,
    #[default]
    Percent70,
    Percent80,
}

impl OceanCoverage {
    pub const fn percent(self) -> i32 {
        match self {
            Self::Percent60 => 60,
            Self::Percent70 => 70,
            Self::Percent80 => 80,
        }
    }
}

impl std::str::FromStr for OceanCoverage {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "60" => Ok(Self::Percent60),
            "70" => Ok(Self::Percent70),
            "80" => Ok(Self::Percent80),
            _ => Err("ocean coverage must be 60, 70, or 80".into()),
        }
    }
}

/// Climate choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Climate {
    Arid,
    #[default]
    Normal,
    Wet,
}

impl std::str::FromStr for Climate {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "arid" => Ok(Self::Arid),
            "normal" => Ok(Self::Normal),
            "wet" => Ok(Self::Wet),
            _ => Err("climate must be arid, normal, or wet".into()),
        }
    }
}

/// World age controls the amount of hilly and mountainous terrain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum WorldAge {
    Billion3,
    #[default]
    Billion4,
    Billion5,
}

impl WorldAge {
    pub const fn billions(self) -> u8 {
        match self {
            Self::Billion3 => 3,
            Self::Billion4 => 4,
            Self::Billion5 => 5,
        }
    }
}
impl std::str::FromStr for WorldAge {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "3" => Ok(Self::Billion3),
            "4" => Ok(Self::Billion4),
            "5" => Ok(Self::Billion5),
            _ => Err("world age must be 3, 4, or 5 billion years".into()),
        }
    }
}

/// Landmass scale choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Landform {
    Archipelago,
    #[default]
    Continents,
    Pangaea,
}

impl std::str::FromStr for Landform {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "archipelago" => Ok(Self::Archipelago),
            "continents" => Ok(Self::Continents),
            "pangaea" => Ok(Self::Pangaea),
            _ => Err("landform must be archipelago, continents, or pangaea".into()),
        }
    }
}

/// Global temperature choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Temperature {
    Cool,
    #[default]
    Temperate,
    Warm,
}

impl std::str::FromStr for Temperature {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "cool" => Ok(Self::Cool),
            "temperate" => Ok(Self::Temperate),
            "warm" => Ok(Self::Warm),
            _ => Err("temperature must be cool, temperate, or warm".into()),
        }
    }
}

/// The choices of the world setup screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorldSettings {
    pub ocean_coverage: OceanCoverage,
    pub climate: Climate,
    pub age: WorldAge,
    pub landform: Landform,
    pub temperature: Temperature,
}

impl WorldSettings {
    /// Land share of the map, in percent.
    pub(super) fn land_percent(self) -> i32 {
        100 - self.ocean_coverage.percent()
    }

    /// Height threshold between water and land on the 0-1000 scale.
    pub(super) fn shore(self) -> i32 {
        1000 * self.ocean_coverage.percent() / 100
    }
}
