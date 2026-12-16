//! World options shared by the desktop and headless entry points.

use crate::mapgen::{self, MapGenerator, MapSize, WorldSettings};
use crate::rules::game_rules::Barbarians;
use crate::rules::seating::RosterChoice;
use crate::world::GeneratedMap;
use serde_json::{Value, json};

pub const GENERATOR_FLAG: &str = "--map-generator";
const SIZE_FLAG: &str = "--map-size";
const OCEAN_FLAG: &str = "--ocean-coverage";
const CLIMATE_FLAG: &str = "--climate";
const AGE_FLAG: &str = "--world-age";
const LANDFORM_FLAG: &str = "--landform";
const TEMPERATURE_FLAG: &str = "--temperature";
pub const FLAGS: &[&str] = &[
    SIZE_FLAG,
    GENERATOR_FLAG,
    OCEAN_FLAG,
    CLIMATE_FLAG,
    AGE_FLAG,
    LANDFORM_FLAG,
    TEMPERATURE_FLAG,
];

#[derive(Clone, Copy, Debug)]
pub struct WorldSetup {
    pub generator: MapGenerator,
    pub size: MapSize,
    pub settings: WorldSettings,
    pub specified: bool,
}

impl WorldSetup {
    pub fn settings_metadata(self) -> Value {
        json!({
            "ocean_coverage": self.settings.ocean_coverage.percent(),
            "climate": format!("{:?}", self.settings.climate).to_ascii_lowercase(),
            "world_age_billions": self.settings.age.billions(),
            "landform": format!("{:?}", self.settings.landform).to_ascii_lowercase(),
            "temperature": format!("{:?}", self.settings.temperature).to_ascii_lowercase()
        })
    }

    pub fn parse(
        default_size: MapSize,
        mut value: impl FnMut(&str) -> Result<Option<String>, String>,
    ) -> Result<Self, String> {
        let size = value(SIZE_FLAG)?;
        let generator = value(GENERATOR_FLAG)?;
        let ocean = value(OCEAN_FLAG)?;
        let climate = value(CLIMATE_FLAG)?;
        let age = value(AGE_FLAG)?;
        let landform = value(LANDFORM_FLAG)?;
        let temperature = value(TEMPERATURE_FLAG)?;
        let specified = size.is_some()
            || generator.is_some()
            || ocean.is_some()
            || climate.is_some()
            || age.is_some()
            || landform.is_some()
            || temperature.is_some();
        let generator = parse_option(generator, GENERATOR_FLAG)?.unwrap_or_default();
        let default = WorldSettings::default();
        let settings = WorldSettings {
            ocean_coverage: parse_option(ocean, OCEAN_FLAG)?.unwrap_or(default.ocean_coverage),
            climate: parse_option(climate, CLIMATE_FLAG)?.unwrap_or(default.climate),
            age: parse_option(age, AGE_FLAG)?.unwrap_or(default.age),
            landform: parse_option(landform, LANDFORM_FLAG)?.unwrap_or(default.landform),
            temperature: parse_option(temperature, TEMPERATURE_FLAG)?
                .unwrap_or(default.temperature),
        };
        Ok(Self {
            generator,
            size: parse_option(size, SIZE_FLAG)?.unwrap_or(default_size),
            settings,
            specified,
        })
    }

    /// The setup used when nothing is chosen, at the given size.
    pub fn default_for(size: MapSize) -> Self {
        Self::parse(size, |_| Ok(None)).expect("no options to reject")
    }

    pub fn generate(self, seed: u64) -> GeneratedMap {
        self.generate_for(seed, &RosterChoice::default(), Barbarians::default())
    }

    /// The world for a game with the civilizations and barbarians the player
    /// asked for. Civ III has no villages in a game without barbarians.
    pub fn generate_for(
        self,
        seed: u64,
        roster: &RosterChoice,
        barbarians: Barbarians,
    ) -> GeneratedMap {
        let mut request = mapgen::request_for_roster(seed, self.size, self.settings, roster);
        request.generator = self.generator;
        request.villages = barbarians != Barbarians::None;
        mapgen::generate_from_request(request)
    }
}

fn parse_option<T: std::str::FromStr<Err = String>>(
    value: Option<String>,
    flag: &str,
) -> Result<Option<T>, String> {
    value
        .map(|value| value.parse())
        .transpose()
        .map_err(|error| format!("invalid {flag} value: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genesis_is_the_default_and_civ3_a_choice() {
        let setup = WorldSetup::default_for(MapSize::Tiny);
        assert!(!setup.specified);
        let parse = |name: &str| {
            WorldSetup::parse(MapSize::Tiny, |flag| {
                Ok((flag == GENERATOR_FLAG).then(|| name.to_owned()))
            })
        };
        let explicit = parse("genesis").unwrap();
        assert!(explicit.specified);
        let a = explicit.generate(42);
        let b = setup.generate(42);
        assert_eq!(a.starts, b.starts);
        assert_eq!(
            bincode::serialize(&a.tiles).unwrap(),
            bincode::serialize(&b.tiles).unwrap()
        );
        let civ3 = parse("civ3").unwrap();
        assert_eq!(civ3.generator.name(), "civ3");
        let c = civ3.generate(42);
        assert_eq!(
            (c.map_seed, &c.game_random),
            (a.map_seed, &a.game_random),
            "both start from one campaign stream"
        );
        assert_ne!(
            bincode::serialize(&a.tiles).unwrap(),
            bincode::serialize(&c.tiles).unwrap()
        );
        for name in ["fractal", "opensimplex", "other"] {
            let error = parse(name).unwrap_err();
            assert!(error.contains("expected genesis or civ3"), "{error}");
        }
    }
}
