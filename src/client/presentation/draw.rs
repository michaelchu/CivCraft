//! Drawing the event that is playing back on the world map.
use super::{
    AirMissionPhase, Assets, Color, Game, PresentationEventView, TILE_W, Vec2, WORLD_ART_SCALE,
    air_mission_phase, attack_action, combat_impact_duration, combat_phase, draw_circle,
    draw_circle_lines, draw_line, map_view, vec2, world,
};

impl Game {
    pub(in crate::client) fn draw_playback(&self, assets: &Assets, view: world::WorldMapView) {
        let Some(event) = self.presentation.playback.events.front() else {
            return;
        };
        if matches!(
            event,
            PresentationEventView::WorkStarted { .. }
                | PresentationEventView::Fortify { .. }
                | PresentationEventView::EnterHut { .. }
        ) {
            return;
        }
        let progress = self.presentation.playback.progress();
        if let PresentationEventView::Eruption { x, y, .. } = *event {
            assets.art_tileset.draw_eruption(
                progress,
                view.project(self.sim.map_wrap(), x, y),
                view.zoom,
            );
            return;
        }
        if let PresentationEventView::Celebration { x, y, ended, .. } = *event {
            if !ended {
                assets.art_tileset.draw_fireworks(
                    self.presentation.stage_clock.time(),
                    view.project(self.sim.map_wrap(), x, y),
                    view.zoom,
                );
            }
            return;
        }
        if let PresentationEventView::AirMission(mission) = event {
            self.draw_air_mission(assets, view, mission, progress);
            return;
        }
        self.draw_playback_actors(assets, view, event, progress);
        self.draw_playback_impact(assets, view, event);
    }

    /// One fixed-wing, missile or nuclear mission: target, effect, then aircraft.
    fn draw_air_mission(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        mission: &crate::sim::AirMissionPresentationView,
        progress: f32,
    ) {
        let project = |x, y| view.project(self.sim.map_wrap(), x, y);
        let elapsed = f64::from(progress) * mission.duration;
        let phase = air_mission_phase(mission, elapsed);
        let from_center = project(mission.from.0, mission.from.1);
        let to_center = project(mission.to.0, mission.to.1);
        let period = self.sim.map_wrap().width() as f32 * TILE_W * view.zoom;
        let dx = map_view::shortest_wrapped_delta(to_center.x - from_center.x, period);
        let dy = to_center.y - from_center.y;
        let flight_vector = vec2(dx, dy);

        if let crate::sim::AirMissionPresentationKind::NuclearStrike { intercepted_by_sdi } =
            mission.kind
        {
            self.draw_nuclear_mission(
                assets,
                view,
                mission,
                phase,
                (from_center, to_center),
                intercepted_by_sdi,
            );
            return;
        }
        self.draw_air_mission_target(assets, view, mission, phase, to_center);
        if self.draw_air_mission_effect(assets, view, mission, phase, to_center) {
            return;
        }
        self.draw_mission_aircraft(
            assets,
            view,
            mission,
            phase,
            (from_center, to_center),
            flight_vector,
        );
    }

    /// Nuclear launch, incoming trail or SDI laser, then the blast clip.
    fn draw_nuclear_mission(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        mission: &crate::sim::AirMissionPresentationView,
        phase: AirMissionPhase,
        (from_center, to_center): (Vec2, Vec2),
        intercepted_by_sdi: bool,
    ) {
        use super::super::tileset::UnitArtAction as Action;
        let palette_index = self.sim.player_team_palette_view(mission.aircraft.owner);
        let unit_zoom = view.zoom * WORLD_ART_SCALE;
        match phase {
            AirMissionPhase::Outbound(t) => {
                let _ = assets.art_tileset.draw_unit(
                    mission.aircraft.kind,
                    mission.aircraft.owner,
                    palette_index,
                    0,
                    mission.aircraft.dress,
                    Action::Capture,
                    t,
                    Some(mission.fly_duration as f32),
                    from_center,
                    unit_zoom,
                    false,
                );
            }
            AirMissionPhase::Action(t) => {
                let _ = assets.art_tileset.draw_unit(
                    mission.aircraft.kind,
                    mission.aircraft.owner,
                    palette_index,
                    0,
                    mission.aircraft.dress,
                    Action::Run,
                    t,
                    Some(mission.action_duration as f32),
                    to_center,
                    unit_zoom,
                    false,
                );
                if intercepted_by_sdi {
                    let drawn = assets
                        .art_tileset
                        .draw_sdi_effect(0, t, to_center, view.zoom);
                    if !drawn {
                        draw_line(
                            to_center.x + 80.0 * view.zoom,
                            to_center.y - 120.0 * view.zoom,
                            to_center.x,
                            to_center.y - 12.0 * view.zoom,
                            (3.0 * view.zoom).max(2.0),
                            Color::from_rgba(120, 235, 255, 240),
                        );
                    }
                }
            }
            AirMissionPhase::Crash(t) | AirMissionPhase::Return(t) => {
                let blast_action = if intercepted_by_sdi {
                    Action::Victory
                } else {
                    Action::Death
                };
                let _ = assets.art_tileset.draw_unit(
                    mission.aircraft.kind,
                    mission.aircraft.owner,
                    palette_index,
                    0,
                    mission.aircraft.dress,
                    blast_action,
                    t,
                    Some(mission.outcome_duration as f32),
                    to_center,
                    unit_zoom,
                    false,
                );
            }
        }
    }

