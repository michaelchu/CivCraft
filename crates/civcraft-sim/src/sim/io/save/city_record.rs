//! The saved layout of one city: the `City` row with the AI's advisor memo in
//! the slots it held when the memo was a `City` field. Live cities and the
//! fog-of-war city snapshots (`ObservedCity`) both use it. The memo slots are
//! [`SavedCityAdvice`], a save-layer twin of the AI's `CityAdvisorMemo`
//! converted here, so `ObservedCity` in `environment` never names the memo.
//!
//! Saves are bincode, which writes a struct's fields in order with no framing,
//! so the nested `advice` struct occupies exactly the bytes of its seven
//! fields between `buildings` and `drafts`. Both conversions destructure every
//! field, so adding one to `City` fails to compile until it is placed here.

use crate::sim::CityId;
use crate::sim::{Building, City, CultureBuildingAge, Production, Tech, advisors::CityAdvisorMemo};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// The seven save slots of the AI's per-city advisor memo, in save order.
/// Bincode writes fields in order with no names, so this must keep the field
/// order and types of the memo it was split from; the golden save in
/// `io/save/tests.rs` fails if it drifts. A default value is a city the AI has
/// never advised.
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

impl CityAdvisorMemo {
    /// The memo's save slots. Both conversions destructure every field, so a
    /// field added here fails to compile until the save layout places it.
    pub(in crate::sim) fn to_saved(&self) -> SavedCityAdvice {
        let Self {
            building_choice,
            building_next,
            settlement_choice,
            settlement_next,
            domestic_tech_wants,
            domestic_tech_rates,
            domestic_tech_next,
        } = self;
        SavedCityAdvice {
            building_choice: *building_choice,
            building_next: *building_next,
            settlement_choice: *settlement_choice,
            settlement_next: *settlement_next,
            domestic_tech_wants: domestic_tech_wants.clone(),
            domestic_tech_rates: *domestic_tech_rates,
            domestic_tech_next: *domestic_tech_next,
        }
    }

    /// The memo read back from its save slots.
    pub(in crate::sim) fn from_saved(saved: SavedCityAdvice) -> Self {
        let SavedCityAdvice {
            building_choice,
            building_next,
            settlement_choice,
            settlement_next,
            domestic_tech_wants,
            domestic_tech_rates,
            domestic_tech_next,
        } = saved;
        Self {
            building_choice,
            building_next,
            settlement_choice,
            settlement_next,
            domestic_tech_wants,
            domestic_tech_rates,
            domestic_tech_next,
        }
    }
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
    protected_shields: i32,
    production_before_switch: Option<(Production, i32)>,
    buildings: Cow<'a, [Building]>,
    advice: Cow<'a, SavedCityAdvice>,
    drafts: Cow<'a, [i32]>,
    resisters: Cow<'a, [(usize, i32)]>,
    extra_specialists: [i32; 2],
    /// Was `pop_rushes`, the turns of each sacrifice, now one timer saved
    /// beside the cities (`SavedCampaign::whip_turns`): always empty.
    retired_pop_rushes: Vec<i32>,
    disease_relapse: bool,
    /// Was `granary_filled`, which no rule reads any more: kept so that the
    /// positional layout stays frozen.
    #[serde(default)]
    retired_granary_filled: bool,
}

impl<'a> SavedCity<'a> {
    pub(in crate::sim) fn new(city: &'a City, advice: Cow<'a, SavedCityAdvice>) -> Self {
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
            protected_shields,
            production_before_switch,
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
            protected_shields: *protected_shields,
            production_before_switch: *production_before_switch,
            buildings: Cow::Borrowed(buildings),
            advice,
            drafts: Cow::Borrowed(drafts),
            resisters: Cow::Borrowed(resisters),
            extra_specialists: *extra_specialists,
            retired_pop_rushes: Vec::new(),
            disease_relapse: *disease_relapse,
            retired_granary_filled: false,
        }
    }

    pub(in crate::sim) fn into_parts(self) -> (City, SavedCityAdvice) {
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
            protected_shields,
            production_before_switch,
            buildings,
            advice,
            drafts,
            resisters,
            extra_specialists,
            retired_pop_rushes: _,
            disease_relapse,
            retired_granary_filled: _,
        } = self;
        let city = City {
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
            confused_citizens,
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
            protected_shields,
            production_before_switch,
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
        };
        (city, advice.into_owned())
    }
}
