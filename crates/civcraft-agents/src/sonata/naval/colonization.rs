//! A civilian crossing is a commitment to one viable city. The port supplies
//! a hull and a spare defender, a nearby town can supply the population.
//! They compete for real workshops and upkeep, with no new rules for cargo.
//! Reserve the party until it founds, returns to a friendly port or is lost.

mod crossing;
mod recovery;
mod sites;
mod staging;

use super::{Actor, Memory, OwnCity, SeatView, UnitId, UnitKind, own, release};
use crate::sonata::plans::Survey;
use civcraft_sim::agent_api::{CityId, Command};
use serde::{Deserialize, Serialize};

pub(super) use recovery::rescue;
pub(crate) use staging::order;
type Tile = (i32, i32);

/// An expedition can stall on population, war, a closed strait or a ship
/// that cannot reach this port. Give other projects a chance after a stall.
const STALLED: u32 = 18;
const MAX_PREPARATION: u32 = 45;
const REVIEW: u32 = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Colonies {
    mission: Option<Mission>,
    review_after: u32,
    /// Delay a failed shore, not every other island in the region.
    avoid: Option<(Tile, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Stage {
    Muster,
    Sailing,
    Ashore,
    Return,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Mission {
    port: CityId,
    supplier: CityId,
    site: Tile,
    anchor: Tile,
    ship: Option<UnitId>,
    founder: Option<UnitId>,
    guard: Option<UnitId>,
    stage: Stage,
    started: u32,
    progress: u32,
    diverted: bool,
}

impl Colonies {
    pub(super) fn valid(&self) -> bool {
        let sane = |(x, y): Tile| (0..=65535).contains(&x) && (0..=65535).contains(&y);
        self.avoid.is_none_or(|(tile, _)| sane(tile))
            && self.mission.as_ref().is_none_or(|m| {
                let members = [m.ship, m.founder, m.guard];
                sane(m.site)
                    && sane(m.anchor)
                    && m.anchor != m.site
                    && m.progress >= m.started
                    && members
                        .iter()
                        .enumerate()
                        .all(|(i, id)| id.is_none() || !members[..i].contains(id))
                    && match m.stage {
                        Stage::Muster => true,
                        Stage::Sailing | Stage::Ashore => members.iter().all(Option::is_some),
                        Stage::Return => m.ship.is_some(),
                    }
            })
    }
}

pub(super) fn reserved(memory: &Memory, id: UnitId) -> bool {
    memory
        .maritime
        .colonies
        .mission
        .as_ref()
        .is_some_and(|m| [m.ship, m.founder, m.guard].contains(&Some(id)))
}

impl Mission {
    fn transition(&mut self, actor: &mut Actor<'_, '_>, stage: Stage) {
        self.stage = stage;
        self.progress = actor.view().turn();
        actor.turn.trace(
            "colony_stage",
            &format!(
                "stage={stage:?} port={} ship={} settler={} guard={} x={} y={}",
                self.port.get(),
                self.ship.map_or(0, UnitId::get),
                self.founder.map_or(0, UnitId::get),
                self.guard.map_or(0, UnitId::get),
                self.site.0,
                self.site.1
            ),
        );
    }

    fn release(&self, actor: &mut Actor<'_, '_>, memory: &mut Memory) {
        for id in [self.ship, self.guard, self.founder].into_iter().flatten() {
            let Some(unit) = own(&actor.view(), id) else {
                memory.unassign(id);
                continue;
            };
            if unit.busy {
                actor.apply(Command::Wake(id));
            }
            if self.founder == Some(id) {
                memory.unassign(id);
            } else {
                release(memory, id);
            }
        }
    }

    fn overdue(&self, now: u32) -> bool {
        now.saturating_sub(self.progress) >= STALLED
            || (self.stage == Stage::Muster && now.saturating_sub(self.started) >= MAX_PREPARATION)
    }

    fn invalid(
        &self,
        view: &SeatView<'_>,
        memory: &Memory,
        survey: &Survey,
    ) -> Option<&'static str> {
        if [self.ship, self.guard, self.founder]
            .into_iter()
            .flatten()
            .any(|id| own(view, id).is_none())
        {
            return Some("lost_member");
        }
        if self.overdue(view.turn()) {
            return Some("stalled");
        }
        if self.stage == Stage::Muster {
            if memory.director.crisis || memory.relief_due || survey.threatened(self.port) {
                return Some("home_defense");
            }
            if !survey.cities.iter().any(|c| c.id == self.port)
                || (self.founder.is_none() && !survey.cities.iter().any(|c| c.id == self.supplier))
            {
                return Some("lost_port");
            }
        }
        if !sites::open(view, memory, self.site) {
            return Some("site_closed");
        }
        None
    }

    /// If both passengers are still aboard, try one alternative from the
    /// actual ship's location. Otherwise bring back what remains.
    fn abandon(
        &mut self,
        actor: &mut Actor<'_, '_>,
        memory: &mut Memory,
        why: &'static str,
    ) -> bool {
        let turn = actor.view().turn();
        memory.maritime.colonies.avoid = Some((self.site, turn.saturating_add(3 * REVIEW)));
        if why == "site_closed"
            && !self.diverted
            && self.stage == Stage::Sailing
            && let Some(destination) = sites::diversion(&actor.view(), memory, self)
        {
            self.site = destination.site;
            self.anchor = destination.anchor;
            self.diverted = true;
            self.progress = turn;
            actor.turn.trace(
                "colony_divert",
                &format!("reason={why} x={} y={}", self.site.0, self.site.1),
            );
            return true;
        }
        actor.turn.trace(
            "colony_cancel",
            &format!(
                "reason={why} stage={:?} x={} y={}",
                self.stage, self.site.0, self.site.1
            ),
        );
        if self.stage != Stage::Muster && self.ship.is_some() {
            self.transition(actor, Stage::Return);
            return self.return_home(actor);
        }
        false
    }

    fn advance(&mut self, actor: &mut Actor<'_, '_>, memory: &mut Memory, survey: &Survey) -> bool {
        if self.stage == Stage::Return {
            return self.return_home(actor);
        }
        if let Some(why) = self.invalid(&actor.view(), memory, survey) {
            return self.abandon(actor, memory, why);
        }
        if self.stage == Stage::Muster && !self.assemble(actor, memory, survey) {
            return true;
        }
        if self.stage == Stage::Sailing {
            if let Err(why) = self.sail(actor, memory) {
                return self.abandon(actor, memory, why);
            }
            if self.stage == Stage::Sailing {
                return true;
            }
        }
        match self.found(actor, memory) {
            Ok(founded) => !founded,
            Err(why) => self.abandon(actor, memory, why),
        }
    }
}

pub(super) fn act(actor: &mut Actor<'_, '_>, memory: &mut Memory, survey: &Survey) {
    let now = survey.turn;
    let mut mission = if let Some(m) = memory.maritime.colonies.mission.take() {
        m
    } else {
        if now < memory.maritime.colonies.review_after
            || memory.director.crisis
            || memory.director.recovering
            || memory.relief_due
            || survey.cities.is_empty()
            || memory.diplomacy.government_wanted.is_some()
        {
            return;
        }
        memory.maritime.colonies.review_after = now.saturating_add(REVIEW);
        let Some(mission) = sites::plan(actor, memory, survey) else {
            return;
        };
        mission
    };
    if mission.advance(actor, memory, survey) {
        memory.maritime.colonies.mission = Some(mission);
    } else {
        mission.release(actor, memory);
        memory.maritime.colonies.review_after = now.saturating_add(REVIEW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn under_way() -> Mission {
        Mission {
            port: CityId::new(1),
            supplier: CityId::new(2),
            site: (10, 8),
            anchor: (11, 7),
            ship: Some(UnitId::new(10)),
            founder: Some(UnitId::new(11)),
            guard: Some(UnitId::new(12)),
            stage: Stage::Sailing,
            started: 50,
            progress: 60,
            diverted: false,
        }
    }

    #[test]
    fn saves_cargo_ownership_and_rejects_incomplete_or_aliased_passengers() {
        let mut m = Memory::default();
        m.director.enabled = true;
        m.maritime.colonies.mission = Some(under_way());
        let restored = Memory::decode(&m.encode()).unwrap();
        assert_eq!(restored.maritime, m.maritime);
        for id in 10..=12 {
            assert!(reserved(&restored, UnitId::new(id)));
        }
        assert!(!reserved(&restored, UnitId::new(13)));
        for guard in [None, Some(UnitId::new(11))] {
            m.maritime.colonies.mission = Some(Mission {
                guard,
                ..under_way()
            });
            assert!(Memory::decode(&m.encode()).is_none());
        }
    }

    #[test]
    fn stalled_or_perpetually_reassembling_jobs_expire() {
        let mut mission = under_way();
        assert!(!mission.overdue(60 + STALLED - 1));
        assert!(mission.overdue(60 + STALLED));
        mission.stage = Stage::Muster;
        mission.progress = 50 + MAX_PREPARATION - 1;
        assert!(mission.overdue(50 + MAX_PREPARATION));
    }
}
