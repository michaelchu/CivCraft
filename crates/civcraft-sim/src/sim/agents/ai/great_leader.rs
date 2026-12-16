//! AI use of Great Leaders: walk to a city whose building production a Leader
//! can complete, then complete it, or start an Age of Science. See the Great Leader design spec.

use super::{City, GotoTask, Simulation, Unit, military_observation};
use crate::rules::Genus;
use crate::sim::normal_paths::AiGotoResult;
use crate::sim::{Building, CityId, Production};

impl Simulation {
    /// The owner's city whose current building a Leader should complete: the
    /// wonder city when it is building a wonder, otherwise the city with the
    /// most shields still to go, ties to the nearest city, then the lowest id.
    pub(in crate::sim) fn great_leader_target(&self, unit: &Unit) -> Option<CityId> {
        let candidates: Vec<&City> = self
            .cities
            .iter()
            .filter(|city| city.owner == unit.owner && self.leader_can_complete_in(unit, city))
            .collect();
        if let Some(wonder_city) = self.ai_wonder_city(unit.owner)
            && let Some(city) = candidates.iter().find(|city| city.id == wonder_city)
            && matches!(city.production, Production::Building(building)
                if matches!(building.data().genus, Genus::SmallWonder | Genus::GreatWonder))
        {
            return Some(city.id);
        }
        candidates
            .into_iter()
            .max_by_key(|city| {
                (
                    self.production_cost(city.owner, city.production) - city.build_progress(),
                    std::cmp::Reverse(self.map_distance(unit.x, unit.y, city.x, city.y)),
                    std::cmp::Reverse(city.id),
                )
            })
            .map(|city| city.id)
    }

    /// Moves a Leader toward its target city and completes production on
    /// arrival. With no target it waits in a city of its owner. Returns true
    /// because a Leader never takes part in other unit handling.
    pub(in crate::sim) fn run_ai_great_leader(&mut self, unit: &Unit) -> bool {
        let here = self
            .city_at(unit.x, unit.y)
            .filter(|city| city.owner == unit.owner && self.worth_finishing(unit, city))
            .map(|city| city.id);
        if let Some(city) = here {
            self.complete_production(unit.id, city);
            return true;
        }
        if self.ai_goes_for_age_of_science(unit) {
            return true;
        }
        let Some(city_id) = self.great_leader_target(unit) else {
            let can_form_army = self.can_form_army(unit);
            self.shelter_great_leader(unit);
            if self.trace.wants::<military_observation::LeaderEvent>() {
                self.trace_leader_event(military_observation::LeaderEvent {
                    owner: unit.owner,
                    action: "sheltered",
                    unit_id: Some(unit.id),
                    leader_id: Some(unit.id),
                    army_id: None,
                    city_id: None,
                    kind: None,
                    building: None,
                    attacked: None,
                    denominator: None,
                    heroic_epic: None,
                    shields_saved: None,
                    can_form_army: Some(can_form_army),
                    members_now: None,
                    capacity: None,
                });
            }
            return true;
        };
        let Some((x, y)) = self.city_by_id(city_id).map(|city| (city.x, city.y)) else {
            return true;
        };
        if (unit.x, unit.y) != (x, y) {
            let result = self.leader_travels(unit, (x, y));
            if !result.alive || !result.at_goal {
                if result.alive && self.trace.wants::<military_observation::LeaderEvent>() {
                    self.trace_leader_event(military_observation::LeaderEvent {
                        owner: unit.owner,
                        action: "en_route",
                        unit_id: Some(unit.id),
                        leader_id: Some(unit.id),
                        army_id: None,
                        city_id: Some(city_id),
                        kind: None,
                        building: None,
                        attacked: None,
                        denominator: None,
                        heroic_epic: None,
                        shields_saved: None,
                        can_form_army: None,
                        members_now: None,
                        capacity: None,
                    });
                }
                return true;
            }
        }
        self.complete_production(unit.id, city_id);
        true
    }

    /// Whether the Leader can finish what the city would need more than ten
    /// turns for (`0x46233b`).
    fn worth_finishing(&self, unit: &Unit, city: &City) -> bool {
        const TURNS: i32 = 10;
        let missing = self.production_cost(city.owner, city.production) - city.build_progress();
        self.leader_can_complete_in(unit, city)
            && missing
                > TURNS
                    * self
                        .city_forecast(city)
                        .build_rate(city, city.production)
                        .max(0)
    }

    /// A Scientific Leader goes to the capital and starts an Age of Science,
    /// unless one is running or a city needs him more: the program's order
    /// (`0x4622a0`) is first to finish something more than ten turns away.
    /// False when he should do something else.
    fn ai_goes_for_age_of_science(&mut self, unit: &Unit) -> bool {
        if !unit.scientific || self.in_age_of_science(unit.owner) {
            return false;
        }
        let needed = self
            .cities_owned_by(unit.owner)
            .any(|city| self.worth_finishing(unit, city));
        let capital = self
            .cities_owned_by(unit.owner)
            .find(|city| city.has_building(Building::PALACE))
            .map(|city| (city.x, city.y));
        let Some(capital) = capital.filter(|_| !needed) else {
            return false;
        };
        if (unit.x, unit.y) != capital {
            let result = self.leader_travels(unit, capital);
            if !result.at_goal {
                // Without a way there he is of more use elsewhere.
                let moved = self
                    .unit_by_id(unit.id)
                    .is_none_or(|now| (now.x, now.y) != (unit.x, unit.y));
                return !result.alive || moved;
            }
        }
        self.start_age_of_science(unit.id);
        true
    }

