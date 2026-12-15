//! Which unit sounds each presentation event plays.
use super::{
    Base, HUMAN, PresentationEventView, RenderedUnitView, WorkKind, combat_impact_duration,
};
use crate::sim::{Terrain, UnitId};

fn trajectory_sound(trajectory: crate::sim::Trajectory) -> &'static str {
    match trajectory {
        crate::sim::Trajectory::Hit(_) => "TRAJECTORY_HIT",
        crate::sim::Trajectory::MissLand => "TRAJECTORY_MISS_LAND",
        crate::sim::Trajectory::MissWater => "TRAJECTORY_MISS_WATER",
    }
}

pub(super) fn sound_requests(
    event: &PresentationEventView,
    active_unit: Option<UnitId>,
) -> Vec<super::super::unit_sound::UnitSoundRequest> {
    if let PresentationEventView::AirMission(mission) = event {
        let selected_matches =
            active_unit.is_some_and(|id| event.actors().any(|unit| unit.id == id));
        let human_involved = mission.aircraft.owner == HUMAN
            || match &mission.kind {
                crate::sim::AirMissionPresentationKind::Bombard {
                    defender: Some((defender, _, _)),
                    ..
                }
                | crate::sim::AirMissionPresentationKind::CruiseMissileStrike {
                    defender: Some((defender, _, _)),
                    ..
                } => defender.owner == HUMAN,
                crate::sim::AirMissionPresentationKind::Bombard {
                    city: Some(city), ..
                }
                | crate::sim::AirMissionPresentationKind::CruiseMissileStrike {
                    city: Some(city),
                    ..
                } => city.owner == HUMAN,
                crate::sim::AirMissionPresentationKind::AaUnitIntercept { aa_unit, .. } => {
                    aa_unit.owner == HUMAN
                }
                crate::sim::AirMissionPresentationKind::SamIntercept { .. }
                | crate::sim::AirMissionPresentationKind::NuclearStrike { .. } => true,
                _ => false,
            };
        if !selected_matches && !human_involved {
            return Vec::new();
        }
        let mut requests = Vec::with_capacity(4);
        let mut push = |unit: &RenderedUnitView, action: &str, delay_seconds: f64| {
            requests.push(super::super::unit_sound::UnitSoundRequest {
                #[cfg(test)]
                unit_id: unit.id,
                kind: unit.kind,
                dress: unit.dress,
                action: action.to_owned(),
                delay_seconds,
            });
        };
        match &mission.kind {
            crate::sim::AirMissionPresentationKind::NuclearStrike { intercepted_by_sdi } => {
                // Civ III ICBM / Tactical Nuke INIs play RUN on descent, SDI Laser on
                // intercept, VICTORY (`ICBM Death.wav`) on shootdown, or DEATH (`ICBMBomb.wav`)
                // on mushroom-cloud detonation.
                push(&mission.aircraft, "RUN", mission.fly_duration);
                if *intercepted_by_sdi {
                    push(&mission.aircraft, "SDI_EFFECT", mission.fly_duration);
                    push(
                        &mission.aircraft,
                        "VICTORY",
                        mission.fly_duration + mission.action_duration,
                    );
                } else {
                    push(
                        &mission.aircraft,
                        "DEATH",
                        mission.fly_duration + mission.action_duration,
                    );
                }
                return requests;
            }
            crate::sim::AirMissionPresentationKind::CruiseMissileStrike { defender, .. } => {
                push(&mission.aircraft, "RUN", 0.0);
                push(&mission.aircraft, "DEATH", mission.fly_duration);
                if let Some((defender, _, hp_after)) = defender
                    && *hp_after <= 0
                {
                    push(
                        defender,
                        "DEATH",
                        mission.fly_duration + mission.action_duration * 0.45,
                    );
                }
                return requests;
            }
            _ => {}
        }
        push(&mission.aircraft, "RUN", 0.0);
        match &mission.kind {
            crate::sim::AirMissionPresentationKind::Bombard { defender, .. } => {
                // Civ III stores each aircraft's bombing-run sound under VICTORY.
                push(&mission.aircraft, "VICTORY", mission.fly_duration);
                if let Some((defender, _, hp_after)) = defender
                    && *hp_after <= 0
                {
                    push(
                        defender,
                        "DEATH",
                        mission.fly_duration + mission.action_duration * 0.45,
                    );
                }
            }
            crate::sim::AirMissionPresentationKind::Recon
            | crate::sim::AirMissionPresentationKind::Rebase => {}
            crate::sim::AirMissionPresentationKind::SamIntercept { shot_down } => {
                push(&mission.aircraft, "SAM_EFFECT", mission.fly_duration);
                if *shot_down {
                    push(
                        &mission.aircraft,
                        "DEATH",
                        mission.fly_duration + mission.action_duration,
                    );
                }
            }
            crate::sim::AirMissionPresentationKind::AaUnitIntercept { aa_unit, shot_down } => {
                push(aa_unit, "ATTACK1", mission.fly_duration);
                if *shot_down {
                    push(
                        &mission.aircraft,
                        "DEATH",
                        mission.fly_duration + mission.action_duration,
                    );
                }
            }
            crate::sim::AirMissionPresentationKind::NuclearStrike { .. }
            | crate::sim::AirMissionPresentationKind::CruiseMissileStrike { .. } => {
                unreachable!("handled above")
            }
        }
        return requests;
    }
    let is_hut = matches!(event, PresentationEventView::EnterHut { .. });
    let Some(active_unit) = active_unit
        .filter(|id| event.actors().any(|unit| unit.id == *id))
        .or_else(|| {
            is_hut
                .then(|| event.actors().next().map(|unit| unit.id))
                .flatten()
        })
    else {
        return Vec::new();
    };
    let capacity = match event {
        PresentationEventView::Combat(combat) => combat.hp.len().saturating_sub(1).max(1) + 2,
        PresentationEventView::Shot(_) => 2,
        _ => 1,
    };
    let mut requests = Vec::with_capacity(capacity);
    let mut request = |unit: &RenderedUnitView, action: &str, delay_seconds: f64| {
        if unit.id == active_unit {
            requests.push(super::super::unit_sound::UnitSoundRequest {
                #[cfg(test)]
                unit_id: unit.id,
                kind: unit.kind,
                dress: unit.dress,
                action: action.to_owned(),
                delay_seconds,
            });
        }
    };
    match event {
        PresentationEventView::Eruption { .. } => {}
        PresentationEventView::Celebration { .. } => {} // The clip is silent.
        PresentationEventView::Caption { .. } => {}
        PresentationEventView::Move { unit, .. } => request(unit, "RUN", 0.0),
        PresentationEventView::Capture { unit, .. } => request(unit, "CAPTURE", 0.0),
        PresentationEventView::FoundCity { unit, .. } => request(unit, "BUILD", 0.0),
        PresentationEventView::WorkStarted { unit, kind, .. } => {
            let action = match kind {
                WorkKind::Road | WorkKind::Railroad => "ROAD",
                WorkKind::Mine | WorkKind::OilWell | WorkKind::OilPlatform => "MINE",
                WorkKind::Irrigation | WorkKind::Farmland => "IRRIGATE",
                WorkKind::Cultivate if unit.clearing == Some(Terrain::Forest) => "FOREST",
                // Jungle and marsh are the one "Clear Wetlands" job.
                WorkKind::Cultivate => "JUNGLE",
                WorkKind::Plant => "PLANT",
                WorkKind::BuildBase(Base::Fortress) => "FORTRESS",
                WorkKind::BuildBase(_) | WorkKind::Clean(_) | WorkKind::Colony => "BUILD",
                WorkKind::Pillage(_) => return Vec::new(),
            };
            request(unit, action, 0.0);
        }
        PresentationEventView::Fortify { unit, .. } => request(unit, "FORTIFY", 0.0),
        PresentationEventView::EnterHut { unit, .. } => {
            requests.push(super::super::unit_sound::UnitSoundRequest {
                #[cfg(test)]
                unit_id: unit.id,
                kind: unit.kind,
                dress: unit.dress,
                action: "HUT".to_owned(),
                delay_seconds: 0.0,
            });
        }
        PresentationEventView::Combat(combat) => {
            let steps = combat.hp.len().saturating_sub(1).max(1);
            let mut delay = 0.0;
            for index in 0..steps {
                let attack = ["ATTACK1", "ATTACK2", "ATTACK3"][index % 3];
                request(&combat.attacker, attack, delay);
                request(&combat.defender, "DEFEND", delay);
                delay += combat.round_durations.get(index).copied().unwrap_or(0.0);
            }
            if let Some((attacker_hp, defender_hp)) = combat.hp.last().copied() {
                let end = combat.round_durations.iter().sum();
                if attacker_hp <= 0 {
                    request(&combat.attacker, "DEATH", end);
                    if combat.battle_ended {
                        request(&combat.defender, "VICTORY", end);
                    }
                } else if defender_hp <= 0 {
                    request(&combat.defender, "DEATH", end);
                    if combat.battle_ended {
                        request(&combat.attacker, "VICTORY", end);
                    }
                }
            }
            if let Some(trajectory) = combat.trajectory {
                let impact_start = (combat.duration - combat_impact_duration(combat)).max(0.0);
                request(&combat.attacker, trajectory_sound(trajectory), impact_start);
            }
        }
        PresentationEventView::Shot(shot) => {
            request(&shot.attacker, "ATTACK1", 0.0);
            if let Some(trajectory) = shot.trajectory {
                request(
                    &shot.attacker,
                    trajectory_sound(trajectory),
                    shot.attack_duration,
                );
            }
        }
        PresentationEventView::AirMission(_) => unreachable!("handled above"),
    }
    requests
}
