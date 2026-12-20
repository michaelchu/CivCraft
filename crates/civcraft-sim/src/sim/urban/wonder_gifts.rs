//! Periodic units from the Statue of Zeus and Knights Templar. As in
//! Civ III (0x4c5d80), a full clock waits for resources, obsolescence and
//! foreign occupation to clear. Gifts need support (BIQ requiresSupport).

use crate::sim::{Building, Resource, Simulation, UnitKind, lifecycle};

pub(in crate::sim) struct WonderGiftRule {
    wonder: Building,
    pub(in crate::sim) kind: UnitKind,
    pub(in crate::sim) period: i32,
    pub(in crate::sim) resource: Option<Resource>,
    unit_text: &'static str,
}

// Table order determines spawn order. Persist clocks by building identity.
const RULES: &[WonderGiftRule] = &[
    WonderGiftRule {
        wonder: Building::STATUE_OF_ZEUS,
        kind: UnitKind::AncientCavalry,
        period: 5,
        resource: Some(Resource::Ivory),
        unit_text: "an Ancient Cavalry unit",
    },
    WonderGiftRule {
        wonder: Building::KNIGHTS_TEMPLAR,
        kind: UnitKind::Crusader,
        period: 5,
        resource: None,
        unit_text: "a Crusader",
    },
];

#[derive(Clone, Copy, Default)]
pub(in crate::sim) struct WonderGifts {
    started: [Option<i32>; RULES.len()],
}

pub(in crate::sim) fn rule_for(building: Building) -> Option<&'static WonderGiftRule> {
    RULES.iter().find(|rule| rule.wonder == building)
}

impl WonderGifts {
    pub(in crate::sim) fn start(&mut self, building: Building, turn: i32) {
        if let Some(index) = RULES.iter().position(|rule| rule.wonder == building) {
            self.started[index] = Some(turn);
        }
    }

    pub(in crate::sim) fn since(&self, building: Building) -> Option<i32> {
        let index = RULES.iter().position(|rule| rule.wonder == building)?;
        self.started[index]
    }

    pub(in crate::sim) fn restore(
        clocks: impl IntoIterator<Item = (Building, Option<i32>)>,
    ) -> Self {
        let mut gifts = Self::default();
        for (wonder, turn) in clocks {
            if let Some(turn) = turn {
                gifts.start(wonder, turn);
            }
        }
        gifts
    }

    pub(in crate::sim) fn known_to(mut self, owns: impl Fn(Building) -> bool) -> Self {
        for (rule, started) in RULES.iter().zip(&mut self.started) {
            if !owns(rule.wonder) {
                *started = None;
            }
        }
        self
    }
}

impl Simulation {
    pub(in crate::sim) fn advance_wonder_gifts(&mut self) {
        for (index, rule) in RULES.iter().enumerate() {
            let Some(turn) = self.wonder_gifts.started[index] else {
                continue;
            };
            // 0x4c5d69–0x4c5da2: pause the gift clock while the wonder is obsolete.
            if self
                .cities
                .iter()
                .find(|city| city.has_building(rule.wonder))
                .is_some_and(|city| self.building_is_obsolete(city, rule.wonder, None))
            {
                self.wonder_gifts.started[index] = Some(turn + 1);
                continue;
            }
            let elapsed = self.turn - turn;
            if elapsed >= rule.period {
                self.give_wonder_unit(rule);
            }
        }
    }

    fn give_wonder_unit(&mut self, rule: &WonderGiftRule) {
        let WonderGiftRule {
            wonder,
            kind,
            resource,
            unit_text,
            ..
        } = *rule;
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
        self.wonder_gifts.start(wonder, self.turn);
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
            let wonder_name = wonder.data().name;
            self.add_event(format!(
                "The {wonder_name} has created {unit_text} in {name}."
            ));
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
        game.wonder_gifts.start(Building::STATUE_OF_ZEUS, game.turn);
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
            game.advance_wonder_gifts();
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
        game.wonder_gifts = WonderGifts::default();
        let city_id = game.cities[0].id;
        game.finish_building(city_id, HUMAN, Building::STATUE_OF_ZEUS, 0);
        assert_eq!(
            game.wonder_gifts.since(Building::STATUE_OF_ZEUS),
            Some(game.turn)
        );
    }

