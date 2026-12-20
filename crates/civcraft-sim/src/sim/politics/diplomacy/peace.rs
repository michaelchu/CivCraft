//! What ending a war is worth to a nation (`0x43ac30`), and what a computer
//! asks of a person for it (`0x43ee40`). Divisions drop the remainder at
//! every step, in the order written.

use super::deals::GPT_VALUE;
use super::record::Deed;
use super::{Concessions, Pact, Simulation, TreatyOffer};
use crate::sim::military::war_weariness::is_combat_unit;
use crate::sim::{City, Tech};
use std::collections::BTreeSet;

/// A city and the tiles round it that an enemy army threatens it from.
const THREAT_TILES: usize = 25;

/// A computer talks again in the last of the turns a war is sure to go on
/// for, if it was hurt enough.
const SILENT_TURNS: i32 = 4;
/// More gold than this is asked for in tens.
const SMALL_SUM: i32 = 25;

/// How the enemy presses the city it marches on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Siege {
    /// Its units stand near the city; beside it.
    near: bool,
    beside: bool,
    /// Nobody defends the city.
    open: bool,
    /// It has a city of its own on that landmass.
    foothold: bool,
}

impl Siege {
    fn weight(self) -> i64 {
        if self.near {
            1 + i64::from(self.beside)
        } else {
            i64::from(self.foothold)
        }
    }
}

/// One side of a war.
#[derive(Clone, Debug, Default)]
struct Front {
    /// Our place by power, 1 the strongest.
    place: i64,
    damage: i64,
    /// Our cities and theirs.
    cities: [i64; 2],
    wars: i64,
    weariness: i64,
    sieges: Vec<Siege>,
    /// We are allied with somebody against them.
    common_cause: bool,
    protected: bool,
}

impl Front {
    fn peace_value(&self) -> i64 {
        let [ours, theirs] = self.cities;
        let mut value = self.place
            + 8 * self.damage / (ours + theirs).max(1)
            + (theirs / ours.max(1)).min(4)
            + self.wars
            + self.weariness
            + self.sieges.iter().map(|siege| siege.weight()).sum::<i64>();
        let open = |beside| {
            let mut sieges = self.sieges.iter();
            sieges.any(|siege| siege.near && siege.open && siege.beside == beside)
        };
        if open(true) {
            value *= 2;
        } else if open(false) {
            value = value * 3 / 2;
        }
        for holds in [self.common_cause, self.protected] {
            if holds {
                value /= 2;
            }
        }
        20 * value
    }
}

/// The advance that covers a gap best: the one worth the most of those within
/// it, unless one that covers it alone came first, or a cheaper such one.
fn pick_advance(offered: &[(Tech, i64)], gap: i64) -> Option<(Tech, i64)> {
    let mut best: Option<(Tech, i64)> = None;
    for &(tech, worth) in offered {
        let held = best.map_or(0, |(_, worth)| worth);
        let better = if worth > gap {
            best.is_none() || worth < held
        } else {
            worth > held
        };
        if better {
            best = Some((tech, worth));
        }
    }
    best
}

/// The gold asked for `gap` of a nation that has `gold`.
fn lump_sum(gap: i64, gold: i32) -> i32 {
    let sum = gap.min(i64::from(gold.max(0))) as i32;
    if sum <= SMALL_SUM {
        sum
    } else {
        (sum + (10 - sum % 10) % 10).min(gold)
    }
}

impl Simulation {
    /// Whether a computer hears `other` out (`0x442c00`). Early in a war it
    /// does not; towards the end of that time it does if each of its cities
    /// suffered for it.
    pub(in crate::sim) fn willing_to_talk(&self, computer: usize, other: usize) -> bool {
        let left = self.diplomacy.war_cooldown_left(computer, other, self.turn);
        if left == 0 || self.contacted_pact(computer, other) != Some(Pact::War) {
            return true;
        }
        let cities = (self.cities_owned_by(computer).count() as i32).max(1);
        left <= SILENT_TURNS && self.diplomacy.excess_damage(computer, other) / cities >= left
    }

    /// `owner` comes to a person it fights, if the person can pay the peace
    /// it wants.
    pub(super) fn offer_peace(&mut self, owner: usize, person: usize) {
        if !self.willing_to_talk(owner, person)
            || self.pact_refusal(owner, person, Pact::Peace).is_some()
        {
            return;
        }
        let Some(wanted) = self.price_of_peace(owner, person) else {
            return;
        };
        let mut offer = TreatyOffer {
            pact: Some(Pact::Peace),
            ..TreatyOffer::default()
        };
        offer.terms[usize::from(person > owner)] = wanted;
        self.send_ai_negotiated_offer(owner, person, &offer, "peace_wanted");
        if self.is_viewer(person) {
            self.add_event(format!("{} offers peace.", self.players[owner].name));
        }
    }

