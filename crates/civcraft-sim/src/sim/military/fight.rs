//! The strengths, odds and forecast of one Civ III fight. The battle itself
//! (`combat.rs`), the agent API and every AI estimate read the same
//! [`Fight`], so a predicted chance is the real one.
//!
//! Every bonus of a side is added into one percentage and applied once:
//! `strength × (100 + bonuses)`. The odds of a round are whole 1024ths.

use crate::rules::game_rules::Difficulty;
use crate::sim::movement_rules::campaign_move_fragments;
use crate::sim::unit_rules::experience_rank;
use crate::sim::{
    BARBARIANS, Building, City, EIGHT_WAY_DIRS, EffectKind, POWER_FACTOR, Simulation, Unit, UnitId,
    UnitKind,
};

/// A round is a draw below this; the attacker loses it below [`round_odds`].
pub(in crate::sim) const ODDS_SCALE: i32 = 1024;

/// How many of 1024 draws the attacker loses a round with.
pub fn round_odds(attack: i32, defense: i32) -> i32 {
    (defense * ODDS_SCALE / (attack + defense).max(1)).clamp(1, ODDS_SCALE - 1)
}

/// One unit's part in a fight: its strength and the hit points it fights
/// with. An Army fields its members one after another, each with its share
/// of the Army's hit points; any other unit fields itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct Fighter {
    pub(in crate::sim) id: UnitId,
    pub(in crate::sim) strength: i32,
    pub(in crate::sim) hp: i32,
}

/// The unit fighting when its side has `hp` hit points left.
fn fighting(side: &[Fighter], hp: i32) -> &Fighter {
    let mut lost = side.iter().map(|fighter| fighter.hp).sum::<i32>() - hp;
    side.iter()
        .find(|fighter| {
            lost -= fighter.hp;
            lost < 0
        })
        .unwrap_or_else(|| side.last().expect("a side of a fight has a unit"))
}

/// The roll a losing unit makes to retreat: it gets away below `own` in a
/// draw below `of`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct RetreatOdds {
    pub(in crate::sim) own: i32,
    pub(in crate::sim) of: i32,
}

/// Both sides of a fight as it starts. Nothing here changes while it lasts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sim) struct Fight {
    attackers: Vec<Fighter>,
    defenders: Vec<Fighter>,
    pub(in crate::sim) attacker_retreat: Option<RetreatOdds>,
    pub(in crate::sim) defender_retreat: Option<RetreatOdds>,
}

/// The chances of a fight's outcomes; the attacker dies in the rest. Whether
/// a retreating defender finds a tile to flee to is not foreseen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::sim) struct FightForecast {
    /// The defender is killed.
    pub(in crate::sim) win: f64,
    pub(in crate::sim) attacker_retreats: f64,
    pub(in crate::sim) defender_retreats: f64,
}

impl FightForecast {
    /// The attacker is killed.
    pub(in crate::sim) fn loss(&self) -> f64 {
        (1.0 - self.win - self.attacker_retreats - self.defender_retreats).max(0.0)
    }
}

impl Fight {
    pub(in crate::sim) fn attacker(&self, hp: i32) -> &Fighter {
        fighting(&self.attackers, hp)
    }

    pub(in crate::sim) fn defender(&self, hp: i32) -> &Fighter {
        fighting(&self.defenders, hp)
    }

    /// The strengths the fight opens with.
    pub(in crate::sim) fn strengths(&self) -> (i32, i32) {
        (self.attackers[0].strength, self.defenders[0].strength)
    }

    /// The round odds with these hit points left to each side.
    pub(in crate::sim) fn odds(&self, attacker_hp: i32, defender_hp: i32) -> i32 {
        round_odds(
            self.attacker(attacker_hp).strength,
            self.defender(defender_hp).strength,
        )
    }

    /// The chance to win, of 1024, as a computer nation reckons it before it
    /// attacks (`0x4adf40`): no retreat counts, an Army fights at its average
    /// strength, more than 16 hit points are scaled down, and `shot_at` is a
    /// hit point lost to defensive fire. Divisions truncate.
    pub(in crate::sim) fn reckoned_win(&self, shot_at: bool) -> i32 {
        let side = |side: &[Fighter]| {
            let count = side.len() as i32;
            let strength: i32 = side.iter().map(|fighter| fighter.strength).sum();
            let hp: i32 = side.iter().map(|fighter| fighter.hp).sum();
            ((strength + count / 2) / count, hp)
        };
        let ((attack, mut attacker), (defense, mut defender)) =
            (side(&self.attackers), side(&self.defenders));
        if attack <= 0 {
            return 0;
        }
        if defense <= 0 || defender <= 0 {
            return ODDS_SCALE;
        }
        if shot_at {
            attacker = (attacker - 1).max(1);
        }
        let most = attacker.max(defender);
        if most > 16 {
            attacker = attacker * 16 / most;
            defender = defender * 16 / most;
        }
        let scale = i64::from(ODDS_SCALE);
        let lost = i64::from(round_odds(attack, defense));
        // The chance to lose every hit point while the defender has lost
        // `taken` of its own, summed.
        let mut chance = (0..attacker).fold(scale, |chance, _| chance * lost / scale);
        let mut ways = 1;
        let mut loses = 0;
        for taken in 0..i64::from(defender) {
            if taken > 0 {
                ways = ways * (i64::from(attacker) - 1 + taken) / taken;
                chance = chance * (scale - lost) / scale;
            }
            loses += ways * chance;
        }
        (scale - loses) as i32
    }

