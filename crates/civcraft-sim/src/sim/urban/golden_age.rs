//! Golden Ages, as the Civilopedia describes them: once per civilization, 20
//! turns in which every worked tile that already gives a shield or commerce
//! gives one more. A civilization's unique unit winning a battle against
//! another civilization starts one, and so does building Great Wonders that
//! between them match all the civilization's traits.

use crate::rules::Genus;
use crate::rules::native::CivTrait;
use crate::sim::{BARBARIANS, Simulation, Unit};

/// How many turns a Golden Age lasts.
pub(in crate::sim) const GOLDEN_AGE_TURNS: i32 = 20;

impl Simulation {
    /// Whether `owner` is in its Golden Age.
    pub(in crate::sim) fn in_golden_age(&self, owner: usize) -> bool {
        self.players
            .get(owner)
            .is_some_and(|player| player.golden_age_ends.is_some())
    }

    /// Starts `owner`'s Golden Age, if it has not had its one.
    pub(in crate::sim) fn start_golden_age(&mut self, owner: usize) {
        let ends = self.turn + GOLDEN_AGE_TURNS;
        let player = &mut self.players[owner];
        if player.had_golden_age {
            return;
        }
        player.had_golden_age = true;
        player.golden_age_ends = Some(ends);
        if self.is_viewer(owner) {
            self.add_event("Our Great Civilization has entered a Golden Age!");
            self.in_script_words("SUMMARY_GOLDEN_AGE", &[]);
        }
    }

    /// After `winner` beat `loser` in battle: a unique unit's victory over
    /// another civilization (not barbarians) starts its owner's Golden Age.
    pub(in crate::sim) fn golden_age_from_victory(&mut self, winner: &Unit, loser: &Unit) {
        if winner.owner == loser.owner || winner.owner == BARBARIANS || loser.owner == BARBARIANS {
            return;
        }
        let rule = winner.kind.conquests_rule();
        let Some(civilization) = self.ai_civilization(winner.owner) else {
            return;
        };
        if rule.category == "unique" && rule.unique_civilization == civilization.noun {
            self.start_golden_age(winner.owner);
        }
    }

    /// After `owner` completes a Great Wonder: its Great Wonders together
    /// matching every trait of its civilization start the Golden Age.
    pub(in crate::sim) fn golden_age_from_wonders(&mut self, owner: usize) {
        if self.players[owner].had_golden_age {
            return;
        }
        let Some(civilization) = self.ai_civilization(owner) else {
            return;
        };
        let wanted: Vec<CivTrait> = CivTrait::ALL
            .into_iter()
            .filter(|&civ_trait| civilization.has_trait(civ_trait))
            .collect();
        let matched: Vec<CivTrait> = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .flat_map(|city| city.buildings.iter())
            .filter(|building| building.data().genus == Genus::GreatWonder)
            .flat_map(|building| building.data().traits.iter().copied())
            .collect();
        if !wanted.is_empty() && wanted.iter().all(|civ_trait| matched.contains(civ_trait)) {
            self.start_golden_age(owner);
        }
    }

