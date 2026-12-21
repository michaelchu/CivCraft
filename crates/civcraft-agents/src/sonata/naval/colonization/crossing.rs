//! Recheck actual cargo, visibility and movement after each order. A loaded
//! ship cannot be freed for patrol or exploration even on a failed crossing.
use super::{Actor, Command, Memory, Mission, Stage, Tile, own, sites};
use crate::sonata::{
    constants::REVIEW_TURNS,
    geometry::Grid,
    memory::{Goal, PlanKind, Role},
    naval::{Sea, VOYAGE_MAX_RISK, danger, direction, sail_along, step},
    sites::suspect_cities,
};
use civcraft_sim::agent_api::{OwnUnit, TurnDuration};

impl Mission {
    /// A path is a prediction, not permission to cross a newly seen border
    /// or pass a newly sighted warship. Check again before each step.
    pub(super) fn travel(
        &mut self,
        actor: &mut Actor<'_, '_>,
        ship: &OwnUnit,
        path: &[Tile],
    ) -> Result<bool, &'static str> {
        for &next in path {
            let view = actor.view();
            let current = own(&view, ship.id).ok_or("lost_hull")?;
            if current.moves_left <= 0 {
                return Ok(false);
            }
            if view
                .tile(next.0, next.1)
                .is_none_or(|t| t.owner.is_some_and(|i| i != view.seat()))
                || view.sea_corner_blocked(current.kind, (current.x, current.y), next)
            {
                return Err("route_closed");
            }
            if danger(
                &view,
                Grid::new(&view),
                &[next],
                Some((current.kind, current.hp)),
            ) > VOYAGE_MAX_RISK
                && !(self.stage == Stage::Return
                    && super::recovery::escaping(&view, (current.x, current.y), next))
            {
                return Err("sea_threat");
            }
            if sail_along(actor, ship.id, &[next], 1) != Some(next) {
                return Ok(false);
            }
            self.progress = actor.view().turn();
            if self.stage == Stage::Sailing && !actor.view().can_found_at(self.site.0, self.site.1)
            {
                return Err("site_closed");
            }
        }
        Ok(true)
    }

    pub(super) fn sail(
        &mut self,
        actor: &mut Actor<'_, '_>,
        memory: &Memory,
    ) -> Result<(), &'static str> {
        let view = actor.view();
        let id = self.ship.ok_or("no_hull")?;
        let ship = own(&view, id).ok_or("lost_hull")?;
        let guard = self.guard.ok_or("missing_guard")?;
        let founder = self.founder.ok_or("missing_settler")?;
        let at = (ship.x, ship.y);
        if at != self.anchor {
            if [guard, founder]
                .iter()
                .any(|&u| view.transport_of(u) != Some(id))
            {
                return Err("incomplete_cargo");
            }
            let sea = sites::waters(&view, ship.kind);
            let reached = sea.charted(&view, ship.kind, at, 48);
            let path = Sea::route(&reached, self.anchor).ok_or("route_closed")?;
            if danger(&view, Grid::new(&view), &path, Some((ship.kind, ship.hp))) > VOYAGE_MAX_RISK
            {
                return Err("sea_threat");
            }
            if !self.travel(actor, &ship, &path)? {
                return Ok(());
            }
        }
        // Newly observed borders or hostile land units can invalidate a
        // previously sound site. Never disembark the civilian to test it.
        if !actor
            .view()
            .tile(self.site.0, self.site.1)
            .is_some_and(|t| t.visible)
            || !sites::open(&actor.view(), memory, self.site)
        {
            return Err("site_closed");
        }
        let toward = direction(&actor.view(), self.anchor, self.site).ok_or("bad_anchorage")?;
        for passenger in [guard, founder] {
            let view = actor.view();
            let u = own(&view, passenger).ok_or("lost_passenger")?;
            if view.transport_of(passenger).is_none() && (u.x, u.y) == self.site {
                continue;
            }
            // The soldier's new sight can reveal a city or enemy on the
            // far side of the beach. Keep the civilian aboard in that case.
            if passenger == founder && !sites::open(&view, memory, self.site) {
                return Err("site_closed");
            }
            if view.transport_of(passenger) != Some(id) {
                return Err("wrong_carrier");
            }
            if [guard, founder].iter().any(|&p| {
                view.transport_of(p) == Some(id) && own(&view, p).is_none_or(|u| u.moves_left <= 0)
            }) {
                return Ok(());
            }
            if !step(actor, passenger, toward)
                || actor.view().transport_of(passenger).is_some()
                || own(&actor.view(), passenger).is_none_or(|u| (u.x, u.y) != self.site)
            {
                return Err("landing_blocked");
            }
        }
        self.transition(actor, Stage::Ashore);
        Ok(())
    }

    pub(super) fn found(
        &mut self,
        actor: &mut Actor<'_, '_>,
        memory: &mut Memory,
    ) -> Result<bool, &'static str> {
        let view = actor.view();
        let settler = self.founder.ok_or("lost_settler")?;
        let guard = self.guard.ok_or("lost_guard")?;
        if ![settler, guard].iter().all(|&id| {
            view.transport_of(id).is_none()
                && own(&view, id).is_some_and(|u| (u.x, u.y) == self.site)
        }) {
            return Err("party_separated");
        }
        if own(&view, settler).is_none_or(|u| u.moves_left <= 0) {
            return Ok(false);
        }
        if !actor.apply(Command::FoundCity(settler)) {
            for tile in suspect_cities(&actor.view(), self.site) {
                memory.note_refused_site(tile);
            }
            return Err("founding_refused");
        }
        let view = actor.view();
        let city = view
            .cities()
            .into_iter()
            .find(|c| (c.x, c.y) == self.site)
            .ok_or("no_city")?;
        // Keep the soldier on the new city before reserve movement runs.
        let expiry = view
            .campaign_turn()
            .saturating_add(TurnDuration::new(REVIEW_TURNS));
        if let Some(plan) = memory.open_plan(PlanKind::Garrison, Goal::City(city.id), expiry) {
            memory.assign(guard, Role::Garrison, Some(plan));
            self.guard = None;
        }
        memory.review_due = true;
        actor.turn.trace(
            "colony_founded",
            &format!(
                "city={} port={} settler={} guard={} x={} y={} elapsed={}",
                city.id.get(),
                self.port.get(),
                settler.get(),
                guard.get(),
                self.site.0,
                self.site.1,
                actor.view().turn().saturating_sub(self.started)
            ),
        );
        Ok(true)
    }
}
