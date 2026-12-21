//! A periodic strategic review can afford to read the victory screen in
//! full. The lighter `victory_progress` remains available for every turn.

use super::{CityId, SeatView, VictoryProgress};
use crate::sim::spaceship::SPACE_PART_PROJECTS;

/// Whether the published construction project completes part of a ship.
pub fn spaceship_component(building: crate::sim::Building) -> bool {
    crate::sim::buildings::spaceship_part(building).is_some()
}

/// The United Nations, if diplomatic victory is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Election {
    Unbuilt,
    Ours,
    Other,
}

/// The single-city culture race. No unseen rival city's ID or location
/// is exposed. Even the nation is identified only after contact.
#[derive(Clone, Copy, Debug, Default)]
pub struct CityRace {
    pub city: Option<CityId>,
    pub ours: i64,
    pub rival: Option<usize>,
    pub theirs: i64,
    pub target: i64,
}

/// Public standings and enabled conditions, stripped of the histograph.
/// Each optional race is absent when disabled. The score tiebreaker always
/// applies at the turn limit, even when conquest is disabled.
#[derive(Clone, Copy, Debug, Default)]
pub struct VictoryRaces {
    pub progress: VictoryProgress,
    pub conquest: bool,
    pub rivals_alive: usize,
    /// Best-scoring living rival, if met, and next rival's score.
    pub score_leader: Option<usize>,
    pub next_score: i64,
    pub cities: Option<CityRace>,
    /// Highest rival percentages, possibly held by *different* nations.
    pub rival_shares: Option<(i64, i64)>,
    /// Completed components (us, greatest rival, total required).
    pub space: Option<(i64, i64, i64)>,
    /// Our unbuilt components at current prices before shields in progress.
    /// Zero if the space race is disabled or our ship is complete.
    pub component_shields: i64,
    pub election: Option<Election>,
}

