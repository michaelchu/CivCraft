//! Diplomacy as the seat knows it: the rivals it has met, its pacts and
//! deals with them, each rival's civilization and traits, and the wars and
//! peace between rivals it has met.
//!
//! A rival's civilization and traits are public once met (the Civilopedia
//! lists them). Wars and peace between two rivals the seat has both met are
//! what it is told (`diplomacy/news.rs`: Civ III announces such wars and
//! peace treaties to everyone who knows both sides). A rival's attitude
//! toward the seat is the bucket the diplomacy screen shows a person
//! (Furious to Gracious), never the trust behind it. Nothing else a rival
//! keeps to itself (offers to others, war plans, deals with others) is read.

use super::SeatView;
use crate::rules::Tech;
use crate::rules::native::CivTrait;
use crate::sim::{DiplomaticNews, Pact, Resource};

/// How a leader feels about another nation, from its side of the
/// relationship, in the buckets Civ III's diplomacy screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attitude {
    Furious,
    Annoyed,
    Cautious,
    Polite,
    Gracious,
}

impl Attitude {
    /// The bucket for their side of the relationship, in tenths of attitude points.
    pub fn from_love(love: i32) -> Self {
        match love {
            ..-500 => Self::Furious,
            -500..-100 => Self::Annoyed,
            -100..=100 => Self::Cautious,
            101..=500 => Self::Polite,
            _ => Self::Gracious,
        }
    }
}

/// The seat's standing with a rival it has met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    pub rival: usize,
    pub pact: Pact,
    /// A running Military Alliance deal binds the two.
    pub allied: bool,
    /// The seat holds an embassy with the rival.
    pub our_embassy: bool,
    /// The rival holds an embassy with the seat.
    pub their_embassy: bool,
    /// The rival's master, when it is a vassal.
    pub master: Option<usize>,
    /// How the rival's leader feels about the seat, as Civ III's diplomacy
    /// screen shows it to a person.
    pub attitude: Attitude,
}

/// A deal the seat is party to, as seen from the seat's side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatDeal {
    pub id: crate::sim::DealId,
    /// The other party.
    pub with: usize,
    pub started_turn: i32,
    /// Gold per turn the seat pays, and the other party pays.
    pub gold_per_turn: (i32, i32),
    /// Resources the seat delivers, and receives.
    pub resources: (Vec<Resource>, Vec<Resource>),
    /// Right of Passage the seat grants, and is granted.
    pub passage: (bool, bool),
    pub mutual_protection: bool,
    /// Civilizations the seat, and the other party, will not trade with.
    pub embargo: (Vec<usize>, Vec<usize>),
    /// Civilizations the two have agreed to fight together.
    pub alliance_against: Vec<usize>,
}

/// A civilization the seat has met (or its own), with its verified traits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RivalCivilization {
    pub owner: usize,
    /// The catalog id, e.g. `"rome"`; `None` for a nation without one.
    pub civilization_id: Option<String>,
    pub name: String,
    /// Only the traits in the civilization data; none is inferred.
    pub traits: Vec<CivTrait>,
}

/// What the trade table shows for a rival the seat can meet: the rival's
/// treasury and the advances each side could hand the other, as the
/// diplomacy meeting screen lists them for a person
/// (`client_views::diplomacy_meeting_view`, open to any nation met).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeTable {
    pub rival: usize,
    /// The rival's gold.
    pub gold: i32,
    /// Advances the seat knows and the rival could receive.
    pub ours: Vec<Tech>,
    /// Advances the rival knows and the seat could receive.
    pub theirs: Vec<Tech>,
}

impl<'a> SeatView<'a> {
    /// The trade table with `rival`; `None` unless the seat has met it and
    /// could open the diplomacy screen with it, as a person could.
    pub fn trade_table(&self, rival: usize) -> Option<TradeTable> {
        let _profile = self.profile();
        let sim = self.sim;
        if rival == self.seat
            || rival >= sim.players.len()
            || !self.knows(rival)
            || !sim.player_alive(rival)
            || !sim.diplomatic_meeting_possible(self.seat, rival)
        {
            return None;
        }
        let tradeable = |giver: usize, receiver: usize| -> Vec<Tech> {
            Tech::all()
                .filter(|&tech| sim.tech_trade_quote(giver, receiver, tech, false).is_some())
                .collect()
        };
        Some(TradeTable {
            rival,
            gold: sim.players[rival].gold,
            ours: tradeable(self.seat, rival),
            theirs: tradeable(rival, self.seat),
        })
    }