    /// The ground or naval target, or the firing AA unit, under the aircraft.
    fn draw_air_mission_target(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        mission: &crate::sim::AirMissionPresentationView,
        phase: AirMissionPhase,
        to_center: Vec2,
    ) {
        use super::super::tileset::UnitArtAction as Action;
        // 1. Draw any ground/naval target or firing AA unit underneath the aircraft.
        match &mission.kind {
            crate::sim::AirMissionPresentationKind::Bombard {
                defender: Some((defender, hp_before, hp_after)),
                ..
            }
            | crate::sim::AirMissionPresentationKind::CruiseMissileStrike {
                defender: Some((defender, hp_before, hp_after)),
                ..
            } => {
                let mut def = defender.clone();
                let (def_action, def_progress, def_duration) = match phase {
                    AirMissionPhase::Outbound(_) => (Action::Default, 0.0, None),
                    AirMissionPhase::Action(t) if t < 0.5 => {
                        def.hp = *hp_before;
                        (
                            Action::Defend,
                            t * 2.0,
                            Some((mission.action_duration * 0.5) as f32),
                        )
                    }
                    AirMissionPhase::Action(t) => {
                        def.hp = *hp_after;
                        if *hp_after <= 0 {
                            (
                                Action::Death,
                                (t - 0.5) * 2.0,
                                Some((mission.action_duration * 0.5) as f32),
                            )
                        } else {
                            (
                                Action::Defend,
                                1.0,
                                Some((mission.action_duration * 0.5) as f32),
                            )
                        }
                    }
                    AirMissionPhase::Return(_) | AirMissionPhase::Crash(_) => {
                        def.hp = *hp_after;
                        if *hp_after <= 0 {
                            (Action::Death, 1.0, Some(0.5))
                        } else {
                            (Action::Default, 0.0, None)
                        }
                    }
                };
                if !(*hp_after <= 0 && matches!(phase, AirMissionPhase::Return(_))) {
                    self.draw_unit_at_zoom(
                        assets,
                        &def,
                        to_center,
                        1,
                        def_action,
                        def_progress,
                        def_duration,
                        view.zoom,
                    );
                    self.draw_unit_health_at_zoom(assets, &def, to_center, view.zoom);
                }
            }
            crate::sim::AirMissionPresentationKind::AaUnitIntercept { aa_unit, .. } => {
                let (aa_action, aa_progress, aa_duration) = match phase {
                    AirMissionPhase::Action(t) => {
                        (Action::Attack, t, Some(mission.action_duration as f32))
                    }
                    _ => (Action::Default, 0.0, None),
                };
                self.draw_unit_at_zoom(
                    assets,
                    aa_unit,
                    to_center,
                    1,
                    aa_action,
                    aa_progress,
                    aa_duration,
                    view.zoom,
                );
                self.draw_unit_health_at_zoom(assets, aa_unit, to_center, view.zoom);
            }
            _ => {}
        }
    }

