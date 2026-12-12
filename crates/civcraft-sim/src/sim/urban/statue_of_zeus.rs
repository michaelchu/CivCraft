//! The Statue of Zeus (Civ III Conquests): a free Ancient Cavalry unit every
//! five turns. Owner decision 2026-12-11 (AGENTS.md "Mausoleum and Statue of
//! Zeus"; the source is the printed Conquests manual plus community text, not
//! a definite source). The first unit comes five turns after completion, the
//! unit costs no upkeep (`require_support = 0` on its unit record), the spawn is
//! skipped without a catch-up when the city tile is held by a foreign unit, and
//! the wonder works only while its city is connected to Ivory and its owner
//! has not learned Metallurgy (`building_is_obsolete`).
//!
//! No hard unit cap exists in the simulation, so none can block a spawn.

use crate::sim::{Building, Resource, Simulation, UnitKind, lifecycle};

/// Turns between gifts.
pub(in crate::sim) const ZEUS_PERIOD: i32 = 5;

impl Simulation {
    /// End-of-turn step: gives the Statue's owner a cavalry unit on every
    /// fifth turn after its completion.
    pub(in crate::sim) fn advance_statue_of_zeus(&mut self) {
        self.advance_wonder_gift(
            self.zeus_completed_turn,
            Building::STATUE_OF_ZEUS,
            UnitKind::AncientCavalry,
            Some(Resource::Ivory),
            "The Statue of Zeus",
            "an Ancient Cavalry unit",
        );
    }

    /// End-of-turn step: the Knights Templar (owner decision 2026-12-12,
    /// AGENTS.md "Knights Templar") gives a free Crusader every fifth turn
    /// after completion until its owner learns Steam Power. No resource.
    pub(in crate::sim) fn advance_knights_templar(&mut self) {
        self.advance_wonder_gift(
            self.templar_completed_turn,
            Building::KNIGHTS_TEMPLAR,
            UnitKind::Crusader,
            None,
            "The Knights Templar",
            "a Crusader",
        );
    }

    /// Shared clock for wonders that create a free unit every `ZEUS_PERIOD`
    /// turns: the owner's own obsolescence, an optional connected resource and
    /// a foreign unit on the city tile stop (skip) a spawn without catch-up.
    fn advance_wonder_gift(
        &mut self,
        completed: Option<i32>,
        wonder: Building,
        kind: UnitKind,
        resource: Option<Resource>,
        wonder_name: &str,
        unit_text: &str,
    ) {
        let Some(completed) = completed else {
            return;
        };
        let elapsed = self.turn - completed;
        if elapsed <= 0 || elapsed % ZEUS_PERIOD != 0 {
            return;
        }
        let Some(city) = self.cities.iter().find(|city| city.has_building(wonder)) else {
            return;
        };
        let (owner, x, y, name) = (city.owner, city.x, city.y, city.name.clone());
        if self.building_is_obsolete(city, wonder, None)
            || resource.is_some_and(|resource| !self.resource_connected_to_city(city, resource))
            || self
                .units
                .iter()
                .any(|unit| (unit.x, unit.y) == (x, y) && unit.owner != owner)
        {
            return;
        }
        let city_id = city.id;
        let id = self.spawn_unit_with_origin(
            owner,
            kind,
            x,
            y,
            lifecycle::UnitOrigin::WonderCreated { city_id },
        );
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
            unit.home_city = None;
        }
        if self.is_viewer(owner) {
            self.add_event(format!("{wonder_name} has created {unit_text} in {name}."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Government, HUMAN, Tech, Terrain};

    /// A human city holding a just-completed Statue of Zeus on Ivory.
    fn zeus_city() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 10);
        game.tile_mut(10, 10).terrain = Terrain::Plains;
        game.tile_mut(10, 10).resource = Some(Resource::Ivory);
        game.cities[0].buildings.push(Building::STATUE_OF_ZEUS);
        game.zeus_completed_turn = Some(game.turn);
        game
    }

    fn cavalry(game: &Simulation) -> usize {
        game.units
            .iter()
            .filter(|unit| unit.kind == UnitKind::AncientCavalry)
            .count()
    }

    fn run_turns(game: &mut Simulation, turns: i32) {
        for _ in 0..turns {
            game.turn += 1;
            game.advance_statue_of_zeus();
        }
    }

    #[test]
    fn a_cavalry_unit_comes_every_fifth_turn_after_completion() {
        let mut game = zeus_city();
        run_turns(&mut game, 4);
        assert_eq!(cavalry(&game), 0, "nothing before turn +5");
        run_turns(&mut game, 1);
        assert_eq!(cavalry(&game), 1, "the first comes at +5");
        let unit = game.units.last().unwrap();
        assert_eq!((unit.owner, unit.x, unit.y), (HUMAN, 10, 10));
        run_turns(&mut game, 4);
        assert_eq!(cavalry(&game), 1);
        run_turns(&mut game, 1);
        assert_eq!(cavalry(&game), 2, "and the next at +10");
    }

    #[test]
    fn completing_the_wonder_starts_the_clock() {
        let mut game = zeus_city();
        game.cities[0].buildings.clear();
        game.zeus_completed_turn = None;
        let city_id = game.cities[0].id;
        game.finish_building(city_id, HUMAN, Building::STATUE_OF_ZEUS, 0);
        assert_eq!(game.zeus_completed_turn, Some(game.turn));
    }

