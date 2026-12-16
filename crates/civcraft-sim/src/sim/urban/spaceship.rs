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

/// Every civilization's ship.
#[derive(Clone, Default)]
pub(in crate::sim) struct SpaceRace {
    /// One per player, in player slot order.
    ships: Vec<Spaceship>,
}

impl SpaceRace {
    pub(in crate::sim) fn new(players: usize) -> Self {
        Self::restore(vec![Spaceship::default(); players])
    }
    pub(in crate::sim) fn restore(ships: Vec<Spaceship>) -> Self {
        Self { ships }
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
}

impl Simulation {
    /// Whether `owner` may build spaceship parts: it needs an Apollo Program
    /// of its own (`0x576a64`, Civilopedia `BLDG_Apollo_Project`).
    pub(in crate::sim) fn has_apollo(&self, owner: usize) -> bool {
        self.cities_owned_by(owner)
            .any(|city| city.has_building(Building::APOLLO_PROGRAM))
    }

    pub fn spaceship_status(&self, owner: usize) -> Option<String> {
        let ship = self.space_race.ship(owner);
        (self.has_apollo(owner) || ship.started()).then(|| {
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
        // Civ III's SUMMARY_THEIR_SPACESHIP_PART, for a rival we have met.
        let viewer = self.viewer();
        if owner != viewer && self.has_contact(viewer, owner) {
            let name = SPACE_PART_PROJECTS[part].0.data().name;
            let noun = self.civilization_noun(owner);
            self.add_event(format!("The {noun} have added {name} to their ship."));
            self.in_script_words(
                "SUMMARY_THEIR_SPACESHIP_PART",
                &[("$CIVNOUN0", noun), ("$SPACESHIP_PART1", name.to_owned())],
            );
        }
        if self.is_classic(owner) {
            self.send_spaceship(owner);
        }
    }

    /// Scraps every part built so far, as `taker` captures the capital.
    pub(in crate::sim) fn destroy_spaceship(&mut self, owner: usize, taker: usize) {
        if self.space_race.ship(owner).started() {
            // Civ III's LOSTSPACESHIP and DESTROYEDSPACESHIP.
            if self.is_viewer(owner) {
                let noun = self.civilization_noun(taker);
                self.add_event(format!("The {noun} have destroyed our spaceship!"));
                self.in_script_words("LOSTSPACESHIP", &[("$CIVNOUN0", noun)]);
            } else if self.is_viewer(taker) {
                let adjective = self.civilization_adjective(owner);
                self.add_event(format!("We have destroyed the {adjective} spaceship!"));
                self.in_script_words("DESTROYEDSPACESHIP", &[("$CIVADJ0", adjective)]);
            }
        }
        self.space_race.scrap(owner);
    }

    /// What `owner`'s people are called, "the Romans": the civilization's
    /// noun, or the player's name without one.
    pub(in crate::sim) fn civilization_noun(&self, owner: usize) -> String {
        self.ai_civilization(owner)
            .map_or_else(|| self.players[owner].name.clone(), |civ| civ.noun.clone())
    }

    /// `owner`'s civilization, "Rome" (Civ III's `$CIVNAME`), or the player's
    /// name without one.
    pub(in crate::sim) fn civilization_name(&self, owner: usize) -> String {
        self.ai_civilization(owner)
            .map_or_else(|| self.players[owner].name.clone(), |civ| civ.name.clone())
    }

    /// `owner`'s adjective, "Roman", or the player's name without one.
    pub(in crate::sim) fn civilization_adjective(&self, owner: usize) -> String {
        self.ai_civilization(owner).map_or_else(
            || self.players[owner].name.clone(),
            |civ| civ.adjective.clone(),
        )
    }

    /// `Command::LaunchSpaceship`: only the acting seat may launch its own
    /// ship.
    pub(in crate::sim) fn launch_spaceship(&mut self, owner: usize) -> bool {
        self.is_actor(owner) && self.send_spaceship(owner)
    }

    /// Sends a finished ship on its way, which wins the space race.
    fn send_spaceship(&mut self, owner: usize) -> bool {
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
    fn only_the_acting_seat_launches_its_ship() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.players[1].control = crate::sim::ControlMode::Agent(crate::sim::AgentId(1));
        for part in 0..10 {
            game.complete_space_part(1, part);
        }
        assert!(game.game_over.is_none(), "an agent seat launches itself");
        assert!(
            !game.apply(Command::LaunchSpaceship(1)),
            "not the viewer's ship"
        );
        assert!(!game.apply_for(2, Command::LaunchSpaceship(1)));
        assert!(game.game_over.is_none());
        assert!(game.apply_for(1, Command::LaunchSpaceship(1)));
        assert!(game.game_over.is_some());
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
            let noun = game.civilization_noun(1);
            assert!(
                game.notification_texts_since(0)
                    .contains(&format!("The {noun} have destroyed our spaceship!")),
                "size {size}"
            );
            let tags = game.script_tags_since(0);
            assert!(tags.contains(&"LOSTSPACESHIP"), "size {size}: {tags:?}");
            // The loser hears of the city once, in Civ III's words for its fate.
            let fate = if size == 1 {
                &["THEY_DESTROY_CITY_GOLD"][..]
            } else {
                &["THEY_CAPTURE_CITY_GOLD", "THEY_RAZE_CITY_GOLD"][..]
            };
            assert_eq!(
                tags.iter().filter(|tag| fate.contains(tag)).count(),
                1,
                "size {size}: {tags:?}"
            );
        }
    }

    #[test]
    fn taking_a_rival_capital_tells_us_we_destroyed_their_ship() {
        let mut game = war_planning_game();
        game.sign_pact(HUMAN, 1, Pact::War);
        game.complete_space_part(1, 0);
        let theirs = game.cities.iter().position(|c| c.owner == 1).unwrap();
        game.cities[theirs].size = 3;
        let (x, y) = (game.cities[theirs].x, game.cities[theirs].y);
        let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);

        game.capture_city_if_needed(attacker, x, y);

        let adjective = game.civilization_adjective(1);
        assert!(
            game.notification_texts_since(0)
                .contains(&format!("We have destroyed the {adjective} spaceship!"))
        );
    }

    #[test]
    fn a_rival_we_know_adding_a_part_is_news() {
        let mut game = war_planning_game();
        let before = game.last_notification_id();
        game.complete_space_part(1, 0);
        let noun = game.civilization_noun(1);
        assert_eq!(
            game.notification_texts_since(before),
            [format!("The {noun} have added SS Thrusters to their ship.")]
        );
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

#[cfg(test)]
mod apollo_tests {
    use crate::sim::{Building, HUMAN, Simulation, Terrain};

    #[test]
    fn each_nation_needs_its_own_apollo_program() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 24);
        game.create_city(1, 20, 24);
        let theirs = game.cities.iter_mut().find(|city| city.owner == 1);
        theirs.unwrap().buildings.push(Building::APOLLO_PROGRAM);
        assert!(game.has_apollo(1) && !game.has_apollo(HUMAN));
        let ours = game.cities.iter().find(|city| city.owner == HUMAN).unwrap();
        assert_eq!(
            game.building_blocker(ours, Building::SS_THRUSTERS)
                .as_deref(),
            Some("Needs the Apollo Program")
        );
    }
}