    /// What `owner` asks of `person`, who wants the peace more: the Workers in
    /// its capital, an advance, gold, and gold each turn. `None` if all of it
    /// is not enough.
    pub(in crate::sim) fn price_of_peace(
        &self,
        owner: usize,
        person: usize,
    ) -> Option<Concessions> {
        let mut gap = self.peace_value(person, owner) - self.peace_value(owner, person);
        let mut wanted = Concessions::default();
        if let Some(capital) = self.capital_of(person)
            && self.capitals_connected(owner, person)
        {
            for id in self.treaty_trade_workers(person, owner) {
                let Some(worker) = self
                    .unit_by_id(id)
                    .filter(|unit| (unit.x, unit.y) == (capital.x, capital.y))
                else {
                    continue;
                };
                wanted = wanted.add_worker(id);
                gap -= 2 * self.worker_worth_to(worker, owner);
            }
        }
        if gap > 0 {
            let offered: Vec<_> = Tech::all()
                .filter_map(|tech| {
                    let worth = self.diplomatic_technology_value(owner, person, tech, false);
                    worth.ok().map(|worth| (tech, worth))
                })
                .collect();
            if let Some((tech, worth)) = pick_advance(&offered, gap) {
                wanted = wanted.add_technology(tech);
                gap -= worth;
            }
        }
        if gap > 0 {
            let gold = lump_sum(gap, self.players[person].gold);
            wanted = wanted.set_gold(gold);
            gap -= i64::from(gold);
        }
        if gap > 0 {
            let each_turn = ((gap + GPT_VALUE - 1) / GPT_VALUE)
                .min(i64::from(self.trade_income(person).max(0)));
            wanted = wanted.set_gold_per_turn(each_turn as i32);
            gap -= each_turn * GPT_VALUE;
        }
        (gap <= 0).then_some(wanted)
    }

    /// What peace with `other` is worth to `owner`; nothing unless they fight.
    pub(in crate::sim) fn peace_value(&self, owner: usize, other: usize) -> i64 {
        if self.contacted_pact(owner, other) != Some(Pact::War) {
            return 0;
        }
        let cities = [owner, other].map(|side| self.cities_owned_by(side).count() as i64);
        let lands: BTreeSet<usize> = self
            .cities_owned_by(owner)
            .filter_map(|city| self.landmass(city.x, city.y))
            .collect();
        Front {
            place: i64::from(self.power_place(owner)),
            damage: i64::from(self.diplomacy.record(owner, other)[Deed::Damage]),
            cities,
            wars: self.enemies_of(owner).len() as i64,
            weariness: i64::from(self.players[owner].government.war_weariness()),
            sieges: lands
                .into_iter()
                .filter_map(|land| self.land_target(other, land).map(|city| (land, city)))
                .filter(|(_, city)| city.owner == owner)
                .map(|(land, city)| self.siege(other, land, city))
                .collect(),
            common_cause: self.causes_against(owner, other) > 0,
            protected: self.protection_pacts(owner) > 0,
        }
        .peace_value()
    }

