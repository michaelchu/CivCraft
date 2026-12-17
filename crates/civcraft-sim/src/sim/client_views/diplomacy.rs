//! Diplomacy, treaty, and city deal projections.

use super::super::diplomacy::Concessions;
use super::super::{CityId, Simulation, UnitId, UnitKind};
use super::{Pact, Resource, Tech, TreatyOffer};

pub struct DiplomacyRivalView {
    pub owner: usize,
    pub has_embassy: bool,
    pub vassal_status: Option<String>,
    pub treaty_offer: Option<TreatyOffer>,
}

pub struct DiplomacyMeetingView {
    pub can_negotiate: bool,
    pub ai_offer: Option<TreatyOffer>,
    pub renewing_peace: bool,
    pub pact: Pact,
    pub next_pact: Option<Pact>,
    /// A Military Alliance with the human is running.
    pub allied: bool,
    pub offer: TreatyOffer,
    pub sides: [TreatySideView; 2],
    pub vassal_offer: Result<TreatyOffer, String>,
    pub civilization_id: Option<String>,
    pub leader_name: String,
    pub civ_name: String,
    /// How they feel about us.
    pub attitude: Attitude,
    /// Their age, which dresses the leader: 0 ancient to 3 modern.
    pub era_index: usize,
    pub can_cancel_pact: bool,
    pub can_release: bool,
    /// Whether a Mutual Protection pact could be signed now.
    pub can_protect: bool,
    /// Whom the two could go to war with together.
    pub alliance_targets: Vec<(usize, String)>,
    /// Every leader the arrows step through, in order.
    pub others: Vec<usize>,
    pub deals: Vec<DealView>,
    pub them: Nation,
    pub us: Nation,
    /// Their army against ours: 0 weaker, 1 a match, 2 stronger.
    pub power: usize,
    /// Their advances against ours: 0 behind, 1 level, 2 ahead.
    pub science: usize,
    /// Why goods cannot pass between us, when they cannot.
    pub trade_barrier: Option<TradeBarrier>,
    /// A broken deal makes them refuse to rely on our promises.
    pub distrusts_us: bool,
    /// Their offer is a demand, and turning it down may mean war.
    pub threatens: bool,
    /// What they are about to say about our units on their land, and the
    /// city they name.
    pub border_demand: Option<crate::sim::diplomacy::borders::BorderDemand>,
    pub border_city: String,
    /// What we may say about their units on ours.
    pub border_complaint: Option<crate::sim::diplomacy::borders::BorderDemand>,
    pub turn: i32,
}

/// Why luxuries and resources cannot be traded with a rival.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeBarrier {
    /// We have promised them an embargo.
    OurEmbargo,
    /// They have promised one against us.
    TheirEmbargo,
    /// Our capitals are not joined; a road would do, as they share our
    /// continent.
    NoRoad,
    /// Our capitals are not joined, and only the sea lies between.
    NoSeaRoute,
}

/// How a civilization and its leader are named in speech.
#[derive(Debug, Clone, Default)]
pub struct Nation {
    pub leader: String,
    pub name: String,
    pub noun: String,
    pub adjective: String,
}

/// How a leader feels about the human, from their side of the relationship.
pub use crate::sim::agent_api::Attitude;

/// A worker one side could hand over in a treaty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreatyWorker {
    pub id: UnitId,
    pub kind: UnitKind,
    pub x: i32,
    pub y: i32,
}

/// One term of a running deal, as the client words it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DealItem {
    Resource(Resource),
    GoldPerTurn(i32),
    RightOfPassage,
    MutualProtection,
    /// A military alliance against this nation.
    AllianceAgainst(String),
    /// An embargo against this nation.
    EmbargoAgainst(String),
}

pub struct DealView {
    pub peace: bool,
    pub id: crate::sim::DealId,
    pub ours: Vec<DealItem>,
    pub theirs: Vec<DealItem>,
    /// Turns until either side may cancel; 0 once it may.
    pub turns_left: i32,
}

pub struct TreatySideView {
    pub gold: i32,
    pub technologies: Vec<(Tech, String)>,
    pub cities: Vec<(CityId, String)>,
    /// Gold per turn this side can still promise.
    pub spare_income: i32,
    /// Spare copies it could send; empty unless the capitals are connected.
    pub luxuries: Vec<Resource>,
    pub strategics: Vec<Resource>,
    /// Whether this side could grant Right of Passage now.
    pub can_grant_passage: bool,
    pub can_trade_world_map: bool,
    pub workers: Vec<TreatyWorker>,
    /// Civilizations this side could introduce to the other.
    pub contacts: Vec<(usize, String)>,
    /// Civilizations this side could promise to stop trading with.
    pub embargo_targets: Vec<(usize, String)>,
}

