//! The Trade Advisor's word when a road first brings a resource or a luxury
//! into our cities (`HAVE_RESOURCE`, `HAVE_RESOURCE_NO_UNIT`, `HAVE_LUXURY`)
//! and when one is lost (`LOSTGOOD`),
//! and the Domestic Advisor's when a small wonder can first be built
//! (`SUMMARY_NEW_SMALL_WONDER`).

use crate::rules::{Building, Genus};
use crate::sim::{Resource, Simulation, UnitKind};

impl Simulation {
    /// Tells the viewer of each resource its cities can now draw on that they
    /// could not at the last look.
    pub(in crate::sim) fn announce_new_resources(&mut self, owner: usize) {
        if owner != self.viewer() {
            return;
        }
        let mut reached: Vec<(Resource, usize)> = Vec::new();
        // The capital first, so that it names the city where it can.
        let mut order: Vec<usize> = (0..self.cities.len())
            .filter(|&index| self.cities[index].owner == owner)
            .collect();
        order.sort_by_key(|&index| !self.cities[index].has_building(crate::sim::Building::PALACE));
        for index in order {
            for &resource in self.connected_resources(&self.cities[index]).iter() {
                if (resource.is_strategic() || resource.is_luxury())
                    && self.resource_visible_to(owner, resource)
                    && !reached.iter().any(|&(known, _)| known == resource)
                {
                    reached.push((resource, index));
                }
            }
        }
        let before = self.players[owner]
            .resources_reached
            .replace(reached.iter().map(|&(resource, _)| resource).collect());
        let Some(before) = before else {
            return;
        };
        for &resource in &before {
            if !reached.iter().any(|&(now, _)| now == resource) {
                let name = resource.name();
                self.add_event(format!("We lost our supply of {name}!"));
                self.in_script_words("LOSTGOOD", &[("$RESOURCES0", name.to_owned())]);
            }
        }
        for (resource, index) in reached {
            if !before.contains(&resource) {
                self.announce_resource(resource, index);
            }
        }
    }

    /// Tells the viewer of each small wonder one of its cities can now build
    /// that none could at the last look.
    pub(in crate::sim) fn announce_new_small_wonders(&mut self, owner: usize) {
        if owner != self.viewer() {
            return;
        }
        let open: Vec<Building> = Building::all()
            .filter(|building| building.data().genus == Genus::SmallWonder)
            .filter(|&building| {
                self.cities.iter().any(|city| {
                    city.owner == owner && self.building_blocker(city, building).is_none()
                })
            })
            .collect();
        let before = self.players[owner].small_wonders_open.replace(open.clone());
        let Some(before) = before else {
            return;
        };
        for wonder in open {
            if !before.contains(&wonder) {
                let name = wonder.data().name;
                self.add_event(format!("Our people want to build the {name}!"));
                self.in_script_words(
                    "SUMMARY_NEW_SMALL_WONDER",
                    &[("$SMALL_WONDER0", name.to_owned())],
                );
            }
        }
    }

