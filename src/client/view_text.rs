//! Wording for diplomacy, map and standings data, built from the typed values
//! the simulation's views return.

use crate::sim::{
    Attitude, BestCity, CityGrowth, CityProduction, ClientSimulation, DealItem, LeaderRole,
    Resource, TileFeature, TileInfoView, TreatyWorker, UnitId, UnitKind,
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

pub(super) fn worker_name(sim: &ClientSimulation, unit: UnitId) -> String {
    sim.worker_view(unit).map_or_else(
        || "Unavailable worker".to_owned(),
        |(kind, x, y)| format!("{} ({x}, {y})", kind.name()),
    )
}

/// Their feeling toward us, in Civ III's words.
pub(super) fn attitude(attitude: Attitude) -> &'static str {
    match attitude {
        Attitude::Furious => "Furious",
        Attitude::Annoyed => "Annoyed",
        Attitude::Cautious => "Cautious",
        Attitude::Polite => "Polite",
        Attitude::Gracious => "Gracious",
    }
}

/// A worker offered in a treaty: its kind and tile.
pub(super) fn treaty_worker(worker: &TreatyWorker) -> String {
    format!("{} ({}, {})", worker.kind.name(), worker.x, worker.y)
}

/// A unit's name; a Scientific Leader is named for what it does.
pub(super) fn unit_label(kind: UnitKind, scientific: bool) -> &'static str {
    if scientific {
        "Scientific Leader"
    } else {
        kind.name()
    }
}

/// The Leader an army can call on.
pub(super) fn leader_role(role: LeaderRole) -> &'static str {
    match role {
        LeaderRole::Great => "Great Leader",
        LeaderRole::Scientific => "Scientific Leader",
    }
}

