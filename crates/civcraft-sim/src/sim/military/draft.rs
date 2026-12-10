//! Civ III's draft: with Nationalism a large city gives up a citizen for a
//! conscript, and resents it for a while.

use crate::rules::native::LABOR_RULES;
use crate::sim::{City, Government, Production, Simulation, Tech, UnitKind};

/// A smaller city has no one to spare: Civilopedia.txt lines 657-658.
const MIN_SIZE: i32 = LABOR_RULES.draft_minimum_size;
/// Turns a drafted citizen is missed: RULE `draftTurnPenalty`.
const RESENTMENT_TURNS: i32 = LABOR_RULES.draft_turn_penalty;
/// Turns a citizen sacrificed by forced labor is missed: RULE
/// `turnPenaltyForWhip`.
const WHIP_RESENTMENT_TURNS: i32 = LABOR_RULES.turn_penalty_for_whip;
/// Best first, as the Civilopedia lists the draft's units.
const DRAFTEES: [UnitKind; 5] = [
    UnitKind::Infantry,
    UnitKind::Rifleman,
    UnitKind::Musketman,
    UnitKind::Pikeman,
    UnitKind::Spearman,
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

impl Simulation {
    pub fn can_draft(&self, city: &City) -> bool {
        let taken = city.drafts.iter().filter(|&&turn| turn == self.turn);
        self.has_tech(city.owner, Tech::NATIONALISM)
            && city.size >= MIN_SIZE
            && taken.count() < draft_limit(self.players[city.owner].government)
    }

    /// Citizens upset for now, by propaganda, the draft, or pop-rushing.
    pub(in crate::sim) fn temporarily_unhappy(&self, city: &City) -> i32 {
        let drafted = city
            .drafts
            .iter()
            .filter(|&&turn| self.turn - turn < RESENTMENT_TURNS)
            .count() as i32;
        let pop_rushed = city
            .pop_rushes
            .iter()
            .filter(|&&turn| self.turn - turn < WHIP_RESENTMENT_TURNS)
            .count() as i32;
        (city.confused_citizens + drafted + pop_rushed).clamp(0, city.size)
    }

    pub(in crate::sim) fn draft(&mut self, owner: usize, city_id: u32) -> bool {
        let Some(index) = self.city_index_by_id(city_id) else {
            return false;
        };
        let city = &self.cities[index];
        if city.owner != owner || !self.can_draft(city) {
            return false;
        }
        let kind = DRAFTEES
            .into_iter()
            .find(|&kind| self.can_produce(city, Production::Unit(kind)))
            .unwrap_or(UnitKind::Spearman);
        let (x, y, turn) = (city.x, city.y, self.turn);
        self.reduce_city_population(index);
        let drafts = &mut self.cities[index].drafts;
        drafts.retain(|&known| turn - known < RESENTMENT_TURNS);
        drafts.push(turn);
        let id = self.spawn_unit(owner, kind, x, y);
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
            unit.home_city = Some(city_id);
            unit.moves_left = 0;
            unit.set_experience_rank(0);
            unit.hp = unit.hp.min(unit.max_hit_points());
        }
        self.invalidate_stable_city_advice_for_owner(owner);
        true
    }

    /// A computer player drafts where an enemy is close.
    pub(in crate::sim) fn draft_ai_defenders(&mut self, owner: usize) {
        let threatened: Vec<u32> = self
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
    use crate::sim::{Command, HUMAN};

    fn game(size: i32) -> (Simulation, u32) {
        let mut game = war_planning_game();
        game.players[HUMAN].known.push(Tech::NATIONALISM);
        game.players[HUMAN].government = Government::DESPOTISM;
        let city = game.cities.iter_mut().find(|c| c.owner == HUMAN).unwrap();
        city.size = size;
        let id = city.id;
        (game, id)
    }

    #[test]
    fn drafting_turns_a_citizen_into_a_conscript() {
        let (mut game, id) = game(9);
        let units = game.units.len();
        let unhappy = |game: &Simulation| game.temporarily_unhappy(game.city_by_id(id).unwrap());
        assert!(game.apply(Command::Draft(CityId::new(id))));
        assert_eq!(game.city_by_id(id).unwrap().size, 8);
        let unit = &game.units[units];
        assert_eq!((unit.owner, unit.veteran, unit.moves_left), (HUMAN, 0, 0));
        assert_eq!(unit.kind, UnitKind::Rifleman);
        assert_eq!(unit.hp, unit.max_hit_points(), "a Conscript's full health");
        assert_eq!(unhappy(&game), 1);

        assert!(
            game.apply(Command::Draft(CityId::new(id))),
            "two under Despotism"
        );
        assert!(
            !game.apply(Command::Draft(CityId::new(id))),
            "city is down to size 7"
        );
        game.turn += RESENTMENT_TURNS - 1;
        assert_eq!(unhappy(&game), 2);
        game.turn += 1;
        assert_eq!(unhappy(&game), 0);
    }

    #[test]
    fn the_draft_needs_nationalism_a_large_city_and_a_government() {
        let (mut game, id) = game(6);
        assert!(!game.apply(Command::Draft(CityId::new(id))), "too small");
        game.cities.iter_mut().find(|c| c.id == id).unwrap().size = 12;
        game.players[HUMAN].government = Government::during_revolution();
        assert!(!game.apply(Command::Draft(CityId::new(id))), "anarchy");
        game.players[HUMAN].government = Government::REPUBLIC;
        assert!(game.apply(Command::Draft(CityId::new(id))));
        assert!(
            !game.apply(Command::Draft(CityId::new(id))),
            "one under a Republic"
        );
        game.players[HUMAN].known.clear();
        game.turn += 1;
        assert!(
            !game.apply(Command::Draft(CityId::new(id))),
            "no Nationalism"
        );
    }

    /// Communism drafts two citizens per turn, like Despotism, Monarchy,
    /// Fascism and Feudalism: `conquests.biq` GOVT Communism `draftLimit` = 2;
    /// Civilopedia.txt line 655.
    #[test]
    fn communism_drafts_two_citizens_a_turn() {
        let (mut game, id) = game(12);
        game.players[HUMAN].government = Government::COMMUNISM;
        assert!(game.apply(Command::Draft(CityId::new(id))));
        assert!(game.apply(Command::Draft(CityId::new(id))));
        assert!(
            !game.apply(Command::Draft(CityId::new(id))),
            "two under Communism"
        );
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
        assert_eq!(
            (MIN_SIZE, RESENTMENT_TURNS, WHIP_RESENTMENT_TURNS),
            (7, 20, 20)
        );
    }
}
