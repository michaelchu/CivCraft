//! The saved layout of one city: the `City` row with the slots the AI's
//! advisor memo held when it was a `City` field. Live cities and the fog-of-war
//! city snapshots (`ObservedCity`) both use it.
//!
//! Saves are bincode, which writes a struct's fields in order with no framing,
//! so the nested `advice` struct occupies exactly the bytes of its seven
//! fields between `buildings` and `drafts`. Both conversions destructure every
//! field, so adding one to `City` fails to compile until it is placed here.

use crate::sim::CityId;
use crate::sim::{Building, City, CultureBuildingAge, Production, Tech};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// The seven retired slots of the AI's per-city advisor memo, in save order:
/// the building and founder wants of the old production advice (LAT-19), then
/// the wants for advances of the old research advice (LAT-24). Always written
/// empty; bincode needs the field order and types kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(in crate::sim) struct SavedCityAdvice {
    pub(in crate::sim) building_choice: Option<(Production, f64)>,
    pub(in crate::sim) building_next: i32,
    pub(in crate::sim) settlement_choice: Option<(Production, f64)>,
    pub(in crate::sim) settlement_next: i32,
    pub(in crate::sim) domestic_tech_wants: Option<Vec<(Tech, i32)>>,
    pub(in crate::sim) domestic_tech_rates: [i32; 3],
    pub(in crate::sim) domestic_tech_next: i32,
}

#[derive(Serialize, Deserialize)]
pub(in crate::sim) struct SavedCity<'a> {
    id: CityId,
    owner: usize,
    x: i32,
    y: i32,
    name: Cow<'a, str>,
    size: i32,
    specialists: [i32; 3],
    worked_tiles: Cow<'a, [(i32, i32)]>,
    was_happy: bool,
    anarchy: i32,
    confused_citizens: i32,
    history: i32,
    culture_buildings: Cow<'a, [CultureBuildingAge]>,
    foreign_citizens: Cow<'a, [(usize, i32)]>,
    airlift_used: bool,
    food: i32,
    shields: i32,
    production: Production,
    founded_turn: i32,
    bought_production: bool,
    sold_building: bool,
    worklist: Cow<'a, [Production]>,
    retired_protected_shields: i32,
    retired_production_before_switch: Option<(Production, i32)>,
    buildings: Cow<'a, [Building]>,
    retired_advice: SavedCityAdvice,
    drafts: Cow<'a, [i32]>,
    resisters: Cow<'a, [(usize, i32)]>,
    extra_specialists: [i32; 2],
    /// Was `pop_rushes`, the turns of each sacrifice, now one timer saved
    /// beside the cities (`SavedCampaign::whip_turns`): always empty.
    retired_pop_rushes: Vec<i32>,
    #[serde(with = "relapse_source")]
    disease_relapse: Option<crate::sim::DiseaseSource>,
    /// Was `granary_filled`, which no rule reads any more: kept so that the
    /// positional layout stays frozen.
    #[serde(default)]
    retired_granary_filled: bool,
}

impl<'a> SavedCity<'a> {
    pub(in crate::sim) fn new(city: &'a City) -> Self {
        let City {
            id,
            owner,
            x,
            y,
            name,
            size,
            specialists,
            worked_tiles,
            was_happy,
            anarchy,
            confused_citizens,
            history,
            culture_buildings,
            foreign_citizens,
            airlift_used,
            food,
            shields,
            production,
            founded_turn,
            bought_production,
            sold_building,
            worklist,
            buildings,
            drafts,
            resisters,
            extra_specialists,
            disease_relapse,
            // Saved beside the cities (`SavedCampaign`, `SavedCampaignV64`).
            whip_turns: _,
            draft_turns: _,
            engineer_shields: _,
            // Saved beside the cities (`SavedCampaign::city_culture`).
            former_culture: _,
            conversion_immunity: _,
            citizen_ages: _,
        } = city;
        Self {
            id: *id,
            owner: *owner,
            x: *x,
            y: *y,
            name: Cow::Borrowed(name),
            size: *size,
            specialists: *specialists,
            worked_tiles: Cow::Borrowed(worked_tiles),
            was_happy: *was_happy,
            anarchy: *anarchy,
            confused_citizens: *confused_citizens,
            history: *history,
            culture_buildings: Cow::Borrowed(culture_buildings),
            foreign_citizens: Cow::Borrowed(foreign_citizens),
            airlift_used: *airlift_used,
            food: *food,
            shields: *shields,
            production: *production,
            founded_turn: *founded_turn,
            bought_production: *bought_production,
            sold_building: *sold_building,
            worklist: Cow::Borrowed(worklist),
            retired_protected_shields: 0,
            retired_production_before_switch: None,
            buildings: Cow::Borrowed(buildings),
            retired_advice: SavedCityAdvice::default(),
            drafts: Cow::Borrowed(drafts),
            resisters: Cow::Borrowed(resisters),
            extra_specialists: *extra_specialists,
            retired_pop_rushes: Vec::new(),
            disease_relapse: *disease_relapse,
            retired_granary_filled: false,
        }
    }

