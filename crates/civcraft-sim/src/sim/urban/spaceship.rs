//! Civ III spaceship: ten distinct components, each built once.
//!
//! The Conquests Civilopedia lists ten components that "may be built in any
//! order" and "must be built prior to launch". The owner decided on
//! 2026-12-07 that the player presses LAUNCH to win, and computer players
//! launch as soon as the tenth part is built. There is no flight time or
//! success roll.

use crate::sim::{Building, Simulation};

pub(in crate::sim) const SPACE_PART_PROJECTS: [(Building, usize); 10] = [
    (Building::SS_THRUSTERS, 1),
    (Building::SS_ENGINE, 1),
    (Building::SS_DOCKING_BAY, 1),
    (Building::SS_COCKPIT, 1),
    (Building::SS_FUEL_CELLS, 1),
    (Building::SS_LIFE_SUPPORT_SYSTEM, 1),
    (Building::SS_STASIS_CHAMBER, 1),
    (Building::SS_STORAGE_SUPPLY, 1),
    (Building::SS_PLANETARY_PARTY_LOUNGE, 1),
    (Building::SS_EXTERIOR_CASING, 1),
];

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct Spaceship {
    pub(in crate::sim) built: [usize; 10],
}

impl Spaceship {
    pub(in crate::sim) fn add_part(&mut self, part: usize) {
        self.built[part] = 1;
    }

    pub(in crate::sim) fn started(&self) -> bool {
        self.built.iter().any(|&n| n > 0)
    }

    pub(in crate::sim) fn complete(&self) -> bool {
        self.built.iter().all(|&n| n > 0)
    }

    pub(in crate::sim) fn parts_built(&self) -> usize {
        self.built.iter().filter(|&&n| n > 0).count()
    }
}

/// Every civilization's ship, and whether the Apollo Program has opened the race.
#[derive(Clone, Default)]
pub(in crate::sim) struct SpaceRace {
    /// One per player, in player slot order.
    ships: Vec<Spaceship>,
    apollo_completed: bool,
}

impl SpaceRace {
    pub(in crate::sim) fn new(players: usize) -> Self {
        Self::restore(vec![Spaceship::default(); players], false)
    }
    pub(in crate::sim) fn restore(ships: Vec<Spaceship>, apollo_completed: bool) -> Self {
        Self {
            ships,
            apollo_completed,
        }
    }
    pub(in crate::sim) fn ships(&self) -> &[Spaceship] {
        &self.ships
    }
    pub(in crate::sim) fn ship(&self, owner: usize) -> &Spaceship {
        &self.ships[owner]
    }
    pub(in crate::sim) fn add_part(&mut self, owner: usize, part: usize) {
        self.ships[owner].add_part(part);
    }
    /// Gives a civilization created during play its own empty ship.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::sim) fn add_player(&mut self) {
        self.ships.push(Spaceship::default());
    }
    fn scrap(&mut self, owner: usize) {
        self.ships[owner] = Spaceship::default();
    }
    pub(in crate::sim) fn apollo_completed(&self) -> bool {
        self.apollo_completed
    }
    pub(in crate::sim) fn complete_apollo(&mut self) {
        self.apollo_completed = true;
    }
}

impl Simulation {
    pub fn spaceship_status(&self, owner: usize) -> Option<String> {
        let ship = self.space_race.ship(owner);
        (self.space_race.apollo_completed || ship.started()).then(|| {
            format!(
                "Spaceship parts: {} / {}",
                ship.parts_built(),
                SPACE_PART_PROJECTS.len()
            )
        })
    }

    pub(crate) fn spaceship_parts(&self, owner: usize) -> Vec<(&'static str, bool)> {
        SPACE_PART_PROJECTS
            .iter()
            .enumerate()
            .map(|(part, &(building, _))| {
                (
                    building.data().name,
                    self.space_race.ship(owner).built[part] > 0,
                )
            })
            .collect()
    }

    #[cfg(any(test, feature = "scenarios"))]
    pub fn spaceship_progress(&self, owner: usize) -> [usize; 10] {
        self.space_race.ship(owner).built
    }

