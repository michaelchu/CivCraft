//! The histograph and the victory status screen.

use super::super::Simulation;

/// One civilization's column of the histograph.
pub(crate) struct NationStanding {
    pub(crate) owner: usize,
    pub(crate) name: String,
    /// Running average score on each turn, oldest first; 0 once destroyed.
    pub(crate) scores: Vec<i32>,
    pub(crate) power: Vec<i32>,
    pub(crate) score: i32,
}

/// Our own figure toward one victory beside the best rival's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Race {
    pub(crate) own: i64,
    pub(crate) rival: i64,
}

pub(crate) struct StandingsView {
    /// The years of the turns in each nation's history.
    pub(crate) years: Vec<i32>,
    /// Every civilization, the living by score and then the destroyed.
    pub(crate) nations: Vec<NationStanding>,
    pub(crate) own_name: String,
    /// Our averaged happy citizens, other citizens, territory and future tech.
    pub(crate) parts: [f64; 4],
    pub(crate) score: Race,
    /// None when the victory is switched off.
    pub(crate) domination: Option<Domination>,
    pub(crate) culture: Option<CultureRace>,
    pub(crate) spaceship: Option<Race>,
    pub(crate) rivals_alive: usize,
    /// Who built the United Nations, if anyone; none when the victory is off.
    pub(crate) united_nations: Option<Option<String>>,
    pub(crate) turn: i32,
    pub(crate) turn_limit: i32,
}

pub(crate) struct Domination {
    pub(crate) target: i64,
    pub(crate) area: Race,
    pub(crate) people: Race,
}

pub(crate) struct CultureRace {
    pub(crate) city_target: i64,
    /// Name and culture of our best city, and the best rival city's.
    pub(crate) own_city: Option<(String, i64)>,
    pub(crate) rival_city: Option<(String, i64)>,
    pub(crate) empire_target: i64,
    pub(crate) empire: Race,
}

impl Simulation {
    pub(crate) fn standings_view(&self, owner: usize) -> StandingsView {
        let scored = self.score_standings();
        let rivals: Vec<usize> = scored
            .iter()
            .map(|&(other, _)| other)
            .filter(|&other| other != owner && self.player_alive(other))
            .collect();
        let race = |value: &dyn Fn(usize) -> i64| Race {
            own: value(owner),
            rival: rivals.iter().map(|&other| value(other)).max().unwrap_or(0),
        };
        let nations = scored
            .iter()
            .map(|&(other, score)| self.nation_standing(other, score))
            .collect();
        let mut years: Vec<i32> = self.nation_scores[owner]
            .history
            .iter()
            .map(|record| record.year)
            .collect();
        if years.is_empty() {
            years.push(self.year);
        }
        let allowed = |victory| self.victory_enabled(victory);
        use crate::rules::engine_rules::VictoryCondition::{
            Culture, Diplomatic, Domination as Dom, SpaceRace,
        };
        let best_city = |holders: &[usize]| {
            self.cities
                .iter()
                .filter(|city| holders.contains(&city.owner))
                .map(|city| (city, self.city_culture_score(city)))
                .max_by_key(|&(_, culture)| culture)
        };
        StandingsView {
            years,
            nations,
            own_name: self.players[owner].name.clone(),
            parts: self.score_parts(owner),
            score: race(&|other| i64::from(self.civilization_score(other))),
            domination: allowed(Dom).then(|| Domination {
                target: super::super::score::DOMINATION_PERCENT,
                area: race(&|other| self.world_shares(other).0),
                people: race(&|other| self.world_shares(other).1),
            }),
            culture: allowed(Culture).then(|| CultureRace {
                city_target: super::super::culture::CULTURE_VICTORY_CITY_POINTS,
                own_city: best_city(&[owner]).map(|(city, culture)| (city.name.clone(), culture)),
                rival_city: best_city(&rivals).map(|(city, culture)| {
                    let name = format!("{} ({})", city.name, self.players[city.owner].name);
                    (name, culture)
                }),
                empire_target: self.culture_empire_target(),
                empire: race(&|other| self.civilization_culture(other)),
            }),
            spaceship: allowed(SpaceRace).then(|| {
                race(&|other| {
                    let parts = self.spaceship_parts(other);
                    parts.iter().filter(|&&(_, built)| built).count() as i64
                })
            }),
            rivals_alive: rivals.len(),
            united_nations: allowed(Diplomatic).then(|| {
                self.united_nations_owner()
                    .map(|holder| self.players[holder].name.clone())
            }),
            turn: self.turn,
            turn_limit: super::super::score::TURN_LIMIT,
        }
    }

    fn nation_standing(&self, owner: usize, score: i32) -> NationStanding {
        let history = &self.nation_scores[owner].history;
        let mut total = 0_i64;
        let mut scores: Vec<i32> = history
            .iter()
            .enumerate()
            .map(|(turn, record)| {
                total += i64::from(record.score);
                if record.power == 0 {
                    0
                } else {
                    i32::try_from(total / (turn as i64 + 1)).unwrap_or(i32::MAX)
                }
            })
            .collect();
        let mut power: Vec<i32> = history.iter().map(|record| record.power).collect();
        if history.is_empty() {
            scores.push(score);
            power.push(i32::from(self.player_alive(owner)));
        }
        NationStanding {
            owner,
            name: self.players[owner].name.clone(),
            scores,
            power,
            score,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::HUMAN;
    use crate::sim::diplomacy::war_planning_game;

    #[test]
    fn each_turn_adds_a_row_to_every_nations_column() {
        let mut game = war_planning_game();
        assert_eq!(game.standings_view(HUMAN).years.len(), 1);
        game.record_turn_score();
        game.record_turn_score();
        let view = game.standings_view(HUMAN);
        assert_eq!(view.years.len(), 2);
        assert!(
            view.nations
                .iter()
                .all(|nation| { nation.scores.len() == 2 && nation.power.len() == 2 })
        );
        let alive = view
            .nations
            .iter()
            .filter(|nation| nation.owner != HUMAN && game.player_alive(nation.owner));
        assert_eq!(view.rivals_alive, alive.count());
        assert_eq!(view.turn_limit, 540);
    }

    #[test]
    fn a_switched_off_victory_is_not_listed() {
        let mut game = war_planning_game();
        assert!(game.standings_view(HUMAN).domination.is_some());
        game.game_rules.victories.domination = false;
        let view = game.standings_view(HUMAN);
        assert!(view.domination.is_none());
        assert!(view.culture.is_some());
    }
}