    /// Without a legal target a Leader waits inside the nearest city of its
    /// owner and uses the first target that appears.
    fn shelter_great_leader(&mut self, unit: &Unit) {
        if self
            .cities
            .iter()
            .any(|city| city.owner == unit.owner && (city.x, city.y) == (unit.x, unit.y))
        {
            return;
        }
        let nearest = self
            .cities
            .iter()
            .filter(|city| city.owner == unit.owner)
            .min_by_key(|city| (self.map_distance(unit.x, unit.y, city.x, city.y), city.id))
            .map(|city| (city.x, city.y));
        if let Some(goal) = nearest {
            self.leader_travels(unit, goal);
        }
    }

    /// A Leader leaves its tile only with an escort, or to flee.
    fn leader_travels(&mut self, unit: &Unit, goal: (i32, i32)) -> AiGotoResult {
        if self.travels_with_escort(unit) {
            return self.ai_goto_unit(unit.id, goal, GotoTask::None);
        }
        let now = self.unit_by_id(unit.id).map(|now| (now.x, now.y));
        AiGotoResult {
            alive: now.is_some(),
            moved: now.is_some_and(|now| now != (unit.x, unit.y)),
            at_goal: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::UnitKind;
    use super::*;
    use crate::sim::guards::GuardTarget;
    use crate::sim::{Tech, Terrain};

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

    #[test]
    fn great_leader_target_prefers_a_wonder_in_the_wonder_city() {
        let mut game = game();
        let a = city_with(
            &mut game,
            10,
            24,
            Production::Building(Building::MARKETPLACE),
        );
        let b = city_with(&mut game, 20, 24, Production::Building(Building::PYRAMIDS));
        let c = city_with(
            &mut game,
            30,
            24,
            Production::Building(Building::MARKETPLACE),
        );
        game.reconcile_city_workers();
        let wonder_city = game.ai_wonder_city(1).expect("three cities host one");
        let wonder = game
            .cities
            .iter_mut()
            .find(|city| city.id == wonder_city)
            .unwrap();
        wonder.production = Production::Building(Building::PYRAMIDS);
        // Almost finished, so only the wonder-city rule can pick it over the
        // Marketplaces that still need most of their shields.
        wonder.shields = Production::Building(Building::PYRAMIDS).cost() - 10;
        let leader = scientific_leader_at(&mut game, 10, 24);
        assert!([a, b, c].contains(&wonder_city));
        assert_eq!(game.great_leader_target(&leader), Some(wonder_city));

        // A military Leader cannot rush a Great Wonder, so it never targets one.
        let military = leader_at(&mut game, 10, 24);
        let target = game
            .great_leader_target(&military)
            .expect("the Marketplaces remain legal targets");
        let production = game
            .cities
            .iter()
            .find(|city| city.id == target)
            .unwrap()
            .production;
        assert_eq!(production, Production::Building(Building::MARKETPLACE));
    }

    #[test]
    fn great_leader_target_falls_back_to_the_most_expensive_building_then_nearest() {
        let mut game = game();
        let cheap = city_with(&mut game, 10, 24, Production::Building(Building::TEMPLE));
        let dear = city_with(
            &mut game,
            30,
            24,
            Production::Building(Building::MARKETPLACE),
        );
        let leader = leader_at(&mut game, 10, 24);
        assert_eq!(game.great_leader_target(&leader), Some(dear));
        assert!(
            Production::Building(Building::MARKETPLACE).cost()
                > Production::Building(Building::TEMPLE).cost()
        );

        let mut game = self::game();
        let far = city_with(&mut game, 30, 24, Production::Building(Building::TEMPLE));
        let near = city_with(&mut game, 12, 24, Production::Building(Building::TEMPLE));
        let leader = leader_at(&mut game, 10, 24);
        assert_eq!(game.great_leader_target(&leader), Some(near));
        assert_ne!(far, near);
        let _ = cheap;
    }

    #[test]
    fn a_scientific_leader_starts_an_age_of_science_unless_a_city_needs_him() {
        // The capital, and a city whose order is nearly done.
        let mut game = game();
        city_with(&mut game, 10, 24, Production::Building(Building::COINAGE));
        let city = city_with(&mut game, 14, 24, Production::Building(Building::TEMPLE));
        let cost = Production::Building(Building::TEMPLE).cost();
        game.cities[1].shields = cost - 1;
        let leader = scientific_leader_at(&mut game, 10, 24);
        assert!(game.run_ai_great_leader(&leader));
        assert!(game.unit_by_id(leader.id).is_none());
        assert!(game.in_age_of_science(1));
        // One is running: the next Leader finishes the city's order.
        let second = scientific_leader_at(&mut game, 14, 24);
        assert!(game.run_ai_great_leader(&second));
        assert!(game.city_by_id(city).unwrap().bought_production);

        // A wonder that would take long comes first.
        let mut game = self::game();
        let city = city_with(&mut game, 10, 24, Production::Building(Building::PYRAMIDS));
        let leader = scientific_leader_at(&mut game, 10, 24);
        assert!(game.run_ai_great_leader(&leader));
        assert!(!game.in_age_of_science(1));
        assert!(game.city_by_id(city).unwrap().bought_production);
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
