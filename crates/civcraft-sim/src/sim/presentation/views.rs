//! Client-facing projection of presentation events.

use super::{AirMissionVisualKind, VisualEvent};
use crate::sim::Simulation;
use crate::sim::WorkKind;
use crate::sim::client_views::{RenderedCityView, RenderedUnitView};
use std::collections::VecDeque;

/// Render-ready copy of a transient simulation event. It replaces campaign
/// entity records with the same projections used by the normal world painter.
#[derive(Clone)]
pub enum PresentationEventView {
    Eruption {
        x: i32,
        y: i32,
        duration: f64,
    },
    /// The notice `notice`, said above the tile `x`, `y`.
    Caption {
        x: i32,
        y: i32,
        notice: u64,
        duration: f64,
    },
    Celebration {
        x: i32,
        y: i32,
        city: String,
        ended: bool,
        duration: f64,
    },
    Move {
        unit: RenderedUnitView,
        from: (i32, i32),
        to: (i32, i32),
        duration: f64,
    },
    Capture {
        unit: RenderedUnitView,
        duration: f64,
    },
    FoundCity {
        unit: RenderedUnitView,
        duration: f64,
    },
    WorkStarted {
        unit: RenderedUnitView,
        kind: WorkKind,
        duration: f64,
    },
    Fortify {
        unit: RenderedUnitView,
        duration: f64,
    },
    EnterHut {
        unit: RenderedUnitView,
        gold: bool,
        duration: f64,
    },
    Combat(Box<CombatPresentationView>),
    Shot(Box<ShotPresentationView>),
    AirMission(Box<AirMissionPresentationView>),
}

#[derive(Clone)]
pub enum AirMissionPresentationKind {
    Bombard {
        defender: Option<(RenderedUnitView, i32, i32)>,
        city: Option<RenderedCityView>,
    },
    CruiseMissileStrike {
        defender: Option<(RenderedUnitView, i32, i32)>,
        city: Option<RenderedCityView>,
    },
    NuclearStrike {
        intercepted_by_sdi: bool,
    },
    Recon,
    Rebase,
    SamIntercept {
        shot_down: bool,
    },
    AaUnitIntercept {
        aa_unit: RenderedUnitView,
        shot_down: bool,
    },
}

#[derive(Clone)]
pub struct AirMissionPresentationView {
    pub aircraft: RenderedUnitView,
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub outbound_facing: u8,
    pub return_facing: u8,
    pub kind: AirMissionPresentationKind,
    /// Duration of each flight leg (`from -> to` and, when applicable, `to -> from`).
    pub fly_duration: f64,
    /// Duration of the target-tile action (bombing run, SAM strike, AA fire).
    pub action_duration: f64,
    /// Duration of the post-action crash clip when shot down.
    pub outcome_duration: f64,
    pub duration: f64,
}

#[derive(Clone)]
pub struct CombatPresentationView {
    pub attacker: RenderedUnitView,
    pub defender: RenderedUnitView,
    pub hp: Vec<(i32, i32)>,
    pub battle_ended: bool,
    pub city: Option<RenderedCityView>,
    pub trajectory: Option<crate::sim::presentation::Trajectory>,
    pub animated: bool,
    /// Client may replace these defaults with the resolved source clip timings.
    pub round_durations: Vec<f64>,
    pub result_duration: f64,
    pub impact_duration: f64,
    pub duration: f64,
}

#[derive(Clone)]
pub struct ShotPresentationView {
    pub attacker: RenderedUnitView,
    pub target: (i32, i32),
    pub city: Option<RenderedCityView>,
    pub trajectory: Option<crate::sim::presentation::Trajectory>,
    /// Client may replace these defaults with the resolved source clip timings.
    pub attack_duration: f64,
    pub impact_duration: f64,
    pub duration: f64,
}

impl PresentationEventView {
    pub fn duration(&self) -> f64 {
        match self {
            Self::Eruption { duration, .. }
            | Self::Celebration { duration, .. }
            | Self::Caption { duration, .. }
            | Self::Move { duration, .. }
            | Self::Capture { duration, .. }
            | Self::FoundCity { duration, .. }
            | Self::WorkStarted { duration, .. }
            | Self::Fortify { duration, .. }
            | Self::EnterHut { duration, .. } => *duration,
            Self::Combat(combat) => combat.duration,
            Self::Shot(shot) => shot.duration,
            Self::AirMission(mission) => mission.duration,
        }
    }