    /// Living nations the seat has met, by player id. A nation that never
    /// negotiates (the barbarians) is not one: no person meets it on the
    /// diplomacy screen, and its war never ends.
    pub fn rivals_met(&self) -> Vec<usize> {
        let sim = self.sim;
        (0..sim.players.len())
            .filter(|&other| {
                self.knows(other)
                    && other != self.seat
                    && sim.player_alive(other)
                    && !sim.player_has_no_diplomacy(other)
            })
            .collect()
    }

    /// The seat's standing with each rival it has met.
    pub fn relations(&self) -> Vec<Relation> {
        let _profile = self.profile();
        let sim = self.sim;
        self.rivals_met()
            .into_iter()
            .map(|rival| Relation {
                rival,
                pact: sim.pact(self.seat, rival),
                allied: sim.allied(self.seat, rival),
                our_embassy: sim.has_embassy(self.seat, rival),
                their_embassy: sim.has_embassy(rival, self.seat),
                master: sim.vassal_master(rival),
                attitude: Attitude::from_love(
                    sim.diplomacy
                        .relations
                        .get(&crate::sim::Simulation::relation_key(self.seat, rival))
                        .map_or(0, |relation| {
                            relation.trust[usize::from(rival > self.seat)] / 10
                        }),
                ),
            })
            .collect()
    }

    /// The deals the seat is party to.
    pub fn deals(&self) -> Vec<SeatDeal> {
        let _profile = self.profile();
        self.sim
            .diplomacy
            .deals
            .deals
            .iter()
            .filter_map(|deal| {
                let (a, b) = deal.parties;
                let side = if a == self.seat {
                    0
                } else if b == self.seat {
                    1
                } else {
                    return None;
                };
                let other = 1 - side;
                Some(SeatDeal {
                    id: deal.id,
                    with: if side == 0 { b } else { a },
                    started_turn: deal.started,
                    gold_per_turn: (deal.gold_per_turn[side], deal.gold_per_turn[other]),
                    resources: (deal.resources[side].clone(), deal.resources[other].clone()),
                    passage: (deal.passage[side], deal.passage[other]),
                    mutual_protection: deal.protection,
                    embargo: (deal.embargo[side].clone(), deal.embargo[other].clone()),
                    alliance_against: deal.alliance.clone(),
                })
            })
            .collect()
    }

    /// The pact between two nations as the seat knows it: its own pacts,
    /// and those between two rivals it has both met. `None` otherwise.
    pub fn pact_between(&self, a: usize, b: usize) -> Option<Pact> {
        (a != b && self.knows(a) && self.knows(b)).then(|| self.sim.pact(a, b))
    }

    /// A nation's civilization and traits, for the seat itself or a nation it
    /// has met; `None` otherwise.
    pub fn civilization(&self, owner: usize) -> Option<RivalCivilization> {
        if owner >= self.sim.players.len() || !self.knows(owner) {
            return None;
        }
        let player = &self.sim.players[owner];
        let native = player
            .civilization_id
            .as_deref()
            .and_then(crate::rules::native::civilization);
        Some(RivalCivilization {
            owner,
            civilization_id: player.civilization_id.clone(),
            name: self.sim.civilization_name(owner),
            traits: CivTrait::ALL
                .into_iter()
                .filter(|&civ_trait| native.is_some_and(|civ| civ.has_trait(civ_trait)))
                .collect(),
        })
    }

    /// What the seat has been told of its diplomacy since its last turn
    /// began, oldest first: wars declared on it (and declarations Mutual
    /// Protection forced on it), pacts broken, deals ended, made or given,
    /// and proposals turned down. Kept for agent seats only, at most
    /// [`crate::sim::MAX_DIPLOMATIC_NEWS`] items. What the seat's turn opened
    /// with is cleared when that turn ends; what arrived during it (the
    /// answer to a deal it proposed) stays for its next turn, so each item
    /// is shown at the start of exactly one turn.
    pub fn diplomatic_news(&self) -> &'a [DiplomaticNews] {
        &self.sim.players[self.seat].diplomatic_news
    }

    /// The seat itself or a nation it has met.
    fn knows(&self, owner: usize) -> bool {
        owner == self.seat || self.sim.has_contact(self.seat, owner)
    }
}

#[cfg(test)]
mod tests;
