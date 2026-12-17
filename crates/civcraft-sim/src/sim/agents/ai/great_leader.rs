//! What a computer nation's Leaders do (`0x4622a0`): walk with an escort to
//! the nearest own city and finish what it builds.

use super::{GotoTask, Simulation, Unit, military_observation};
use crate::sim::normal_paths::NormalPaths;
use crate::sim::{BARBARIANS, CityId};

/// An Army is formed only on a landmass of this many tiles.
const ARMY_LANDMASS: usize = 75;

impl Simulation {
    /// The own city on the landmass that is cheapest to reach, the oldest if
    /// several are, whatever its size and whatever it builds that he may
    /// finish.
    pub(in crate::sim) fn great_leader_target(&self, unit: &Unit) -> Option<CityId> {
        let land = self.landmass(unit.x, unit.y)?;
        let mut routes = NormalPaths::goto_map(self, unit, GotoTask::None);
        let mut best: Option<(i32, CityId)> = None;
        for city in self.cities_owned_by(unit.owner) {
            if self.landmass(city.x, city.y) != Some(land)
                || !self.leader_can_complete_in(unit, city)
            {
                continue;
            }
            let limit = best.map_or(i32::MAX / 4, |(cost, _)| cost - 1);
            let cost = if (city.x, city.y) == (unit.x, unit.y) {
                Some(0)
            } else {
                routes.movement_cost_within(self, city.x, city.y, limit)
            };
            if let Some(cost) = cost {
                best = Some((cost, city.id));
            }
        }
        best.map(|(_, city)| city)
    }

    /// Finishes the order of the city he stands in, else goes to the next one.
    /// With none he forms an Army or starts an Age of Science, or waits in a
    /// city. Where his nation has no city on the landmass he is disbanded.
    pub(in crate::sim) fn run_ai_great_leader(&mut self, unit: &Unit) -> bool {
        if unit.transport.is_some() {
            return true;
        }
        let land = self.landmass(unit.x, unit.y);
        if land.is_none_or(|land| self.own_cities_on(unit.owner, land).next().is_none()) {
            self.disband_unit(unit.id, None);
            return true;
        }
        let here = self
            .city_at(unit.x, unit.y)
            .filter(|city| city.owner == unit.owner)
            .map(|city| city.id);
        if here.is_some_and(|city| self.complete_production(unit.id, city)) {
            return true;
        }
        if !self.travels_with_escort(unit) {
            let stays = self
                .unit_by_id(unit.id)
                .is_some_and(|now| (now.x, now.y) == (unit.x, unit.y));
            if stays {
                self.fortify_unit(unit.id);
                self.trace_leader_wait(unit, "sheltered", None);
            }
            return true;
        }
        // Once on his way he does not choose again.
        let city = self
            .goto_orders
            .get(unit.id)
            .and_then(|(x, y)| self.city_at(x, y))
            .filter(|city| city.owner == unit.owner && Some(city.id) != here)
            .map(|city| city.id)
            .or_else(|| self.great_leader_target(unit));
        let Some((city, goal)) = city
            .and_then(|city| self.city_by_id(city))
            .map(|city| (city.id, (city.x, city.y)))
        else {
            self.leader_without_city(unit, land);
            return true;
        };
        self.set_goto_order(unit.id, goal);
        let result = self.ai_goto_unit(unit.id, goal, GotoTask::None);
        if result.at_goal {
            self.cancel_goto_order(unit.id);
            self.complete_production(unit.id, city);
        } else if result.alive {
            if !result.moved {
                self.cancel_goto_order(unit.id);
            }
            self.trace_leader_wait(unit, "en_route", Some(city));
        }
        true
    }

    /// No city has anything for him. The program writes these steps down but
    /// never gets to them, since its own Leaders may finish anything; ours may
    /// not finish a Great Wonder in war (Civilopedia, LEA-11).
    fn leader_without_city(&mut self, unit: &Unit, land: Option<usize>) {
        let labels = self.continent_labels();
        let tiles = labels.iter().filter(|&&label| Some(label) == land).count();
        let contested = self.cities.iter().any(|city| {
            city.owner != unit.owner
                && city.owner != BARBARIANS
                && self.landmass(city.x, city.y) == land
        });
        if tiles >= ARMY_LANDMASS
            && contested
            && self.can_form_army(unit)
            && self.form_army(unit.id)
            || self.start_age_of_science(unit.id)
        {
            return;
        }
        self.trace_leader_wait(unit, "sheltered", None);
        self.retreats(unit);
    }

