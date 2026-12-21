//! The same obligations apply when proposing a treaty and when answering
//! one, including during other seats' turns.

use super::super::{director::Director, victory};
use super::{Attitude, Concessions, Memory, Pact, SeatView, Tech, rivals, warned};
use civcraft_sim::agent_api::{DiplomaticNews, UnitKind};

/// The older strategic ladder is limited to the early game. Export risk
/// also covers modern arms, ships, aircraft, defensive units and artillery.
pub(super) fn military_advances() -> Vec<Tech> {
    let mut advances = super::military_ladder();
    for kind in UnitKind::all() {
        let stats = kind.stats();
        if (kind.is_military() || stats.defense > 0 || stats.bombard > 0)
            && let Some(tech) = kind.required_tech()
            && !advances.contains(&tech)
        {
            advances.push(tech);
        }
    }
    advances
}

#[derive(Clone, Copy, Default)]
pub(super) struct Policy {
    leader: bool,
    hostile: bool,
    unreliable: bool,
    trusted: bool,
}

impl Policy {
    pub(super) fn read(view: &SeatView<'_>, memory: &Memory, rival: usize) -> Self {
        let attitude = rivals::attitude(memory, rival);
        let relation = view.relations().into_iter().find(|r| r.rival == rival);
        let hostile = warned(memory, rival, view.turn())
            || attitude < memory.profile.diplomacy.hostile_at
            || relation.as_ref().is_none_or(|r| {
                r.pact == Pact::War || matches!(r.attitude, Attitude::Annoyed | Attitude::Furious)
            });
        // An offer can arrive before our next turn and the normal update
        // to our diplomatic record.
        let unreliable = memory.director.foreign.unreliable(rival)
            || view.diplomatic_news().iter().any(|news| {
                matches!(news,
                DiplomaticNews::PactBroken { by } |
                DiplomaticNews::DealEnded { broken_by: Some(by), .. } if *by == rival)
            });
        let trusted = attitude >= memory.profile.diplomacy.ally_trust
            && relation
                .is_some_and(|r| matches!(r.attitude, Attitude::Polite | Attitude::Gracious));
        Self {
            leader: memory.director.rival == Some(rival),
            hostile,
            unreliable,
            trusted,
        }
    }

    pub(super) fn risky(self) -> bool {
        self.leader || self.hostile || self.unreliable
    }

    pub(super) fn can_sell(self, tech: Tech, military: &[Tech]) -> bool {
        !(self.risky() && military.contains(&tech) || self.leader && victory::space_advance(tech))
    }

    /// Never turn an army risk into a price the buyer can simply exceed.
    /// Neutral partners may still pay cash or exchange civilian advances.
    pub(super) fn permits(
        self,
        d: &Director,
        give: &Concessions,
        get: &Concessions,
        military: &[Tech],
    ) -> bool {
        if give.gold_per_turn > d.support_room
            || !give
                .technologies()
                .all(|tech| self.can_sell(tech, military))
            || (give.protection() && (!self.trusted || d.crisis || d.recovering))
            || (give.passage() && !self.trusted)
            || (self.unreliable && (get.gold_per_turn > 0 || !get.resources().is_empty()))
        {
            return false;
        }
        if self.risky()
            && (give.protection()
                || give.passage()
                || !give.alliances().is_empty()
                || !give.embargoes().is_empty()
                || give.maps().next().is_some()
                || !give.cities().is_empty()
                || give.resources().iter().any(|r| r.is_strategic()))
        {
            return false;
        }
        true
    }
}

fn no_new_front(known: usize, alive: usize, pacts: impl IntoIterator<Item = Option<Pact>>) -> bool {
    known == alive && pacts.into_iter().all(|p| p == Some(Pact::Peace))
}

/// Voluntary submission transfers the applicant's existing wars. Decline
/// unassessable commitments and never end an allied war by separate surrender.
pub(super) fn can_take_vassal(
    view: &SeatView<'_>,
    memory: &Memory,
    rival: usize,
    kind: civcraft_sim::agent_api::VassalKind,
) -> bool {
    if kind == civcraft_sim::agent_api::VassalKind::Capitulation {
        return !super::war::allied_against(view, rival);
    }
    let relations = view.relations();
    !memory.director.crisis
        && !memory.director.recovering
        && no_new_front(
            relations.len(),
            view.victory_races().rivals_alive,
            relations
                .iter()
                .filter(|r| r.rival != rival && r.pact == Pact::Peace)
                .map(|r| view.pact_between(rival, r.rival)),
        )
}

/// Recheck the live position for interturn offers. The last review's
/// support room alone cannot account for another promise just signed.
/// Count all outgoing payments and no temporary receipts or Wealth.
pub(super) fn sustainable(view: &SeatView<'_>, amount: i32) -> bool {
    let Some(budget) = view.budget_at_rates(view.rates()) else {
        return false;
    };
    let outgoings: i32 = view.deals().iter().map(|d| d.gold_per_turn.0).sum();
    amount
        <= budget.city_gold
            - budget.coinage
            - budget.unit_upkeep
            - budget.building_upkeep
            - outgoings
}