    #[test]
    fn the_gift_costs_no_upkeep() {
        let mut game = zeus_city();
        game.players[HUMAN].government = Government::DEMOCRACY;
        run_turns(&mut game, 10);
        assert_eq!(cavalry(&game), 2);
        assert!(game.national_unit_gold_upkeep(HUMAN).paid.is_empty());
        // An ordinary unit of the same kind of cost still pays past the free
        // allowance, so the exemption is Zeus's alone.
        for _ in 0..8 {
            game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);
        }
        let paid = game.national_unit_gold_upkeep(HUMAN).paid;
        assert!(!paid.is_empty());
        assert!(
            paid.iter()
                .all(|(id, _)| { game.unit_by_id(*id).unwrap().kind != UnitKind::AncientCavalry })
        );
    }

    #[test]
    fn a_foreign_unit_on_the_city_tile_skips_the_spawn_without_catch_up() {
        let mut game = zeus_city();
        let intruder = game.spawn_unit(1, UnitKind::Warrior, 10, 10);
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 0);
        game.units.retain(|unit| unit.id != intruder);
        run_turns(&mut game, 4);
        assert_eq!(cavalry(&game), 0, "no catch-up for the skipped turn");
        run_turns(&mut game, 1);
        assert_eq!(cavalry(&game), 1);
    }

    #[test]
    fn it_stops_without_ivory_and_resumes_when_it_returns() {
        let mut game = zeus_city();
        game.tile_mut(10, 10).resource = None;
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 0);
        game.tile_mut(10, 10).resource = Some(Resource::Ivory);
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 1);
    }

    #[test]
    fn its_owner_learning_metallurgy_ends_it_but_a_rival_learning_it_does_not() {
        let mut game = zeus_city();
        game.players[1].known.push(Tech::METALLURGY);
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 1, "a rival's Metallurgy changes nothing");
        game.players[HUMAN].known.push(Tech::METALLURGY);
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 1, "the owner's Metallurgy ends the gift");
    }

    #[test]
    fn a_captured_statue_pays_its_new_owner() {
        let mut game = zeus_city();
        game.cities[0].owner = 1;
        run_turns(&mut game, 5);
        let unit = game.units.last().unwrap();
        assert_eq!((unit.kind, unit.owner), (UnitKind::AncientCavalry, 1));
    }

    /// A human city holding a just-completed Knights Templar.
    fn templar_city() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 10);
        game.cities[0].buildings.push(Building::KNIGHTS_TEMPLAR);
        game.templar_completed_turn = Some(game.turn);
        game
    }

    fn crusaders(game: &Simulation) -> usize {
        game.units
            .iter()
            .filter(|unit| unit.kind == UnitKind::Crusader)
            .count()
    }

    fn run_templar(game: &mut Simulation, turns: i32) {
        for _ in 0..turns {
            game.turn += 1;
            game.advance_knights_templar();
        }
    }

    #[test]
    fn templar_crusaders_come_at_plus_five_and_plus_ten_without_resources() {
        let mut game = templar_city();
        run_templar(&mut game, 4);
        assert_eq!(crusaders(&game), 0);
        run_templar(&mut game, 1);
        assert_eq!(crusaders(&game), 1);
        let unit = game.units.last().unwrap();
        assert_eq!((unit.owner, unit.x, unit.y), (HUMAN, 10, 10));
        run_templar(&mut game, 5);
        assert_eq!(crusaders(&game), 2);
    }

    #[test]
    fn completing_the_templar_starts_its_clock() {
        let mut game = templar_city();
        game.cities[0].buildings.clear();
        game.templar_completed_turn = None;
        let city_id = game.cities[0].id;
        game.finish_building(city_id, HUMAN, Building::KNIGHTS_TEMPLAR, 0);
        assert_eq!(game.templar_completed_turn, Some(game.turn));
    }

    #[test]
    fn templar_crusaders_cost_no_upkeep_but_ordinary_ones_do() {
        let mut game = templar_city();
        game.players[HUMAN].government = Government::DEMOCRACY;
        run_templar(&mut game, 10);
        assert_eq!(crusaders(&game), 2);
        assert!(game.national_unit_gold_upkeep(HUMAN).paid.is_empty());
        for _ in 0..8 {
            game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);
        }
        let paid = game.national_unit_gold_upkeep(HUMAN).paid;
        assert!(!paid.is_empty());
        assert!(
            paid.iter()
                .all(|(id, _)| game.unit_by_id(*id).unwrap().kind != UnitKind::Crusader)
        );
    }

    #[test]
    fn a_foreign_unit_blocks_a_templar_spawn_without_catch_up() {
        let mut game = templar_city();
        let intruder = game.spawn_unit(1, UnitKind::Warrior, 10, 10);
        run_templar(&mut game, 5);
        assert_eq!(crusaders(&game), 0);
        game.units.retain(|unit| unit.id != intruder);
        run_templar(&mut game, 4);
        assert_eq!(crusaders(&game), 0);
        run_templar(&mut game, 1);
        assert_eq!(crusaders(&game), 1);
    }

    #[test]
    fn steam_power_for_the_owner_ends_the_templar_gift() {
        let mut game = templar_city();
        game.players[1].known.push(Tech::STEAM_POWER);
        run_templar(&mut game, 5);
        assert_eq!(crusaders(&game), 1, "a rival's Steam Power changes nothing");
        game.players[HUMAN].known.push(Tech::STEAM_POWER);
        run_templar(&mut game, 5);
        assert_eq!(crusaders(&game), 1);
    }

    #[test]
    fn a_captured_templar_pays_its_new_owner() {
        let mut game = templar_city();
        game.cities[0].owner = 1;
        run_templar(&mut game, 5);
        let unit = game.units.last().unwrap();
        assert_eq!((unit.kind, unit.owner), (UnitKind::Crusader, 1));
    }

    #[test]
    fn a_rival_without_the_wonder_gets_nothing() {
        let mut game = zeus_city();
        game.zeus_completed_turn = None;
        run_turns(&mut game, 10);
        assert_eq!(cavalry(&game), 0);
    }
}
