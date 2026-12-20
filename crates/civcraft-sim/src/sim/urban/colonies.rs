//! Colonies: a Worker builds one on a luxury or strategic resource outside
//! every border, and the resource reaches our cities while a road joins the
//! colony to them. A colony adds nothing to our borders, and is lost to a
//! rival or a barbarian who takes its tile (`COLONY_CIV`, `COLONY_BARBS`).
//! Owner decisions in AGENTS.md; the Civilopedia's `GCON_Colony` has the rest.

use crate::sim::state::war_damage::damage;
use crate::sim::{BARBARIANS, Resource, Simulation, Unit, UnitId};

/// A colony on the tile at (`x`, `y`), held by `owner`. Saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Colony {
    pub x: i32,
    pub y: i32,
    pub owner: usize,
}

impl Simulation {
    /// Whether a colony of `owner` stands on (`x`, `y`).
    pub(in crate::sim) fn is_colony_of(&self, x: i32, y: i32, owner: usize) -> bool {
        self.colonies
            .iter()
            .any(|colony| colony.owner == owner && (colony.x, colony.y) == (x, y))
    }

    /// Whether any colony stands on (`x`, `y`).
    pub fn has_colony_at(&self, x: i32, y: i32) -> bool {
        self.colonies
            .iter()
            .any(|colony| (colony.x, colony.y) == (x, y))
    }

    /// The resource `unit` could found a colony on where it stands, if the
    /// tile allows one: a luxury or strategic resource outside every border,
    /// not in a city and not already a colony.
    pub(in crate::sim) fn colony_resource(&self, unit: &Unit) -> Option<Resource> {
        if !unit.kind.is_worker()
            || unit.transport.is_some()
            || self.city_at(unit.x, unit.y).is_some()
            || self.has_colony_at(unit.x, unit.y)
        {
            return None;
        }
        let tile = self.tile(unit.x, unit.y);
        tile.active_resource()
            .filter(|resource| resource.is_luxury() || resource.is_strategic())
            .filter(|resource| self.resource_visible_to(unit.owner, *resource))
            // `allowColonies` (`0x602fc0`).
            .filter(|_| {
                !tile.terrain.is_water()
                    && !matches!(
                        tile.terrain,
                        crate::sim::Terrain::Marsh | crate::sim::Terrain::Volcano
                    )
            })
            .filter(|_| tile.owner.is_none())
    }