    pub(in crate::sim) fn forecast(&self) -> FightForecast {
        let total = |side: &[Fighter]| side.iter().map(|fighter| fighter.hp).sum::<i32>().max(0);
        let (attacker_hp, defender_hp) = (total(&self.attackers), total(&self.defenders));
        let (attack, defense) = self.strengths();
        let mut forecast = FightForecast::default();
        if attacker_hp == 0 || attack <= 0 {
            return forecast;
        }
        if defender_hp == 0 || defense <= 0 {
            forecast.win = 1.0;
            return forecast;
        }
        let gets_away = |odds: Option<RetreatOdds>| {
            odds.map_or(0.0, |odds| {
                (f64::from(odds.own) / f64::from(odds.of)).clamp(0.0, 1.0)
            })
        };
        let attacker_gets_away = gets_away(self.attacker_retreat);
        let defender_gets_away = gets_away(self.defender_retreat);
        // The chance the fight passes through each pair of hit points left.
        let width = defender_hp as usize + 1;
        let mut reached = vec![0.0_f64; (attacker_hp as usize + 1) * width];
        let at = |attacker: i32, defender: i32| attacker as usize * width + defender as usize;
        reached[at(attacker_hp, defender_hp)] = 1.0;
        for attacker in (1..=attacker_hp).rev() {
            for defender in (1..=defender_hp).rev() {
                let here = reached[at(attacker, defender)];
                let lost = f64::from(self.odds(attacker, defender)) / f64::from(ODDS_SCALE);
                let mut attacker_hit = here * lost;
                let mut defender_hit = here - attacker_hit;
                if attacker == 2 && defender > 1 {
                    let away = attacker_hit * attacker_gets_away;
                    forecast.attacker_retreats += away;
                    attacker_hit -= away;
                }
                if defender == 2 && attacker > 1 {
                    let away = defender_hit * defender_gets_away;
                    forecast.defender_retreats += away;
                    defender_hit -= away;
                }
                reached[at(attacker - 1, defender)] += attacker_hit;
                reached[at(attacker, defender - 1)] += defender_hit;
            }
        }
        forecast.win = (1..=attacker_hp)
            .map(|attacker| reached[at(attacker, 0)])
            .sum();
        forecast
    }
}

impl Simulation {
    /// The fight if `attacker` attacked `defender` on (x, y).
    pub(in crate::sim) fn fight(&self, attacker: &Unit, defender: &Unit, x: i32, y: i32) -> Fight {
        self.fight_if(attacker, defender, x, y, None, None, None)
    }