/// Value only the research we would save. Buying an advance the turn
/// before finishing it should rarely beat a different, useful offer.
pub(super) fn research_saved(view: &SeatView<'_>, memory: &Memory, tech: Tech, cost: f64) -> f64 {
    if tech == view.researching()
        && let Some(budget) = view.budget_at_rates(view.rates())
        && budget.science > 0
        && let Some(turns) = view.research_turns_left(tech, budget.science)
    {
        return cost.min(f64::from(turns.max(0)) * f64::from(budget.science));
    }
    if memory.research_goal == Some(tech)
        || memory
            .director
            .signature
            .is_some_and(|kind| kind.required_tech() == Some(tech))
        || memory.victory.research(tech) > 0.
    {
        cost * 1.15
    } else {
        cost
    }
}

/// Compare only already acceptable, funded proposals. The same multiplier
/// is removed when tracing their value in gold.
pub(super) fn alignment(d: &Director, kind: &str) -> f64 {
    if !d.enabled {
        return 1.;
    }
    let p = &d.priorities;
    let score = match kind {
        "advance_purchase" | "advance_swap" | "advance_swap_gold" | "map_for_advance" => p.science,
        "advance_sale" => p.economy,
        "map_swap" => p.maritime.max(p.expansion),
        "strategic_import" => p.defense.max(p.offense),
        "alliance" | "containment" => p.diplomacy.max(p.defense),
        _ => p.diplomacy,
    };
    1. + f64::from(score.saturating_sub(50)) / 200.
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::Resource;

    #[test]
    fn voluntary_vassals_cannot_import_unassessed_wars() {
        let peace = Some(Pact::Peace);
        let war = Some(Pact::War);
        assert!(no_new_front(2, 2, [peace, peace]));
        assert!(!no_new_front(2, 3, [peace, peace]));
        assert!(!no_new_front(2, 2, [peace, war]));
        assert!(!no_new_front(2, 2, [None, peace]));
    }

    #[test]
    fn threats_cannot_buy_a_modern_army_or_the_means_to_build_one() {
        let military = military_advances();
        // Not just the ancient military ladder.
        assert!(military.contains(&Tech::MOTORIZED_TRANSPORTATION));
        let leader = Policy {
            leader: true,
            ..Default::default()
        };
        let ally = Policy::default();
        assert!(!leader.can_sell(Tech::MOTORIZED_TRANSPORTATION, &military));
        assert!(!leader.can_sell(Tech::SPACE_FLIGHT, &military));
        assert!(leader.can_sell(Tech::LITERATURE, &military));
        assert!(ally.can_sell(Tech::MOTORIZED_TRANSPORTATION, &military));
        let director = Director::default();
        let free = Concessions::default();
        let iron = free.add_resource(Resource::Iron);
        assert!(!leader.permits(&director, &iron, &free, &military));
        assert!(ally.permits(&director, &iron, &free, &military));
        let arms = free
            .add_technology(Tech::LITERATURE)
            .add_technology(Tech::GUNPOWDER);
        assert!(!leader.permits(&director, &arms, &free.set_gold(10000), &military));
        // Taking help and selling a harmless advance are still options.
        assert!(leader.permits(&director, &free, &arms, &military));
        assert!(leader.permits(
            &director,
            &free.add_technology(Tech::LITERATURE),
            &free.set_gold(50),
            &military
        ));
    }

    #[test]
    fn broken_promises_disfavor_credit_and_access_but_not_cash() {
        let policy = Policy {
            unreliable: true,
            ..Default::default()
        };
        let director = Director::default();
        let terms = Concessions::default();
        let advance = terms.add_technology(Tech::LITERATURE);
        assert!(!policy.permits(&director, &advance, &terms.set_gold_per_turn(20), &[]));
        assert!(!policy.permits(&director, &terms.set_passage(true), &terms, &[]));
        assert!(policy.permits(&director, &advance, &terms.set_gold(20), &[]));
    }

    #[test]
    fn a_deal_cannot_spend_the_armys_next_turn_of_support() {
        let mut d = Director::default();
        d.support_room = 4;
        let policy = Policy {
            trusted: true,
            ..Default::default()
        };
        let terms = Concessions::default();
        assert!(policy.permits(&d, &terms.set_gold_per_turn(4), &terms, &[]));
        assert!(!policy.permits(&d, &terms.set_gold_per_turn(5), &terms, &[]));
        d.crisis = true;
        assert!(!policy.permits(
            &d,
            &terms.set_protection(true),
            &terms.set_protection(true),
            &[]
        ));
    }
}
