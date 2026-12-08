//! Read-only relationship state and structured diplomatic transitions.
use super::super::trace;
use super::{BARBARIANS, Pact, Simulation, TreatyOffer, WarObjective, WarPlan, WarReason};
use serde::Serialize;

#[derive(Clone, Serialize)]
pub(crate) struct DiplomacySnapshot {
    /// All directional arrays follow this player order.
    pub players: [usize; 2],
    pub names: [String; 2],
    pub alive: [bool; 2],
    pub first_contact: Option<i32>,
    /// None means no contact, distinct from explicit War.
    pub pact: Option<Pact>,
    pub vassalage: Option<(usize, super::vassalage::VassalAgreement)>,
    pub independence_reason: Option<String>,
    pub until: i32,
    pub trust: [i32; 2],
    pub religion_attitude: [i32; 2],
    pub relationship_memory: [super::relationships::RelationshipSnapshot; 2],
    pub embassy: [bool; 2],
    pub offer: Option<TreatyOffer>,
    pub war_plans: [Option<WarPlanSnapshot>; 2],
}
#[derive(Clone, Serialize)]
pub(crate) struct WarPlanSnapshot {
    pub countdown: i32,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective: Option<WarObjective>,
}
impl From<WarPlan> for WarPlanSnapshot {
    fn from(plan: WarPlan) -> Self {
        Self {
            countdown: plan.countdown,
            reason: plan.reason.observation_name().to_owned(),
            objective: plan.objective,
        }
    }
}
#[derive(Serialize)]
pub(crate) struct DiplomacyEvent {
    pub actor: usize,
    pub other: usize,
    pub action: &'static str,
    pub reason: &'static str,
    pub previous: Option<Pact>,
    pub current: Option<Pact>,
    pub offer: Option<TreatyOffer>,
}
impl trace::Payload for DiplomacyEvent {
    const KIND: &'static str = "diplomacy.transition";
}
impl Simulation {
    pub(crate) fn observe_diplomacy(&self) -> Vec<DiplomacySnapshot> {
        let mut pairs: Vec<_> = self
            .diplomacy
            .relations
            .iter()
            .filter(|&(&(a, b), _)| {
                [a, b]
                    .iter()
                    .all(|&owner| self.is_campaign_civilization(owner) || owner == BARBARIANS)
            })
            .collect();
        pairs.sort_by_key(|&(key, _)| *key);
        pairs
            .into_iter()
            .map(|(&(a, b), r)| DiplomacySnapshot {
                players: [a, b],
                religion_attitude: [self.religion_attitude(a, b), self.religion_attitude(b, a)],
                names: [self.players[a].name.clone(), self.players[b].name.clone()],
                alive: [self.player_alive(a), self.player_alive(b)],
                first_contact: r.first_contact,
                pact: r.first_contact.map(|_| r.pact),
                vassalage: [a, b].into_iter().find_map(|v| {
                    self.diplomacy
                        .vassalage
                        .agreements
                        .get(&v)
                        .filter(|agreement| [a, b].contains(&agreement.master))
                        .map(|agreement| (v, agreement.clone()))
                }),
                independence_reason: [a, b]
                    .into_iter()
                    .filter(|&v| {
                        self.vassal_master(v)
                            .is_some_and(|master| [a, b].contains(&master))
                    })
                    .find_map(|v| self.vassal_independence_reason(v).map(str::to_owned)),
                until: r.until,
                trust: r.trust,
                relationship_memory: [
                    self.observe_relationship(a, b),
                    self.observe_relationship(b, a),
                ],
                embassy: r.embassy,
                offer: r.offer.clone(),
                war_plans: [
                    self.ai
                        .memory
                        .war_plans
                        .get(&(a, b))
                        .copied()
                        .map(Into::into),
                    self.ai
                        .memory
                        .war_plans
                        .get(&(b, a))
                        .copied()
                        .map(Into::into),
                ],
            })
            .collect()
    }
    pub(super) fn trace_diplomacy(
        &mut self,
        actor: usize,
        other: usize,
        action: &'static str,
        reason: &'static str,
        previous: Option<Pact>,
        offer: Option<&TreatyOffer>,
    ) {
        let current = self.contacted_pact(actor, other);
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Civilization(actor),
                    trace::Entity::Civilization(other),
                ]
            },
            || DiplomacyEvent {
                actor,
                other,
                action,
                reason,
                previous,
                current,
                offer: offer.cloned(),
            },
        );
    }
}

