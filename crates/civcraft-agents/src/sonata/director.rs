//! One strategic assessment for production, diplomacy, research and field
//! command. All inputs come from the seat or its own previous observations.
//! Commitments have inertia, but an invasion does not wait for a review.
mod forecast;
mod objectives;
mod signature;

use super::{
    Actor, campaigns::Fronts, civilization::Strategy, constants::REVIEW_TURNS, memory::Memory,
    rivals::Foreign,
};
use bincode::Options;
use civcraft_sim::agent_api::{SeatView, UnitKind};
use forecast::{History, Outlook};
use objectives::Objective;
pub(crate) use objectives::Priorities;
use serde::{Deserialize, Serialize};

/// Only fixed-size observations, never a copy of a map, city list or command
/// history. Off-turn prompts use these same commitments after a save/load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Director {
    pub(crate) enabled: bool,
    pub(crate) priorities: Priorities,
    pub(crate) fronts: Fronts,
    pub(crate) foreign: Foreign,
    pub(crate) rival: Option<usize>,
    pub(crate) aggression: u8,
    pub(crate) crisis: bool,
    pub(crate) recovering: bool,
    pub(crate) reserve: i32,
    /// Extra recurring GPT at the science floor, before new commitments.
    pub(crate) support_room: i32,
    pub(crate) signature: Option<UnitKind>,
    pub(crate) window: u8,
    pub(crate) golden: bool,
    pub(crate) obsolete: bool,
    history: History,
    focus: Objective,
    since: u32,
    recover_until: u32,
}

impl Director {
    // Reserve a hard upper bound in the seat's 64 KiB slot. A layout change
    // also requires a new version in memory.rs.
    pub(super) const MAX_BYTES: usize = 640;

    fn codec() -> impl Options {
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(Self::MAX_BYTES as u64)
    }

    pub(super) fn save(&self) -> Vec<u8> {
        Self::codec()
            .serialize(self)
            .expect("bounded strategy record")
    }

    pub(super) fn restore(bytes: &[u8]) -> Option<Self> {
        let plan: Self = Self::codec().deserialize(bytes).ok()?;
        (plan.enabled
            && plan.aggression <= 5
            && plan.rival.is_none_or(|s| s < super::constants::MAX_RIVALS)
            && plan.signature.is_none_or(|u| u.index() < UnitKind::count())
            && plan.window <= 100
            && plan.priorities.ranked()[0].1 <= 100
            && plan.reserve >= 0
            && plan.support_room >= 0)
            .then_some(plan)
    }

    pub(super) fn research_weight(&self, category: super::builds::Category) -> f64 {
        if !self.enabled {
            return 1.;
        }
        self.priorities.unlock_weight(category)
    }

    pub(super) fn signature_research(
        &self,
        view: &SeatView<'_>,
    ) -> Option<(civcraft_sim::agent_api::Tech, f64)> {
        signature::research(view, self)
    }
}

pub(super) fn review(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let turn = view.turn();
    let cities = view.cities();
    let old = memory.director;
    let outlook = Outlook::read(&view, memory, &cities);
    let national = view.national_preferences();
    let traits = Strategy::read(&view);
    let special = signature::opportunity(&view, &cities, &outlook);
    let d = &mut memory.director;
    d.aggression = national.map_or(3, |n| (3 + n.aggression) as u8);
    d.signature = special.kind;
    d.window = special.window;
    d.obsolete = special.obsolete;
    d.golden = special.golden;
    d.reserve = outlook.money.reserve;
    d.support_room = outlook.money.room;
    d.respond(turn, &outlook);
    let mut p = objectives::assess(traits, national, &outlook, d);
    memory.victory.prioritize(&mut p);
    p.protect(d.crisis, d.recovering, &outlook);
    d.commit(turn, p);
    d.history.observe(turn, &outlook);

    let changed = !old.history.started()
        || old.crisis != d.crisis
        || old.recovering != d.recovering
        || (old.window >= 60) != (d.window >= 60)
        || old.focus != d.focus
        || old.obsolete != d.obsolete;
    if changed {
        memory.review_due = true;
    }
    let evidence = changed || turn.is_multiple_of(REVIEW_TURNS);
    let identity = if evidence {
        view.civilization(view.seat())
            .and_then(|c| c.civilization_id)
    } else {
        None
    };
    actor
        .turn
        .trace("director", &d.report(&outlook, special.state));
    if evidence {
        let name = d.signature.map_or("none", |k| k.name());
        let opening = national.map(|n| n.starting_techs.map(|t| t.name()));
        actor.turn.trace("director_evidence", &format!(
            "identity={:?} starts={opening:?} aggression={} often={} unit={name:?} state={:?} golden={} goal={:?} reason={}",
            identity,
            d.aggression, national.map_or(0, |n| n.build_often), special.state,
            d.golden, memory.victory.goal, outlook.reason(d)
        ));
    }
}