    fn trace_leader_wait(&mut self, unit: &Unit, action: &'static str, city: Option<CityId>) {
        if !self.trace.wants::<military_observation::LeaderEvent>() {
            return;
        }
        let can_form_army = city.is_none().then(|| self.can_form_army(unit));
        self.trace_leader_event(military_observation::LeaderEvent {
            owner: unit.owner,
            action,
            unit_id: Some(unit.id),
            leader_id: Some(unit.id),
            army_id: None,
            city_id: city,
            kind: None,
            building: None,
            attacked: None,
            denominator: None,
            heroic_epic: None,
            shields_saved: None,
            can_form_army,
            members_now: None,
            capacity: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::UnitKind;
    use super::*;
    use crate::sim::guards::GuardTarget;
    use crate::sim::{Building, Production, Tech, Terrain};

    fn game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[1].control = crate::sim::ControlMode::Ai;
        // A nation that builds nothing more cheaply.
        game.players[1].civilization_id = Some("inca".into());
        game.players[1].known = Tech::all().collect();
        game.flatten_terrain(Terrain::Forest);
        game
    }

    fn city_with(game: &mut Simulation, x: i32, y: i32, production: Production) -> CityId {
        game.create_city(1, x, y);
        let index = game.cities.len() - 1;
        game.cities[index].production = production;
        game.cities[index].shields = 0;
        game.cities[index].id
    }

    fn leader_at(game: &mut Simulation, x: i32, y: i32) -> Unit {
        let id = game.spawn_unit(1, UnitKind::Leader, x, y);
        game.unit_by_id(id).unwrap().clone()
    }

    fn scientific_leader_at(game: &mut Simulation, x: i32, y: i32) -> Unit {
        let id = game.spawn_unit(1, UnitKind::Leader, x, y);
        game.units
            .iter_mut()
            .find(|u| u.id == id)
            .unwrap()
            .scientific = true;
        game.unit_by_id(id).unwrap().clone()
    }

    /// Gives him an escort, and the city he is in a garrison that can spare it.
    fn escorted(game: &mut Simulation, leader: &Unit) {
        for _ in 0..3 {
            game.spawn_unit(1, UnitKind::Spearman, leader.x, leader.y);
        }
        let guard = game.spawn_unit(1, UnitKind::Spearman, leader.x, leader.y);
        game.assign_ai_guard(guard, GuardTarget::Unit(leader.id));
    }

    fn rested(game: &mut Simulation) {
        for unit in &mut game.units {
            unit.moves_left = 3;
        }
    }

    #[test]
    fn a_leader_goes_to_the_city_that_is_cheapest_to_reach() {
        let mut game = game();
        let far = city_with(&mut game, 30, 24, Production::Building(Building::PYRAMIDS));
        let near = city_with(&mut game, 12, 24, Production::Building(Building::TEMPLE));
        // Neither the size of the order nor of the city matters.
        game.cities[0].size = 12;
        let leader = scientific_leader_at(&mut game, 16, 24);
        assert_eq!(game.great_leader_target(&leader), Some(near));
        // A Military Leader may not finish a Great Wonder, so he passes it by.
        game.cities[1].production = Production::Building(Building::PYRAMIDS);
        game.cities[0].production = Production::Building(Building::TEMPLE);
        let military = leader_at(&mut game, 16, 24);
        assert_eq!(game.great_leader_target(&military), Some(far));
        // The older city wins between two as near.
        game.cities[1].production = Production::Building(Building::TEMPLE);
        let beside = city_with(&mut game, 20, 24, Production::Building(Building::TEMPLE));
        let between = leader_at(&mut game, 16, 24);
        assert_ne!(near, beside);
        assert_eq!(game.great_leader_target(&between), Some(near));
    }

    #[test]
    fn a_leader_finishes_even_a_nearly_finished_order_where_he_stands() {
        let mut game = game();
        let city = city_with(&mut game, 10, 24, Production::Building(Building::TEMPLE));
        city_with(&mut game, 30, 24, Production::Building(Building::PYRAMIDS));
        game.cities[0].shields = Production::Building(Building::TEMPLE).cost() - 1;
        let leader = scientific_leader_at(&mut game, 10, 24);
        assert!(game.run_ai_great_leader(&leader));
        assert!(game.unit_by_id(leader.id).is_none());
        assert!(game.city_by_id(city).unwrap().bought_production);
        assert!(!game.in_age_of_science(1));
    }

    #[test]
    fn with_nothing_to_finish_a_leader_starts_an_age_or_forms_an_army() {
        let mut game = game();
        for x in [10, 14, 18, 22] {
            city_with(&mut game, x, 24, Production::Building(Building::COINAGE));
        }
        if !game.cities[0].has_building(Building::PALACE) {
            game.cities[0].buildings.push(Building::PALACE);
        }
        let scientist = scientific_leader_at(&mut game, 10, 24);
        // Not without an escort.
        assert!(game.run_ai_great_leader(&scientist));
        assert!(!game.in_age_of_science(1));
        escorted(&mut game, &scientist);
        rested(&mut game);
        assert!(game.run_ai_great_leader(&scientist));
        assert!(game.in_age_of_science(1));

        let soldier = leader_at(&mut game, 10, 24);
        escorted(&mut game, &soldier);
        let armies = |game: &Simulation| {
            game.units
                .iter()
                .filter(|unit| unit.kind == UnitKind::Army)
                .count()
        };
        // An Army is for a landmass that another nation shares.
        assert!(game.run_ai_great_leader(&soldier));
        assert_eq!(armies(&game), 0);
        game.create_city(0, 30, 30);
        rested(&mut game);
        assert!(game.run_ai_great_leader(&soldier));
        assert_eq!(armies(&game), 1);
        assert!(game.unit_by_id(soldier.id).is_none());
    }

    #[test]
    fn a_leader_with_no_city_on_his_landmass_is_disbanded() {
        let mut game = game();
        for y in 0..game.map_wrap.height() {
            game.tile_mut(30, y).terrain = Terrain::Ocean;
            game.tile_mut(31, y).terrain = Terrain::Ocean;
            game.tile_mut(0, y).terrain = Terrain::Ocean;
            game.tile_mut(1, y).terrain = Terrain::Ocean;
        }
        city_with(&mut game, 20, 24, Production::Building(Building::TEMPLE));
        let leader = leader_at(&mut game, 33, 24);
        assert!(game.run_ai_great_leader(&leader));
        assert!(game.unit_by_id(leader.id).is_none());
        assert!(!game.cities[0].bought_production);
    }

    #[test]
    fn great_leader_no_legal_target_means_no_target() {
        let mut game = game();
        city_with(&mut game, 10, 24, Production::Unit(UnitKind::Warrior));
        city_with(&mut game, 20, 24, Production::Building(Building::COINAGE));
        let leader = leader_at(&mut game, 10, 24);
        assert_eq!(game.great_leader_target(&leader), None);
    }

    #[test]
    fn great_leader_in_its_target_city_completes_production() {
        let mut game = game();
        let city = city_with(&mut game, 10, 24, Production::Building(Building::TEMPLE));
        let leader = leader_at(&mut game, 10, 24);
        assert!(game.run_ai_great_leader(&leader));
        assert!(game.unit_by_id(leader.id).is_none());
        assert!(game.city_by_id(city).unwrap().bought_production);
    }

    #[test]
    fn great_leader_is_dispatched_by_the_ai_turn() {
        let mut game = game();
        let city = city_with(&mut game, 10, 24, Production::Building(Building::TEMPLE));
        let leader = leader_at(&mut game, 10, 24);
        game.run_ai_player_planning(1);
        assert!(
            game.unit_by_id(leader.id).is_none(),
            "the AI turn must hand its Leader to the Leader behavior"
        );
        assert!(game.city_by_id(city).unwrap().bought_production);
    }

    #[test]
    fn great_leader_walks_toward_its_target() {
        let mut game = game();
        let city = city_with(&mut game, 10, 24, Production::Building(Building::TEMPLE));
        let (cx, cy) = (
            game.city_by_id(city).unwrap().x,
            game.city_by_id(city).unwrap().y,
        );
        let leader = leader_at(&mut game, 16, 24);
        let guard = game.spawn_unit(1, UnitKind::Spearman, leader.x, leader.y);
        game.assign_ai_guard(guard, GuardTarget::Unit(leader.id));
        let before = game.map_distance(leader.x, leader.y, cx, cy);
        assert!(game.run_ai_great_leader(&leader));
        let after = game
            .unit_by_id(leader.id)
            .map_or(0, |unit| game.map_distance(unit.x, unit.y, cx, cy));
        assert!(after < before, "{before} -> {after}");
    }

    #[test]
    fn great_leader_without_target_stays_put_and_is_never_a_defender() {
        let mut game = game();
        city_with(&mut game, 10, 24, Production::Unit(UnitKind::Warrior));
        let leader = leader_at(&mut game, 10, 24);
        game.refresh_ai_guards();
        let defenders = game.assign_ai_city_defenders(1);
        assert!(!defenders.contains(&leader.id));
        assert!(!game.ai.memory.guard_targets.contains_key(&leader.id));
        assert!(game.run_ai_great_leader(&leader));
        let after = game.unit_by_id(leader.id).unwrap();
        assert_eq!((after.x, after.y), (10, 24));
    }
}