    pub fn actors(&self) -> impl Iterator<Item = &RenderedUnitView> {
        match self {
            Self::Eruption { .. } | Self::Celebration { .. } | Self::Caption { .. } => [None, None],
            Self::Move { unit, .. }
            | Self::Capture { unit, .. }
            | Self::FoundCity { unit, .. }
            | Self::WorkStarted { unit, .. }
            | Self::Fortify { unit, .. }
            | Self::EnterHut { unit, .. } => [Some(unit), None],
            Self::Combat(combat) => [Some(&combat.attacker), Some(&combat.defender)],
            Self::Shot(shot) => [Some(&shot.attacker), None],
            Self::AirMission(mission) => match &mission.kind {
                AirMissionPresentationKind::Bombard {
                    defender: Some((defender, _, _)),
                    ..
                }
                | AirMissionPresentationKind::CruiseMissileStrike {
                    defender: Some((defender, _, _)),
                    ..
                } => [Some(&mission.aircraft), Some(defender)],
                AirMissionPresentationKind::AaUnitIntercept { aa_unit, .. } => {
                    [Some(&mission.aircraft), Some(aa_unit)]
                }
                _ => [Some(&mission.aircraft), None],
            },
        }
        .into_iter()
        .flatten()
    }
}

/// Fallback clip lengths in seconds, used until the client measures the art's
/// own clips; the client shares these rather than keeping copies.
pub const COMBAT_CLIP_SECONDS: f64 = 0.5;
pub const COMBAT_IMPACT_SECONDS: f64 = 0.100;

impl Simulation {
    pub(in crate::sim) fn has_visual_events(&self) -> bool {
        !(self.visual_events.own_phase.is_empty() && self.visual_events.queue.is_empty())
    }

    pub fn take_presentation_event_views(&mut self) -> VecDeque<PresentationEventView> {
        self.take_visual_events()
            .into_iter()
            .map(|event| self.presentation_event_view(event))
            .collect()
    }

    #[doc(hidden)]
    pub fn presentation_event_view_for_test(&self, event: VisualEvent) -> PresentationEventView {
        self.presentation_event_view(event)
    }

