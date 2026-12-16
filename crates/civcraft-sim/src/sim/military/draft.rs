//! Civ III's draft: with Nationalism a large city gives up a citizen for a
//! conscript, and resents it for a while.

use crate::rules::native::LABOR_RULES;
use crate::sim::CityId;
use crate::sim::{City, Government, Production, Simulation, Tech, UnitKind};

/// A smaller city has no one to spare: Civilopedia.txt lines 657-658.
const MIN_SIZE: i32 = LABOR_RULES.draft_minimum_size;
/// Turns each drafted citizen adds to the city's resentment: RULE
/// `draftTurnPenalty`.
const RESENTMENT_TURNS: i32 = LABOR_RULES.draft_turn_penalty;
/// The units conquests.biq PRTO lets a city draft.
const DRAFTEES: [UnitKind; 11] = [
    UnitKind::Spearman,
    UnitKind::NumidianMercenary,
    UnitKind::Pikeman,
    UnitKind::SwissMercenary,
    UnitKind::MedievalInfantry,
    UnitKind::Musketman,
    UnitKind::Rifleman,
    UnitKind::Infantry,
    UnitKind::Guerilla,
    UnitKind::TOWInfantry,
    UnitKind::MechInfantry,
];
/// How near an enemy must be for a computer player to call people up.
const AI_THREAT_STEPS: i32 = 3;

/// Citizens one city may give up in a turn: `conquests.biq` GOVT
/// `draftLimit` from the native government table (Anarchy 0, Republic and
/// Democracy 1, every other government 2, Communism included); Conquests
/// Civilopedia `GCON_Draft`, Civilopedia.txt lines 653-655.
fn draft_limit(government: Government) -> usize {
    crate::rules::native::governments()
        .governments
        .get(government.index())
        .map_or(0, |record| record.draft_limit.max(0) as usize)
}

impl City {
    /// Citizens unhappy over the draft now.
    pub(in crate::sim) fn draft_unhappy(&self) -> i32 {
        Self::resentful_citizens(self.draft_turns, RESENTMENT_TURNS)
    }

    /// Gives a city from an older save, where every draft was resented for
    /// its own 20 turns, one timer with the turns those drafts had left.
    pub(in crate::sim) fn join_draft_timers(&mut self, turn: i32) {
        self.draft_turns = self
            .drafts
            .iter()
            .map(|&drafted| (RESENTMENT_TURNS - (turn - drafted)).clamp(0, RESENTMENT_TURNS))
            .sum();
    }

    /// A conqueror inherits half the anger over the draft and forced labor.
    pub(in crate::sim) fn halve_resentment(&mut self) {
        self.draft_turns /= 2;
        self.whip_turns /= 2;
    }
}

impl Simulation {
    /// Whether `city` may draft now (`0x4bbdb0`): not in disorder, with no
    /// resister and with a citizen of its owner's own people.
    pub fn can_draft(&self, city: &City) -> bool {
        let taken = city.drafts.iter().filter(|&&turn| turn == self.turn);
        self.has_tech(city.owner, Tech::NATIONALISM)
            && city.size >= MIN_SIZE
            && taken.count() < draft_limit(self.players[city.owner].government)
            && city.resisting() == 0
            && city.domestic_citizens() > 0
            && self.draftee(city).is_some()
            && !self.city_forecast(city).disorder
    }

    /// Whom `city` would draft (`0x436840`): the best defender it can build
    /// among the draft's units, the cheapest of equals.
    fn draftee(&self, city: &City) -> Option<UnitKind> {
        DRAFTEES
            .into_iter()
            .filter(|&kind| self.can_produce(city, Production::Unit(kind)))
            .min_by_key(|&kind| {
                let cost = self.production_cost(city.owner, Production::Unit(kind));
                (std::cmp::Reverse(kind.stats().defense), cost)
            })
    }

    /// Citizens upset for now, by propaganda, the draft, or pop-rushing.
    pub(in crate::sim) fn temporarily_unhappy(&self, city: &City) -> i32 {
        city.confused_citizens + city.draft_unhappy() + city.whip_unhappy()
    }

