//! The Age of Science, as the Civilopedia describes it: a Scientific Leader
//! in the capital gives himself up for twenty turns in which every city's
//! science is 25% more productive. Another Leader can start another once it
//! has ended.

use crate::sim::{Building, Simulation, Unit, UnitId, UnitKind, lifecycle, military_observation};

/// How many turns an Age of Science lasts.
pub(in crate::sim) const AGE_OF_SCIENCE_TURNS: i32 = 20;

impl Simulation {
    /// Whether `owner` is in an Age of Science.
    pub(in crate::sim) fn in_age_of_science(&self, owner: usize) -> bool {
        self.players
            .get(owner)
            .is_some_and(|player| player.leadership.age_of_science_ends.is_some())
    }

    /// `science` as `owner`'s Age of Science, if one is running, makes it.
    /// Rounded down once on what it is given: research takes the nation's
    /// total (`0x576365`), while a city shows its own.
    pub(in crate::sim) fn with_age_of_science(&self, owner: usize, science: i32) -> i32 {
        if self.in_age_of_science(owner) {
            science * 5 / 4
        } else {
            science
        }
    }

    /// Whether `unit` can start an Age of Science now: a Scientific Leader in
    /// his capital, with none running.
    pub fn can_start_age_of_science(&self, unit: &Unit) -> bool {
        unit.kind == UnitKind::Leader
            && unit.scientific
            && unit.moves_left > 0
            && unit.transport.is_none()
            && !self.in_age_of_science(unit.owner)
            && self
                .city_at(unit.x, unit.y)
                .is_some_and(|city| city.owner == unit.owner && city.has_building(Building::PALACE))
    }

    pub(in crate::sim) fn start_age_of_science(&mut self, unit_id: UnitId) -> bool {
        let Some(leader) = self
            .unit_by_id(unit_id)
            .filter(|unit| self.can_start_age_of_science(unit))
        else {
            return false;
        };
        let owner = leader.owner;
        self.remove_units_with_cargo_because(vec![unit_id], lifecycle::UnitRemoval::Expended);
        self.players[owner].leadership.age_of_science_ends = Some(self.turn + AGE_OF_SCIENCE_TURNS);
        if self.is_viewer(owner) {
            self.add_event("Our Great Civilization has entered an Age of Scientific Discovery!");
            self.in_script_words("SUMMARY_SCIENCE_AGE", &[]);
        }
        if self.trace.wants::<military_observation::LeaderEvent>() {
            self.trace_leader_event(military_observation::LeaderEvent {
                owner,
                action: "started_age_of_science",
                unit_id: Some(unit_id),
                leader_id: Some(unit_id),
                ..Default::default()
            });
        }
        true
    }

    /// At the end of `owner`'s turn, after its research: the Age of Science
    /// ends once its twenty turns have been played.
    pub(in crate::sim) fn advance_age_of_science(&mut self, owner: usize) {
        let Some(ends) = self.players[owner].leadership.age_of_science_ends else {
            return;
        };
        if self.turn + 1 < ends {
            return;
        }
        self.players[owner].leadership.age_of_science_ends = None;
        if self.is_viewer(owner) {
            self.add_event(
                "Our Civilization's Age of Scientific Discovery has ended. So say our analysts...",
            );
            self.in_script_words("SUMMARY_END_SCIENCE_AGE", &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Command, HUMAN, Terrain};

    fn game() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.units.clear();
        game.create_city(HUMAN, 10, 20);
        game.create_city(HUMAN, 20, 20);
        game
    }

    fn scientist(game: &mut Simulation, x: i32, y: i32) -> UnitId {
        let id = game.spawn_unit(HUMAN, UnitKind::Leader, x, y);
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .scientific = true;
        id
    }

    #[test]
    fn a_scientific_leader_in_the_capital_starts_twenty_turns_of_it() {
        let mut game = game();
        game.turn = 30;
        let elsewhere = scientist(&mut game, 20, 20);
        let military = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 20);
        for refused in [elsewhere, military] {
            assert!(!game.apply(Command::StartAgeOfScience(refused)));
        }
        let leader = scientist(&mut game, 10, 20);
        assert!(game.apply(Command::StartAgeOfScience(leader)));
        assert!(game.unit_by_id(leader).is_none(), "he is spent");
        assert!(game.script_tags_since(0).contains(&"SUMMARY_SCIENCE_AGE"));
        // A second one has to wait until it ends.
        let second = scientist(&mut game, 10, 20);
        assert!(!game.apply(Command::StartAgeOfScience(second)));
        let mut turns = 0;
        while game.in_age_of_science(HUMAN) {
            turns += 1;
            game.advance_age_of_science(HUMAN);
            game.turn += 1;
        }
        assert_eq!(turns, AGE_OF_SCIENCE_TURNS);
        assert_eq!(
            game.script_tags_since(0).last(),
            Some(&"SUMMARY_END_SCIENCE_AGE")
        );
        assert!(game.apply(Command::StartAgeOfScience(second)));
    }

    /// 37 beakers show as 46; the nation's total is rounded once.
    #[test]
    fn it_adds_a_quarter_rounded_down_to_research_and_its_forecast() {
        let mut game = game();
        for tile in &mut game.tiles {
            tile.road = true;
            tile.river = true;
        }
        for city in &mut game.cities {
            city.size = 2;
        }
        game.reconcile_city_workers();
        game.players[HUMAN].rates = [100, 0, 0];
        let base = game.research_rate_view(HUMAN);
        assert!(base > 0);
        game.players[HUMAN].leadership.age_of_science_ends = Some(game.turn + 5);
        assert_eq!(game.with_age_of_science(HUMAN, 37), 46);
        assert_eq!(game.with_age_of_science(1, 37), 37, "only its own nation");
        assert_eq!(game.research_rate_view(HUMAN), base * 5 / 4);
        assert_eq!(
            game.ai_projected_budget_at_rates(HUMAN, [100, 0, 0]).1,
            base * 5 / 4
        );
        let raw: i32 = game
            .cities_owned_by(HUMAN)
            .map(|city| game.city_forecast(city).science)
            .sum();
        assert_eq!(raw, base, "a city's own output is untouched");
        game.finish_player_national_activities(HUMAN, 37);
        assert_eq!(game.players[HUMAN].last_science, 46);
    }
}
