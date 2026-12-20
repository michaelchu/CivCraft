//! Strategic resources run out: every fifth turn a resource tile that some city
//! draws on has a one in N chance of being exhausted, N being the editor's
//! Disappearance Probability (`Resource::disappearance_odds`: Iron 800, Coal
//! 400, Oil 200, Uranium 100; Horses and Rubber never). The colony disappears
//! immediately. Replacement prefers worked land in one living nation's territory.
//!
//! The rolls come from a hash of the turn and tile, not the game's random
//! stream, so adding them leaves every other draw as it was.

use std::collections::BTreeSet;

use crate::sim::{Resource, Simulation};

/// A well-mixed 64-bit value from `input` (splitmix64).
fn mix(input: u64) -> u64 {
    let mut z = input.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Simulation {
    fn depletion_roll(&self, x: i32, y: i32, salt: u64) -> u64 {
        mix(((self.turn.max(0) as u64) << 40) ^ ((x as u64) << 20) ^ (y as u64) ^ (salt << 56))
    }

    /// At the end of a turn: exhausts resources, and gives each a new source.
    pub(in crate::sim) fn deplete_resources(&mut self) {
        // Conquests 0x4fe000, checked before the turn counter advances.
        if self.turn % 5 != 0 {
            return;
        }
        let mut used: BTreeSet<(i32, i32)> = BTreeSet::new();
        let mut viewer_used: BTreeSet<(i32, i32)> = BTreeSet::new();
        let viewer = self.viewer();
        for city in &self.cities {
            if !self.player_alive(city.owner) {
                continue;
            }
            for (x, y, resource) in self.connected_resource_tiles(city) {
                // A source its owner cannot yet see is not drawn on, so it
                // stays put until the reveal technology arrives.
                if resource.disappearance_odds() > 0
                    && self.resource_visible_to(city.owner, resource)
                {
                    used.insert((x, y));
                    if city.owner == viewer {
                        viewer_used.insert((x, y));
                    }
                }
            }
        }
        let mut gone = Vec::new();
        for &(x, y) in &used {
            let Some(resource) = self.tile(x, y).active_resource() else {
                continue;
            };
            let odds = resource.disappearance_odds().max(1) as u64;
            if self.depletion_roll(x, y, 1).is_multiple_of(odds) {
                gone.push((x, y, resource));
            }
        }
        if gone.is_empty() {
            return;
        }
        self.ai.advisor_cache.memos().clear_connected_resources();
        for (x, y, resource) in gone {
            self.exhaust_resource(x, y, resource, viewer_used.contains(&(x, y)));
        }
    }

    /// Exhausts the source on (`x`, `y`), telling the viewer if its cities
    /// drew on it, and has the resource turn up elsewhere.
    pub(in crate::sim) fn exhaust_resource(
        &mut self,
        x: i32,
        y: i32,
        resource: Resource,
        viewer_used: bool,
    ) {
        self.tile_mut(x, y).resource = None;
        self.colonies.retain(|c| (c.x, c.y) != (x, y));
        if viewer_used {
            let name = resource.name();
            self.add_event(format!("This source of {name} has been exhausted!"));
            self.in_script_words("GOODDISAPPEARED", &[("$RESOURCES0", name.to_owned())]);
        }
        self.resource_appears(resource, (x, y));
    }

    // Conquests 0x5e5282–0x5e56e0. Randomize once within each priority.
    fn replacement_site(
        &self,
        resource: Resource,
        from: (i32, i32),
        preferred: Option<usize>,
    ) -> Option<(i32, i32)> {
        let worked: BTreeSet<_> = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied().chain([(city.x, city.y)]))
            .collect();
        let seed = self.depletion_roll(from.0, from.1, 2);
        let mut sites = Vec::new();
        for (index, tile) in self.tiles.iter().enumerate() {
            if tile.resource.is_some() || !tile.terrain.resource_options().contains(&resource) {
                continue;
            }
            let pos = self.map_wrap.position(index);
            let priority = if preferred.is_none() || tile.owner != preferred {
                2
            } else if worked.contains(&pos) {
                0
            } else {
                1
            };
            sites.push((priority, mix(seed ^ index as u64), pos));
        }
        sites.sort_unstable();
        // 0x6032f4: Civ III measures width in staggered half-columns.
        let radius = 2 + ((self.map_wrap.width() * 2 + self.map_wrap.height()) / 100).min(4);
        let land = self.continent_labels();
        sites.into_iter().map(|(_, _, pos)| pos).find(|&(x, y)| {
            let continent = land[self.map_wrap.index(x, y)];
            for dx in -radius..=radius {
                for dy in -radius..=radius {
                    let Some((nx, ny)) = self.map_wrap.offset(x, y, dx, dy) else {
                        continue;
                    };
                    if let Some(other) = self.tile(nx, ny).resource
                        && (other == resource || dx.abs().max(dy.abs()) <= 1)
                        && land[self.map_wrap.index(nx, ny)] == continent
                    {
                        return false;
                    }
                }
            }
            true
        })
    }

    fn resource_appears(&mut self, resource: Resource, from: (i32, i32)) {
        let living: Vec<_> = (0..self.civilization_count)
            .filter(|&p| self.player_alive(p))
            .collect();
        let preferred = living
            .get(self.depletion_roll(from.0, from.1, 3) as usize % living.len().max(1))
            .copied();
        let Some((x, y)) = self.replacement_site(resource, from, preferred) else {
            return;
        };
        self.tile_mut(x, y).resource = Some(resource);
        self.ai.advisor_cache.memos().clear_connected_resources();
        // A resource shows only once its reveal technology is known, so the
        // viewer cannot be told of a source it could not see.
        if self.tile(x, y).known_by[self.viewer()]
            && self.resource_visible_to(self.viewer(), resource)
        {
            let name = resource.name();
            self.add_event(format!("We have discovered a new source of {name}!"));
            self.in_script_words("GOODAPPEARED", &[("$RESOURCES0", name.to_owned())]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Terrain};

    const SITE: (i32, i32) = (12, 20);

    /// Rome with a road to an Iron tile inside its borders.
    fn game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        for x in 8..=14 {
            let tile = game.tile_mut(x, 20);
            tile.terrain = Terrain::Hills;
            tile.resource = None;
            tile.road = true;
            tile.owner = None;
        }
        game.create_city(HUMAN, 10, 20);
        if let Some(tech) = Resource::Iron.visibility_tech() {
            game.discover(HUMAN, tech);
        }
        game.tile_mut(SITE.0, SITE.1).resource = Some(Resource::Iron);
        game.tile_mut(SITE.0, SITE.1).owner = Some(HUMAN);
        assert_eq!(
            game.tile(SITE.0, SITE.1).active_resource(),
            Some(Resource::Iron)
        );
        game
    }

    fn iron_tiles(game: &Simulation) -> Vec<(i32, i32)> {
        (0..game.map_wrap.tile_count())
            .map(|index| game.map_wrap.position(index))
            .filter(|&(x, y)| game.tile(x, y).resource == Some(Resource::Iron))
            .collect()
    }

    /// Runs turns until `done`, at most `limit`.
    fn run_until(game: &mut Simulation, limit: i32, done: impl Fn(&Simulation) -> bool) -> bool {
        for _ in 0..limit {
            if done(game) {
                return true;
            }
            game.deplete_resources();
            game.turn += 1;
        }
        done(game)
    }

    #[test]
    fn even_a_winning_depletion_roll_requires_a_fifth_turn() {
        let mut game = game();
        for eligible in [false, true] {
            game.turn = (1..100_000)
                .find(|&turn| {
                    game.turn = turn;
                    (turn % 5 == 0) == eligible
                        && game.depletion_roll(SITE.0, SITE.1, 1).is_multiple_of(800)
                })
                .unwrap();
            game.deplete_resources();
            // Replacement may select the exhausted site again. The
            // depletion notification is independent of replacement.
            let exhausted = game.notifications.iter().any(|notice| {
                notice
                    .script
                    .as_ref()
                    .is_some_and(|line| line.tag == "GOODDISAPPEARED")
            });
            assert_eq!(exhausted, eligible);
        }
    }

    #[test]
    fn the_editors_odds_are_the_ones_in_conquests() {
        let odds = |resource: Resource| resource.disappearance_odds();
        assert_eq!(
            [
                Resource::Iron,
                Resource::Saltpeter,
                Resource::Coal,
                Resource::Oil,
                Resource::Uranium
            ]
            .map(odds),
            [800, 800, 400, 200, 100]
        );
        assert_eq!(
            [Resource::Horses, Resource::Rubber, Resource::Wine].map(odds),
            [0, 0, 0]
        );
    }

    #[test]
    fn a_resource_a_city_draws_on_runs_out_and_turns_up_elsewhere() {
        let mut game = game();
        let city = game.cities[0].clone();
        assert!(game.resource_connected_to_city(&city, Resource::Iron));
        let before = iron_tiles(&game).len();
        assert!(run_until(&mut game, 20_000, |game| {
            game.tile(SITE.0, SITE.1).resource.is_none()
        }));
        // Exactly one source went and one came.
        let now = iron_tiles(&game);
        assert_eq!(now.len(), before);
        assert!(!now.contains(&SITE));
        let tags: Vec<_> = game
            .notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.as_str()))
            .collect();
        assert_eq!(tags.first(), Some(&"GOODDISAPPEARED"));
    }

    #[test]
    fn a_new_source_is_announced_only_once_its_reveal_technology_is_known() {
        let appeared = |game: &Simulation| {
            game.notifications
                .iter()
                .filter(|notice| {
                    notice
                        .script
                        .as_ref()
                        .is_some_and(|line| line.tag == "GOODAPPEARED")
                })
                .count()
        };
        let mut game = game();
        for tile in &mut game.tiles {
            // Make room for two independent, well-spaced deposits.
            tile.terrain = Terrain::Desert;
            tile.resource = None;
            tile.known_by.set(HUMAN, true);
        }
        game.players[HUMAN].known.clear();
        assert!(!game.resource_visible_to(HUMAN, Resource::Oil));
        game.resource_appears(Resource::Oil, (0, 0));
        assert_eq!(appeared(&game), 0);
        game.discover(HUMAN, crate::sim::Tech::REFINING);
        game.resource_appears(Resource::Oil, (0, 0));
        assert_eq!(appeared(&game), 1);
    }

    #[test]
    fn a_source_its_owner_cannot_see_yet_never_runs_out() {
        let mut game = game();
        game.tile_mut(SITE.0, SITE.1).resource = Some(Resource::Oil);
        game.tile_mut(SITE.0, SITE.1).terrain = Terrain::Desert;
        // An adjacent resource prevents immediate replacement at SITE.
        let (nx, ny) = game.map_wrap.offset(SITE.0, SITE.1, 1, 0).unwrap();
        game.tile_mut(nx, ny).terrain = Terrain::Hills;
        game.tile_mut(nx, ny).resource = Some(Resource::Horses);
        game.players[HUMAN].known.clear();
        assert!(!game.resource_visible_to(HUMAN, Resource::Oil));
        assert!(!run_until(&mut game, 20_000, |game| {
            game.tile(SITE.0, SITE.1).resource.is_none()
        }));
        game.discover(HUMAN, crate::sim::Tech::REFINING);
        assert!(run_until(&mut game, 20_000, |game| {
            game.tile(SITE.0, SITE.1).resource.is_none()
        }));
    }

    #[test]
    fn a_resource_no_city_draws_on_never_runs_out() {
        let mut game = game();
        // The road is cut, so no city reaches the tile.
        game.tile_mut(11, 20).road = false;
        let city = game.cities[0].clone();
        assert!(!game.resource_connected_to_city(&city, Resource::Iron));
        assert!(!run_until(&mut game, 20_000, |game| {
            game.tile(SITE.0, SITE.1).resource.is_none()
        }));
    }

    #[test]
    fn horses_and_luxuries_never_run_out() {
        let mut game = game();
        game.tile_mut(SITE.0, SITE.1).resource = Some(Resource::Horses);
        assert!(!run_until(&mut game, 20_000, |game| {
            game.tile(SITE.0, SITE.1).resource.is_none()
        }));
    }

    #[test]
    fn replacements_prefer_worked_then_owned_then_any_compatible_site() {
        let mut game = game();
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Grassland;
            tile.owner = None;
            tile.resource = None;
        }
        let sites = [(11, 20), (13, 20), (14, 20)];
        for (i, (x, y)) in sites.into_iter().enumerate() {
            let tile = game.tile_mut(x, y);
            tile.terrain = Terrain::Hills;
            tile.owner = (i < 2).then_some(HUMAN);
        }
        game.cities[0].worked_tiles = vec![sites[0]];
        let pick = |g: &Simulation| g.replacement_site(Resource::Iron, SITE, Some(HUMAN));
        assert_eq!(pick(&game), Some(sites[0]));
        game.tile_mut(11, 20).terrain = Terrain::Grassland;
        assert_eq!(pick(&game), Some(sites[1]));
        game.tile_mut(13, 20).terrain = Terrain::Grassland;
        assert_eq!(pick(&game), Some(sites[2]));
        let (x, y) = game.map_wrap.offset(14, 20, 1, 0).unwrap();
        game.tile_mut(x, y).resource = Some(Resource::Horses);
        assert_eq!(pick(&game), None);
        game.tile_mut(x, y).resource = None;
        let (x, y) = game.map_wrap.offset(14, 20, 2, 0).unwrap();
        game.tile_mut(x, y).resource = Some(Resource::Iron);
        assert_eq!(pick(&game), None);
        game.tile_mut(x, y).resource = Some(Resource::Horses);
        assert_eq!(pick(&game), Some(sites[2]));
    }

    #[test]
    fn a_colonys_resource_runs_out_too() {
        let mut game = game();
        game.tile_mut(SITE.0, SITE.1).owner = None;
        game.colonies.push(crate::sim::urban::colonies::Colony {
            x: SITE.0,
            y: SITE.1,
            owner: HUMAN,
        });
        assert!(run_until(&mut game, 20_000, |game| {
            game.tile(SITE.0, SITE.1).resource.is_none()
        }));
        assert!(!game.has_colony_at(SITE.0, SITE.1));
    }
}