    pub(in crate::sim) fn draft(&mut self, owner: usize, city_id: CityId) -> bool {
        let Some(index) = self.city_index_by_id(city_id) else {
            return false;
        };
        let city = &self.cities[index];
        if city.owner != owner || !self.can_draft(city) {
            return false;
        }
        let Some(kind) = self.draftee(city) else {
            return false;
        };
        let (x, y, turn) = (city.x, city.y, self.turn);
        self.reduce_city_population_of(index, Some(owner));
        let city = &mut self.cities[index];
        city.drafts.retain(|&known| known == turn);
        city.drafts.push(turn);
        city.draft_turns += RESENTMENT_TURNS;
        let id = self.spawn_conscript(owner, kind, x, y);
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
            unit.home_city = Some(city_id);
            unit.moves_left = 0;
        }
        self.invalidate_stable_city_advice_for_owner(owner);
        true
    }

    /// A computer player drafts where an enemy is close.
    pub(in crate::sim) fn draft_ai_defenders(&mut self, owner: usize) {
        let threatened: Vec<CityId> = self
            .cities
            .iter()
            .filter(|city| city.owner == owner && self.can_draft(city))
            .filter(|city| {
                self.units.iter().any(|unit| {
                    unit.owner != owner
                        && unit.kind.stats().attack > 0
                        && self.at_war(owner, unit.owner)
                        && self.map_wrap.step_distance(unit.x, unit.y, city.x, city.y)
                            <= AI_THREAT_STEPS
                })
            })
            .map(|city| city.id)
            .collect();
        for city in threatened {
            self.draft(owner, city);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::CityId;
    use crate::sim::diplomacy::war_planning_game;
    use crate::sim::{Building, Command, HUMAN};

    fn game(size: i32) -> (Simulation, CityId) {
        let mut game = war_planning_game();
        game.players[HUMAN].known.push(Tech::NATIONALISM);
        game.players[HUMAN].government = Government::DESPOTISM;
        let city = game.cities.iter_mut().find(|c| c.owner == HUMAN).unwrap();
        city.size = size;
        // Calm enough that no draft is stopped by disorder.
        city.buildings.extend([
            Building::TEMPLE,
            Building::COLOSSEUM,
            Building::CATHEDRAL,
            Building::SISTINE_CHAPEL,
            Building::SHAKESPEARES_THEATER,
        ]);
        let id = city.id;
        (game, id)
    }

    #[test]
    fn drafting_turns_a_citizen_into_a_conscript() {
        let (mut game, id) = game(9);
        let units = game.units.len();
        let unhappy = |game: &Simulation| game.temporarily_unhappy(game.city_by_id(id).unwrap());
        assert!(game.apply(Command::Draft(id)));
        assert_eq!(game.city_by_id(id).unwrap().size, 8);
        let unit = &game.units[units];
        assert_eq!((unit.owner, unit.veteran, unit.moves_left), (HUMAN, 0, 0));
        assert_eq!(unit.kind, UnitKind::Rifleman);
        assert_eq!(unit.hp, unit.max_hit_points(), "a Conscript's full health");
        assert_eq!(unhappy(&game), 1);

        assert!(game.apply(Command::Draft(id)), "two under Despotism");
        assert!(!game.apply(Command::Draft(id)), "city is down to size 7");
        assert_eq!(unhappy(&game), 2);

        // One timer: the two faces fade one after the other.
        let index = game.city_index_by_id(id).unwrap();
        assert_eq!(game.cities[index].draft_turns, 40);
        for (turns, faces) in [(21, 2), (20, 1), (1, 1), (0, 0)] {
            game.cities[index].draft_turns = turns;
            assert_eq!(unhappy(&game), faces, "{turns} turns left");
        }
    }

    #[test]
    fn older_drafts_join_one_timer_with_the_turns_they_had_left() {
        let (mut game, id) = game(9);
        let city = game.cities.iter_mut().find(|c| c.id == id).unwrap();
        city.drafts = vec![5, 5, 12, 30];
        city.join_draft_timers(30);
        assert_eq!(city.draft_turns, 2 + 20);
        assert_eq!(city.draft_unhappy(), 2);
    }

    #[test]
    fn the_draft_needs_nationalism_a_large_city_and_a_government() {
        let (mut game, id) = game(6);
        assert!(!game.apply(Command::Draft(id)), "too small");
        game.cities.iter_mut().find(|c| c.id == id).unwrap().size = 12;
        game.players[HUMAN].government = Government::during_revolution();
        assert!(!game.apply(Command::Draft(id)), "anarchy");
        game.players[HUMAN].government = Government::REPUBLIC;
        assert!(game.apply(Command::Draft(id)));
        assert!(!game.apply(Command::Draft(id)), "one under a Republic");
        game.players[HUMAN].known.clear();
        game.turn += 1;
        assert!(!game.apply(Command::Draft(id)), "no Nationalism");
    }

    #[test]
    fn disorder_resisters_and_a_foreign_people_stop_the_draft() {
        let (mut game, id) = game(9);
        let index = game.city_index_by_id(id).unwrap();
        assert!(game.can_draft(&game.cities[index]));
        let calm = game.cities[index].clone();
        game.cities[index].resisters = vec![(1, 1)];
        game.cities[index].foreign_citizens = vec![(1, 1)];
        assert!(!game.can_draft(&game.cities[index]), "resisters");
        game.cities[index].resisters.clear();
        assert!(game.can_draft(&game.cities[index]));
        game.cities[index].foreign_citizens = vec![(1, 9)];
        assert!(!game.can_draft(&game.cities[index]), "no one of ours");
        game.cities[index] = calm;
        game.cities[index].buildings.clear();
        assert!(game.city_forecast(&game.cities[index]).disorder);
        assert!(!game.can_draft(&game.cities[index]), "disorder");
    }

    /// Defense first, then cost: a Rifleman (6) goes before a Spearman (2);
    /// with neither technology there is no one to draft.
    #[test]
    fn the_draft_takes_the_best_defender_the_city_can_build() {
        let (mut game, id) = game(12);
        let index = game.city_index_by_id(id).unwrap();
        let mut draftee = |known: &[Tech]| {
            game.players[HUMAN].known = known.to_vec();
            game.draftee(&game.cities[index])
        };
        assert_eq!(draftee(&[]), None);
        assert_eq!(draftee(&[Tech::BRONZE_WORKING]), Some(UnitKind::Spearman));
        let nationalism = [Tech::BRONZE_WORKING, Tech::NATIONALISM];
        assert_eq!(draftee(&nationalism), Some(UnitKind::Rifleman));
        game.players[HUMAN].known = vec![Tech::NATIONALISM];
        assert!(game.can_draft(&game.cities[index]));
    }

    /// Communism drafts two citizens per turn, like Despotism, Monarchy,
    /// Fascism and Feudalism: `conquests.biq` GOVT Communism `draftLimit` = 2;
    /// Civilopedia.txt line 655.
    #[test]
    fn communism_drafts_two_citizens_a_turn() {
        let (mut game, id) = game(12);
        game.players[HUMAN].government = Government::COMMUNISM;
        assert!(game.apply(Command::Draft(id)));
        assert!(game.apply(Command::Draft(id)));
        assert!(!game.apply(Command::Draft(id)), "two under Communism");
        for government in [
            Government::DESPOTISM,
            Government::MONARCHY,
            Government::COMMUNISM,
            Government::FASCISM,
            Government::FEUDALISM,
        ] {
            assert_eq!(draft_limit(government), 2, "{government:?}");
        }
    }

    /// Every government's draft limit, in catalog order, as GOVT `draftLimit`
    /// gives it (Civilopedia.txt lines 653-655).
    #[test]
    fn draft_limits_follow_the_government_table() {
        let limits: Vec<usize> = Government::all().map(draft_limit).collect();
        assert_eq!(limits, [0, 2, 2, 2, 1, 1, 2, 2]);
        assert_eq!((MIN_SIZE, RESENTMENT_TURNS), (7, 20));
    }
}