    /// That fight if the city there had `building` as well. `known_city`,
    /// when given, stands for that city (an agent seat's view leaves out
    /// buildings it cannot see), and `seat` is that seat.
    #[expect(
        clippy::too_many_arguments,
        reason = "A forecast states the fight, what is supposed about it and who asks."
    )]
    pub(in crate::sim) fn fight_if(
        &self,
        attacker: &Unit,
        defender: &Unit,
        x: i32,
        y: i32,
        building: Option<Building>,
        known_city: Option<&City>,
        seat: Option<usize>,
    ) -> Fight {
        // Aircraft meet in the air on their bare attack and defense.
        let air_to_air = attacker.kind.is_aircraft() && defender.kind.is_aircraft();
        let (attack_percent, defense_percent) = if air_to_air {
            (POWER_FACTOR, POWER_FACTOR)
        } else {
            (
                POWER_FACTOR
                    + self.attack_bonus(attacker, x, y, self.combat_action_for_unit(attacker))
                    + self.radar_tower_bonus(attacker.owner, x, y, seat)
                    + self.barbarian_combat_bonus(attacker.owner, defender.owner),
                POWER_FACTOR
                    + self.defense_bonus(defender, x, y, Some(attacker.kind), building, known_city)
                    + self.river_defense_bonus(attacker, x, y)
                    + self.radar_tower_bonus(defender.owner, x, y, seat)
                    + self.barbarian_combat_bonus(defender.owner, attacker.owner),
            )
        };
        let retreats = |unit: &Unit, opponent: &Unit| {
            (unit.owner != BARBARIANS && self.fights_fast(unit) && !self.fights_fast(opponent))
                .then(|| RetreatOdds {
                    own: experience_rank(unit.veteran).retreat_bonus_percent,
                    of: experience_rank(opponent.veteran).retreat_bonus_percent + 50,
                })
        };
        Fight {
            attackers: self.fighters(attacker, true, attack_percent),
            defenders: self.fighters(defender, false, defense_percent),
            attacker_retreat: retreats(attacker, defender),
            // A unit in a city holds it.
            defender_retreat: retreats(defender, attacker).filter(|_| self.city_at(x, y).is_none()),
        }
    }

    /// The outcomes of a fight, from the game's own odds.
    pub(in crate::sim) fn fight_forecast(
        &self,
        attacker: &Unit,
        defender: &Unit,
        x: i32,
        y: i32,
    ) -> FightForecast {
        self.fight(attacker, defender, x, y).forecast()
    }

    /// Whether a unit retreats as a fast one: two or more moves a turn. A
    /// loaded Army always has them (its slowest member's and one more).
    /// Aircraft and missiles never retreat.
    fn fights_fast(&self, unit: &Unit) -> bool {
        !unit.kind.is_aircraft()
            && !unit.kind.is_missile()
            && self.unit_move_rate(unit) >= 2 * campaign_move_fragments()
    }

    /// The units a side fields, in the order they fight. An Army splits its
    /// hit points evenly, the first members taking the odd ones.
    fn fighters(&self, unit: &Unit, attacking: bool, percent: i32) -> Vec<Fighter> {
        let stat = |kind: UnitKind| {
            if attacking {
                kind.attack_strength()
            } else {
                kind.stats().defense
            }
        };
        let members = self.army_members_in_order(unit, attacking);
        if members.is_empty() {
            return vec![Fighter {
                id: unit.id,
                strength: stat(unit.kind) * percent,
                hp: unit.hp,
            }];
        }
        let bonus = self.army_stat_bonus(unit, attacking);
        let count = members.len() as i32;
        members
            .into_iter()
            .zip(0..)
            .map(|(member, index)| Fighter {
                id: member.id,
                strength: (stat(member.kind) + bonus) * percent,
                hp: unit.hp / count + i32::from(index < unit.hp % count),
            })
            .collect()
    }

    /// The bonus percent of an attack on (x, y), whoever defends it.
    pub(in crate::sim) fn attack_bonus(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        action: crate::rules::engine_rules::ActionId,
    ) -> i32 {
        let effects = crate::sim::action_rules::SimulationRequirementContext::for_unit_at(
            self,
            attacker,
            (x, y),
        )
        .with_action(action)
        .effect(EffectKind::AttackBonus);
        i32::try_from(effects).expect("campaign attack bonus fits in i32")
    }

    /// The bonus percent of a unit defending (x, y) that does not depend on
    /// who attacks from where: terrain, city size, the best defensive
    /// building, a Fortress, and being fortified. `attacker` is the type
    /// attacking, when one is known.
    pub(in crate::sim) fn defense_bonus(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        attacker: Option<UnitKind>,
        building: Option<Building>,
        known_city: Option<&City>,
    ) -> i32 {
        let place = attacker.map_or(0, |attacker| {
            self.defend_bonus_against_city(unit.owner, attacker, x, y, building, known_city)
        });
        let fortified =
            crate::sim::action_rules::SimulationRequirementContext::for_unit_at(self, unit, (x, y))
                .effect(EffectKind::FortifyDefenseBonus);
        self.tile(x, y).terrain.defense_bonus()
            + place
            + i32::try_from(fortified).expect("campaign fortification bonus fits in i32")
    }

    /// conquests.biq RULE `riverDefensiveBonus`, only for an attack across
    /// the river (Civilopedia GCON_Combat). An attacker that is not next to
    /// the tile crosses none.
    fn river_defense_bonus(&self, attacker: &Unit, x: i32, y: i32) -> i32 {
        let from = (attacker.x, attacker.y);
        let crosses = (0..EIGHT_WAY_DIRS.len()).any(|direction| {
            self.map_wrap.eight_way_neighbor(from.0, from.1, direction) == Some((x, y))
                && Self::step_crosses_river(self.tile(from.0, from.1), self.tile(x, y), || {
                    Some(direction)
                })
        });
        if crosses {
            crate::rules::engine_rules::extra_by_name("River")
                .expect("the campaign has a River extra")
                .defense_bonus
        } else {
            0
        }
    }

    /// A civilization's bonus against barbarians, on attack and defense: the
    /// difficulty's (a computer player's is always Regent's), and 100 for the
    /// owner of a working Great Wall (BLDG `doubleCombatVsBarbarians`).
    pub(in crate::sim) fn barbarian_combat_bonus(&self, owner: usize, opponent: usize) -> i32 {
        if opponent != BARBARIANS || owner == BARBARIANS {
            return 0;
        }
        let difficulty = if self.is_computer_controlled(owner) {
            Difficulty::Regent
        } else {
            self.game_rules.difficulty
        };
        let great_wall = self.has_active_wonder(owner, Building::GREAT_WALL);
        difficulty.handicaps().barbarian_combat_bonus + if great_wall { 100 } else { 0 }
    }
}

#[cfg(test)]
mod tests;