impl WarReason {
    pub(super) fn observation_name(self) -> &'static str {
        match self {
            Self::Spoils => "spoils",
            Self::Hatred => "hatred",
            Self::Excuse => "excuse",
            Self::Alliance => "alliance",
            Self::Space => "space",
            Self::Behavior => "behavior",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Relation;
    use super::*;

    #[test]
    fn active_war_plan_metric_excludes_cooldowns_and_existing_wars() {
        use crate::analytics::{AnalysisOutput, Analyzer, analyzers::diplomacy::Diplomacy};
        use crate::sim::observation::Snapshot;

        let mut analyzer = Diplomacy::default();
        let mut out = AnalysisOutput::default();
        out.context("diplomacy", 30, None, None);
        let game = Simulation::new(crate::mapgen::generate(42));
        for (contact, alive, pact, countdowns, expected) in [
            (Some(1), [true, true], Some(Pact::Peace), [3, 0], 2),
            (Some(1), [true, true], Some(Pact::Ceasefire), [0, -20], 1),
            (Some(1), [true, true], Some(Pact::Peace), [-20, -1], 0),
            // Both stale zero and still-positive timers can outlive a treaty.
            (Some(1), [true, true], Some(Pact::War), [0, 3], 0),
            (Some(1), [false, true], Some(Pact::Peace), [3, 0], 0),
            (Some(1), [true, false], Some(Pact::Peace), [3, 0], 0),
            (None, [true, true], None, [3, 0], 0),
        ] {
            let pair = DiplomacySnapshot {
                players: [0, 1],
                religion_attitude: [0, 0],
                names: ["Romans".into(), "Inca".into()],
                alive,
                first_contact: contact,
                pact,
                vassalage: None,
                independence_reason: None,
                until: 0,
                trust: [0, 0],
                embassy: [false, false],
                offer: None,
                relationship_memory: std::array::from_fn(|_| game.observe_relationship(0, 1)),
                war_plans: countdowns.map(|countdown| {
                    Some(WarPlanSnapshot {
                        countdown,
                        reason: "hatred".into(),
                        objective: None,
                    })
                }),
            };
            let mut snapshot = Snapshot::new(30, trace::Phase::TurnEnd, 2);
            snapshot.insert("diplomacy", vec![pair]);
            analyzer.on_boundary(&snapshot, &mut out);
            assert_eq!(
                out.metrics["diplomacy.active_war_plans"], expected,
                "contact={contact:?}, alive={alive:?}, pact={pact:?}, timers={countdowns:?}"
            );
            if contact.is_some() {
                // Filtering the summary must not remove diagnostic memory.
                assert_eq!(
                    out.metrics["diplomacy.relationships"][0]["war_plans"][0]["countdown"],
                    countdowns[0]
                );
            }
        }
    }

    #[test]
    fn ai_pairs_capture_contact_treaty_and_expiry_without_player_messages() {
        let mut game = Simulation::new(crate::mapgen::generate(42));
        game.trace = trace::Collector::enabled(["*".to_owned()].into(), 1000);
        game.initialize_diplomatic_contact(1, 2);
        game.sign_pact(1, 2, Pact::Peace);
        let snapshots = game.observe_diplomacy();
        let pair = snapshots.iter().find(|p| p.players == [1, 2]).unwrap();
        assert_eq!(pair.pact, Some(Pact::Armistice));
        game.turn = pair.until;
        game.advance_diplomacy();
        let events = game.trace.drain();
        assert!(events.iter().any(|e| e.payload["action"] == "contact"));
        assert!(
            events
                .iter()
                .any(|e| e.payload["reason"] == "treaty_signed"
                    && e.payload["current"] == "Armistice")
        );
        assert!(
            events
                .iter()
                .any(|e| e.payload["reason"] == "treaty_timer_expired"
                    && e.payload["current"] == "Peace")
        );
    }
    #[test]
    fn uncontacted_storage_is_not_reported_as_war_and_order_is_stable() {
        let mut game = Simulation::new(crate::mapgen::generate(42));
        game.diplomacy.relations.clear();
        game.diplomacy.relations.insert((2, 3), Relation::default());
        game.diplomacy.relations.insert((1, 2), Relation::default());
        let pairs = game.observe_diplomacy();
        assert_eq!(pairs[0].players, [1, 2]);
        assert!(pairs.iter().all(|p| p.pact.is_none()));
        assert_eq!(
            serde_json::to_value(&pairs).unwrap(),
            serde_json::to_value(game.observe_diplomacy()).unwrap()
        );
    }
}