    fn presentation_event_view(&self, event: VisualEvent) -> PresentationEventView {
        let duration = event.duration();
        match event {
            VisualEvent::Eruption { x, y } => PresentationEventView::Eruption { x, y, duration },
            VisualEvent::Caption { x, y, notice } => PresentationEventView::Caption {
                x,
                y,
                notice,
                duration,
            },
            VisualEvent::Celebration { x, y, city, ended } => PresentationEventView::Celebration {
                x,
                y,
                city,
                ended,
                duration,
            },
            VisualEvent::Move { unit, from, to } => PresentationEventView::Move {
                unit: self.rendered_unit_override_view(&unit),
                from,
                to,
                duration,
            },
            VisualEvent::Capture { unit } => PresentationEventView::Capture {
                unit: self.rendered_unit_override_view(&unit),
                duration,
            },
            VisualEvent::FoundCity { unit } => PresentationEventView::FoundCity {
                unit: self.rendered_unit_override_view(&unit),
                duration,
            },
            VisualEvent::WorkStarted { unit, kind } => PresentationEventView::WorkStarted {
                unit: self.rendered_unit_override_view(&unit),
                kind,
                duration,
            },
            VisualEvent::Fortify { unit } => PresentationEventView::Fortify {
                unit: self.rendered_unit_override_view(&unit),
                duration,
            },
            VisualEvent::EnterHut { unit, gold } => PresentationEventView::EnterHut {
                gold,
                unit: self.rendered_unit_override_view(&unit),
                duration,
            },
            VisualEvent::Combat(combat) => {
                let mut attacker = self.rendered_unit_override_view(&combat.attacker);
                let mut defender = self.rendered_unit_override_view(&combat.defender);
                // Intentional Civ III-style presentation: face combatants
                // toward each other while preserving their stored facings.
                // FLC rows use SW, S, SE, E, NE, N, NW, W order. Combatants
                // should face one another regardless of their last move.
                if let Some(direction) =
                    (0..crate::sim::topology::EIGHT_WAY_DIRS.len()).find(|&direction| {
                        self.map_wrap
                            .eight_way_neighbor(attacker.x, attacker.y, direction)
                            == Some((defender.x, defender.y))
                    })
                    && let Some(facing) = self.map_wrap.flic_direction_index(direction)
                {
                    attacker.facing = facing;
                    defender.facing = (facing + 4) % 8;
                }
                let round_durations =
                    vec![COMBAT_CLIP_SECONDS; combat.hp.len().saturating_sub(1).max(1)];
                PresentationEventView::Combat(Box::new(CombatPresentationView {
                    attacker,
                    defender,
                    hp: combat.hp,
                    city: combat
                        .city
                        .as_ref()
                        .map(|city| self.rendered_city_override_view(city)),
                    trajectory: combat.trajectory,
                    battle_ended: combat.battle_ended,
                    animated: true,
                    round_durations,
                    result_duration: COMBAT_CLIP_SECONDS,
                    impact_duration: if combat.trajectory.is_some() {
                        COMBAT_IMPACT_SECONDS
                    } else {
                        0.0
                    },
                    duration,
                }))
            }
            VisualEvent::Shot(shot) => {
                let mut attacker = self.rendered_unit_override_view(&shot.attacker);
                if let Some(facing) =
                    self.facing_between((shot.attacker.x, shot.attacker.y), shot.target)
                {
                    attacker.facing = facing;
                }
                PresentationEventView::Shot(Box::new(ShotPresentationView {
                    attacker,
                    target: shot.target,
                    city: shot
                        .city
                        .as_ref()
                        .map(|city| self.rendered_city_override_view(city)),
                    trajectory: shot.trajectory,
                    attack_duration: COMBAT_CLIP_SECONDS,
                    impact_duration: if shot.trajectory.is_some() {
                        COMBAT_IMPACT_SECONDS
                    } else {
                        0.0
                    },
                    duration,
                }))
            }
            VisualEvent::AirMission(mission) => {
                let (fly_duration, action_duration, outcome_duration) = mission.default_timings();
                let outbound_facing = self
                    .facing_between(mission.from, mission.to)
                    .unwrap_or(mission.aircraft.facing);
                let return_facing = (outbound_facing + 4) % 8;
                let mut aircraft = self.rendered_unit_override_view(&mission.aircraft);
                aircraft.facing = outbound_facing;
                let kind = match mission.kind {
                    AirMissionVisualKind::Bombard { defender, city } => {
                        let defender = defender.map(|(unit, hp_before, hp_after)| {
                            let mut view = self.rendered_unit_override_view(&unit);
                            view.hp = hp_before;
                            (view, hp_before, hp_after)
                        });
                        AirMissionPresentationKind::Bombard {
                            defender,
                            city: city
                                .as_deref()
                                .map(|city| self.rendered_city_override_view(city)),
                        }
                    }
                    AirMissionVisualKind::CruiseMissileStrike { defender, city } => {
                        let defender = defender.map(|(unit, hp_before, hp_after)| {
                            let mut view = self.rendered_unit_override_view(&unit);
                            view.hp = hp_before;
                            (view, hp_before, hp_after)
                        });
                        AirMissionPresentationKind::CruiseMissileStrike {
                            defender,
                            city: city
                                .as_deref()
                                .map(|city| self.rendered_city_override_view(city)),
                        }
                    }
                    AirMissionVisualKind::NuclearStrike { intercepted_by_sdi } => {
                        AirMissionPresentationKind::NuclearStrike { intercepted_by_sdi }
                    }
                    AirMissionVisualKind::Recon => AirMissionPresentationKind::Recon,
                    AirMissionVisualKind::Rebase => AirMissionPresentationKind::Rebase,
                    AirMissionVisualKind::SamIntercept { shot_down } => {
                        AirMissionPresentationKind::SamIntercept { shot_down }
                    }
                    AirMissionVisualKind::AaUnitIntercept { aa_unit, shot_down } => {
                        let mut view = self.rendered_unit_override_view(&aa_unit);
                        view.facing = return_facing;
                        AirMissionPresentationKind::AaUnitIntercept {
                            aa_unit: view,
                            shot_down,
                        }
                    }
                };
                PresentationEventView::AirMission(Box::new(AirMissionPresentationView {
                    aircraft,
                    from: mission.from,
                    to: mission.to,
                    outbound_facing,
                    return_facing,
                    kind,
                    fly_duration,
                    action_duration,
                    outcome_duration,
                    duration,
                }))
            }
        }
    }
}
