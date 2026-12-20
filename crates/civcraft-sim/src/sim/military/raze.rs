//! What a conqueror does with a city: keep it, or raze it and leave ruins.

use crate::rules::Genus;
use crate::sim::state::deeds::Deed;
use crate::sim::{
    BARBARIANS, Building, CaptureResponse, CityId, Simulation, UnitKind, lifecycle, notifications,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A city we have just taken and not yet decided about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureDecision {
    pub city_id: CityId,
    pub loot: i32,
    /// Whom we took it from.
    pub former: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(in crate::sim) struct Conquests {
    /// Where a city was burned, and how big it was: 0, 1 or 2.
    pub(in crate::sim) ruins: BTreeMap<(i32, i32), u8>,
    waiting: Vec<CaptureDecision>,
}

impl Conquests {
    /// Only the captures `seat` has still to decide: an imagined game's
    /// conquests (`agent_api/imagined.rs`), whose other cities are not there.
    pub(in crate::sim) fn waiting_for(&self, seat_cities: &[CityId]) -> Self {
        Self {
            ruins: BTreeMap::new(),
            waiting: self
                .waiting
                .iter()
                .copied()
                .filter(|waiting| seat_cities.contains(&waiting.city_id))
                .collect(),
        }
    }
}

pub(in crate::sim) fn ruin_size(population: i32) -> u8 {
    match population {
        ..=6 => 0,
        7..=12 => 1,
        _ => 2,
    }
}

/// Whether a computer player would rather burn a city than hold it: only a
/// small town of mostly foreigners, without a wonder, far from its capital.
fn rival_razes(size: i32, wonder: bool, foreigners: i32, distance: Option<i32>) -> bool {
    size <= 2 && !wonder && foreigners * 2 > size && distance.is_some_and(|away| away > 16)
}

impl Simulation {
    pub(crate) fn ruins_at(&self, x: i32, y: i32) -> Option<u8> {
        self.conquests.ruins.get(&(x, y)).copied()
    }

    /// Leaves the ruins of a city of `size` at `at`.
    pub(in crate::sim) fn leave_ruins(&mut self, at: (i32, i32), size: i32) {
        self.conquests.ruins.insert(at, ruin_size(size));
    }

    /// The captured city the actor (`Simulation::actor`, the viewer outside
    /// `apply_for`) is being asked about.
    pub fn capture_decision(&self) -> Option<CaptureDecision> {
        self.capture_decision_for(self.actor())
    }

    /// The captured city `seat` is being asked about: the person at the
    /// screen or an agent seat (classic seats decide at once).
    pub(in crate::sim) fn capture_decision_for(&self, seat: usize) -> Option<CaptureDecision> {
        if self.game_over.is_some() {
            return None;
        }
        self.conquests
            .waiting
            .iter()
            .copied()
            .find(|waiting| self.city_is_held_by(waiting.city_id, seat))
    }

    pub fn captured_city_view(&self, city_id: CityId) -> Option<(String, Option<String>)> {
        let city = self.city(city_id)?;
        let wonder = city
            .buildings
            .iter()
            .find(|building| building.data().genus == Genus::GreatWonder)
            .map(|building| building.data().name.to_string());
        Some((city.name.clone(), wonder))
    }

    pub(in crate::sim) fn city_is_held_by(&self, city_id: CityId, owner: usize) -> bool {
        self.city_index_by_id(city_id)
            .is_some_and(|index| self.cities[index].owner == owner)
    }

    /// Settles what becomes of a city that has just fallen to `taker`. The
    /// person at the screen is asked ([`Self::capture_decision`], answered
    /// by `Command::AnswerCapture`), and so is an agent seat during its own
    /// turn (the question waits in its view); off its turn the agent's brain
    /// is asked at once. A classic seat's brain decides at once, and any
    /// other seat (a person off screen, an inert seat) follows
    /// [`rival_razes`].
    pub(in crate::sim) fn dispose_of_captured_city(
        &mut self,
        city_id: CityId,
        taker: usize,
        former: usize,
        loot: i32,
    ) {
        // A city retaken before its last taker answered drops that question.
        self.conquests
            .waiting
            .retain(|waiting| waiting.city_id != city_id);
        if !self.city_is_held_by(city_id, taker) || taker == BARBARIANS {
            return;
        }
        if self.is_interactive_viewer(taker) || self.is_agent(taker) {
            self.conquests.waiting.push(CaptureDecision {
                city_id,
                loot,
                former,
            });
            // An agent's capture off its own turn (a queued move) is asked
            // of its brain now; one made during its turn waits for it.
            if self.is_agent(taker)
                && !self.is_agent_turn_open(taker)
                && let Some(brain) = self.brain(taker)
            {
                let response = brain.capture_response(self, taker, city_id);
                self.settle_capture(taker, city_id, response);
            }
            return;
        }
        let response = match self.brain(taker) {
            Some(brain) => brain.capture_response(self, taker, city_id),
            None => self.classic_capture_response(city_id, taker),
        };
        if response == CaptureResponse::Raze {
            self.raze_city(city_id, taker, former, loot);
        }
    }

    /// Whether the classic computer player burns `city_id`, which `taker`
    /// has just captured and holds: [`rival_razes`] for that city.
    pub(in crate::sim) fn classic_capture_response(
        &self,
        city_id: CityId,
        taker: usize,
    ) -> CaptureResponse {
        let index = self
            .city_index_by_id(city_id)
            .expect("a captured city being decided on is held");
        let city = &self.cities[index];
        let wonder = city
            .buildings
            .iter()
            .any(|building| building.data().genus == Genus::GreatWonder);
        let foreigners = city.size - city.domestic_citizens();
        let distance = self
            .cities
            .iter()
            .find(|other| other.owner == taker && other.has_building(Building::PALACE))
            .map(|capital| self.map_distance(capital.x, capital.y, city.x, city.y));
        CaptureResponse::from_raze_flag(rival_razes(city.size, wonder, foreigners, distance))
    }

    /// The actor keeps or burns the city it was asked about.
    pub(in crate::sim) fn answer_capture(&mut self, response: CaptureResponse) -> bool {
        let seat = self.actor();
        self.capture_decision_for(seat)
            .is_some_and(|decision| self.settle_capture(seat, decision.city_id, response))
    }

    /// `seat` keeps or burns `city_id`, a capture waiting for its answer.
    /// False, changing nothing, when no such question waits for `seat`.
    pub(in crate::sim) fn settle_capture(
        &mut self,
        seat: usize,
        city_id: CityId,
        response: CaptureResponse,
    ) -> bool {
        if self.game_over.is_some() || !self.city_is_held_by(city_id, seat) {
            return false;
        }
        let Some(decision) = self
            .conquests
            .waiting
            .iter()
            .copied()
            .find(|waiting| waiting.city_id == city_id)
        else {
            return false;
        };
        self.conquests
            .waiting
            .retain(|waiting| waiting.city_id != city_id);
        if response == CaptureResponse::Raze {
            self.raze_city(city_id, seat, decision.former, decision.loot);
            self.check_game_over_by(&[seat]);
        }
        true
    }

    /// Conquests' Abandon City order: the owner gives the city up. It is
    /// destroyed and leaves ruins; its people are lost and its units stay
    /// on the tile without a home. A foreign nation that was its largest group
    /// remembers it (`0x4f37d0`). A nation's last city cannot be abandoned.
    pub(in crate::sim) fn abandon_city(&mut self, owner: usize, city_id: CityId) -> bool {
        if !self.can_abandon_city(owner, city_id) {
            return false;
        }
        let Some(city) = self.city_by_id(city_id) else {
            return false;
        };
        let (x, y, size, name) = (city.x, city.y, city.size, city.name.clone());
        let natives = city.domestic_citizens();
        let largest = city
            .foreign_citizens
            .iter()
            .copied()
            .filter(|&(_, count)| count > natives)
            .max_by_key(|&(nation, count)| (count, std::cmp::Reverse(nation)));
        if let Some((nation, _)) = largest {
            self.diplomacy.remember(nation, owner, Deed::RazedCity);
        }
        self.remove_city_because(city_id, lifecycle::CityRemoval::Abandoned, Some(owner));
        self.conquests.ruins.insert((x, y), ruin_size(size));
        self.refresh_visibility();
        if self.is_viewer(owner) {
            self.add_event(format!("{name} was abandoned."));
        }
        true
    }

    /// Whether `owner` may abandon `city_id`: its own, and not its last.
    pub(crate) fn can_abandon_city(&self, owner: usize, city_id: CityId) -> bool {
        self.city_by_id(city_id)
            .is_some_and(|city| city.owner == owner)
            && self
                .cities
                .iter()
                .filter(|city| city.owner == owner)
                .count()
                > 1
    }

    /// Burns a city its holder has taken: its people are marched off as
    /// Workers, and its former owner remembers it (`0x56f656`).
    fn raze_city(&mut self, city_id: CityId, razer: usize, former: usize, loot: i32) {
        let Some(index) = self.city_index_by_id(city_id) else {
            return;
        };
        let city = &self.cities[index];
        let wonder = city
            .buildings
            .iter()
            .copied()
            .find(|building| building.data().genus == Genus::GreatWonder);
        let (x, y, size, name) = (city.x, city.y, city.size, city.name.clone());
        let mut people: Vec<usize> = city
            .foreign_citizens
            .iter()
            .flat_map(|&(nation, count)| std::iter::repeat_n(nation, count.max(0) as usize))
            .collect();
        people.resize(size.max(0) as usize, razer);
        self.remove_city_because(city_id, lifecycle::CityRemoval::Conquest, Some(razer));
        self.conquests.ruins.insert((x, y), ruin_size(size));
        for nationality in people {
            let id = self.spawn_unit(razer, UnitKind::Worker, x, y);
            if let Some(worker) = self.units.iter_mut().find(|unit| unit.id == id) {
                worker.nationality = nationality;
                worker.moves_left = 0;
            }
        }
        self.diplomacy.remember(former, razer, Deed::RazedCity);
        self.refresh_visibility();
        // The city's former owner is told of the burning, so it no longer
        // remembers a city there, even out of sight.
        self.witness_site(former, x, y);
        if self.is_viewer(former) && !self.is_viewer(razer) {
            self.add_contextual_notification(
                format!("{} burned {name} to the ground.", self.players[razer].name),
                notifications::NotificationCategory::City,
                notifications::NotificationPriority::Important,
                None,
                None,
            );
            let mut values = vec![
                ("$CITY1", name),
                ("$CIVNOUN2", self.civilization_noun(razer)),
                ("$NUM0", loot.to_string()),
            ];
            let tag = if let Some(wonder) = wonder {
                values.push(("$WONDER3", wonder.data().name.to_owned()));
                "CITY_RAZED_WITH_WONDER"
            } else {
                "THEY_RAZE_CITY_GOLD"
            };
            self.in_script_words(tag, &values);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::{AgentId, Command, ControlMode, Pact};

    /// A size-`size` rival city just captured by us.
    fn captured(size: i32) -> (Simulation, CityId) {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(1, 10, 24);
        game.create_city(1, 20, 24);
        game.create_city(HUMAN, 30, 24);
        game.cities[1].size = size;
        let id = game.cities[1].id;
        game.sign_pact(HUMAN, 1, Pact::War);
        let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        game.capture_city_if_needed(attacker, 20, 24);
        (game, id)
    }

    fn workers(game: &Simulation) -> usize {
        game.units
            .iter()
            .filter(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Worker)
            .count()
    }

    #[test]
    fn capture_responses_preserve_the_public_raze_flag() {
        for (response, flag) in [
            (CaptureResponse::Keep, false),
            (CaptureResponse::Raze, true),
        ] {
            assert!(
                matches!(Command::answer_capture(response), Command::AnswerCapture(value) if value == flag)
            );
            assert_eq!(CaptureResponse::from_raze_flag(flag), response);
        }
    }

    #[test]
    fn we_are_asked_about_a_city_we_capture_and_may_keep_it() {
        let (mut game, id) = captured(6);
        let decision = game.capture_decision().unwrap();
        assert_eq!(decision.city_id, id);
        assert!(game.apply(Command::answer_capture(CaptureResponse::Keep)));
        assert!(game.capture_decision().is_none());
        assert!(game.city_index_by_id(id).is_some());
        assert!(game.ruins_at(20, 24).is_none());
    }

    #[test]
    fn razing_leaves_ruins_and_gives_a_worker_for_each_citizen() {
        let (mut game, id) = captured(8);
        let left = game.cities[game.city_index_by_id(id).unwrap()].size;
        assert!(game.apply(Command::answer_capture(CaptureResponse::Raze)));
        assert!(game.city_index_by_id(id).is_none());
        assert_eq!(workers(&game), left as usize);
        assert_eq!(game.ruins_at(20, 24), Some(1));
        assert_eq!(game.diplomacy.record(1, HUMAN)[Deed::RazedCity], 1);
        assert_eq!(game.diplomacy.record(2, HUMAN)[Deed::RazedCity], 0);
        assert!(!game.apply(Command::AnswerCapture(true)));
    }

    #[test]
    fn a_size_one_city_burns_unasked() {
        let (game, id) = captured(1);
        assert!(game.city_index_by_id(id).is_none());
        assert!(game.capture_decision().is_none());
        assert_eq!(game.ruins_at(20, 24), Some(0));
    }

    #[test]
    fn a_new_city_clears_the_ruins() {
        let (mut game, _) = captured(1);
        game.units.clear();
        game.create_city(HUMAN, 20, 24);
        assert!(game.ruins_at(20, 24).is_none());
    }

    #[test]
    fn ruins_and_the_open_question_survive_a_save() {
        let (mut game, id) = captured(6);
        game.conquests.ruins.insert((3, 5), 2);
        game.reconcile_city_workers();
        let path = std::env::temp_dir().join(format!("civcraft-raze-{}", std::process::id()));
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.capture_decision().unwrap().city_id, id);
        assert_eq!(loaded.ruins_at(3, 5), Some(2));
    }

    #[test]
    fn the_burned_city_message_goes_to_whoever_just_lost_it() {
        let (mut game, id) = captured(6);
        // Its people are ours by birth, but we are the ones burning it.
        let index = game.city_index_by_id(id).unwrap();
        game.cities[index].foreign_citizens = vec![(HUMAN, game.cities[index].size)];
        assert!(game.apply(Command::AnswerCapture(true)));
        assert!(!told_of_a_burning(&game));

        // A rival burns a city taken from us, whatever its people were.
        let (mut game, id) = captured(6);
        game.raze_city(id, 1, HUMAN, 0);
        assert!(told_of_a_burning(&game));
    }

    fn told_of_a_burning(game: &Simulation) -> bool {
        game.notifications
            .iter()
            .any(|notice| notice.text.contains("to the ground"))
    }

    #[test]
    fn the_screenshot_fixture_leaves_a_capture_to_decide() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        crate::sim::ui_review::ReviewFixture(&mut game).captured_city();
        assert!(game.capture_decision().is_some());
    }

    /// A size-`size` city of seat 2, far from seat 1's capital and peopled by
    /// seat 2, just captured by seat 1 with the given control (an agent seat
    /// during its own turn, so the question waits); and its tile.
    fn taken_by_seat_one(control: ControlMode, size: i32) -> (Simulation, CityId, (i32, i32)) {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.players[1].control = control;
        game.create_city(1, 10, 4);
        game.cities[0].buildings.push(Building::PALACE);
        let (x, y) = (10, 44);
        assert!(game.map_distance(10, 4, x, y) > 16);
        game.create_city(2, x, y);
        let index = game.cities.len() - 1;
        game.cities[index].size = size;
        game.cities[index].foreign_citizens = vec![(2, size)];
        let id = game.cities[index].id;
        game.sign_pact(1, 2, Pact::War);
        let attacker = game.spawn_unit(1, UnitKind::Warrior, x, y);
        if matches!(control, ControlMode::Agent(_)) {
            game.agent_turn = Some(1);
        }
        game.capture_city_if_needed(attacker, x, y);
        game.agent_turn = None;
        (game, id, (x, y))
    }

    #[test]
    fn an_agent_capture_waits_for_the_agent() {
        let (mut game, id, (x, y)) = taken_by_seat_one(ControlMode::Agent(AgentId(1)), 2);
        assert!(game.city_is_held_by(id, 1), "held, not burned by the rule");
        assert!(
            game.capture_decision().is_none(),
            "not the viewer's question"
        );
        game.acting_seat = Some(1);
        assert_eq!(game.capture_decision().map(|d| d.city_id), Some(id));
        game.acting_seat = None;
        assert!(!game.apply(Command::AnswerCapture(true)));
        assert!(game.city_is_held_by(id, 1));

        assert!(game.apply_for(1, Command::AnswerCapture(true)));
        assert!(game.city_by_id(id).is_none());
        assert!(game.ruins_at(x, y).is_some());
        game.acting_seat = Some(1);
        assert!(game.capture_decision().is_none());
    }

    #[test]
    fn an_agent_may_keep_its_capture() {
        let (mut game, id, _) = taken_by_seat_one(ControlMode::Agent(AgentId(1)), 6);
        assert!(game.apply_for(1, Command::AnswerCapture(false)));
        assert!(game.city_is_held_by(id, 1));
        assert!(!game.apply_for(1, Command::AnswerCapture(false)));
    }

    /// A city retaken before its last taker answered asks only the new
    /// taker, about its own capture.
    #[test]
    fn a_retaken_city_drops_the_earlier_takers_question() {
        let (mut game, id, (x, y)) = taken_by_seat_one(ControlMode::Agent(AgentId(1)), 6);
        assert_eq!(game.capture_decision_for(1).map(|d| d.former), Some(2));
        game.create_city(HUMAN, 30, 24);
        game.units.retain(|unit| unit.owner != 1);
        game.sign_pact(HUMAN, 1, Pact::War);
        let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        game.capture_city_if_needed(attacker, x, y);
        assert!(game.city_is_held_by(id, HUMAN));
        assert_eq!(game.conquests.waiting.len(), 1);
        let decision = game.capture_decision().expect("the viewer is asked");
        assert_eq!((decision.city_id, decision.former), (id, 1));
        assert!(game.capture_decision_for(1).is_none());
    }

    /// The classic player still decides on the spot by [`rival_razes`].
    #[test]
    fn a_classic_taker_burns_a_small_far_foreign_town_unasked() {
        let (mut game, id, _) = taken_by_seat_one(ControlMode::Ai, 2);
        assert!(game.city_by_id(id).is_none());
        game.acting_seat = Some(1);
        assert!(game.capture_decision().is_none());

        let (game, id, _) = taken_by_seat_one(ControlMode::Ai, 6);
        assert!(game.city_is_held_by(id, 1));
    }

    #[test]
    fn a_rival_burns_only_a_small_foreign_far_off_town() {
        assert!(rival_razes(2, false, 2, Some(20)));
        assert!(!rival_razes(3, false, 3, Some(20)));
        assert!(!rival_razes(2, true, 2, Some(20)));
        assert!(!rival_razes(2, false, 1, Some(20)));
        assert!(!rival_razes(2, false, 2, Some(16)));
        assert!(!rival_razes(2, false, 2, None));
    }

    #[test]
    fn an_abandoned_city_leaves_ruins_but_the_last_city_stays() {
        let mut game = crate::sim::Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 10);
        let first = game.cities.last().unwrap().id;
        game.create_city(HUMAN, 20, 20);
        let second = game.cities.last().unwrap().id;
        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);

        assert!(!game.abandon_city(1, first));
        assert!(game.abandon_city(HUMAN, first));
        assert!(game.city_by_id(first).is_none());
        assert!(game.conquests.ruins.contains_key(&(10, 10)));
        assert!(game.unit_by_id(warrior).is_some());
        assert!(!game.abandon_city(HUMAN, second));
        assert!(game.city_by_id(second).is_some());
    }

    /// A size-`size` city of ours, far from anything else we can see with,
    /// just captured by seat 1 (which decides nothing about it).
    fn ours_taken_out_of_sight(size: i32) -> (Simulation, CityId) {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.players[1].control = ControlMode::Inert;
        game.create_city(1, 10, 4);
        game.cities[0].buildings.push(Building::PALACE);
        game.create_city(HUMAN, 30, 4);
        game.create_city(HUMAN, 10, 44);
        let index = game.cities.len() - 1;
        game.cities[index].size = size;
        let id = game.cities[index].id;
        game.refresh_visibility();
        game.sign_pact(HUMAN, 1, Pact::War);
        let attacker = game.spawn_unit(1, UnitKind::Warrior, 10, 44);
        game.capture_city_if_needed(attacker, 10, 44);
        assert!(!game.viewer_sees_at(10, 44));
        (game, id)
    }

    fn drawn_owner(game: &Simulation, id: CityId) -> Option<usize> {
        let views = game.rendered_city_views();
        views.iter().find(|city| city.id == id).map(|c| c.owner)
    }

    #[test]
    fn a_city_lost_out_of_sight_is_drawn_as_its_takers() {
        let (game, id) = ours_taken_out_of_sight(8);
        assert!(game.city_is_held_by(id, 1));
        assert_eq!(drawn_owner(&game, id), Some(1));
        assert_eq!(game.observed_city_owner(HUMAN, 10, 44), Some(1));
        let views = game.rendered_city_views();
        let city = views.iter().find(|city| city.id == id).unwrap();
        assert!(city.growth.is_none() && city.production.is_none());
    }

    #[test]
    fn what_happens_to_a_lost_city_later_stays_unseen() {
        let (mut game, id) = ours_taken_out_of_sight(8);
        let index = game.city_index_by_id(id).unwrap();
        let size = game.cities[index].size;
        game.cities[index].size += 3;
        game.refresh_visibility();
        let views = game.rendered_city_views();
        assert_eq!(views.iter().find(|c| c.id == id).unwrap().size, size);
    }

    #[test]
    fn a_lost_city_burned_out_of_sight_is_no_longer_drawn() {
        let (mut game, id) = ours_taken_out_of_sight(8);
        game.raze_city(id, 1, HUMAN, 0);
        assert!(!game.viewer_sees_at(10, 44));
        assert_eq!(drawn_owner(&game, id), None);
        assert_eq!(game.observed_city_owner(HUMAN, 10, 44), None);
        assert!(game.render_tile_view(10, 44).ruins.is_some());
    }

    #[test]
    fn a_size_one_city_lost_out_of_sight_is_no_longer_drawn() {
        let (game, id) = ours_taken_out_of_sight(1);
        assert_eq!(drawn_owner(&game, id), None);
        assert!(game.render_tile_view(10, 44).ruins.is_some());
    }
}