    /// The explosion or SAM launch on the target tile. Returns true when the
    /// mission has no aircraft left to draw (a cruise missile is consumed).
    fn draw_air_mission_effect(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        mission: &crate::sim::AirMissionPresentationView,
        phase: AirMissionPhase,
        to_center: Vec2,
    ) -> bool {
        use super::super::tileset::UnitArtAction as Action;
        // 2. Draw the target explosion / SAM launch animation on the target tile.
        if let AirMissionPhase::Action(t) = phase {
            match &mission.kind {
                crate::sim::AirMissionPresentationKind::Bombard { .. } => {
                    let palette_index = self.sim.player_team_palette_view(mission.aircraft.owner);
                    // Civ III stores each aircraft's dedicated bomb explosion
                    // clip (`BomberBomb.flc`, `FighterBomb.flc`, etc.) in VICTORY.
                    let drawn = assets.art_tileset.draw_unit(
                        mission.aircraft.kind,
                        mission.aircraft.owner,
                        palette_index,
                        mission.outbound_facing,
                        mission.aircraft.dress,
                        Action::Victory,
                        t,
                        Some(mission.action_duration as f32),
                        to_center,
                        view.zoom * WORLD_ART_SCALE,
                        false,
                    );
                    if !drawn {
                        let _ = assets.art_tileset.draw_bomb_effect(
                            mission.outbound_facing,
                            t,
                            to_center,
                            view.zoom,
                        );
                    }
                }
                crate::sim::AirMissionPresentationKind::CruiseMissileStrike { .. } => {
                    let palette_index = self.sim.player_team_palette_view(mission.aircraft.owner);
                    let drawn = assets.art_tileset.draw_unit(
                        mission.aircraft.kind,
                        mission.aircraft.owner,
                        palette_index,
                        0,
                        mission.aircraft.dress,
                        Action::Death,
                        t,
                        Some(mission.action_duration as f32),
                        to_center,
                        view.zoom * WORLD_ART_SCALE,
                        false,
                    );
                    if !drawn {
                        let _ = assets.art_tileset.draw_bomb_effect(
                            mission.outbound_facing,
                            t,
                            to_center,
                            view.zoom,
                        );
                    }
                    return true;
                }
                crate::sim::AirMissionPresentationKind::SamIntercept { .. } => {
                    let drawn = assets.art_tileset.draw_sam_effect(
                        mission.outbound_facing,
                        t,
                        to_center,
                        view.zoom,
                    );
                    if !drawn {
                        let tail = to_center + vec2(0.0, 22.0 * view.zoom);
                        let tip = to_center + vec2(0.0, (22.0 - 46.0 * t) * view.zoom);
                        draw_line(
                            tail.x,
                            tail.y,
                            tip.x,
                            tip.y,
                            (2.5 * view.zoom).max(1.5),
                            Color::from_rgba(255, 240, 180, 235),
                        );
                    }
                }
                _ => {}
            }
        }

        false
    }

    /// The aircraft on its outbound, over-target, crash or return path.
    fn draw_mission_aircraft(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        mission: &crate::sim::AirMissionPresentationView,
        phase: AirMissionPhase,
        (from_center, to_center): (Vec2, Vec2),
        flight_vector: Vec2,
    ) {
        use super::super::tileset::UnitArtAction as Action;
        // 3. Draw the aircraft flying its outbound / over-target / crash / return path.
        let mut aircraft = mission.aircraft.clone();
        let (plane_center, plane_action, plane_progress, plane_duration) = match phase {
            AirMissionPhase::Outbound(t) => {
                aircraft.facing = mission.outbound_facing;
                (
                    from_center + flight_vector * t,
                    Action::Run,
                    t,
                    mission.fly_duration as f32,
                )
            }
            AirMissionPhase::Action(t) => {
                aircraft.facing = mission.outbound_facing;
                let drift = flight_vector.normalize_or_zero() * ((t - 0.5) * 18.0 * view.zoom);
                (
                    to_center + drift,
                    Action::Run,
                    t,
                    mission.action_duration as f32,
                )
            }
            AirMissionPhase::Crash(t) => {
                aircraft.facing = mission.outbound_facing;
                aircraft.hp = 0;
                (to_center, Action::Death, t, mission.outcome_duration as f32)
            }
            AirMissionPhase::Return(t) => {
                aircraft.facing = mission.return_facing;
                (
                    to_center - flight_vector * t,
                    Action::Run,
                    t,
                    mission.fly_duration as f32,
                )
            }
        };
        self.draw_unit_at_zoom(
            assets,
            &aircraft,
            plane_center,
            1,
            plane_action,
            plane_progress,
            Some(plane_duration.max(0.05)),
            view.zoom,
        );
    }