    /// A successful founding consumes the Worker immediately.
    pub(in crate::sim) fn found_colony(&mut self, unit_id: UnitId) -> bool {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return false;
        };
        if self.colony_resource(&unit).is_none() {
            return false;
        }
        self.colonies.push(Colony {
            x: unit.x,
            y: unit.y,
            owner: unit.owner,
        });
        self.remove_units_with_cargo_because(
            vec![unit_id],
            crate::sim::lifecycle::UnitRemoval::Expended,
        );
        self.ai.advisor_cache.memos().clear_connected_resources();
        true
    }

    /// A unit of `owner` entered `(x, y)` (`0x5cc4c0..0x5cc703`): immediately
    /// overrun any enemy or barbarian-targeted colony there, recording war
    /// damage and clearing connected resources.
    pub(in crate::sim) fn overrun_colony(
        &mut self,
        kind: crate::sim::UnitKind,
        owner: usize,
        x: i32,
        y: i32,
    ) {
        if kind.stats().attack <= 0 {
            return;
        }
        let Some(index) = self
            .colonies
            .iter()
            .position(|colony| colony.x == x && colony.y == y && colony.owner != owner)
        else {
            return;
        };
        let colony = self.colonies[index];
        if owner != BARBARIANS && !self.at_war(owner, colony.owner) {
            return;
        }
        self.colonies.remove(index);
        self.diplomacy
            .record_war_damage(owner, colony.owner, damage::COLONY_TAKEN);
        self.ai.advisor_cache.memos().clear_connected_resources();
        self.report_colony_lost(colony, owner);
    }

    /// At the end of a turn, colonies that were taken are lost: a rival's or
    /// a barbarian's soldier stands on the tile, or a rival's border has
    /// grown over it. Colonies of civilizations that are gone, and on tiles
    /// that no longer carry their resource, just go.
    pub(in crate::sim) fn resolve_colonies(&mut self) {
        let mut lost = Vec::new();
        let mut stormed = Vec::new();
        let mut colonies = std::mem::take(&mut self.colonies);
        colonies.retain(|colony| {
            let tile = self.tile(colony.x, colony.y);
            let has_resource = tile
                .active_resource()
                .is_some_and(|resource| resource.is_luxury() || resource.is_strategic());
            if !self.player_alive(colony.owner) || !has_resource {
                return false;
            }
            let taker = self.units.iter().find_map(|unit| {
                (unit.x == colony.x
                    && unit.y == colony.y
                    && unit.owner != colony.owner
                    && unit.kind.stats().attack > 0
                    && (unit.owner == BARBARIANS || self.at_war(unit.owner, colony.owner)))
                .then_some(unit.owner)
            });
            if let Some(taker) = taker {
                stormed.push((taker, colony.owner));
            }
            let taker = taker.or_else(|| tile.owner.filter(|&owner| owner != colony.owner));
            match taker {
                Some(taker) => {
                    lost.push((*colony, taker));
                    false
                }
                None => tile.owner.is_none(),
            }
        });
        self.colonies = colonies;
        for (taker, owner) in stormed {
            self.diplomacy
                .record_war_damage(taker, owner, damage::COLONY_TAKEN);
        }
        if lost.is_empty() {
            return;
        }
        self.ai.advisor_cache.memos().clear_connected_resources();
        for (colony, taker) in lost {
            self.report_colony_lost(colony, taker);
        }
    }

    /// Tells the viewer of its colony's loss, in Civ III's words.
    fn report_colony_lost(&mut self, colony: Colony, taker: usize) {
        if !self.is_viewer(colony.owner) {
            return;
        }
        let Some(resource) = self
            .tile(colony.x, colony.y)
            .active_resource()
            .map(|resource| resource.name().to_owned())
        else {
            return;
        };
        if taker == BARBARIANS {
            let tribe = self.village_tribe();
            self.add_event(format!(
                "Our {resource} colony was overrun by a tribe of {tribe}s. We should be protecting our colonies better!"
            ));
            self.in_script_words(
                "COLONY_BARBS",
                &[("$RESOURCE0", resource), ("$BARBARIAN1", tribe)],
            );
            return;
        }
        let city = self
            .cities
            .iter()
            .filter(|city| city.owner == colony.owner)
            .min_by_key(|city| self.map_distance(city.x, city.y, colony.x, colony.y))
            .map(|city| city.name.clone())
            .unwrap_or_default();
        let noun = self.civilization_noun(taker);
        self.add_event(format!(
            "Our {resource} colony near {city} was overrun by the evil {noun}. We should be protecting our colonies!"
        ));
        self.in_script_words(
            "COLONY_CIV",
            &[
                ("$RESOURCE0", resource),
                ("$CITY2", city),
                ("$CIVNOUN1", noun),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Terrain, UnitKind, WorkKind};

    const SITE: (i32, i32) = (16, 20);

    /// Rome with a road east to a Horses tile outside every border.
    fn game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.players[HUMAN].known.push(crate::sim::Tech::THE_WHEEL);
        game.cities.clear();
        game.players[HUMAN].civilization_id = Some("rome".into());
        game.players[1].civilization_id = Some("germany".into());
        for x in 8..=18 {
            let tile = game.tile_mut(x, 20);
            tile.terrain = Terrain::Plains;
            tile.owner = None;
            tile.resource = None;
            tile.road = true;
        }
        game.create_city(HUMAN, 10, 20);
        for x in 11..=18 {
            let tile = game.tile_mut(x, 20);
            tile.owner = (x <= 12).then_some(HUMAN);
        }
        game.tile_mut(SITE.0, SITE.1).resource = Some(Resource::Horses);
        assert_eq!(
            game.tile(SITE.0, SITE.1).active_resource(),
            Some(Resource::Horses)
        );
        game
    }

    fn tags(game: &Simulation) -> Vec<String> {
        game.notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .collect()
    }

    fn colony(game: &mut Simulation) {
        game.colonies.push(Colony {
            x: SITE.0,
            y: SITE.1,
            owner: HUMAN,
        });
    }

    #[test]
    fn no_colony_stands_on_marsh() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, SITE.0, SITE.1);
        game.players[HUMAN].known = crate::sim::Tech::all().collect();
        let tile = game.tile_mut(SITE.0, SITE.1);
        (tile.owner, tile.resource) = (None, Some(Resource::Oil));
        for (terrain, allowed) in [(Terrain::Plains, true), (Terrain::Marsh, false)] {
            game.tile_mut(SITE.0, SITE.1).terrain = terrain;
            let unit = game.unit_by_id(worker).unwrap();
            assert_eq!(game.colony_resource(unit).is_some(), allowed, "{terrain:?}");
        }
    }

    #[test]
    fn a_worker_builds_a_colony_on_a_resource_outside_every_border() {
        let mut game = game();
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, SITE.0, SITE.1);
        game.players[HUMAN].known.clear();
        assert!(!game.apply(crate::sim::Command::Work(worker, WorkKind::Colony)));
        assert!(game.unit_by_id(worker).is_some());
        game.players[HUMAN].known.push(crate::sim::Tech::THE_WHEEL);
        assert!(game.apply(crate::sim::Command::Work(worker, WorkKind::Colony)));
        assert!(game.unit_by_id(worker).is_none());
        assert_eq!(
            game.colonies,
            [Colony {
                x: SITE.0,
                y: SITE.1,
                owner: HUMAN
            }]
        );
        // It adds nothing to the borders.
        assert_eq!(game.tile(SITE.0, SITE.1).owner, None);
    }

    #[test]
    fn only_a_luxury_or_strategic_resource_outside_the_borders_will_do() {
        let mut game = game();
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, SITE.0, SITE.1);
        let site = |game: &Simulation| game.colony_resource(game.unit_by_id(worker).unwrap());
        assert_eq!(site(&game), Some(Resource::Horses));
        game.tile_mut(SITE.0, SITE.1).owner = Some(HUMAN);
        assert_eq!(site(&game), None, "inside our own borders");
        game.tile_mut(SITE.0, SITE.1).owner = Some(1);
        assert_eq!(site(&game), None, "inside a rival's");
        game.tile_mut(SITE.0, SITE.1).owner = None;
        game.tile_mut(SITE.0, SITE.1).resource = None;
        assert_eq!(site(&game), None, "no resource");
        colony(&mut game);
        game.tile_mut(SITE.0, SITE.1).resource = Some(Resource::Horses);
        assert_eq!(site(&game), None, "already a colony");
        assert!(!game.apply(crate::sim::Command::Work(worker, WorkKind::Colony)));
    }

    #[test]
    fn a_colony_gives_its_resource_only_while_a_road_joins_it() {
        let mut game = game();
        let city = game.cities[0].clone();
        assert!(!game.resource_connected_to_city(&city, Resource::Horses));
        colony(&mut game);
        assert!(game.resource_connected_to_city(&city, Resource::Horses));
        // A rival's colony is not ours to use.
        game.colonies[0].owner = 1;
        assert!(!game.resource_connected_to_city(&city, Resource::Horses));
        game.colonies[0].owner = HUMAN;
        // Cut the road between.
        game.tile_mut(14, 20).road = false;
        assert!(!game.resource_connected_to_city(&city, Resource::Horses));
        game.tile_mut(14, 20).road = true;
        assert!(game.resource_connected_to_city(&city, Resource::Horses));
    }

    #[test]
    fn a_rival_soldier_on_the_tile_takes_the_colony() {
        let mut game = game();
        colony(&mut game);
        game.resolve_colonies();
        assert_eq!(game.colonies.len(), 1, "nobody has come");
        game.spawn_unit(1, UnitKind::Warrior, SITE.0, SITE.1);
        game.resolve_colonies();
        assert!(game.colonies.is_empty());
        assert_eq!(tags(&game), ["COLONY_CIV"]);
        let text = &game.notifications.last().unwrap().text;
        assert!(text.contains("Horses colony near"), "{text}");
        assert!(text.contains("Germans"), "{text}");
        let city = game.cities[0].clone();
        assert!(!game.resource_connected_to_city(&city, Resource::Horses));
    }

    #[test]
    fn barbarians_take_it_in_their_own_words() {
        let mut game = game();
        colony(&mut game);
        game.spawn_unit(BARBARIANS, UnitKind::Warrior, SITE.0, SITE.1);
        game.resolve_colonies();
        assert!(game.colonies.is_empty());
        assert_eq!(tags(&game), ["COLONY_BARBS"]);
        let text = &game.notifications.last().unwrap().text;
        assert!(text.starts_with("Our Horses colony was overrun by a tribe of"));
    }

    #[test]
    fn a_rivals_border_growing_over_it_takes_it_too_but_a_worker_does_not() {
        let mut game = game();
        colony(&mut game);
        game.spawn_unit(1, UnitKind::Worker, SITE.0, SITE.1);
        game.resolve_colonies();
        assert_eq!(game.colonies.len(), 1, "a worker is no soldier");
        game.tile_mut(SITE.0, SITE.1).owner = Some(1);
        game.resolve_colonies();
        assert!(game.colonies.is_empty());
        assert_eq!(tags(&game), ["COLONY_CIV"]);
    }

    #[test]
    fn colonies_are_saved() {
        let mut game = game();
        colony(&mut game);
        let path = std::env::temp_dir().join("civcraft-colony-save-test");
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.colonies, game.colonies);
    }
}
