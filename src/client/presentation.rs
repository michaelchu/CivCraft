//! Non-blocking playback of real simulation events; campaign state stays final.
use super::{
    Assets, Base, Color, Game, HUMAN, PresentationEventView, RenderedCityView, RenderedUnitView,
    TILE_W, Vec2, WORLD_ART_SCALE, WorkKind, draw_circle, draw_circle_lines, draw_line, map_view,
    vec2, world,
};
use std::collections::{BTreeMap, VecDeque};

#[cfg(any(test, feature = "ui-review"))]
use crate::sim::COMBAT_CLIP_SECONDS;
use crate::sim::COMBAT_IMPACT_SECONDS as COMBAT_EXPLOSION_SECONDS;
use crate::sim::{CityId, UnitId};

pub(in crate::client) mod ambience;
pub(in crate::client) mod captions;
mod draw;
pub(in crate::client) mod pacing;
pub(super) mod screen_sounds;
mod sounds;
#[cfg(test)]
mod tests;
use sounds::sound_requests;

fn combat_impact_duration(combat: &crate::sim::CombatPresentationView) -> f64 {
    if !combat.animated {
        return 0.0;
    }
    if combat.trajectory.is_some() {
        if combat.impact_duration > 0.0 {
            combat.impact_duration
        } else {
            COMBAT_EXPLOSION_SECONDS
        }
    } else {
        0.0
    }
}

