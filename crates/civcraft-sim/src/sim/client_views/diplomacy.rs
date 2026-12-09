//! Diplomacy, treaty, and city deal projections.

use super::super::{Concessions, HUMAN, Simulation};
use super::{
    DealView, DiplomacyMeetingView, DiplomacyRivalView, Nation, Pact, TreatyOffer, TreatySideView,
};

impl Simulation {
    pub fn diplomacy_meeting_view(
        &self,
        owner: usize,
        draft: Option<TreatyOffer>,
    ) -> Option<DiplomacyMeetingView> {
        if owner == HUMAN {
            return None;
        }
        let leader = self.players.get(owner)?;
        let pact = self.pact(HUMAN, owner);
        let ai_offer = self.treaty_offer(owner);
        let next_pact = self.next_pact(HUMAN, owner);
        let offer = draft.or_else(|| ai_offer.clone()).unwrap_or_default();
        let connected = self.capitals_connected(HUMAN, owner);
        let sides = [HUMAN, owner].map(|side| {
            let other = if side == HUMAN { owner } else { HUMAN };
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
            luxuries.sort_by_key(|resource| format!("{resource:?}"));
            strategics.sort_by_key(|resource| format!("{resource:?}"));
            TreatySideView {
                spare_income: self.diplomacy.spare_income(side),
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
                        self.unit_by_id(id).map(|unit| {
                            (id, format!("{} ({}, {})", unit.kind.name(), unit.x, unit.y))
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
            pact,
            next_pact,
            offer,
            sides,
            vassal_offer: self.vassal_offer_view(owner),
            civilization_id: leader.civilization_id.clone(),
            leader_name: leader.leader_name(),
            civ_name: leader.name.clone(),
            attitude: self.attitude_word(owner),
            can_cancel_pact: pact != Pact::War && !self.diplomacy.same_vassal_group(HUMAN, owner),
            can_release: self.vassal_master(owner) == Some(HUMAN),
            can_protect: {
                let terms = Concessions::default().set_protection(true);
                [(HUMAN, owner), (owner, HUMAN)]
                    .iter()
                    .all(|&(a, b)| self.relational_terms_valid(a, b, &terms, pact))
            },
            alliance_targets: (0..self.players.len())
                .filter(|&target| {
                    let terms = Concessions::default().add_alliance(target);
                    [(HUMAN, owner), (owner, HUMAN)]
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
            us: self.nation(HUMAN),
            power: self.relative_power(owner),
            distrusts_us: self.promise_distrusted(owner, HUMAN),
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
        let (theirs, ours) = (army(owner), army(HUMAN));
        if theirs * 3 < ours * 2 {
            0
        } else if theirs * 2 > ours * 3 {
            2
        } else {
            1
        }
    }

    fn attitude_word(&self, owner: usize) -> &'static str {
        // Their side of the relationship, in tenths of attitude points.
        let love = self
            .diplomacy
            .relations
            .get(&Self::relation_key(HUMAN, owner))
            .map_or(0, |relation| relation.trust[1] / 10);
        match love {
            ..-500 => "Furious",
            -500..-100 => "Annoyed",
            -100..=100 => "Cautious",
            101..=500 => "Polite",
            _ => "Gracious",
        }
    }

    pub(super) fn deal_views(&self, owner: usize) -> Vec<DealView> {
        self.deals_between(HUMAN, owner)
            .map(|deal| {
                let [ours, theirs] =
                    [0, 1].map(|side| {
                        let mut items: Vec<String> = deal.resources[side]
                            .iter()
                            .map(|resource| format!("{resource:?}"))
                            .collect();
                        if deal.gold_per_turn[side] > 0 {
                            items.push(format!("{} gold per turn", deal.gold_per_turn[side]));
                        }
                        if deal.passage[side] {
                            items.push("Right of Passage".to_owned());
                        }
                        if deal.protection {
                            items.push("Mutual Protection".to_owned());
                        }
                        items.extend(deal.alliance.iter().map(|&target| {
                            format!("Military Alliance against {}", self.players[target].name)
                        }));
                        items.extend(deal.embargo[side].iter().map(|&target| {
                            format!("Embargo against {}", self.players[target].name)
                        }));
                        items
                    });
                DealView {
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
        (1..self.players.len())
            .any(|owner| self.can_negotiate(owner) || self.treaty_offer(owner).is_some())
    }

    pub fn diplomacy_overview_view(&self) -> Vec<DiplomacyRivalView> {
        (1..self.players.len())
            .filter_map(|owner| {
                let can_negotiate = self.can_negotiate(owner);
                let treaty_offer = self.treaty_offer(owner);
                if !can_negotiate && treaty_offer.is_none() {
                    return None;
                }
                let pact = self.pact(HUMAN, owner);
                Some(DiplomacyRivalView {
                    owner,
                    has_embassy: self.has_embassy(HUMAN, owner),
                    senate_veto: pact != Pact::War && self.senate_blocks_cancellation(HUMAN, owner),
                    vassal_status: self.vassal_status(owner),
                    treaty_offer,
                })
            })
            .collect()
    }

    pub fn treasury_view(&self, owner: usize) -> Option<i32> {
        self.players.get(owner).map(|player| player.gold)
    }

    pub fn player_name_view(&self, owner: usize) -> String {
        self.players
            .get(owner)
            .map_or_else(|| "Unknown nation".to_owned(), |player| player.name.clone())
    }

    pub fn worker_name_view(&self, unit_id: u32) -> String {
        self.unit_by_id(unit_id).map_or_else(
            || "Unavailable worker".to_owned(),
            |unit| format!("{} ({}, {})", unit.kind.name(), unit.x, unit.y),
        )
    }

    pub fn city_name_view(&self, city_id: u32) -> Option<String> {
        self.city_by_id(city_id).map(|city| city.name.clone())
    }
}