impl Simulation {
    pub fn diplomacy_meeting_view(
        &self,
        owner: usize,
        draft: Option<TreatyOffer>,
    ) -> Option<DiplomacyMeetingView> {
        if self.is_viewer(owner) {
            return None;
        }
        let leader = self.players.get(owner)?;
        let pact = self.pact(self.viewer(), owner);
        let ai_offer = self.treaty_offer(owner);
        let next_pact = self.next_pact(self.viewer(), owner);
        let renewing_peace = self.renewing_peace(owner);
        let offer = draft
            .filter(|_| !renewing_peace)
            .or_else(|| ai_offer.clone())
            .unwrap_or_default();
        let connected = !self.diplomacy.embargoed(self.viewer(), owner)
            && self.capitals_connected(self.viewer(), owner);
        let sides = [self.viewer(), owner].map(|side| {
            let other = if self.is_viewer(side) {
                owner
            } else {
                self.viewer()
            };
            let spares = self
                .capital_of(side)
                .filter(|_| connected)
                .map(|capital| self.connected_resources(capital).to_vec())
                .unwrap_or_default()
                .into_iter()
                .filter(|&resource| self.spare_copies(side, resource) > 0);
            let (mut luxuries, mut strategics): (Vec<_>, Vec<_>) = spares
                .filter(|resource| resource.is_luxury() || resource.is_strategic())
                .partition(|resource| resource.is_luxury());
            luxuries.sort_by_key(|resource| resource.name());
            strategics.sort_by_key(|resource| resource.name());
            TreatySideView {
                spare_income: self.trade_income(side),
                can_trade_world_map: self.either_knows(side, other, Tech::NAVIGATION),
                can_grant_passage: self.relational_terms_valid(
                    side,
                    other,
                    &Concessions::default().set_passage(true),
                    pact,
                ),
                workers: self
                    .treaty_trade_workers(side, other)
                    .into_iter()
                    .filter_map(|id| {
                        self.unit_by_id(id).map(|unit| TreatyWorker {
                            id,
                            kind: unit.kind,
                            x: unit.x,
                            y: unit.y,
                        })
                    })
                    .collect(),
                contacts: self
                    .treaty_trade_contacts(side, other)
                    .into_iter()
                    .map(|id| (id, self.players[id].name.clone()))
                    .collect(),
                embargo_targets: self
                    .treaty_embargo_targets(side, other)
                    .into_iter()
                    .map(|id| (id, self.players[id].name.clone()))
                    .collect(),
                luxuries,
                strategics,
                gold: self.players[side].gold,
                technologies: self
                    .treaty_trade_technologies(side, other)
                    .into_iter()
                    .map(|tech| (tech, tech.name().to_owned()))
                    .collect(),
                cities: self
                    .treaty_trade_cities(side, other)
                    .into_iter()
                    .filter_map(|id| self.city_by_id(id).map(|city| (id, city.name.clone())))
                    .collect(),
            }
        });
        Some(DiplomacyMeetingView {
            can_negotiate: self.can_negotiate(owner),
            ai_offer,
            renewing_peace,
            pact,
            next_pact,
            allied: self.allied(self.viewer(), owner),
            offer,
            sides,
            vassal_offer: self.vassal_offer_view(owner),
            civilization_id: leader.civilization_id.clone(),
            leader_name: leader.leader_name(),
            civ_name: leader.name.clone(),
            attitude: self.attitude_toward_human(owner),
            can_cancel_pact: pact != Pact::War
                && !self.diplomacy.same_vassal_group(self.viewer(), owner),
            can_release: self.vassal_master(owner) == Some(self.viewer()),
            can_protect: {
                let terms = Concessions::default().set_protection(true);
                [(self.viewer(), owner), (owner, self.viewer())]
                    .iter()
                    .all(|&(a, b)| self.relational_terms_valid(a, b, &terms, pact))
            },
            alliance_targets: (0..self.players.len())
                .filter(|&target| {
                    let terms = Concessions::default().add_alliance(target);
                    [(self.viewer(), owner), (owner, self.viewer())]
                        .iter()
                        .all(|&(a, b)| self.relational_terms_valid(a, b, &terms, pact))
                })
                .map(|target| (target, self.players[target].name.clone()))
                .collect(),
            others: self
                .diplomacy_overview_view()
                .iter()
                .map(|rival| rival.owner)
                .collect(),
            deals: self.deal_views(owner),
            them: self.nation(owner),
            us: self.nation(self.viewer()),
            power: self.relative_power(owner),
            trade_barrier: self.trade_barrier(owner),
            science: {
                let (theirs, ours) = (
                    self.players[owner].known.len(),
                    self.players[self.viewer()].known.len(),
                );
                // Two advances either way still count as level.
                if theirs + 2 < ours {
                    0
                } else if theirs > ours + 2 {
                    2
                } else {
                    1
                }
            },
            distrusts_us: self.promise_distrusted(owner, self.viewer()),
            threatens: self.demands_tribute(owner),
            border_demand: self.border_demand(owner),
            border_city: self.border_demand_city(owner).unwrap_or_default().into(),
            border_complaint: self.border_complaint(owner),
            turn: self.turn,
            era_index: self.research_era(owner).index(),
        })
    }

    pub(super) fn nation(&self, owner: usize) -> Nation {
        let player = &self.players[owner];
        let rules = player
            .civilization_id
            .as_deref()
            .and_then(crate::rules::civilizations::by_id);
        Nation {
            leader: player.leader_name(),
            name: player.name.clone(),
            noun: rules.map_or_else(|| player.name.clone(), |rules| rules.noun.clone()),
            adjective: rules.map_or_else(|| player.name.clone(), |rules| rules.adjective.clone()),
        }
    }