/// A luxury as the city screen names it.
pub(super) fn luxury_name(resource: Resource) -> &'static str {
    match resource {
        Resource::Spice => "Spices",
        other => other.name(),
    }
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
    names.extend(info.base.map(|base| base.name().to_owned()));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Production;
    use crate::sim::Simulation;
    use civcraft_rules::world::{Resource, Terrain};

    fn client() -> ClientSimulation {
        ClientSimulation::from_simulation(Simulation::new(crate::test_support::seeded_map()))
    }

    #[test]
    fn attitudes_have_civ_iii_words() {
        let words = [
            Attitude::Furious,
            Attitude::Annoyed,
            Attitude::Cautious,
            Attitude::Polite,
            Attitude::Gracious,
        ]
        .map(attitude);
        assert_eq!(
            words,
            ["Furious", "Annoyed", "Cautious", "Polite", "Gracious"]
        );
    }

    #[test]
    fn love_buckets_into_attitudes() {
        for (love, expected) in [
            (-501, Attitude::Furious),
            (-500, Attitude::Annoyed),
            (-101, Attitude::Annoyed),
            (-100, Attitude::Cautious),
            (0, Attitude::Cautious),
            (100, Attitude::Cautious),
            (101, Attitude::Polite),
            (500, Attitude::Polite),
            (501, Attitude::Gracious),
        ] {
            assert_eq!(Attitude::from_love(love), expected, "love {love}");
        }
    }

    #[test]
    fn treaty_workers_name_their_kind_and_tile() {
        let worker = TreatyWorker {
            id: UnitId::new(7),
            kind: UnitKind::Worker,
            x: 3,
            y: -2,
        };
        assert_eq!(
            treaty_worker(&worker),
            format!("{} (3, -2)", UnitKind::Worker.name())
        );
    }

    #[test]
    fn units_and_leaders_have_their_labels() {
        assert_eq!(unit_label(UnitKind::Worker, false), UnitKind::Worker.name());
        assert_eq!(unit_label(UnitKind::Leader, false), UnitKind::Leader.name());
        assert_eq!(unit_label(UnitKind::Leader, true), "Scientific Leader");
        assert_eq!(leader_role(LeaderRole::Great), "Great Leader");
        assert_eq!(leader_role(LeaderRole::Scientific), "Scientific Leader");
    }

    #[test]
    fn luxuries_are_named_for_the_city_screen() {
        assert_eq!(luxury_name(Resource::Spice), "Spices");
        for resource in [
            Resource::Wine,
            Resource::Furs,
            Resource::Dyes,
            Resource::Incense,
            Resource::Ivory,
            Resource::Silk,
            Resource::Gems,
        ] {
            assert_eq!(luxury_name(resource), resource.name());
        }
    }

    #[test]
    fn deal_items_have_player_facing_wording() {
        assert_eq!(
            deal_item(&DealItem::Resource(Resource::Iron)),
            Resource::Iron.name()
        );
        assert_eq!(deal_item(&DealItem::GoldPerTurn(5)), "5 gold per turn");
        assert_eq!(deal_item(&DealItem::GoldPerTurn(0)), "0 gold per turn");
        assert_eq!(deal_item(&DealItem::RightOfPassage), "Right of Passage");
        assert_eq!(deal_item(&DealItem::MutualProtection), "Mutual Protection");
        assert_eq!(
            deal_item(&DealItem::AllianceAgainst("Rome".to_owned())),
            "Military Alliance against Rome"
        );
        assert_eq!(
            deal_item(&DealItem::EmbargoAgainst("Egypt".to_owned())),
            "Embargo against Egypt"
        );
    }

    #[test]
    fn items_join_with_commas_and_empty_side_is_empty() {
        assert_eq!(items(&[]), "");
        assert_eq!(items(&[DealItem::RightOfPassage]), "Right of Passage");
        assert_eq!(
            items(&[
                DealItem::GoldPerTurn(3),
                DealItem::MutualProtection,
                DealItem::EmbargoAgainst("Zulu".to_owned()),
            ]),
            "3 gold per turn, Mutual Protection, Embargo against Zulu"
        );
    }

    #[test]
    fn player_name_uses_the_player_or_a_fallback() {
        let sim = client();
        let known = sim.player_name_view(0).expect("seeded map has player 0");
        assert!(!known.is_empty());
        assert_eq!(player_name(&sim, 0), known);
        assert_eq!(player_name(&sim, usize::MAX), "Unknown nation");
    }

    #[test]
    fn worker_name_shows_kind_and_position_or_a_fallback() {
        let sim = client();
        assert_eq!(
            worker_name(&sim, UnitId::new(u32::MAX)),
            "Unavailable worker"
        );
        let (id, (kind, x, y)) = (0..10_000u32)
            .map(UnitId::new)
            .find_map(|id| sim.worker_view(id).map(|view| (id, view)))
            .expect("seeded map has a unit");
        assert_eq!(worker_name(&sim, id), format!("{} ({x}, {y})", kind.name()));
    }

    #[test]
    fn growth_labels_cover_every_state() {
        assert_eq!(growth_label(CityGrowth::Blocked), "blocked");
        assert_eq!(growth_label(CityGrowth::Turns(7)), "7");
        assert_eq!(growth_label(CityGrowth::Famine(3)), "famine 3");
        assert_eq!(growth_label(CityGrowth::Stagnant), "-");
    }

    #[test]
    fn production_labels_show_name_and_turns() {
        let building = Production::Building(civcraft_rules::rules::Building(0));
        let name = building.name();
        assert_eq!(production_label(CityProduction::Converting(building)), name);
        assert_eq!(
            production_label(CityProduction::Item {
                production: building,
                turns: Some(12),
            }),
            format!("{name} : 12")
        );
        // An item that cannot be finished has no completion time.
        assert_eq!(
            production_label(CityProduction::Item {
                production: building,
                turns: None,
            }),
            format!("{name} : -")
        );
    }

    #[test]
    fn feature_names_are_player_facing() {
        let expected = [
            (TileFeature::River, "River"),
            (TileFeature::Road, "Road"),
            (TileFeature::Railroad, "Railroad"),
            (TileFeature::Irrigation, "Irrigation"),
            (TileFeature::Farmland, "Farmland"),
            (TileFeature::Mine, "Mine"),
            (TileFeature::OilWell, "Oil well"),
            (TileFeature::OilPlatform, "Offshore platform"),
            (TileFeature::Pollution, "Pollution"),
            (TileFeature::Fallout, "Fallout"),
            (TileFeature::Craters, "Craters"),
        ];
        for (feature, name) in expected {
            assert_eq!(feature_name(feature), name);
        }
    }

    fn tile(
        resource: Option<Resource>,
        base: Option<crate::sim::Base>,
        features: Vec<TileFeature>,
    ) -> TileInfoView {
        TileInfoView {
            terrain: Terrain::Grassland,
            resource,
            base,
            features,
            food: 0,
            shields: 0,
            gold: 0,
        }
    }

    #[test]
    fn tile_names_lists_terrain_then_resource_base_and_features() {
        assert_eq!(
            tile_names(&tile(None, None, vec![])),
            vec![Terrain::Grassland.name().to_owned()]
        );
        assert_eq!(
            tile_names(&tile(
                Some(Resource::Coal),
                Some(crate::sim::Base::Fortress),
                vec![TileFeature::River, TileFeature::OilWell],
            )),
            vec![
                Terrain::Grassland.name().to_owned(),
                "Coal".to_owned(),
                "Fortress".to_owned(),
                "River".to_owned(),
                "Oil well".to_owned(),
            ]
        );
        assert_eq!(
            tile_names(&tile(None, None, vec![TileFeature::Road])),
            vec![Terrain::Grassland.name().to_owned(), "Road".to_owned()]
        );
        assert_eq!(
            tile_names(&tile(None, Some(crate::sim::Base::RadarTower), vec![])),
            vec![
                Terrain::Grassland.name().to_owned(),
                "Radar Tower".to_owned()
            ]
        );
    }

    #[test]
    fn best_city_words_own_and_rival_cities_and_none() {
        let city = BestCity {
            name: "Memphis".to_owned(),
            nation: "Egypt".to_owned(),
            culture: 1234,
        };
        assert_eq!(best_city(None, false), "");
        assert_eq!(best_city(None, true), "");
        assert_eq!(best_city(Some(&city), false), "Memphis: 1234");
        assert_eq!(best_city(Some(&city), true), "Memphis (Egypt): 1234");
    }
}
