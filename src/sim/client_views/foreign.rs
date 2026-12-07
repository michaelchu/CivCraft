//! The Foreign Advisor: the civilizations the human has met and how they all
//! stand with one another.

use super::super::*;
use super::DealView;

pub(crate) struct ForeignLeader {
    pub(crate) owner: usize,
    pub(crate) nation: String,
    pub(crate) leader: String,
    pub(crate) civilization_id: Option<String>,
    /// 0 ancient through 3 modern: the column of the leader's portraits.
    pub(crate) era: usize,
    /// Toward the human; the human's own entry reads as peace.
    pub(crate) pact: Pact,
    pub(crate) can_negotiate: bool,
    /// Their strongest unit, known only through an embassy in peacetime.
    pub(crate) best_unit: Option<&'static str>,
    /// Running deals with the human.
    pub(crate) deals: Vec<DealView>,
}

pub(crate) struct ForeignView {
    /// The human first, then every living civilization they have met.
    pub(crate) leaders: Vec<ForeignLeader>,
    /// Treaties between pairs of `leaders`, by index.
    pub(crate) treaties: Vec<(usize, usize, Pact)>,
    /// Pairs of `leaders` with a running deal, by index.
    pub(crate) trades: Vec<(usize, usize)>,
    pub(crate) era: usize,
}

impl Simulation {
    /// What an embassy reports, under the same rule as the unit list.
    fn reported_best_unit(&self, owner: usize, other: usize) -> Option<&'static str> {
        if other == owner || self.at_war(owner, other) || !self.has_embassy(owner, other) {
            return None;
        }
        self.units
            .iter()
            .filter(|unit| unit.owner == other)
            .map(|unit| unit.kind)
            .max_by_key(|kind| {
                let stats = kind.stats();
                (stats.attack + stats.defense, stats.attack, kind.name())
            })
            .map(|kind| kind.name())
    }

    pub(crate) fn foreign_view(&self, owner: usize) -> ForeignView {
        let met = (0..self.players.len()).filter(|&other| {
            other != owner
                && other != BARBARIANS
                && self.player_alive(other)
                && self.contacted_pact(owner, other).is_some()
        });
        let leaders: Vec<_> = std::iter::once(owner)
            .chain(met)
            .map(|other| {
                let player = &self.players[other];
                ForeignLeader {
                    owner: other,
                    nation: player.name.clone(),
                    leader: player.leader_name(),
                    civilization_id: player.civilization_id.clone(),
                    era: self.advisor_era(other),
                    pact: if other == owner {
                        Pact::Peace
                    } else {
                        self.pact(owner, other)
                    },
                    can_negotiate: other != owner && self.can_negotiate(other),
                    best_unit: self.reported_best_unit(owner, other),
                    deals: if other == owner {
                        Vec::new()
                    } else {
                        self.deal_views(other)
                    },
                }
            })
            .collect();
        let trades = (0..leaders.len())
            .flat_map(|a| (a + 1..leaders.len()).map(move |b| (a, b)))
            .filter(|&(a, b)| {
                self.deals_between(leaders[a].owner, leaders[b].owner)
                    .next()
                    .is_some()
            })
            .collect();
        let treaties = (0..leaders.len())
            .flat_map(|a| (a + 1..leaders.len()).map(move |b| (a, b)))
            .filter_map(|(a, b)| {
                self.contacted_pact(leaders[a].owner, leaders[b].owner)
                    .map(|pact| (a, b, pact))
            })
            .collect();
        ForeignView {
            leaders,
            treaties,
            trades,
            era: self.advisor_era(owner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::diplomacy::war_planning_game;

    #[test]
    fn running_deals_are_listed_with_their_leader_and_joined_by_a_line() {
        let mut game = war_planning_game();
        let view = game.foreign_view(HUMAN);
        assert!(view.trades.is_empty());
        assert!(view.leaders.iter().all(|leader| leader.deals.is_empty()));

        for _ in 0..2 {
            game.add_deal(crate::sim::diplomacy::deals::Deal {
                id: 0,
                parties: (HUMAN, 1),
                gold_per_turn: [0, 5],
                resources: [vec![Resource::Wine], Vec::new()],
                started: game.turn,
            });
        }
        let view = game.foreign_view(HUMAN);
        assert_eq!(view.trades, [(0, 1)], "one line however many deals");
        assert!(view.leaders[0].deals.is_empty());
        assert_eq!(view.leaders[1].deals.len(), 2);
        assert_eq!(view.leaders[1].deals[0].ours, ["Wine"]);
        assert_eq!(view.leaders[1].deals[0].theirs, ["5 gold per turn"]);
    }
}