impl SeatView<'_> {
    /// A completed ship can be launched between strategy reviews.
    pub fn can_launch_spaceship(&self) -> bool {
        self.sim
            .victory_enabled(crate::rules::engine_rules::VictoryCondition::SpaceRace)
            && self.sim.space_race.ship(self.seat).complete()
    }

    /// The same figures a player reads, including the public leader of
    /// each named race. Do not tie anonymous rival maxima to any nation.
    pub fn victory_races(&self) -> VictoryRaces {
        let _profile = self.profile();
        let sim = self.sim;
        use crate::rules::engine_rules::VictoryCondition::{Diplomatic, SpaceRace};
        // Use the same rule queries as the public standings screen. A
        // headless game need not compile the client or clone the history.
        let progress = self.victory_progress();
        let met = self.rivals_met();
        let mut rivals = sim.score_standings();
        // Liveness itself can require a city/unit scan. Do it once per
        // nation, never again while looking at each city's culture.
        rivals.retain(|&(owner, _)| owner != self.seat && sim.player_alive(owner));
        let score_leader = rivals
            .first()
            .map(|&(id, _)| id)
            .filter(|id| met.contains(id));
        let next_score = rivals.get(1).map_or(0, |&(_, score)| i64::from(score));
        let cities = progress.culture.map(|_| {
            let ours = sim
                .cities_owned_by(self.seat)
                .max_by_key(|city| sim.city_culture_score(city));
            let theirs = sim
                .cities
                .iter()
                .filter(|city| rivals.iter().any(|&(owner, _)| owner == city.owner))
                .max_by_key(|city| sim.city_culture_score(city));
            CityRace {
                city: ours.map(|city| city.id),
                ours: ours.map_or(0, |city| sim.city_culture_score(city)),
                rival: theirs.map(|city| city.owner).filter(|id| met.contains(id)),
                theirs: theirs.map_or(0, |city| sim.city_culture_score(city)),
                target: crate::sim::culture::CULTURE_VICTORY_CITY_POINTS,
            }
        });
        VictoryRaces {
            progress,
            conquest: sim.game_rules.victories.conquest && sim.vassal_master(self.seat).is_none(),
            rivals_alive: rivals.len(),
            score_leader,
            next_score,
            cities,
            rival_shares: progress.domination.map(|_| {
                rivals
                    .iter()
                    .map(|&(other, _)| sim.world_shares(other))
                    .fold((0, 0), |(area, pop), (land, people)| {
                        (area.max(land), pop.max(people))
                    })
            }),
            space: sim.victory_enabled(SpaceRace).then(|| {
                let built = |owner| sim.space_race.ship(owner).parts_built() as i64;
                (
                    built(self.seat),
                    rivals
                        .iter()
                        .map(|&(other, _)| built(other))
                        .max()
                        .unwrap_or(0),
                    SPACE_PART_PROJECTS.len() as i64,
                )
            }),
            component_shields: if sim.victory_enabled(SpaceRace) {
                SPACE_PART_PROJECTS
                    .iter()
                    .zip(sim.space_race.ship(self.seat).built)
                    .filter(|(_, built)| *built == 0)
                    .map(|(&(building, _), _)| i64::from(self.building_shields(building)))
                    .sum()
            } else {
                0
            },
            election: sim
                .victory_enabled(Diplomatic)
                .then(|| match sim.united_nations_owner() {
                    None => Election::Unbuilt,
                    Some(owner) if owner == self.seat => Election::Ours,
                    Some(_) => Election::Other,
                }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{AGENT, RIVAL, fogged_world};
    use super::*;
    use crate::sim::{Building, HUMAN, Pact};

    #[test]
    fn races_match_the_public_screen_but_only_name_a_contact() {
        let mut sim = fogged_world();
        for (owner, x) in [(HUMAN, 4), (AGENT, 20), (RIVAL, 36)] {
            sim.create_city(owner, x, 10);
        }
        sim.players[RIVAL].name = "Rome".into();
        sim.diplomacy.relations.clear();
        let city = sim.cities.iter().find(|c| c.owner == RIVAL).unwrap().id;
        sim.stage_city_culture(city, 12_000);
        sim.record_turn_score();
        sim.nation_scores[RIVAL].totals[0] = 10_000;
        sim.space_race.add_part(RIVAL, 0);
        let view = SeatView::new(&sim, AGENT);
        let races = view.victory_races();
        let screen = sim.standings_view(AGENT);
        assert_eq!(races.progress.scores, view.victory_progress().scores);
        assert_eq!(races.rivals_alive, screen.rivals_alive);
        assert_eq!(
            races.progress.domination,
            view.victory_progress().domination
        );
        assert_eq!(races.progress.culture, view.victory_progress().culture);
        assert_eq!(races.score_leader, None);
        assert_eq!(races.cities.unwrap().rival, None);
        assert_eq!(
            races.cities.unwrap().theirs,
            screen.culture.unwrap().rival_city.unwrap().culture
        );
        assert_eq!(races.space.unwrap().1, 1);
        assert!(!view.can_launch_spaceship());
        assert!(races.component_shields > 0);
        let domination = screen.domination.unwrap();
        assert_eq!(
            races.rival_shares,
            Some((domination.area.rival, domination.people.rival))
        );

        sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
        sim.cities
            .iter_mut()
            .find(|city| city.owner == AGENT)
            .unwrap()
            .buildings
            .push(Building::UNITED_NATIONS);
        for part in 0..SPACE_PART_PROJECTS.len() {
            sim.space_race.add_part(AGENT, part);
        }
        let view = SeatView::new(&sim, AGENT);
        let races = view.victory_races();
        assert_eq!(races.score_leader, Some(RIVAL));
        assert_eq!(races.cities.unwrap().rival, Some(RIVAL));
        assert_eq!(races.election, Some(Election::Ours));
        assert!(view.can_launch_spaceship());
        assert_eq!(races.component_shields, 0);
    }

    #[test]
    fn disabled_conditions_are_absent_including_conquest() {
        let mut sim = fogged_world();
        sim.create_city(AGENT, 20, 10);
        for part in 0..SPACE_PART_PROJECTS.len() {
            sim.space_race.add_part(AGENT, part);
        }
        let rules = &mut sim.game_rules.victories;
        rules.conquest = false;
        rules.diplomatic = false;
        rules.space_race = false;
        rules.domination = false;
        rules.culture = false;
        let view = SeatView::new(&sim, AGENT);
        let races = view.victory_races();
        assert!(!races.conquest && !view.can_launch_spaceship());
        assert!(races.space.is_none());
        assert!(races.election.is_none());
        assert!(races.progress.domination.is_none());
        assert!(races.progress.culture.is_none() && races.cities.is_none());
    }
}