    fn trade_barrier(&self, owner: usize) -> Option<TradeBarrier> {
        if self.diplomacy.embargoes_target(self.viewer(), owner) {
            return Some(TradeBarrier::OurEmbargo);
        }
        if self.diplomacy.embargoes_target(owner, self.viewer()) {
            return Some(TradeBarrier::TheirEmbargo);
        }
        if self.capitals_connected(self.viewer(), owner) {
            return None;
        }
        let (ours, theirs) = (self.capital_of(self.viewer())?, self.capital_of(owner)?);
        let labels = self.continent_labels();
        let land =
            |city: &crate::sim::City| labels.get(self.map_wrap.index(city.x, city.y)).copied();
        Some(if land(ours) == land(theirs) {
            TradeBarrier::NoRoad
        } else {
            TradeBarrier::NoSeaRoute
        })
    }

    fn relative_power(&self, owner: usize) -> usize {
        let army = |side: usize| -> i32 {
            self.units
                .iter()
                .filter(|unit| unit.owner == side)
                .map(|unit| {
                    let stats = unit.kind.stats();
                    stats.attack + stats.defense
                })
                .sum()
        };
        let (theirs, ours) = (army(owner), army(self.viewer()));
        if theirs * 3 < ours * 2 {
            0
        } else if theirs * 2 > ours * 3 {
            2
        } else {
            1
        }
    }

    fn attitude_toward_human(&self, owner: usize) -> Attitude {
        self.attitude_towards(owner, self.viewer())
    }

    pub(super) fn deal_views(&self, owner: usize) -> Vec<DealView> {
        self.deals_between(self.viewer(), owner)
            .map(|deal| {
                let [ours, theirs] =
                    [0, 1].map(|side| {
                        let mut items: Vec<DealItem> = deal.resources[side]
                            .iter()
                            .map(|&resource| DealItem::Resource(resource))
                            .collect();
                        if deal.gold_per_turn[side] > 0 {
                            items.push(DealItem::GoldPerTurn(deal.gold_per_turn[side]));
                        }
                        if deal.passage[side] {
                            items.push(DealItem::RightOfPassage);
                        }
                        if deal.protection {
                            items.push(DealItem::MutualProtection);
                        }
                        items.extend(deal.alliance.iter().map(|&target| {
                            DealItem::AllianceAgainst(self.players[target].name.clone())
                        }));
                        items.extend(deal.embargo_targets().map(|target| {
                            DealItem::EmbargoAgainst(self.players[target].name.clone())
                        }));
                        items
                    });
                DealView {
                    peace: deal.peace,
                    id: deal.id,
                    ours,
                    theirs,
                    turns_left: (deal.started + crate::sim::diplomacy::deals::DEAL_TURNS
                        - self.turn)
                        .max(0),
                }
            })
            .collect()
    }

    pub fn has_diplomacy_rivals(&self) -> bool {
        (0..self.players.len()).any(|owner| {
            !self.is_viewer(owner)
                && (self.can_negotiate(owner) || self.treaty_offer(owner).is_some())
        })
    }

    pub fn diplomacy_overview_view(&self) -> Vec<DiplomacyRivalView> {
        (0..self.players.len())
            .filter(|&owner| !self.is_viewer(owner))
            .filter_map(|owner| {
                let can_negotiate = self.can_negotiate(owner);
                let treaty_offer = self.treaty_offer(owner);
                if !can_negotiate && treaty_offer.is_none() {
                    return None;
                }
                Some(DiplomacyRivalView {
                    owner,
                    has_embassy: self.has_embassy(self.viewer(), owner),
                    vassal_status: self.vassal_status(owner),
                    treaty_offer,
                })
            })
            .collect()
    }

    pub fn treasury_view(&self, owner: usize) -> Option<i32> {
        self.players.get(owner).map(|player| player.gold)
    }

    pub fn player_name_view(&self, owner: usize) -> Option<String> {
        self.players.get(owner).map(|player| player.name.clone())
    }

    /// The worker's kind and position, if it still exists.
    pub fn worker_view(&self, unit_id: UnitId) -> Option<(UnitKind, i32, i32)> {
        self.unit(unit_id).map(|unit| (unit.kind, unit.x, unit.y))
    }

    pub fn city_name_view(&self, city_id: CityId) -> Option<String> {
        self.city(city_id).map(|city| city.name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::TradeBarrier;
    use crate::sim::{HUMAN, Pact, Simulation};

    #[test]
    fn capitals_on_one_continent_without_a_road_need_one() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 10);
        let theirs = game.east_by((10, 10), 8);
        game.create_city(1, theirs.0, theirs.1);
        game.sign_pact(HUMAN, 1, Pact::Peace);
        assert!(game.capital_of(HUMAN).is_some() && game.capital_of(1).is_some());
        assert_eq!(game.trade_barrier(1), Some(TradeBarrier::NoRoad));
    }
}