    fn announce_resource(&mut self, resource: Resource, index: usize) {
        let city = &self.cities[index];
        let city_name = city.name.clone();
        if resource.is_luxury() {
            self.add_event(format!(
                "A road brings {} into {city_name}, to make its people happy.",
                resource.name()
            ));
            self.in_script_words(
                "HAVE_LUXURY",
                &[("$LUX0", resource.name().to_owned()), ("$CITY1", city_name)],
            );
            return;
        }
        let unit = UnitKind::all().find(|&kind| {
            kind.required_resources().contains(&resource) && self.unit_buildable(city, kind)
        });
        let values = [
            ("$RESOURCE0", resource.name().to_owned()),
            ("$CITY1", city_name.clone()),
        ];
        match unit {
            Some(kind) => {
                self.add_event(format!(
                    "A road brings {} into {city_name}, so we can build {}.",
                    resource.name(),
                    kind.name()
                ));
                let mut values = values.to_vec();
                values.push(("$UNIT2", kind.name().to_owned()));
                self.in_script_words("HAVE_RESOURCE", &values);
            }
            None => {
                self.add_event(format!(
                    "A road brings {} into {city_name}.",
                    resource.name()
                ));
                self.in_script_words("HAVE_RESOURCE_NO_UNIT", &values);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{HUMAN, Resource, Simulation, Terrain};

    fn tags(game: &Simulation) -> Vec<String> {
        game.notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .collect()
    }

    #[test]
    fn a_small_wonder_newly_within_reach_is_news_once() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.announce_new_small_wonders(HUMAN);
        assert!(!tags(&game).contains(&"SUMMARY_NEW_SMALL_WONDER".to_owned()));
        game.players[HUMAN].known = crate::rules::Tech::all()
            .filter(|tech| tech.era() < crate::rules::TechEra::Modern)
            .collect();
        game.announce_new_small_wonders(HUMAN);
        let first = tags(&game)
            .iter()
            .filter(|tag| *tag == "SUMMARY_NEW_SMALL_WONDER")
            .count();
        assert!(first > 0, "the advances open some small wonder");
        game.announce_new_small_wonders(HUMAN);
        let again = tags(&game)
            .iter()
            .filter(|tag| *tag == "SUMMARY_NEW_SMALL_WONDER")
            .count();
        assert_eq!(again, first);
    }

    #[test]
    fn a_road_to_a_new_luxury_is_news_once_and_what_was_there_first_is_not() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        let (x, y) = (game.cities[0].x, game.cities[0].y);
        let (iron_x, iron_y) = game.map_wrap.offset(x, y, 1, 0).unwrap();
        let iron = game.tile_mut(iron_x, iron_y);
        iron.terrain = Terrain::Hills;
        iron.resource = Some(Resource::Iron);
        iron.owner = Some(HUMAN);
        iron.road = true;
        // The first look only takes in what the city already has.
        game.announce_new_resources(HUMAN);
        let before = tags(&game).len();
        let (wine_x, wine_y) = game.map_wrap.offset(x, y, -1, 0).unwrap();
        let wine = game.tile_mut(wine_x, wine_y);
        wine.terrain = Terrain::Hills;
        wine.resource = Some(Resource::Wine);
        wine.owner = Some(HUMAN);
        wine.road = true;
        game.announce_new_resources(HUMAN);
        game.announce_new_resources(HUMAN);
        assert_eq!(tags(&game)[before..], ["HAVE_LUXURY".to_owned()]);
    }

    #[test]
    fn a_resource_cut_off_is_news_once() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        let (x, y) = (game.cities[0].x, game.cities[0].y);
        let (wine_x, wine_y) = game.map_wrap.offset(x, y, 1, 0).unwrap();
        let wine = game.tile_mut(wine_x, wine_y);
        wine.terrain = Terrain::Hills;
        wine.resource = Some(Resource::Wine);
        wine.owner = Some(HUMAN);
        wine.road = true;
        game.announce_new_resources(HUMAN);
        let before = tags(&game).len();
        game.tile_mut(wine_x, wine_y).owner = None;
        game.tile_mut(wine_x, wine_y).road = false;
        game.announce_new_resources(HUMAN);
        game.announce_new_resources(HUMAN);
        assert_eq!(tags(&game)[before..], ["LOSTGOOD".to_owned()]);
    }

    #[test]
    fn a_road_to_an_unrevealed_strategic_resource_is_not_announced_until_discovered() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.players[HUMAN].known.clear();
        game.create_city(HUMAN, 10, 20);
        game.announce_new_resources(HUMAN);
        let before = tags(&game).len();

        let (x, y) = (game.cities[0].x, game.cities[0].y);
        let (ux, uy) = game.map_wrap.offset(x, y, 1, 0).unwrap();
        let uranium = game.tile_mut(ux, uy);
        uranium.terrain = Terrain::Mountains;
        uranium.resource = Some(Resource::Uranium);
        uranium.owner = Some(HUMAN);
        uranium.road = true;

        game.announce_new_resources(HUMAN);
        assert!(tags(&game)[before..].is_empty());

        game.discover(HUMAN, crate::rules::Tech::FISSION);
        game.announce_new_resources(HUMAN);
        assert_eq!(tags(&game)[before..], ["HAVE_RESOURCE".to_owned()]);
    }
}