    pub(in crate::sim) fn into_city(self) -> City {
        let Self {
            id,
            owner,
            x,
            y,
            name,
            size,
            specialists,
            worked_tiles,
            was_happy,
            anarchy,
            confused_citizens,
            history,
            culture_buildings,
            foreign_citizens,
            airlift_used,
            food,
            shields,
            production,
            founded_turn,
            bought_production,
            sold_building,
            worklist,
            retired_protected_shields: _,
            retired_production_before_switch: _,
            buildings,
            retired_advice: _,
            drafts,
            resisters,
            extra_specialists,
            retired_pop_rushes: _,
            disease_relapse,
            retired_granary_filled: _,
        } = self;
        City {
            id,
            owner,
            x,
            y,
            name: name.into_owned(),
            size,
            specialists,
            worked_tiles: worked_tiles.into_owned(),
            was_happy,
            anarchy,
            confused_citizens: confused_citizens.max(0),
            history,
            culture_buildings: culture_buildings.into_owned(),
            foreign_citizens: foreign_citizens.into_owned(),
            airlift_used,
            food,
            shields,
            production,
            founded_turn,
            bought_production,
            sold_building,
            worklist: worklist.into_owned(),
            buildings: buildings.into_owned(),
            drafts: drafts.into_owned(),
            resisters: resisters.into_owned(),
            extra_specialists,
            whip_turns: 0,
            draft_turns: 0,
            disease_relapse,
            engineer_shields: 0,
            former_culture: Vec::new(),
            conversion_immunity: 0,
            citizen_ages: Vec::new(),
        }
    }
}

/// Preserve the one-byte bincode slot of the old boolean. Legacy saves
/// with a pending strike (1) lack a source, so retain the old Jungle fallback.
mod relapse_source {
    use crate::sim::DiseaseSource;
    use serde::{Deserialize, Deserializer, Serializer};

    // Wire order is independent of the enum declaration.
    const CODES: [Option<DiseaseSource>; 4] = [
        None,
        Some(DiseaseSource::Jungle),
        Some(DiseaseSource::Marsh),
        Some(DiseaseSource::FloodPlains),
    ];

    pub(super) fn serialize<S: Serializer>(
        source: &Option<DiseaseSource>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let code = CODES
            .iter()
            .position(|entry| entry == source)
            .ok_or_else(|| serde::ser::Error::custom("unknown disease source"))?;
        serializer.serialize_u8(code as u8)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<DiseaseSource>, D::Error> {
        CODES
            .get(usize::from(u8::deserialize(deserializer)?))
            .copied()
            .ok_or_else(|| serde::de::Error::custom("invalid disease source"))
    }
}

#[cfg(test)]
mod tests {
    use super::relapse_source;
    use crate::sim::DiseaseSource;
    use serde::de::value::{Error, U8Deserializer};

    #[test]
    fn historical_disease_flags_and_current_sources_use_stable_codes() {
        let read = |byte| relapse_source::deserialize(U8Deserializer::<Error>::new(byte));
        assert_eq!(read(0).unwrap(), None);
        assert_eq!(read(1).unwrap(), Some(DiseaseSource::Jungle));
        assert_eq!(read(2).unwrap(), Some(DiseaseSource::Marsh));
        assert_eq!(read(3).unwrap(), Some(DiseaseSource::FloodPlains));
        assert!(read(4).is_err());
    }
}