fn air_mission_total_duration(
    kind: &crate::sim::AirMissionPresentationKind,
    fly: f64,
    action: f64,
    outcome: f64,
) -> f64 {
    match kind {
        crate::sim::AirMissionPresentationKind::Rebase => fly,
        crate::sim::AirMissionPresentationKind::CruiseMissileStrike { .. } => fly + action,
        crate::sim::AirMissionPresentationKind::NuclearStrike { .. } => fly + action + outcome,
        crate::sim::AirMissionPresentationKind::Bombard { .. }
        | crate::sim::AirMissionPresentationKind::Recon => fly + action + fly,
        crate::sim::AirMissionPresentationKind::SamIntercept { shot_down }
        | crate::sim::AirMissionPresentationKind::AaUnitIntercept { shot_down, .. } => {
            if *shot_down {
                fly + action + outcome
            } else {
                fly + action + fly
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AirMissionPhase {
    Outbound(f32),
    Action(f32),
    Crash(f32),
    Return(f32),
}

fn air_mission_phase(
    mission: &crate::sim::AirMissionPresentationView,
    elapsed: f64,
) -> AirMissionPhase {
    let t = elapsed.max(0.0);
    if matches!(mission.kind, crate::sim::AirMissionPresentationKind::Rebase) {
        return AirMissionPhase::Outbound((t / mission.fly_duration.max(0.001)).min(1.0) as f32);
    }
    if t < mission.fly_duration {
        return AirMissionPhase::Outbound((t / mission.fly_duration.max(0.001)).min(1.0) as f32);
    }
    let after_out = t - mission.fly_duration;
    if matches!(
        mission.kind,
        crate::sim::AirMissionPresentationKind::CruiseMissileStrike { .. }
    ) {
        return AirMissionPhase::Action(
            (after_out / mission.action_duration.max(0.001)).min(1.0) as f32
        );
    }
    if after_out < mission.action_duration {
        return AirMissionPhase::Action(
            (after_out / mission.action_duration.max(0.001)).min(1.0) as f32
        );
    }
    let after_action = after_out - mission.action_duration;
    let ends_at_target = matches!(
        mission.kind,
        crate::sim::AirMissionPresentationKind::NuclearStrike { .. }
            | crate::sim::AirMissionPresentationKind::SamIntercept { shot_down: true }
            | crate::sim::AirMissionPresentationKind::AaUnitIntercept {
                shot_down: true,
                ..
            }
    );
    if ends_at_target {
        AirMissionPhase::Crash((after_action / mission.outcome_duration.max(0.001)).min(1.0) as f32)
    } else {
        AirMissionPhase::Return((after_action / mission.fly_duration.max(0.001)).min(1.0) as f32)
    }
}

fn attack_action(round: usize) -> super::tileset::UnitArtAction {
    use super::tileset::UnitArtAction::*;
    [Attack, Attack2, Attack3][round % 3]
}

pub(super) fn apply_battle_animation_preference(
    event: &mut PresentationEventView,
    animate_battles: bool,
) {
    const UNANIMATED_ROUND_SECONDS: f64 = 0.25;
    if animate_battles {
        return;
    }
    if let PresentationEventView::Combat(combat) = event {
        combat.animated = false;
        combat.round_durations.fill(UNANIMATED_ROUND_SECONDS);
        combat.result_duration = 0.0;
        combat.impact_duration = 0.0;
        combat.duration = combat.round_durations.iter().sum();
    }
}

pub(super) fn configure_combat_timing(
    events: &mut VecDeque<PresentationEventView>,
    art: &super::tileset::ArtTileset,
) {
    for event in events {
        configure_event_combat_timing(event, art);
    }
}

pub(super) fn configure_event_combat_timing(
    event: &mut PresentationEventView,
    art: &super::tileset::ArtTileset,
) {
    use super::tileset::UnitArtAction::*;
    match event {
        PresentationEventView::Celebration { .. } => {}
        PresentationEventView::Eruption { duration, .. } => {
            if let Some(seconds) = art.eruption_duration_seconds() {
                *duration = seconds;
            }
        }
        PresentationEventView::Combat(combat) => {
            combat.round_durations = (0..combat.hp.len().saturating_sub(1).max(1))
                .map(|round| {
                    art.combat_clip_seconds(&combat.attacker, attack_action(round))
                        .max(art.combat_clip_seconds(&combat.defender, Defend))
                })
                .collect();
            let (a, d) = combat.hp.last().copied().unwrap_or((1, 1));
            combat.result_duration = if a <= 0 {
                art.combat_clip_seconds(&combat.attacker, Death)
                    .max(if combat.battle_ended {
                        art.combat_clip_seconds(&combat.defender, Victory)
                    } else {
                        0.0
                    })
            } else if d <= 0 {
                art.combat_clip_seconds(&combat.defender, Death)
                    .max(if combat.battle_ended {
                        art.combat_clip_seconds(&combat.attacker, Victory)
                    } else {
                        0.0
                    })
            } else {
                0.0
            };
            combat.impact_duration = combat.trajectory.map_or(0.0, |trajectory| {
                art.trajectory_duration_seconds(trajectory)
                    .unwrap_or(COMBAT_EXPLOSION_SECONDS)
            });
            combat.duration = combat.round_durations.iter().sum::<f64>()
                + combat.result_duration
                + combat_impact_duration(combat);
        }
        PresentationEventView::Shot(shot) => {
            shot.attack_duration = art.combat_clip_seconds(&shot.attacker, Attack);
            shot.impact_duration = shot.trajectory.map_or(0.0, |trajectory| {
                art.trajectory_duration_seconds(trajectory)
                    .unwrap_or(COMBAT_EXPLOSION_SECONDS)
            });
            shot.duration = shot.attack_duration + shot.impact_duration;
        }
        PresentationEventView::AirMission(mission) => {
            match &mission.kind {
                crate::sim::AirMissionPresentationKind::Bombard { defender, .. } => {
                    let bomb_seconds = art.combat_clip_seconds(&mission.aircraft, Victory);
                    let defender_death = defender
                        .as_ref()
                        .filter(|(_, _, hp_after)| *hp_after <= 0)
                        .map_or(0.0, |(unit, _, _)| art.combat_clip_seconds(unit, Death));
                    mission.action_duration = bomb_seconds.max(defender_death).max(0.5);
                }
                crate::sim::AirMissionPresentationKind::CruiseMissileStrike {
                    defender, ..
                } => {
                    let impact_seconds = art.combat_clip_seconds(&mission.aircraft, Death);
                    let defender_death = defender
                        .as_ref()
                        .filter(|(_, _, hp_after)| *hp_after <= 0)
                        .map_or(0.0, |(unit, _, _)| art.combat_clip_seconds(unit, Death));
                    mission.action_duration = impact_seconds.max(defender_death).max(0.65);
                }
                crate::sim::AirMissionPresentationKind::NuclearStrike { intercepted_by_sdi } => {
                    mission.fly_duration = art
                        .combat_clip_seconds(&mission.aircraft, Capture)
                        .max(0.75);
                    let trail_seconds = art.combat_clip_seconds(&mission.aircraft, Run).max(0.5);
                    mission.action_duration = if *intercepted_by_sdi {
                        trail_seconds.max(art.sdi_effect_duration_seconds().unwrap_or(0.55))
                    } else {
                        trail_seconds
                    };
                    // Civ III stores the nuclear mushroom cloud in DEATH (`ICBMBomb.flc` /
                    // `TacticalICBMBomb.flc`) and mid-air SDI destruction in VICTORY.
                    let blast_action = if *intercepted_by_sdi { Victory } else { Death };
                    mission.outcome_duration = art
                        .combat_clip_seconds(&mission.aircraft, blast_action)
                        .max(1.0);
                }
                crate::sim::AirMissionPresentationKind::SamIntercept { shot_down } => {
                    mission.action_duration = art.sam_effect_duration_seconds().unwrap_or(0.55);
                    if *shot_down {
                        mission.outcome_duration =
                            art.combat_clip_seconds(&mission.aircraft, Death).max(0.5);
                    }
                }
                crate::sim::AirMissionPresentationKind::AaUnitIntercept { aa_unit, shot_down } => {
                    mission.action_duration = art.combat_clip_seconds(aa_unit, Attack).max(0.5);
                    if *shot_down {
                        mission.outcome_duration =
                            art.combat_clip_seconds(&mission.aircraft, Death).max(0.5);
                    }
                }
                crate::sim::AirMissionPresentationKind::Recon
                | crate::sim::AirMissionPresentationKind::Rebase => {}
            }
            mission.duration = air_mission_total_duration(
                &mission.kind,
                mission.fly_duration,
                mission.action_duration,
                mission.outcome_duration,
            );
        }
        _ => {}
    }
}

/// HP changes only after a complete exchange; each clip receives its own clock.
fn combat_phase(
    combat: &crate::sim::CombatPresentationView,
    elapsed: f64,
) -> (usize, f32, f32, bool) {
    let mut remaining = elapsed.max(0.0);
    for (round, &seconds) in combat.round_durations.iter().enumerate() {
        if remaining < seconds {
            return (round, (remaining / seconds) as f32, seconds as f32, false);
        }
        remaining -= seconds;
    }
    let seconds = combat.result_duration.max(0.001);
    (
        combat.hp.len().saturating_sub(1),
        (remaining / seconds).min(1.0) as f32,
        seconds as f32,
        true,
    )
}

/// What to do with an event whose turn has come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Cue {
    /// Play it after `lead` seconds, in which the view moves there.
    Play { lead: f64 },
    /// Nobody would see it.
    Skip,
}

#[derive(Default)]
pub(super) struct Playback {
    events: VecDeque<PresentationEventView>,
    /// What a finished turn brought after our own moves, held until those have
    /// played. The map already shows its units as they were before it.
    held: VecDeque<PresentationEventView>,
    unit_overrides: BTreeMap<UnitId, RenderedUnitView>,
    city_overrides: BTreeMap<CityId, RenderedCityView>,
    /// Pre-turn tile owners held back while rival combat against one of our
    /// cities is still queued or playing so borders update with the city.
    border_owners: Option<Vec<Option<usize>>>,
    /// The clock at the last update.
    now: f64,
    /// When the front event began, or will once the view has reached it.
    started: f64,
    front_started: bool,
    sound_requests: VecDeque<super::effects::SoundRequest>,
    /// Captions whose moment in the playback has come: tile and notice.
    reached_captions: Vec<((i32, i32), u64)>,
    pub(super) review_progress: Option<f32>,
}
impl Playback {
    #[cfg(test)]
    pub(super) fn update(
        &mut self,
        incoming: VecDeque<PresentationEventView>,
        now: f64,
        active_unit: Option<UnitId>,
    ) {
        self.enqueue(incoming, now);
        self.advance(now, active_unit, |_| Cue::Play { lead: 0.0 });
    }
    /// Adds events to the end of the queue without playing any.
    pub(super) fn enqueue(&mut self, incoming: VecDeque<PresentationEventView>, now: f64) {
        self.now = now;
        if self.events.is_empty() {
            self.started = now;
        }
        if incoming.is_empty() {
            return;
        }
        self.events.extend(incoming);
        // Native clients cap simultaneous animation work too. Keep this
        // bounded even when an entire AI turn generates many visible steps.
        while self.events.len() > 256 {
            self.events.pop_front();
            self.front_started = false;
        }
        self.rebuild_overrides();
    }
    /// Plays our `own` moves at once and keeps the rest of the turn back.
    pub(super) fn stage_turn(
        &mut self,
        own: VecDeque<PresentationEventView>,
        rest: VecDeque<PresentationEventView>,
        now: f64,
    ) {
        self.held.extend(rest);
        self.rebuild_overrides();
        self.enqueue(own, now);
    }
    /// Lets the held events play once our own moves are over.
    pub(super) fn release_next(&mut self, now: f64) {
        if self.holding() && !self.pending() {
            let held = std::mem::take(&mut self.held);
            self.enqueue(held, now);
        }
    }
    /// Whether a turn's events are still to come after our own moves.
    pub(super) fn holding(&self) -> bool {
        !self.held.is_empty()
    }
    /// Plays the queue up to `now`. `cue` is asked once about each event as
    /// its turn comes.
    pub(super) fn advance(
        &mut self,
        now: f64,
        active_unit: Option<UnitId>,
        mut cue: impl FnMut(&PresentationEventView) -> Cue,
    ) {
        self.now = now;
        if self.review_progress.is_some() {
            return;
        }
        let mut changed = false;
        while let Some(event) = self.events.front() {
            if !self.front_started {
                let Cue::Play { lead } = cue(event) else {
                    self.events.pop_front();
                    changed = true;
                    continue;
                };
                self.started += lead;
                let wait = (self.started - now).max(0.0);
                self.sound_requests
                    .extend(
                        sound_requests(event, active_unit)
                            .into_iter()
                            .map(|mut request| {
                                request.delay_seconds += wait;
                                request
                            }),
                    );
                if let PresentationEventView::Caption { x, y, notice, .. } = *event {
                    self.reached_captions.push(((x, y), notice));
                }
                self.front_started = true;
            }
            if now - self.started < event.duration() {
                break;
            }
            self.started += event.duration();
            self.events.pop_front();
            changed = true;
            self.front_started = false;
        }
        if changed {
            self.rebuild_overrides();
        }
    }
    /// Ends the event now playing; the next one follows at once.
    pub(super) fn skip_current(&mut self) {
        if self.events.pop_front().is_some() {
            self.started = self.now;
            self.front_started = false;
            self.sound_requests.clear();
            self.rebuild_overrides();
        }
    }
    /// Ends everything still queued.
    pub(super) fn skip_all(&mut self) {
        self.events.clear();
        self.front_started = false;
        self.sound_requests.clear();
        self.rebuild_overrides();
    }
    /// Tiles whose city is still being founded, so it is not shown yet.
    pub(super) fn founding(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.events
            .iter()
            .chain(&self.held)
            .filter_map(|event| match event {
                PresentationEventView::FoundCity { unit, .. } => Some((unit.x, unit.y)),
                _ => None,
            })
    }
    pub(super) fn take_sound_requests(&mut self) -> VecDeque<super::effects::SoundRequest> {
        std::mem::take(&mut self.sound_requests)
    }
    pub(super) fn take_reached_captions(&mut self) -> Vec<((i32, i32), u64)> {
        std::mem::take(&mut self.reached_captions)
    }
    /// Every queued caption reached at once, for UI review.
    #[cfg(any(test, feature = "ui-review"))]
    pub(super) fn review_reach_captions(&mut self, events: &VecDeque<PresentationEventView>) {
        for event in events.iter().chain(self.events.iter()) {
            if let PresentationEventView::Caption { x, y, notice, .. } = *event {
                self.reached_captions.push(((x, y), notice));
            }
        }
    }
    #[cfg(any(test, feature = "ui-review"))]
    pub(super) fn finish(&mut self) {
        self.events.clear();
        self.unit_overrides.clear();
        self.city_overrides.clear();
        self.border_owners = None;
        self.sound_requests.clear();
        self.front_started = false;
        self.review_progress = None;
    }
    fn progress(&self) -> f32 {
        self.review_progress
            .unwrap_or_else(|| {
                self.events.front().map_or(1.0, |event| {
                    ((self.now - self.started) / event.duration()) as f32
                })
            })
            .clamp(0.0, 1.0)
    }
    #[cfg(any(test, feature = "ui-review"))]
    pub(super) fn review_first_combat_clip(&mut self, fraction: f64) -> bool {
        let Some(PresentationEventView::Combat(combat)) = self.events.front() else {
            return false;
        };
        let seconds = combat
            .round_durations
            .first()
            .copied()
            .unwrap_or(COMBAT_CLIP_SECONDS);
        self.review_progress = Some((fraction * seconds / combat.duration) as f32);
        true
    }

    #[cfg(any(test, feature = "ui-review"))]
    pub(super) fn review_combat_exchange(&mut self, exchange: usize, fraction: f64) -> bool {
        let Some(index) = self
            .events
            .iter()
            .enumerate()
            .filter(|(_, event)| matches!(event, PresentationEventView::Combat(_)))
            .nth(exchange)
            .map(|(index, _)| index)
        else {
            return false;
        };
        self.events.drain(..index);
        self.front_started = false;
        self.rebuild_overrides();
        self.review_first_combat_clip(fraction)
    }

    #[cfg(any(test, feature = "ui-review"))]
    pub(super) fn review_first_air_mission(&mut self, progress: f32) -> bool {
        let Some(PresentationEventView::AirMission(_)) = self.events.front() else {
            return false;
        };
        self.review_progress = Some(progress.clamp(0.0, 1.0));
        true
    }

    pub(super) fn pending(&self) -> bool {
        !self.events.is_empty()
    }

    /// Whether a rival city-capture animation or attack on one of our cities is
    /// still queued to play.
    pub(super) fn has_pending_rival_capture(&self) -> bool {
        self.events.iter().chain(&self.held).any(|event| {
            matches!(
                event,
                PresentationEventView::Capture { unit, .. } if unit.owner != super::HUMAN
            ) || matches!(
                event,
                PresentationEventView::Combat(combat)
                    if combat.attacker.owner != super::HUMAN
                        && combat
                            .city
                            .as_ref()
                            .is_some_and(|city| city.owner == super::HUMAN)
            )
        })
    }
    fn rebuild_overrides(&mut self) {
        self.unit_overrides.clear();
        self.city_overrides.clear();
        for event in self.events.iter().chain(&self.held) {
            for unit in event.actors() {
                self.unit_overrides
                    .entry(unit.id)
                    .or_insert_with(|| unit.clone());
            }
            if let PresentationEventView::Combat(combat) = event
                && let Some(city) = &combat.city
            {
                self.city_overrides
                    .entry(city.id)
                    .or_insert_with(|| city.clone());
            } else if let PresentationEventView::Shot(shot) = event
                && let Some(city) = &shot.city
            {
                self.city_overrides
                    .entry(city.id)
                    .or_insert_with(|| city.clone());
            } else if let PresentationEventView::AirMission(mission) = event
                && let crate::sim::AirMissionPresentationKind::Bombard {
                    city: Some(city), ..
                }
                | crate::sim::AirMissionPresentationKind::CruiseMissileStrike {
                    city: Some(city),
                    ..
                } = &mission.kind
            {
                self.city_overrides
                    .entry(city.id)
                    .or_insert_with(|| city.clone());
            }
        }
        if !self.has_pending_rival_capture() {
            self.border_owners = None;
        }
    }
    pub(super) fn set_border_snapshot(&mut self, owners: Vec<Option<usize>>) {
        self.border_owners = Some(owners);
    }

    pub(super) fn border_owner(&self, index: usize) -> Option<Option<usize>> {
        self.border_owners
            .as_ref()
            .and_then(|owners| owners.get(index).copied())
    }

    /// Only inspect the near end of the presentation queue, never hidden simulation units.
    pub(super) fn upcoming_combatants(&self) -> impl Iterator<Item = &RenderedUnitView> {
        self.events
            .iter()
            .chain(&self.held)
            .take(4)
            .filter_map(|event| match event {
                PresentationEventView::Combat(c) if c.animated => Some([&c.attacker, &c.defender]),
                _ => None,
            })
            .flatten()
    }

    pub(super) fn city_overrides(&self) -> &BTreeMap<CityId, RenderedCityView> {
        &self.city_overrides
    }
    pub(super) fn overrides(&self) -> &BTreeMap<UnitId, RenderedUnitView> {
        &self.unit_overrides
    }
    pub(super) fn is_active(&self, id: UnitId) -> bool {
        self.events
            .front()
            .is_some_and(|event| event.actors().any(|unit| unit.id == id))
    }
    pub(super) fn is_idle(&self) -> bool {
        self.events.is_empty()
    }

    pub(super) fn active(&self) -> Vec<(RenderedUnitView, Vec2)> {
        let Some(event) = self.events.front() else {
            return Vec::new();
        };
        let p = self.progress();
        match event {
            PresentationEventView::Move { unit, .. } => vec![(unit.clone(), vec2(p, 0.0))],
            PresentationEventView::Capture { unit, .. }
            | PresentationEventView::FoundCity { unit, .. } => {
                vec![(unit.clone(), vec2(0.0, 0.0))]
            }
            PresentationEventView::Eruption { .. }
            | PresentationEventView::Celebration { .. }
            | PresentationEventView::Caption { .. }
            | PresentationEventView::WorkStarted { .. }
            | PresentationEventView::Fortify { .. }
            | PresentationEventView::EnterHut { .. } => Vec::new(),
            PresentationEventView::Combat(combat) => {
                let (index, _, _, _) = combat_phase(combat, f64::from(p) * event.duration());
                let mut a = combat.attacker.clone();
                let mut d = combat.defender.clone();
                (a.hp, d.hp) = combat.hp[index];
                vec![(a, vec2(0.0, index as f32)), (d, vec2(0.0, index as f32))]
            }
            PresentationEventView::Shot(shot) => vec![(shot.attacker.clone(), vec2(0.0, 0.0))],
            PresentationEventView::AirMission(mission) => {
                let phase = air_mission_phase(mission, f64::from(p) * mission.duration);
                let mut aircraft = mission.aircraft.clone();
                aircraft.facing = match phase {
                    AirMissionPhase::Return(_) => mission.return_facing,
                    _ => mission.outbound_facing,
                };
                let mut result = Vec::with_capacity(2);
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
                        def.hp = match phase {
                            AirMissionPhase::Outbound(_) => *hp_before,
                            AirMissionPhase::Action(t) if t < 0.5 => *hp_before,
                            _ => *hp_after,
                        };
                        result.push((def, vec2(0.0, 1.0)));
                    }
                    crate::sim::AirMissionPresentationKind::AaUnitIntercept { aa_unit, .. } => {
                        result.push((aa_unit.clone(), vec2(0.0, 2.0)));
                    }
                    _ => {}
                }
                result.push((aircraft, vec2(p, 0.0)));
                result
            }
        }
    }
}