    /// At the end of `owner`'s turn: its Golden Age ends once its twenty
    /// turns have been played.
    pub(in crate::sim) fn advance_golden_age(&mut self, owner: usize) {
        let Some(ends) = self.players[owner].golden_age_ends else {
            return;
        };
        if self.turn + 1 < ends {
            return;
        }
        self.players[owner].golden_age_ends = None;
        if self.is_viewer(owner) {
            self.add_event("Our Civilization's Golden Age has ended. So say our analysts...");
            self.in_script_words("SUMMARY_END_GOLDEN_AGE", &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Building;
    use crate::sim::{HUMAN, Terrain, UnitId, UnitKind};

    fn game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        // Rome: Militaristic and Commercial, with the Legionary as its own.
        game.players[HUMAN].civilization_id = Some("rome".into());
        game.players[1].civilization_id = Some("germany".into());
        game
    }

    fn unit(owner: usize, kind: UnitKind) -> Unit {
        Unit::new(UnitId::new(900 + owner as u32), owner, kind, 10, 20)
    }

    fn tags(game: &Simulation) -> Vec<String> {
        game.notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .collect()
    }

    #[test]
    fn a_unique_unit_beating_another_civilization_starts_the_golden_age_once() {
        let mut game = game();
        game.turn = 30;
        game.golden_age_from_victory(
            &unit(HUMAN, UnitKind::Legionary),
            &unit(1, UnitKind::Warrior),
        );
        assert_eq!(game.players[HUMAN].golden_age_ends, Some(50));
        assert!(game.in_golden_age(HUMAN));
        assert_eq!(tags(&game), ["SUMMARY_GOLDEN_AGE"]);
        // It lasts twenty turns, and the twentieth's end closes it.
        game.turn = 48;
        game.advance_golden_age(HUMAN);
        assert!(game.in_golden_age(HUMAN));
        game.turn = 49;
        game.advance_golden_age(HUMAN);
        assert!(!game.in_golden_age(HUMAN));
        assert_eq!(
            tags(&game),
            ["SUMMARY_GOLDEN_AGE", "SUMMARY_END_GOLDEN_AGE"]
        );
        // A civilization has only the one.
        game.golden_age_from_victory(
            &unit(HUMAN, UnitKind::Legionary),
            &unit(1, UnitKind::Warrior),
        );
        assert!(!game.in_golden_age(HUMAN));
    }

    #[test]
    fn other_victories_do_not() {
        let mut game = game();
        let legion = unit(HUMAN, UnitKind::Legionary);
        // Over barbarians, with an ordinary unit, or by another civilization's
        // unique unit.
        game.golden_age_from_victory(&legion, &unit(BARBARIANS, UnitKind::Warrior));
        game.golden_age_from_victory(&unit(HUMAN, UnitKind::Warrior), &unit(1, UnitKind::Warrior));
        game.golden_age_from_victory(
            &unit(HUMAN, UnitKind::Immortals),
            &unit(1, UnitKind::Warrior),
        );
        assert!(!game.in_golden_age(HUMAN));
        assert!(tags(&game).is_empty());
    }

    #[test]
    fn wonders_that_match_every_trait_start_it() {
        let mut game = game();
        game.cities.clear();
        for (_, _, x, y) in Simulation::city_radius_at(10, 20) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.create_city(HUMAN, 10, 20);
        let wonder_for = |civ_trait| {
            Building::all()
                .filter(|building| building.data().genus == Genus::GreatWonder)
                .find(|building| building.data().traits == [civ_trait])
                .expect("a wonder with just this trait")
        };
        let militaristic = wonder_for(CivTrait::Militaristic);
        let commercial = wonder_for(CivTrait::Commercial);
        game.cities[0].buildings.push(militaristic);
        game.golden_age_from_wonders(HUMAN);
        assert!(!game.in_golden_age(HUMAN));
        game.cities[0].buildings.push(commercial);
        game.golden_age_from_wonders(HUMAN);
        assert!(game.in_golden_age(HUMAN));
    }

    #[test]
    fn it_adds_a_shield_and_a_commerce_to_worked_tiles_that_give_one() {
        let mut game = game();
        game.cities.clear();
        for (_, _, x, y) in Simulation::city_radius_at(10, 20) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.create_city(HUMAN, 10, 20);
        // Under Despotism a tile cannot give more than two of anything, so
        // the bonus is shown under Monarchy.
        game.players[HUMAN].government = crate::sim::Government::MONARCHY;
        game.tile_mut(11, 20).terrain = Terrain::Plains;
        game.tile_mut(11, 20).road = true;
        let tundra = game.tile_mut(12, 20);
        (tundra.terrain, tundra.resource) = (Terrain::Tundra, None);
        let city = game.cities[0].clone();
        let yields = |game: &Simulation, x| game.city_tile_yields(&city, x, 20, false, None);
        let (plains, grass) = (yields(&game, 11), yields(&game, 12));
        game.players[HUMAN].golden_age_ends = Some(game.turn + 20);
        let (golden_plains, golden_grass) = (yields(&game, 11), yields(&game, 12));
        assert_eq!(
            golden_plains,
            (
                plains.0,
                plains.1 + i32::from(plains.1 > 0),
                plains.2 + i32::from(plains.2 > 0)
            )
        );
        assert!(
            plains.1 > 0 && plains.2 > 0,
            "the tile must give both: {plains:?}"
        );
        // Tundra gives no shield or commerce, so gains nothing.
        assert_eq!((grass.1, grass.2), (0, 0));
        assert_eq!(golden_grass, grass);
        // The city's centre is not a laborer's tile.
        let centre = game.city_tile_yields(&city, 10, 20, true, None);
        game.players[HUMAN].golden_age_ends = None;
        assert_eq!(centre, game.city_tile_yields(&city, 10, 20, true, None));
    }
}
