//! The Foreign Advisor: the civilizations the human has met and how they all
//! stand with one another.

use super::super::{BARBARIANS, Pact, Simulation};
use super::DealView;

pub struct ForeignLeader {
    pub owner: usize,
    pub nation: String,
    pub leader: String,
    pub civilization_id: Option<String>,
    /// 0 ancient through 3 modern: the column of the leader's portraits.
    pub era: usize,
    /// Toward the human; the human's own entry reads as peace.
    pub pact: Pact,
    /// A Military Alliance with the human is running.
    pub allied: bool,
    pub can_negotiate: bool,
    /// Their strongest unit, known only through an embassy in peacetime.
    pub best_unit: Option<&'static str>,
    /// We hold an embassy or spy with them, so their dealings are known.
    pub informed: bool,
    /// Running deals with the human.
    pub deals: Vec<DealView>,
}

/// The kinds of line on the Treaties tab, in the order of its switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreatyKind {
    War,
    Peace,
    Protection,
    Passage,
    Alliance,
    Embargo,
}

impl TreatyKind {
    pub const ALL: [Self; 6] = [
        Self::War,
        Self::Peace,
        Self::Protection,
        Self::Passage,
        Self::Alliance,
        Self::Embargo,
    ];
}

/// One treaty between two `leaders`, by index.
pub struct TreatyLink {
    pub a: usize,
    pub b: usize,
    pub kind: TreatyKind,
    /// The civilization an embargo is against, if it is one of `leaders`.
    pub against: Option<usize>,
}

pub struct ForeignView {
    /// The human first, then every living civilization they have met.
    pub leaders: Vec<ForeignLeader>,
    /// Treaties between pairs of `leaders`.
    pub links: Vec<TreatyLink>,
    /// Pairs of `leaders` with a running deal, by index.
    pub trades: Vec<(usize, usize)>,
    pub era: usize,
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

    pub fn foreign_view(&self, owner: usize) -> ForeignView {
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
                    allied: other != owner && self.allied(owner, other),
                    can_negotiate: other != owner && self.can_negotiate(other),
                    best_unit: self.reported_best_unit(owner, other),
                    informed: other != owner && self.informed_about(owner, other),
                    deals: if other == owner {
                        Vec::new()
                    } else {
                        self.deal_views(other)
                    },
                }
            })
            .collect();
        // Our own dealings are always known; rivals' only through one of them.
        let known =
            |a: usize, b: usize| a == 0 || b == 0 || leaders[a].informed || leaders[b].informed;
        let trades = (0..leaders.len())
            .flat_map(|a| (a + 1..leaders.len()).map(move |b| (a, b)))
            .filter(|&(a, b)| known(a, b))
            .filter(|&(a, b)| {
                self.deals_between(leaders[a].owner, leaders[b].owner)
                    .next()
                    .is_some()
            })
            .collect();
        let links = (0..leaders.len())
            .flat_map(|a| (a + 1..leaders.len()).map(move |b| (a, b)))
            .filter(|&(a, b)| known(a, b))
            .flat_map(|(a, b)| {
                let (first, second) = (leaders[a].owner, leaders[b].owner);
                let link = |kind, against| TreatyLink {
                    a,
                    b,
                    kind,
                    against,
                };
                let mut found = Vec::new();
                match self.contacted_pact(first, second) {
                    Some(Pact::War) => found.push(link(TreatyKind::War, None)),
                    Some(_) => found.push(link(TreatyKind::Peace, None)),
                    None => {}
                }
                if self.diplomacy.protection_between(first, second) {
                    found.push(link(TreatyKind::Protection, None));
                }
                if self.diplomacy.passage_granted(first, second)
                    || self.diplomacy.passage_granted(second, first)
                {
                    found.push(link(TreatyKind::Passage, None));
                }
                let allied_against: Vec<usize> = self
                    .deals_between(first, second)
                    .flat_map(|deal| deal.alliance.iter().copied())
                    .collect();
                for target in allied_against {
                    if let Some(index) = leaders.iter().position(|l| l.owner == target) {
                        found.push(link(TreatyKind::Alliance, Some(index)));
                    }
                }
                let mut targets: Vec<usize> = self
                    .deals_between(first, second)
                    .flat_map(|deal| deal.embargo.iter().flatten().copied())
                    .collect();
                targets.sort_unstable();
                targets.dedup();
                for target in targets {
                    if let Some(index) = leaders.iter().position(|l| l.owner == target) {
                        found.push(link(TreatyKind::Embargo, Some(index)));
                    }
                }
                found
            })
            .collect();
        ForeignView {
            leaders,
            links,
            trades,
            era: self.advisor_era(owner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{HUMAN, Resource};
    use super::super::DealItem;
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
                id: crate::sim::DealId::default(),
                parties: (HUMAN, 1),
                gold_per_turn: [0, 5],
                resources: [vec![Resource::Wine], Vec::new()],
                started: game.turn,
                ..Default::default()
            });
        }
        let view = game.foreign_view(HUMAN);
        assert_eq!(view.trades, [(0, 1)], "one line however many deals");
        assert!(view.leaders[0].deals.is_empty());
        assert_eq!(view.leaders[1].deals.len(), 2);
        assert_eq!(
            view.leaders[1].deals[0].ours,
            [DealItem::Resource(Resource::Wine)]
        );
        assert_eq!(view.leaders[1].deals[0].theirs, [DealItem::GoldPerTurn(5)]);
    }

    #[test]
    fn dealings_between_rivals_need_an_embassy_with_one_of_them() {
        let mut game = war_planning_game();
        game.make_diplomatic_contact(HUMAN, 2);
        game.make_diplomatic_contact(1, 2);
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            id: crate::sim::DealId::default(),
            parties: (1, 2),
            gold_per_turn: [3, 0],
            resources: [Vec::new(), Vec::new()],
            started: game.turn,
            ..Default::default()
        });
        let joins_rivals = |view: &ForeignView| {
            let treaty = view.links.iter().any(|link| link.a != 0 && link.b != 0);
            (treaty, view.trades.contains(&(1, 2)))
        };

        let view = game.foreign_view(HUMAN);
        assert_eq!(joins_rivals(&view), (false, false));
        assert!(view.leaders.iter().all(|leader| !leader.informed));
        assert_eq!(view.links.len(), 2, "our own treaties always show");

        game.grant_scenario_embassy(HUMAN, 2);
        let view = game.foreign_view(HUMAN);
        assert_eq!(joins_rivals(&view), (true, true));
        let informed: Vec<_> = view.leaders.iter().map(|leader| leader.informed).collect();
        assert_eq!(informed, [false, false, true]);
    }

    #[test]
    fn every_kind_of_treaty_gets_its_own_link() {
        let mut game = war_planning_game();
        game.make_diplomatic_contact(HUMAN, 2);
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            parties: (HUMAN, 1),
            passage: [true, true],
            protection: true,
            embargo: [Vec::new(), vec![2]],
            alliance: vec![2],
            started: game.turn,
            ..Default::default()
        });
        let kinds: Vec<_> = game
            .foreign_view(HUMAN)
            .links
            .iter()
            .filter(|link| (link.a, link.b) == (0, 1))
            .map(|link| (link.kind, link.against))
            .collect();
        assert_eq!(
            kinds,
            [
                (TreatyKind::Peace, None),
                (TreatyKind::Protection, None),
                (TreatyKind::Passage, None),
                (TreatyKind::Alliance, Some(2)),
                (TreatyKind::Embargo, Some(2)),
            ]
        );
    }
}