impl Director {
    fn respond(&mut self, turn: u32, o: &Outlook) {
        let fronts = self.fronts.threatened_fronts();
        let fallen = o.lost_city || (o.war && o.uncovered && fronts > 0);
        self.crisis = fallen || fronts > 1 || o.money.insolvent;
        // A loss is remembered longer than a temporary cash squeeze. Do
        // not refresh this clock merely because the country is recovering.
        if fallen || fronts > 1 || (self.fronts.setbacks() >= 2 && o.depleted) {
            self.recover_until = turn.saturating_add(12);
        }
        self.recovering = turn < self.recover_until || o.disorder;
    }

    fn commit(&mut self, turn: u32, mut p: Priorities) {
        let (best, score) = p.ranked()[0];
        // Protect a recently chosen investment from small variations in
        // income. No inertia on a survival decision or lost opportunity.
        if self.history.started()
            && !self.crisis
            && best != self.focus
            && turn.saturating_sub(self.since) < 12
            && score < 90
            && p.get(self.focus).saturating_add(6) >= score
        {
            *p.get_mut(self.focus) = score + 1;
        }
        let (focus, _) = p.ranked()[0];
        if !self.history.started() || self.focus != focus {
            self.focus = focus;
            self.since = turn;
        }
        self.priorities = p;
    }

    fn report(&self, o: &Outlook, state: signature::State) -> String {
        let p = self.priorities;
        let ranked = p.ranked();
        let rival = self.rival.map_or_else(|| "-".into(), |v| v.to_string());
        format!(
            "focus={:?} support={:?},{:?} since={} defense={} expansion={} economy={} science={} culture={} offense={} maritime={} diplomacy={} industry={} crisis={} recovering={} fronts={} setbacks={} coast={} sea_loss={} rival={rival} room={} reserve={} net={} gold10={} beakers={} ports={} frontier={} window={} unit_state={state:?} golden={} reason={}",
            self.focus,
            ranked[1].0,
            ranked[2].0,
            self.since,
            p.defense,
            p.expansion,
            p.economy,
            p.science,
            p.culture,
            p.offense,
            p.maritime,
            p.diplomacy,
            p.industry,
            self.crisis,
            self.recovering,
            self.fronts.threatened_fronts(),
            self.fronts.setbacks(),
            self.fronts.coastal_pressure(),
            self.fronts.lost_at_sea(),
            self.support_room,
            self.reserve,
            o.money.net,
            o.money.gold10,
            o.money.beakers,
            o.ports,
            o.frontier,
            self.window,
            self.golden,
            o.reason(self)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::MAX_TRACE_DETAIL_BYTES;

    #[test]
    fn small_variations_do_not_cancel_a_project_but_a_crisis_does() {
        let mut d = Director {
            enabled: true,
            ..Default::default()
        };
        let o = Outlook {
            age: 100,
            left: 440,
            cities: 4,
            ..Default::default()
        };
        let mut p = Priorities {
            science: 75,
            industry: 74,
            ..Default::default()
        };
        d.commit(100, p);
        d.history.observe(100, &o);
        p.industry = 77;
        d.commit(101, p);
        assert_eq!(d.focus, Objective::Science);
        let mut restored = Director::restore(&d.save()).unwrap();
        restored.commit(115, p);
        assert_eq!(restored.focus, Objective::Industry);
        d.crisis = true;
        p.defense = 79;
        d.commit(102, p);
        assert_eq!(d.focus, Objective::Defense);
        assert_eq!(d.since, 102);
        assert!(d.report(&o, signature::State::Available).len() < MAX_TRACE_DETAIL_BYTES);
    }
}
