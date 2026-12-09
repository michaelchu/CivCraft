//! Wording for diplomacy, map and standings data, built from the typed values
//! the simulation's views return.

use crate::sim::{
    BestCity, CityGrowth, CityProduction, ClientSimulation, DealItem, TileFeature, TileInfoView,
};

pub(super) fn deal_item(item: &DealItem) -> String {
    match item {
        DealItem::Resource(resource) => resource.name().to_owned(),
        DealItem::GoldPerTurn(gold) => format!("{gold} gold per turn"),
        DealItem::RightOfPassage => "Right of Passage".to_owned(),
        DealItem::MutualProtection => "Mutual Protection".to_owned(),
        DealItem::AllianceAgainst(nation) => format!("Military Alliance against {nation}"),
        DealItem::EmbargoAgainst(nation) => format!("Embargo against {nation}"),
    }
}

/// One side of a deal, comma separated.
pub(super) fn items(items: &[DealItem]) -> String {
    items.iter().map(deal_item).collect::<Vec<_>>().join(", ")
}

pub(super) fn player_name(sim: &ClientSimulation, owner: usize) -> String {
    sim.player_name_view(owner)
        .unwrap_or_else(|| "Unknown nation".to_owned())
}

pub(super) fn worker_name(sim: &ClientSimulation, unit: u32) -> String {
    sim.worker_view(unit).map_or_else(
        || "Unavailable worker".to_owned(),
        |(kind, x, y)| format!("{} ({x}, {y})", kind.name()),
    )
}

pub(super) fn growth_label(growth: CityGrowth) -> String {
    match growth {
        CityGrowth::Blocked => "blocked".to_owned(),
        CityGrowth::Turns(turns) => turns.to_string(),
        CityGrowth::Famine(turns) => format!("famine {turns}"),
        CityGrowth::Stagnant => "-".to_owned(),
    }
}

pub(super) fn production_label(production: CityProduction) -> String {
    match production {
        CityProduction::Converting(production) => production.name().to_owned(),
        CityProduction::Item { production, turns } => format!(
            "{} : {}",
            production.name(),
            turns.map_or_else(|| "-".to_owned(), |turns| turns.to_string())
        ),
    }
}

fn feature_name(feature: TileFeature) -> &'static str {
    match feature {
        TileFeature::River => "River",
        TileFeature::Road => "Road",
        TileFeature::Railroad => "Railroad",
        TileFeature::Irrigation => "Irrigation",
        TileFeature::Farmland => "Farmland",
        TileFeature::Mine => "Mine",
        TileFeature::OilWell => "Oil well",
        TileFeature::OilPlatform => "Offshore platform",
        TileFeature::Pollution => "Pollution",
        TileFeature::Fallout => "Fallout",
        TileFeature::Craters => "Craters",
    }
}

/// The terrain, then its resource, base and improvements.
pub(super) fn tile_names(info: &TileInfoView) -> Vec<String> {
    let mut names = vec![info.terrain.name().to_owned()];
    names.extend(info.resource.map(|resource| resource.name().to_owned()));
    names.extend(info.base.map(|base| format!("{base:?}")));
    names.extend(
        info.features
            .iter()
            .map(|&feature| feature_name(feature).to_owned()),
    );
    names
}

/// A culture-race city; rivals' also name their nation. Empty when none.
pub(super) fn best_city(city: Option<&BestCity>, with_nation: bool) -> String {
    city.map_or_else(String::new, |city| {
        if with_nation {
            format!("{} ({}): {}", city.name, city.nation, city.culture)
        } else {
            format!("{}: {}", city.name, city.culture)
        }
    })
}