    /// Ancient Cavalry and Crusaders cost upkeep past the free units like any
    /// other type (BIQ `requiresSupport`); a captured one does not.
    #[test]
    fn the_gifts_cost_upkeep_unless_captured() {
        for mut game in [zeus_city(), templar_city()] {
            game.players[HUMAN].government = Government::DESPOTISM;
            for _ in 0..4 {
                game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);
            }
            assert_eq!(game.national_unit_gold(HUMAN), 0, "four are free");
            run_turns(&mut game, 5);
            let gift = game.units.last().unwrap().id;
            assert_ne!(game.unit_by_id(gift).unwrap().kind, UnitKind::Warrior);
            assert_eq!(game.national_unit_gold_upkeep(HUMAN).paid, [(gift, 1)]);
            game.units.last_mut().unwrap().nationality = 1;
            assert_eq!(game.national_unit_gold(HUMAN), 0);
        }
    }

    #[test]
    fn a_foreign_unit_on_the_city_tile_holds_the_spawn() {
        let mut game = zeus_city();
        let intruder = game.spawn_unit(1, UnitKind::Warrior, 10, 10);
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 0);
        game.units.retain(|unit| unit.id != intruder);
        run_turns(&mut game, 1);
        assert_eq!(cavalry(&game), 1);
    }

    #[test]
    fn it_stops_without_ivory_and_resumes_when_it_returns() {
        let mut game = zeus_city();
        game.tile_mut(10, 10).resource = None;
        run_turns(&mut game, 5);
        assert_eq!(cavalry(&game), 0);
        run_turns(&mut game, 2);
        game.tile_mut(10, 10).resource = Some(Resource::Ivory);
        run_turns(&mut game, 1);
        assert_eq!(cavalry(&game), 1, "the full clock pays at once");
        run_turns(&mut game, 4);
        assert_eq!(cavalry(&game), 1, "and then counts five turns again");
        run_turns(&mut game, 1);
        assert_eq!(cavalry(&game), 2);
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
        game.wonder_gifts
            .start(Building::KNIGHTS_TEMPLAR, game.turn);
        game
    }

    fn crusaders(game: &Simulation) -> usize {
        game.units
            .iter()
            .filter(|unit| unit.kind == UnitKind::Crusader)
            .count()
    }

    #[test]
    fn templar_crusaders_come_at_plus_five_and_plus_ten_without_resources() {
        let mut game = templar_city();
        run_turns(&mut game, 4);
        assert_eq!(crusaders(&game), 0);
        run_turns(&mut game, 1);
        assert_eq!(crusaders(&game), 1);
        let unit = game.units.last().unwrap();
        assert_eq!((unit.owner, unit.x, unit.y), (HUMAN, 10, 10));
        run_turns(&mut game, 5);
        assert_eq!(crusaders(&game), 2);
    }

    #[test]
    fn completing_the_templar_starts_its_clock() {
        let mut game = templar_city();
        game.cities[0].buildings.clear();
        game.wonder_gifts = WonderGifts::default();
        let city_id = game.cities[0].id;
        game.finish_building(city_id, HUMAN, Building::KNIGHTS_TEMPLAR, 0);
        assert_eq!(
            game.wonder_gifts.since(Building::KNIGHTS_TEMPLAR),
            Some(game.turn)
        );
    }

    #[test]
    fn a_foreign_unit_holds_a_templar_spawn() {
        let mut game = templar_city();
        let intruder = game.spawn_unit(1, UnitKind::Warrior, 10, 10);
        run_turns(&mut game, 5);
        assert_eq!(crusaders(&game), 0);
        game.units.retain(|unit| unit.id != intruder);
        run_turns(&mut game, 1);
        assert_eq!(crusaders(&game), 1);
    }

    #[test]
    fn steam_power_for_the_owner_ends_the_templar_gift() {
        let mut game = templar_city();
        game.players[1].known.push(Tech::STEAM_POWER);
        run_turns(&mut game, 5);
        assert_eq!(crusaders(&game), 1, "a rival's Steam Power changes nothing");
        game.players[HUMAN].known.push(Tech::STEAM_POWER);
        run_turns(&mut game, 5);
        assert_eq!(crusaders(&game), 1);
    }

    #[test]
    fn a_captured_templar_pays_its_new_owner() {
        let mut game = templar_city();
        game.cities[0].owner = 1;
        run_turns(&mut game, 5);
        let unit = game.units.last().unwrap();
        assert_eq!((unit.kind, unit.owner), (UnitKind::Crusader, 1));
    }

    #[test]
    fn clocks_are_independent_and_filtered_for_imagined_games() {
        let mut game = zeus_city();
        run_turns(&mut game, 2);
        game.cities[0].buildings.push(Building::KNIGHTS_TEMPLAR);
        game.wonder_gifts
            .start(Building::KNIGHTS_TEMPLAR, game.turn);
        run_turns(&mut game, 3);
        assert_eq!((cavalry(&game), crusaders(&game)), (1, 0));
        game.wonder_gifts = game
            .wonder_gifts
            .known_to(|wonder| wonder == Building::KNIGHTS_TEMPLAR);
        run_turns(&mut game, 5);
        assert_eq!((cavalry(&game), crusaders(&game)), (1, 1));
    }

    #[test]
    fn a_rival_without_the_wonder_gets_nothing() {
        let mut game = zeus_city();
        game.wonder_gifts = WonderGifts::default();
        run_turns(&mut game, 10);
        assert_eq!(cavalry(&game), 0);
    }
}