    /// Records a finished part. A computer player launches with its tenth.
    pub(in crate::sim) fn complete_space_part(&mut self, owner: usize, part: usize) {
        self.space_race.add_part(owner, part);
        if self.is_ai_controlled(owner) {
            self.launch_spaceship(owner);
        }
    }

    /// Scraps every part built so far.
    pub(in crate::sim) fn destroy_spaceship(&mut self, owner: usize) {
        if self.space_race.ship(owner).started() && self.is_viewer(owner) {
            self.add_event("Our spaceship was destroyed with our capital.".to_owned());
        }
        self.space_race.scrap(owner);
    }

    /// Sends a finished ship on its way, which wins the space race.
    pub(in crate::sim) fn launch_spaceship(&mut self, owner: usize) -> bool {
        let launches = self.space_race.ship(owner).complete()
            && self.victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace)
            && self.player_alive(owner)
            && self.game_over.is_none();
        if launches {
            self.finish_game(
                crate::sim::VictoryKind::Space,
                Some(owner),
                format!(
                    "{} launched the spaceship and won the space race.",
                    self.players[owner].name
                ),
            );
        }
        launches
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Command;
    use crate::sim::HUMAN;

    #[test]
    fn ship_is_complete_only_with_all_ten_distinct_parts() {
        let mut ship = Spaceship::default();
        for part in 0..9 {
            ship.add_part(part);
            ship.add_part(part);
            assert!(!ship.complete());
        }
        ship.add_part(9);
        assert!(ship.complete());
        assert_eq!(ship.parts_built(), 10);
    }

    #[test]
    fn a_players_finished_ship_wins_when_launched() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for part in 0..9 {
            game.complete_space_part(HUMAN, part);
        }
        assert!(!game.apply(Command::LaunchSpaceship(HUMAN)), "one short");
        game.complete_space_part(HUMAN, 9);
        assert!(game.game_over.is_none());
        assert!(game.apply(Command::LaunchSpaceship(HUMAN)));
        assert!(
            game.game_over
                .as_deref()
                .is_some_and(|text| text.contains("space race"))
        );
    }

    #[test]
    fn computer_players_launch_with_their_tenth_part() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for part in 0..10 {
            game.complete_space_part(1, part);
        }
        assert!(game.game_over.is_some());
    }
}

#[cfg(test)]
mod capture_tests {
    use crate::sim::diplomacy::war_planning_game;
    use crate::sim::{HUMAN, Pact, UnitKind};

    #[test]
    fn capturing_a_capital_destroys_the_ship_being_built() {
        for size in [1, 3] {
            let mut game = war_planning_game();
            game.sign_pact(HUMAN, 1, Pact::War);
            game.complete_space_part(HUMAN, 0);
            let ours = game.cities.iter().position(|c| c.owner == HUMAN).unwrap();
            game.cities[ours].size = size;
            let (x, y) = (game.cities[ours].x, game.cities[ours].y);
            let attacker = game.spawn_unit(1, UnitKind::Warrior, x, y);

            game.capture_city_if_needed(attacker, x, y);

            assert_eq!(game.space_race.ship(HUMAN).parts_built(), 0, "size {size}");
        }
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::Production;

    fn game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 18, 24);
        game
    }

    #[test]
    fn view_lists_modules_first_and_names_the_missing_advance() {
        let view = game().spaceship_assembly_view(HUMAN);
        let names: Vec<_> = view.parts.iter().map(|part| part.name).collect();
        assert_eq!(names[..2], ["Thrusters", "Engine"]);
        assert_eq!(names[9], "Exterior Casing");
        assert!(view.parts.iter().all(|part| part.needs.is_some()));
        assert!(view.parts.iter().all(|part| part.building.is_none()));
    }

    #[test]
    fn view_shows_the_city_building_a_part_and_what_is_finished() {
        let mut game = game();
        game.cities[0].production = Production::Building(Building::SS_ENGINE);
        game.complete_space_part(HUMAN, 0);
        let view = game.spaceship_assembly_view(HUMAN);
        assert!(view.parts[0].built);
        let (city, _) = view.parts[1].building.clone().expect("being built");
        assert_eq!(city, game.cities[0].name);
        assert_eq!((view.race[0].complete, view.race[0].in_progress), (1, 1));
        assert_eq!(view.race.len(), 1, "no embassy or spy, no rivals");
    }
}
