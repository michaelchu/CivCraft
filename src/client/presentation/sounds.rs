//! Which sounds each presentation event plays.
use super::{
    Base, HUMAN, PresentationEventView, RenderedUnitView, WorkKind, combat_impact_duration,
};
use crate::client::{GameSound, effects::SoundRequest};
use crate::sim::{Terrain, UnitId};

fn landing(trajectory: crate::sim::Trajectory) -> GameSound {
    match trajectory {
        crate::sim::Trajectory::Hit(_) => GameSound::ShotHit,
        crate::sim::Trajectory::MissLand => GameSound::ShotMissLand,
        crate::sim::Trajectory::MissWater => GameSound::ShotMissWater,
    }
}

fn unit_sound(unit: &RenderedUnitView, action: &'static str, delay_seconds: f64) -> SoundRequest {
    SoundRequest::unit(unit.id, (unit.kind, unit.dress), action, delay_seconds)
}

pub(super) fn sound_requests(
    event: &PresentationEventView,
    active_unit: Option<UnitId>,
) -> Vec<SoundRequest> {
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
        let mut push = |unit: &RenderedUnitView, action: &'static str, delay_seconds: f64| {
            requests.push(unit_sound(unit, action, delay_seconds));
        };
        match &mission.kind {
            crate::sim::AirMissionPresentationKind::NuclearStrike { intercepted_by_sdi } => {
                // Civ III ICBM / Tactical Nuke INIs play RUN on descent, SDI Laser on
                // intercept, VICTORY (`ICBM Death.wav`) on shootdown, or DEATH (`ICBMBomb.wav`)
                // on mushroom-cloud detonation.
                let (arrival, end) = (
                    mission.fly_duration,
                    mission.fly_duration + mission.action_duration,
                );
                let descent = unit_sound(&mission.aircraft, "RUN", arrival);
                return if *intercepted_by_sdi {
                    vec![
                        descent,
                        SoundRequest::game(GameSound::SdiLaser, arrival),
                        unit_sound(&mission.aircraft, "VICTORY", end),
                    ]
                } else {
                    vec![descent, unit_sound(&mission.aircraft, "DEATH", end)]
                };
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
                requests.push(SoundRequest::game(
                    GameSound::SamAttack,
                    mission.fly_duration,
                ));
                if *shot_down {
                    requests.push(unit_sound(
                        &mission.aircraft,
                        "DEATH",
                        mission.fly_duration + mission.action_duration,
                    ));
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
    // A fight we are shown is heard from both sides, whoever is selected.
    let fight = matches!(
        event,
        PresentationEventView::Combat(_) | PresentationEventView::Shot(_)
    );
    let mut requests = Vec::new();
    let mut request = |unit: &RenderedUnitView, action: &'static str, delay_seconds: f64| {
        if fight || Some(unit.id) == active_unit {
            requests.push(unit_sound(unit, action, delay_seconds));
        }
    };
    match event {
        PresentationEventView::Eruption { .. } => {
            requests.push(SoundRequest::game(GameSound::PopupConsole, 0.0));
        }
        PresentationEventView::Celebration { ended, .. } => {
            let sound = if *ended {
                GameSound::PopupConsole
            } else {
                GameSound::LoveTheKing
            };
            requests.push(SoundRequest::game(sound, 0.0));
        }
        PresentationEventView::Caption { .. } => {}
        PresentationEventView::Move { unit, .. } => request(unit, "RUN", 0.0),
        PresentationEventView::Capture { unit, .. } => request(unit, "CAPTURE", 0.0),
        PresentationEventView::FoundCity { unit, .. } => request(unit, "BUILD", 0.0),
        PresentationEventView::WorkStarted { unit, kind, .. } => {
            let action = match kind {
                WorkKind::Road | WorkKind::Railroad => "ROAD",
                WorkKind::Mine => "MINE",
                WorkKind::Irrigation => "IRRIGATE",
                WorkKind::Cultivate if unit.clearing == Some(Terrain::Forest) => "FOREST",
                // Jungle and marsh are the one "Clear Wetlands" job.
                WorkKind::Cultivate => "JUNGLE",
                WorkKind::Plant => "PLANT",
                WorkKind::BuildBase(Base::Fortress | Base::Barricade) => "FORTRESS",
                WorkKind::BuildBase(_) | WorkKind::Clean(_) | WorkKind::Colony => "BUILD",
                WorkKind::Pillage(_) => return Vec::new(),
            };
            request(unit, action, 0.0);
        }
        PresentationEventView::Fortify { unit, .. } => request(unit, "FORTIFY", 0.0),
        PresentationEventView::EnterHut { gold, .. } => {
            let sound = if *gold {
                GameSound::BagOfMoney
            } else {
                GameSound::Village
            };
            requests.push(SoundRequest::game(sound, 0.0));
        }
        PresentationEventView::Combat(combat) => {
            if !combat.animated {
                return Vec::new();
            }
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
                requests.push(SoundRequest::game(landing(trajectory), impact_start));
            }
        }
        PresentationEventView::Shot(shot) => {
            request(&shot.attacker, "ATTACK1", 0.0);
            if let Some(trajectory) = shot.trajectory {
                requests.push(SoundRequest::game(
                    landing(trajectory),
                    shot.attack_duration,
                ));
            }
        }
        PresentationEventView::AirMission(_) => unreachable!("handled above"),
    }
    requests
}