    fn siege(&self, enemy: usize, land: usize, city: &City) -> Siege {
        let mut siege = Siege {
            foothold: self
                .cities_owned_by(enemy)
                .any(|held| self.landmass(held.x, held.y) == Some(land)),
            open: !self.tile_units_ordered(city.x, city.y).any(|unit| {
                unit.kind.stats().defense > 0 && !unit.kind.is_naval() && !unit.kind.is_aircraft()
            }),
            ..Siege::default()
        };
        for (_, index) in self.tiles_round((city.x, city.y), THREAT_TILES) {
            let (x, y) = self.map_wrap.position(index);
            if (x, y) == (city.x, city.y)
                || self.landmass(x, y) != Some(land)
                || !self
                    .tile_units_ordered(x, y)
                    .any(|unit| unit.owner == enemy && is_combat_unit(unit.kind))
            {
                continue;
            }
            siege.near = true;
            siege.beside |= self.map_distance(x, y, city.x, city.y) == 1;
        }
        siege
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::diplomacy::war_planning_game;

    /// The person in seat 0 and computer 1 at war, the silence over.
    fn war() -> Simulation {
        let mut game = war_planning_game();
        game.sign_pact(HUMAN, 1, Pact::War);
        game.players[HUMAN].known = game.players[1].known.clone();
        game
    }

    #[test]
    fn a_computer_hears_nobody_early_in_a_war() {
        let mut game = war_planning_game();
        assert!(game.willing_to_talk(1, HUMAN));
        assert!(game.cancel_pact(1, HUMAN));
        // One declaration keeps them at war for eight turns.
        assert!(!game.willing_to_talk(1, HUMAN));
        assert!(!game.can_negotiate(1));
        game.diplomacy.remember_many(1, HUMAN, Deed::Damage, 3);
        assert!(!game.willing_to_talk(1, HUMAN), "8 turns left");
        game.turn += 4;
        assert!(!game.willing_to_talk(1, HUMAN), "hurt by 3 with 4 left");
        game.turn += 1;
        assert!(game.willing_to_talk(1, HUMAN), "hurt by 3 with 3 left");
        game.diplomacy.remember_many(HUMAN, 1, Deed::Damage, 3);
        assert!(!game.willing_to_talk(1, HUMAN), "it hurt the other as much");
        game.turn += 3;
        assert!(game.willing_to_talk(1, HUMAN));
    }

    #[test]
    fn a_computer_asks_for_what_the_person_wants_peace_for_more() {
        let mut game = war();
        game.diplomacy.remember_many(1, HUMAN, Deed::Damage, 20);
        assert_eq!(game.price_of_peace(1, HUMAN), Some(Concessions::default()));
        game.diplomacy.remember_many(HUMAN, 1, Deed::Damage, 40);
        // A treasury change during negotiations must not recalculate power.
        game.record_turn_score();
        let gap = game.peace_value(HUMAN, 1) - game.peace_value(1, HUMAN);
        assert!(gap > i64::from(SMALL_SUM));
        game.players[HUMAN].gold = 5000;
        let paid = Concessions::default().set_gold(lump_sum(gap, 5000));
        assert_eq!(game.price_of_peace(1, HUMAN), Some(paid));
        // It does not come to one who cannot pay.
        game.players[HUMAN].gold = 0;
        assert_eq!(game.trade_income(HUMAN).max(0), 0);
        assert_eq!(game.price_of_peace(1, HUMAN), None);
        game.offer_peace(1, HUMAN);
        assert!(game.treaty_offer(1).is_none());
    }

    #[test]
    fn the_peace_a_computer_offers_holds_until_it_is_answered() {
        let mut game = war();
        game.offer_peace(1, HUMAN);
        let offer = game.treaty_offer(1).expect("plain peace is on the table");
        // The war goes well for it meanwhile.
        game.diplomacy.remember_many(HUMAN, 1, Deed::Damage, 90);
        assert!(game.accept_offer(1, offer));
        assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    }

    fn front() -> Front {
        Front {
            place: 3,
            damage: 10,
            cities: [8, 12],
            wars: 2,
            weariness: 1,
            ..Front::default()
        }
    }

    #[test]
    fn a_weak_hurt_and_weary_nation_wants_peace_more() {
        // 3 + 80/20 + 12/8 + 2 + 1 = 11.
        assert_eq!(front().peace_value(), 220);
        let rival = Front {
            cities: [1, 30],
            damage: 0,
            ..front()
        };
        // The rival's size counts four times ours at most.
        assert_eq!(rival.peace_value(), 20 * (3 + 4 + 2 + 1));
    }

    #[test]
    fn an_army_at_an_open_city_doubles_the_worth_of_peace() {
        let with = |siege| {
            Front {
                sieges: vec![siege],
                ..front()
            }
            .peace_value()
        };
        let near = Siege {
            near: true,
            ..Siege::default()
        };
        let beside = Siege {
            beside: true,
            ..near
        };
        assert_eq!(with(near), 20 * 12);
        assert_eq!(with(beside), 20 * 13);
        assert_eq!(with(Siege { open: true, ..near }), 20 * 18);
        assert_eq!(
            with(Siege {
                open: true,
                ..beside
            }),
            20 * 26
        );
        // An open city nobody is near only counts the enemy's foothold.
        let foothold = Siege {
            open: true,
            foothold: true,
            ..Siege::default()
        };
        assert_eq!(with(foothold), 20 * 12);
    }

    #[test]
    fn one_advance_covers_what_it_can() {
        let tech = |index: usize| Tech::all().nth(index).unwrap();
        let offered = [(tech(0), 40), (tech(1), 90), (tech(2), 300), (tech(3), 200)];
        assert_eq!(pick_advance(&offered, 100), Some((tech(1), 90)));
        assert_eq!(pick_advance(&offered[2..], 100), Some((tech(3), 200)));
        assert_eq!(pick_advance(&offered, 500), Some((tech(2), 300)));
        assert_eq!(pick_advance(&[], 100), None);
    }

    #[test]
    fn larger_sums_are_asked_for_in_tens() {
        assert_eq!(lump_sum(23, 500), 23);
        assert_eq!(lump_sum(31, 500), 40);
        assert_eq!(lump_sum(40, 500), 40);
        assert_eq!(lump_sum(31, 33), 33);
        assert_eq!(lump_sum(800, 120), 120);
    }

    #[test]
    fn allies_and_pacts_each_halve_it() {
        let helped = Front {
            common_cause: true,
            ..front()
        };
        assert_eq!(helped.peace_value(), 20 * 5);
        let both = Front {
            protected: true,
            ..helped
        };
        assert_eq!(both.peace_value(), 20 * 2);
    }
}
