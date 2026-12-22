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

pub use crate::sim::Attitude;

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
    fn can_meet(&self, rival: usize) -> bool {
        rival != self.seat
            && rival < self.sim.players.len()
            && self.knows(rival)
            && self.sim.player_alive(rival)
            && self.sim.diplomatic_meeting_possible(self.seat, rival)
    }

    /// Whether a person decides for `rival`. An offer to a person waits for
    /// their next turn: `ProposeTreaty` then returns true once it is put to
    /// them, and the answer comes as diplomatic news. It lapses unanswered
    /// when this seat's next turn comes.
    pub fn answers_later(&self, rival: usize) -> bool {
        self.sim.is_human_controlled(rival)
    }

    /// Whether the seat may propose something to `rival` now. With a person
    /// it keeps silent for 32 turns after each approach.
    pub fn may_approach(&self, rival: usize) -> bool {
        self.can_meet(rival)
            && (!self.answers_later(rival) || self.sim.may_approach_person(self.seat, rival))
    }

    /// Revealed surplus resources on the other side of the trade screen.
    /// Eligibility and the terms of any actual offer are checked on submission.
    pub fn resource_imports(&self, rival: usize) -> Vec<Resource> {
        let _profile = self.profile();
        let sim = self.sim;
        if !self.can_meet(rival)
            || sim.diplomacy.embargoed(self.seat, rival)
            || !sim.capitals_connected(self.seat, rival)
        {
            return Vec::new();
        }
        let Some(capital) = sim.capital_of(rival) else {
            return Vec::new();
        };
        let mut imports: Vec<_> = sim
            .connected_resources(capital)
            .iter()
            .copied()
            .filter(|&resource| {
                (resource.is_strategic() || resource.is_luxury())
                    && sim.resource_visible_to(self.seat, resource)
                    && sim.spare_copies(rival, resource) > 0
            })
            .collect();
        imports.sort_by_key(|r| r.name());
        imports
    }

    /// Whether the meeting permits a world map clause. Use the engine's
    /// public clause check without exposing the other seat's research list.
    pub fn world_map_available(&self, rival: usize) -> bool {
        use crate::sim::{Concessions, TreatyMap};
        self.can_meet(rival)
            && self.sim.one_off_relational_terms_valid(
                self.seat,
                rival,
                &Concessions::default().set_map(Some(TreatyMap::World)),
            )
    }

    /// The trade table with `rival`; `None` unless the seat has met it and
    /// could open the diplomacy screen with it, as a person could.
    pub fn trade_table(&self, rival: usize) -> Option<TradeTable> {
        let _profile = self.profile();
        let sim = self.sim;
        if !self.can_meet(rival) {
            return None;
        }
        let tradeable = |giver: usize, receiver: usize| -> Vec<Tech> {
            Tech::all()
                .filter(|&tech| sim.tech_sell_price(giver, receiver, tech).is_some())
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
                attitude: sim.attitude_towards(rival, self.seat),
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
                let targets: Vec<_> = deal.embargo_targets().collect();
                Some(SeatDeal {
                    id: deal.id,
                    with: if side == 0 { b } else { a },
                    started_turn: deal.started,
                    gold_per_turn: (deal.gold_per_turn[side], deal.gold_per_turn[other]),
                    resources: (deal.resources[side].clone(), deal.resources[other].clone()),
                    passage: (deal.passage[side], deal.passage[other]),
                    mutual_protection: deal.protection,
                    embargo: (targets.clone(), targets),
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

/// The seat's own public Conquests catalog entry. These preferences do not
/// change the rules of play or disclose other players' intentions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NationalPreferences {
    pub starting_techs: [Tech; 2],
    /// RACE aggressionLevel, -2 through 2, before game settings.
    pub aggression: i32,
    /// RACE governor categories, in the published catalog's bit order.
    pub build_often: u32,
    pub favorite: crate::sim::Government,
    pub shunned: crate::sim::Government,
}

impl SeatView<'_> {
    pub fn national_preferences(&self) -> Option<NationalPreferences> {
        use crate::rules::civilizations;
        use crate::sim::Government;

        let id = self.sim.players[self.seat].civilization_id.as_deref()?;
        let entry = civilizations::all().iter().find(|c| c.id == id)?;
        let (favorite, shunned) = civilizations::favorite_and_shunned_governments(id)?;
        Some(NationalPreferences {
            starting_techs: entry.starting_techs,
            aggression: civilizations::aggression(id),
            build_often: civilizations::build_often(id),
            favorite: Government::from_rule_name(favorite)?,
            shunned: Government::from_rule_name(shunned)?,
        })
    }
}