    /// The moving or fighting units of a unit-based playback event.
    fn draw_playback_actors(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        event: &PresentationEventView,
        progress: f32,
    ) {
        let project = |x, y| view.project(self.sim.map_wrap(), x, y);
        for (unit, phase) in self.presentation.playback.active() {
            let center = match event {
                PresentationEventView::Move { from, to, .. } => {
                    let from_center = project(from.0, from.1);
                    let to_center = project(to.0, to.1);
                    let period = self.sim.map_wrap().width() as f32 * TILE_W * view.zoom;
                    let dx = map_view::shortest_wrapped_delta(to_center.x - from_center.x, period);
                    let dy = to_center.y - from_center.y;
                    from_center + vec2(dx, dy) * phase.x
                }
                _ => project(unit.x, unit.y),
            };
            use super::super::tileset::UnitArtAction as Action;
            let mut clip_progress = progress;
            let mut clip_duration = event.duration() as f32;
            let action = match event {
                PresentationEventView::Eruption { .. }
                | PresentationEventView::Celebration { .. }
                | PresentationEventView::Caption { .. } => unreachable!("has no actors"),
                PresentationEventView::Move { .. } => Action::Run,
                PresentationEventView::Capture { .. } => Action::Capture,
                PresentationEventView::Shot(shot) => {
                    let elapsed = f64::from(progress) * shot.duration;
                    clip_progress = (elapsed / shot.attack_duration.max(0.001)).min(1.0) as f32;
                    clip_duration = shot.attack_duration as f32;
                    if elapsed < shot.attack_duration {
                        Action::Attack
                    } else {
                        Action::Default
                    }
                }
                PresentationEventView::FoundCity { .. } => Action::Build,
                PresentationEventView::Combat(combat) => {
                    let (attacker_hp, defender_hp) =
                        combat.hp.get(phase.y as usize).copied().unwrap_or_default();
                    let is_attacker = unit.id == combat.attacker.id;
                    let unit_hp = if is_attacker {
                        attacker_hp
                    } else {
                        defender_hp
                    };
                    let opponent_hp = if is_attacker {
                        defender_hp
                    } else {
                        attacker_hp
                    };
                    let (round, local_progress, local_duration, result) =
                        combat_phase(combat, f64::from(progress) * event.duration());
                    if !combat.animated {
                        clip_progress = 0.0;
                        clip_duration = local_duration;
                        Action::Default
                    } else {
                        clip_progress = local_progress;
                        clip_duration = local_duration;
                        if result && unit_hp <= 0 {
                            Action::Death
                        } else if result && opponent_hp <= 0 && combat.battle_ended {
                            Action::Victory
                        } else if result {
                            Action::Default
                        } else if is_attacker {
                            attack_action(round)
                        } else {
                            Action::Defend
                        }
                    }
                }
                PresentationEventView::WorkStarted { .. }
                | PresentationEventView::Fortify { .. }
                | PresentationEventView::EnterHut { .. }
                | PresentationEventView::AirMission(_) => Action::Default,
            };
            self.draw_unit_at_zoom(
                assets,
                &unit,
                center,
                1,
                action,
                clip_progress,
                Some(clip_duration),
                view.zoom,
            );
            if matches!(event, PresentationEventView::Combat(_)) {
                self.draw_unit_health_at_zoom(assets, &unit, center, view.zoom);
            }
        }
    }

    /// The shell or missile landing effect at the end of a shot or combat.
    fn draw_playback_impact(
        &self,
        assets: &Assets,
        view: world::WorldMapView,
        event: &PresentationEventView,
    ) {
        let project = |x, y| view.project(self.sim.map_wrap(), x, y);
        let landing = match event {
            PresentationEventView::Combat(combat) if combat.animated => {
                combat.trajectory.map(|trajectory| {
                    let target = (combat.defender.x, combat.defender.y);
                    (trajectory, target, combat_impact_duration(combat))
                })
            }
            PresentationEventView::Shot(shot) => shot
                .trajectory
                .map(|trajectory| (trajectory, shot.target, shot.impact_duration)),
            _ => None,
        };
        if let Some((trajectory, (x, y), impact_duration)) = landing {
            let elapsed = self.presentation.playback.progress() as f64 * event.duration();
            let explosion_start = event.duration() - impact_duration;
            if elapsed >= explosion_start {
                let center = project(x, y);
                let effect_progress = ((elapsed - explosion_start) / impact_duration.max(0.001))
                    .clamp(0.0, 1.0) as f32;
                if !assets.art_tileset.draw_trajectory(
                    trajectory,
                    effect_progress,
                    center,
                    view.zoom,
                ) {
                    let frame = (((elapsed - explosion_start) / 0.020) as i32).min(4);
                    let radius = (7.0 + frame as f32 * 3.0) * view.zoom;
                    draw_circle(
                        center.x,
                        center.y,
                        radius,
                        Color::new(1.0, 0.42, 0.08, 0.72),
                    );
                    draw_circle_lines(
                        center.x,
                        center.y,
                        radius,
                        (2.0 * view.zoom).max(1.0),
                        Color::from_rgba(255, 222, 115, 240),
                    );
                }
            }
        }
    }
}
