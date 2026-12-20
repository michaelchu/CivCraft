use super::super::{CombatVisual, Command, UnitKind, VisualEvent};
use super::*;
use crate::sim::UnitId;
use crate::sim::{Contamination, PillageTarget, Simulation};

fn sound_requests_for(
    sim: &Simulation,
    event: VisualEvent,
    active_unit: Option<UnitId>,
) -> Vec<super::super::effects::SoundRequest> {
    let event = sim.presentation_event_view_for_test(event);
    sound_requests(&event, active_unit)
}

#[test]
fn playback_is_clock_driven_and_drops_all_overrides_at_completion() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, target) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let before = sim.unit(id).unwrap().clone();
    assert!(sim.apply(Command::move_by_offset(&sim, id, 1, 0)));
    let mut playback = Playback::default();
    playback.update(sim.take_presentation_event_views(), 10.0, Some(id));
    assert!(playback.pending());
    assert_eq!(
        (playback.overrides()[&id].x, playback.overrides()[&id].y),
        (before.x, before.y)
    );
    assert_eq!(
        {
            let unit = sim.unit(id).unwrap();
            (unit.x, unit.y)
        },
        target
    );
    playback.update(sim.take_presentation_event_views(), 10.015, Some(id));
    assert!(playback.is_active(id));
    playback.update(sim.take_presentation_event_views(), 10.031, Some(id));
    assert!(!playback.pending());
    assert!(playback.overrides().is_empty());
    assert!(playback.city_overrides().is_empty());
}

#[test]
fn playback_overrides_follow_queue_append_completion_and_finish() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, target) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
    let attacker = sim.unit(id).unwrap().clone();
    let defender = sim
        .units()
        .iter()
        .find(|unit| unit.owner != HUMAN)
        .unwrap()
        .clone();
    let city = sim
        .cities()
        .iter()
        .find(|city| (city.x, city.y) == target)
        .unwrap()
        .clone();
    let city_id = city.city_id();
    let mut first =
        sim.presentation_event_view_for_test(VisualEvent::Combat(Box::new(CombatVisual {
            attacker,
            defender,
            hp: vec![(3, 3), (2, 0)],
            city: Some(city),
            trajectory: None,
            battle_ended: true,
        })));
    let PresentationEventView::Combat(combat) = &mut first else {
        unreachable!()
    };
    combat.duration = 1.0;
    let initial_size = combat.city.as_ref().unwrap().size;
    let mut second = first.clone();
    let PresentationEventView::Combat(combat) = &mut second else {
        unreachable!()
    };
    combat.city.as_mut().unwrap().size += 1;
    let mut playback = Playback::default();
    playback.update(VecDeque::from([first]), 0.0, None);
    playback.update(VecDeque::from([second]), 0.2, None);
    assert_eq!(playback.city_overrides()[&city_id].size, initial_size);
    assert_eq!(playback.overrides().len(), 2);
    playback.update(VecDeque::new(), 1.1, None);
    assert_eq!(playback.city_overrides()[&city_id].size, initial_size + 1);
    playback.finish();
    assert!(playback.overrides().is_empty());
    assert!(playback.city_overrides().is_empty());
}

#[test]
fn playback_overrides_preserve_first_retained_snapshot_when_queue_is_capped() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let unit = sim.rendered_unit_override_view(sim.unit(id).unwrap());
    let event = |x| {
        let mut unit = unit.clone();
        unit.x = x;
        PresentationEventView::Move {
            unit,
            from: (0, 24),
            to: (1, 24),
            duration: 1.0,
        }
    };
    let mut playback = Playback {
        review_progress: Some(0.5),
        ..Default::default()
    };
    playback.update((0..300).map(event).collect(), 0.0, None);
    assert_eq!(playback.events.len(), 256);
    assert_eq!(playback.overrides()[&id].x, 44);
    playback.update(VecDeque::from([event(300)]), 0.1, None);
    assert_eq!(playback.overrides()[&id].x, 45);
    playback.review_progress = None;
    playback.update(VecDeque::new(), 1.1, None);
    assert_eq!(playback.overrides()[&id].x, 46);
}

#[test]
fn movement_sound_request_is_emitted_once_when_the_event_starts() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    assert!(sim.apply(Command::move_by_offset(&sim, id, 1, 0)));
    let mut playback = Playback::default();
    playback.update(sim.take_presentation_event_views(), 10.0, Some(id));
    let requests = playback.take_sound_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].of_unit().0, id);
    assert_eq!(requests[0].name(), "RUN");
    playback.update(sim.take_presentation_event_views(), 10.01, Some(id));
    assert!(playback.take_sound_requests().is_empty());
}

#[test]
fn combat_rounds_complete_before_damage_and_result_clips_start() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
    let attacker = sim.unit(id).unwrap().clone();
    let defender = sim
        .units()
        .iter()
        .find(|u| u.owner != HUMAN)
        .unwrap()
        .clone();
    let event = VisualEvent::Combat(Box::new(CombatVisual {
        attacker,
        defender,
        hp: vec![(3, 3), (2, 3), (2, 0)],
        city: None,
        trajectory: None,
        battle_ended: true,
    }));
    let PresentationEventView::Combat(mut combat) = sim.presentation_event_view_for_test(event)
    else {
        unreachable!()
    };
    // Ordinary lethal combat ends with the unit's own death clip.
    assert_eq!(combat_impact_duration(&combat), 0.0);
    combat.trajectory = Some(crate::sim::Trajectory::Hit(0));
    assert_eq!(combat_impact_duration(&combat), 0.1);
    combat.trajectory = None;
    combat.round_durations = vec![0.5, 0.75];
    combat.result_duration = 0.8;
    combat.duration = 2.15;
    assert_eq!(combat_phase(&combat, 0.0), (0, 0.0, 0.5, false));
    let (hp_index, progress, _, result) = combat_phase(&combat, 0.49);
    assert_eq!(hp_index, 0);
    assert!(progress > 0.97 && !result);
    assert_eq!(combat_phase(&combat, 0.5), (1, 0.0, 0.75, false));
    assert_eq!(combat_phase(&combat, 1.25), (2, 0.0, 0.8, true));
    assert_eq!(combat_phase(&combat, 2.10), (2, 1.0, 0.8, true));
    let requests = sound_requests(&PresentationEventView::Combat(combat), Some(id));
    assert_eq!(
        requests.iter().map(|r| r.delay_seconds).collect::<Vec<_>>(),
        // Both sides in each round, then the loser and the winner.
        vec![0.0, 0.0, 0.5, 0.5, 1.25, 1.25]
    );
}

#[test]
fn combat_sounds_follow_each_attack_and_terminal_result() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (attacker_id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
    let attacker = sim.unit(attacker_id).unwrap().clone();
    let defender = sim
        .units()
        .iter()
        .find(|unit| unit.owner != HUMAN)
        .unwrap()
        .clone();
    let event = VisualEvent::Combat(Box::new(CombatVisual {
        attacker,
        defender,
        hp: vec![(3, 3), (2, 1), (2, 0)],
        city: None,
        trajectory: None,
        battle_ended: true,
    }));
    let event = sim.presentation_event_view_for_test(event);
    // Both sides are heard, even if neither is the selected unit.
    for selected in [Some(attacker_id), None] {
        let requests = sound_requests(&event, selected);
        let heard = |attacking: bool| {
            requests
                .iter()
                .filter(|request| (request.of_unit().0 == attacker_id) == attacking)
                .map(|request| request.name())
                .collect::<Vec<_>>()
        };
        assert_eq!(heard(true), ["ATTACK1", "ATTACK2", "VICTORY"]);
        assert_eq!(heard(false), ["DEFEND", "DEFEND", "DEATH"]);
        assert!(requests.is_sorted_by_key(|request| request.delay_seconds));
        assert!(requests[2].delay_seconds > requests[0].delay_seconds);
        assert!(requests[4].delay_seconds > requests[2].delay_seconds);
    }
}

#[test]
fn worker_order_uses_its_ini_action_name() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let unit = sim.unit(id).unwrap().clone();
    let requests = sound_requests_for(
        &sim,
        VisualEvent::WorkStarted {
            unit: unit.clone(),
            kind: WorkKind::Mine,
        },
        Some(id),
    );
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].name(), "MINE");
}

#[test]
fn unit_events_use_the_matching_ini_sound_action() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let unit = sim.unit(id).unwrap().clone();

    for (event, expected_action) in [
        (
            VisualEvent::Move {
                unit: unit.clone(),
                from: (0, 0),
                to: (1, 0),
            },
            "RUN",
        ),
        (VisualEvent::Capture { unit: unit.clone() }, "CAPTURE"),
        (VisualEvent::FoundCity { unit: unit.clone() }, "BUILD"),
        (VisualEvent::Fortify { unit: unit.clone() }, "FORTIFY"),
    ] {
        let requests = sound_requests_for(&sim, event, Some(unit.unit_id()));
        assert_eq!(requests.len(), 1, "{expected_action} request count");
        assert_eq!(requests[0].of_unit().0, unit.unit_id());
        assert_eq!(requests[0].name(), expected_action);
        assert_eq!(requests[0].delay_seconds, 0.0);
    }
    for (gold, sound) in [(false, "Village"), (true, "BagOfMoney")] {
        let unit = unit.clone();
        let hut = sound_requests_for(&sim, VisualEvent::EnterHut { unit, gold }, None);
        assert_eq!(hut.len(), 1);
        assert_eq!(hut[0].name(), sound);
    }
}

#[test]
fn worker_orders_map_to_their_ini_sound_actions() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let unit = sim.unit(id).unwrap().clone();
    let cases = [
        (WorkKind::Road, Some("ROAD")),
        (WorkKind::Railroad, Some("ROAD")),
        (WorkKind::Mine, Some("MINE")),
        (WorkKind::Irrigation, Some("IRRIGATE")),
        (WorkKind::Plant, Some("PLANT")),
        (WorkKind::BuildBase(Base::Fortress), Some("FORTRESS")),
        (WorkKind::BuildBase(Base::Barricade), Some("FORTRESS")),
        (WorkKind::BuildBase(Base::RadarTower), Some("BUILD")),
        (WorkKind::BuildBase(Base::Airfield), Some("BUILD")),
        (WorkKind::BuildBase(Base::Airfield), Some("BUILD")),
        (WorkKind::Clean(Contamination::Pollution), Some("BUILD")),
        (WorkKind::Clean(Contamination::Fallout), Some("BUILD")),
        (WorkKind::Clean(Contamination::Craters), Some("BUILD")),
        (WorkKind::Pillage(PillageTarget::Road), None),
    ];

    for (kind, expected_action) in cases {
        let requests = sound_requests_for(
            &sim,
            VisualEvent::WorkStarted {
                unit: unit.clone(),
                kind,
            },
            Some(id),
        );
        match expected_action {
            Some(action) => {
                assert_eq!(requests.len(), 1, "{kind:?} request count");
                assert_eq!(requests[0].of_unit().0, unit.unit_id());
                assert_eq!(requests[0].name(), action, "{kind:?}");
            }
            None => assert!(requests.is_empty(), "{kind:?} should stay silent"),
        }
    }
}

#[test]
fn clearing_sounds_like_what_is_cleared() {
    use crate::sim::Terrain;
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let unit = sim.unit(id).unwrap().clone();
    for (terrain, action) in [
        (Terrain::Forest, "FOREST"),
        (Terrain::Jungle, "JUNGLE"),
        (Terrain::Marsh, "JUNGLE"),
    ] {
        let mut event = sim.presentation_event_view_for_test(VisualEvent::WorkStarted {
            unit: unit.clone(),
            kind: WorkKind::Cultivate,
        });
        let PresentationEventView::WorkStarted { unit, .. } = &mut event else {
            unreachable!()
        };
        unit.clearing = Some(terrain);
        let requests = sound_requests(&event, Some(id));
        assert_eq!(requests.len(), 1, "{terrain:?}");
        assert_eq!(requests[0].name(), action, "{terrain:?}");
    }
}

#[test]
fn combat_sound_uses_death_and_victory_for_either_loser() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (attacker_id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
    let attacker = sim.unit(attacker_id).unwrap().clone();
    let defender = sim
        .units()
        .iter()
        .find(|unit| unit.owner != HUMAN)
        .unwrap()
        .clone();

    for (hp, loser_id, winner_id) in [
        (vec![(3, 3), (0, 2)], attacker.id, defender.id),
        (vec![(3, 3), (2, 0)], defender.id, attacker.id),
    ] {
        let event = VisualEvent::Combat(Box::new(CombatVisual {
            attacker: attacker.clone(),
            defender: defender.clone(),
            hp,
            city: None,
            trajectory: None,
            battle_ended: true,
        }));
        let requests = sound_requests_for(&sim, event, Some(attacker.unit_id()));
        let last = |action| {
            let request = requests.iter().find(|request| request.name() == action);
            request.map(|request| request.of_unit().0)
        };
        assert_eq!(requests.len(), 4);
        assert_eq!(last("DEATH"), Some(loser_id));
        assert_eq!(last("VICTORY"), Some(winner_id));
    }
}
#[test]
fn army_playback_switches_member_art_health_and_sounds_and_delays_victory_until_the_battle_ends() {
    for attacking in [true, false] {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (actor, _, army) =
            civcraft_sim::review::ReviewFixture::new(&mut sim).army_combat_setup(attacking);
        assert!(sim.apply(Command::move_by_offset(&sim, actor, 1, 0)));
        let mut playback = Playback {
            review_progress: Some(0.0),
            ..Default::default()
        };
        playback.update(sim.take_presentation_event_views(), 0.0, Some(army));
        let expected = if attacking {
            [UnitKind::Swordsman, UnitKind::Horseman, UnitKind::Spearman]
        } else {
            [UnitKind::Swordsman, UnitKind::Spearman, UnitKind::Horseman]
        };
        for (index, kind) in expected.into_iter().enumerate() {
            if index > 0 {
                playback.events.pop_front();
                playback.rebuild_overrides();
            }
            assert!(playback.is_active(army));
            assert_eq!(playback.overrides()[&army].kind, kind);
            let active = playback.active();
            assert_eq!(active.len(), 2);
            let member = &active[usize::from(!attacking)].0;
            assert_eq!(member.kind, kind);
            assert_eq!(member.hp, 1);
            let event = playback.events.front().unwrap();
            let mut sounds = sound_requests(event, Some(army));
            sounds.retain(|sound| sound.of_unit().0 == army);
            assert!(sounds.iter().all(|sound| sound.of_unit().1 == kind));
            assert!(
                sounds
                    .iter()
                    .any(|sound| sound.name() == if attacking { "ATTACK1" } else { "DEFEND" })
            );
            assert!(sounds.iter().any(|sound| sound.name() == "DEATH"));
            // The opponent has not won while the next member can still fight.
            let opponent = if attacking {
                if let PresentationEventView::Combat(c) = event {
                    c.defender.id
                } else {
                    unreachable!()
                }
            } else {
                actor
            };
            assert_eq!(
                sound_requests(event, Some(opponent))
                    .iter()
                    .any(|s| s.name() == "VICTORY"),
                index == 2
            );
        }
        playback.finish();
        assert!(playback.overrides().is_empty());
    }
}

/// Mirrors Civ III behavior.
#[test]
fn air_mission_playback_schedules_authentic_native_sounds_and_phases() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (bomber, (tx, ty)) =
        civcraft_sim::review::ReviewFixture::new(&mut sim).air_combat_setup(false);
    let bomber_unit = sim.unit(bomber).unwrap().clone();
    let (sx, sy) = (bomber_unit.x, bomber_unit.y);
    let defender_unit = sim
        .units()
        .iter()
        .find(|u| u.owner == 1 && (u.x, u.y) == (tx, ty))
        .unwrap()
        .clone();
    let defender = defender_unit.id;
    let flak = UnitId::new(103);
    let mut flak_unit = defender_unit.clone();
    flak_unit.id = flak;
    flak_unit.kind = UnitKind::MobileSAM;
    let artillery = UnitId::new(104);
    let mut artillery_unit = bomber_unit.clone();
    artillery_unit.id = artillery;
    artillery_unit.kind = UnitKind::Artillery;

    // 1. Bombing run killing a defender schedules RUN -> VICTORY (*Bomb.wav) -> defender DEATH.
    let bombard = VisualEvent::AirMission(Box::new(civcraft_sim::review::AirMissionVisual {
        aircraft: bomber_unit.clone(),
        from: (sx, sy),
        to: (tx, ty),
        kind: civcraft_sim::review::AirMissionVisualKind::Bombard {
            defender: Some((defender_unit.clone(), 3, 0)),
            city: None,
        },
    }));
    let bombard_view = sim.presentation_event_view_for_test(bombard);
    let PresentationEventView::AirMission(mission) = &bombard_view else {
        unreachable!()
    };
    assert_eq!(mission.outbound_facing, 3); // East
    assert_eq!(mission.return_facing, 7); // West
    assert!(matches!(
        air_mission_phase(mission, 0.05),
        AirMissionPhase::Outbound(_)
    ));
    assert!(matches!(
        air_mission_phase(mission, mission.fly_duration + 0.1),
        AirMissionPhase::Action(_)
    ));
    assert!(matches!(
        air_mission_phase(
            mission,
            mission.fly_duration + mission.action_duration + 0.05
        ),
        AirMissionPhase::Return(_)
    ));
    let sounds = sound_requests(&bombard_view, Some(bomber));
    assert_eq!(
        sounds
            .iter()
            .map(|r| (r.of_unit().0, r.name()))
            .collect::<Vec<_>>(),
        vec![(bomber, "RUN"), (bomber, "VICTORY"), (defender, "DEATH")]
    );
    assert!(sounds[1].delay_seconds > sounds[0].delay_seconds);
    assert!(sounds[2].delay_seconds > sounds[1].delay_seconds);

    // 2. City SAM Battery interception schedules RUN -> SamAttack -> aircraft DEATH when shot down.
    let sam = VisualEvent::AirMission(Box::new(civcraft_sim::review::AirMissionVisual {
        aircraft: bomber_unit.clone(),
        from: (sx, sy),
        to: (tx, ty),
        kind: civcraft_sim::review::AirMissionVisualKind::SamIntercept { shot_down: true },
    }));
    let sam_view = sim.presentation_event_view_for_test(sam);
    let PresentationEventView::AirMission(sam_mission) = &sam_view else {
        unreachable!()
    };
    assert!(matches!(
        air_mission_phase(
            sam_mission,
            sam_mission.fly_duration + sam_mission.action_duration + 0.05
        ),
        AirMissionPhase::Crash(_)
    ));
    let sam_sounds = sound_requests(&sam_view, Some(bomber));
    assert_eq!(
        sam_sounds.iter().map(|r| r.name()).collect::<Vec<_>>(),
        vec!["RUN", "SamAttack", "DEATH"]
    );

    // 3. Tile AA unit (Mobile SAM / Flak) shoots down bomber: RUN -> AA ATTACK1 -> bomber DEATH.
    let aa = VisualEvent::AirMission(Box::new(civcraft_sim::review::AirMissionVisual {
        aircraft: bomber_unit.clone(),
        from: (sx, sy),
        to: (tx, ty),
        kind: civcraft_sim::review::AirMissionVisualKind::AaUnitIntercept {
            aa_unit: flak_unit,
            shot_down: true,
        },
    }));
    let aa_sounds = sound_requests_for(&sim, aa, Some(bomber));
    assert_eq!(
        aa_sounds
            .iter()
            .map(|r| (r.of_unit().0, r.of_unit().1, r.name()))
            .collect::<Vec<_>>(),
        vec![
            (bomber, UnitKind::Bomber, "RUN"),
            (flak, UnitKind::MobileSAM, "ATTACK1"),
            (bomber, UnitKind::Bomber, "DEATH"),
        ]
    );

    // 4. Recon & Rebase schedule RUN with smooth flight duration.
    let recon_view = sim.presentation_event_view_for_test(VisualEvent::AirMission(Box::new(
        civcraft_sim::review::AirMissionVisual {
            aircraft: bomber_unit.clone(),
            from: (sx, sy),
            to: (tx, ty),
            kind: civcraft_sim::review::AirMissionVisualKind::Recon,
        },
    )));
    assert!(recon_view.duration() >= 0.5);
    assert_eq!(
        sound_requests(&recon_view, Some(bomber))
            .iter()
            .map(|r| r.name())
            .collect::<Vec<_>>(),
        vec!["RUN"]
    );

    // 5. Non-aircraft artillery bombardment sounds its shell's landing after ATTACK1.
    let art_sounds = sound_requests_for(
        &sim,
        VisualEvent::Combat(Box::new(CombatVisual {
            attacker: artillery_unit.clone(),
            defender: defender_unit.clone(),
            hp: vec![(3, 3), (3, 2)],
            city: None,
            trajectory: Some(crate::sim::Trajectory::Hit(2)),
            battle_ended: true,
        })),
        Some(artillery),
    );
    assert_eq!(
        art_sounds.iter().map(|r| r.name()).collect::<Vec<_>>(),
        vec!["ATTACK1", "DEFEND", "ShotHit"]
    );

    for (trajectory, action) in [
        (crate::sim::Trajectory::MissLand, "ShotMissLand"),
        (crate::sim::Trajectory::MissWater, "ShotMissWater"),
    ] {
        let sounds = sound_requests_for(
            &sim,
            VisualEvent::Combat(Box::new(CombatVisual {
                attacker: artillery_unit.clone(),
                defender: defender_unit.clone(),
                hp: vec![(3, 3)],
                city: None,
                trajectory: Some(trajectory),
                battle_ended: true,
            })),
            Some(artillery),
        );
        assert_eq!(sounds.last().map(|r| r.name()), Some(action));
    }

    // 6. ICBM detonation schedules RUN (trail) -> DEATH (mushroom cloud);
    //    SDI interception schedules RUN -> SdiLaser (Laser) -> VICTORY (mid-air blast).
    let mut icbm_unit = bomber_unit.clone();
    icbm_unit.id = UnitId::new(105);
    icbm_unit.kind = UnitKind::ICBM;
    let nuke_det = sim.presentation_event_view_for_test(VisualEvent::AirMission(Box::new(
        civcraft_sim::review::AirMissionVisual {
            aircraft: icbm_unit.clone(),
            from: (sx, sy),
            to: (tx, ty),
            kind: civcraft_sim::review::AirMissionVisualKind::NuclearStrike {
                intercepted_by_sdi: false,
            },
        },
    )));
    let PresentationEventView::AirMission(nuke_mission) = &nuke_det else {
        unreachable!()
    };
    assert!(matches!(
        air_mission_phase(nuke_mission, 0.1),
        AirMissionPhase::Outbound(_)
    ));
    assert!(matches!(
        air_mission_phase(nuke_mission, nuke_mission.fly_duration + 0.1),
        AirMissionPhase::Action(_)
    ));
    assert!(matches!(
        air_mission_phase(
            nuke_mission,
            nuke_mission.fly_duration + nuke_mission.action_duration + 0.1
        ),
        AirMissionPhase::Crash(_)
    ));
    assert_eq!(
        sound_requests(&nuke_det, None)
            .iter()
            .map(|r| r.name())
            .collect::<Vec<_>>(),
        vec!["RUN", "DEATH"]
    );

    let nuke_sdi = sim.presentation_event_view_for_test(VisualEvent::AirMission(Box::new(
        civcraft_sim::review::AirMissionVisual {
            aircraft: icbm_unit,
            from: (sx, sy),
            to: (tx, ty),
            kind: civcraft_sim::review::AirMissionVisualKind::NuclearStrike {
                intercepted_by_sdi: true,
            },
        },
    )));
    assert_eq!(
        sound_requests(&nuke_sdi, None)
            .iter()
            .map(|r| r.name())
            .collect::<Vec<_>>(),
        vec!["RUN", "SdiLaser", "VICTORY"]
    );

    // 7. Cruise Missile strike schedules RUN -> DEATH (impact explosion) -> defender DEATH.
    let mut cruise_unit = bomber_unit;
    cruise_unit.id = UnitId::new(106);
    cruise_unit.kind = UnitKind::CruiseMissile;
    let cruise_sounds = sound_requests_for(
        &sim,
        VisualEvent::AirMission(Box::new(civcraft_sim::review::AirMissionVisual {
            aircraft: cruise_unit,
            from: (sx, sy),
            to: (tx, ty),
            kind: civcraft_sim::review::AirMissionVisualKind::CruiseMissileStrike {
                defender: Some((defender_unit, 3, 0)),
                city: None,
            },
        })),
        Some(UnitId::new(106)),
    );
    assert_eq!(
        cruise_sounds
            .iter()
            .map(|r| (r.of_unit().0, r.name()))
            .collect::<Vec<_>>(),
        vec![
            (UnitId::new(106), "RUN"),
            (UnitId::new(106), "DEATH"),
            (defender, "DEATH")
        ]
    );
}

fn steps(count: i32) -> (VecDeque<PresentationEventView>, UnitId) {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(false);
    let unit = sim.rendered_unit_override_view(sim.unit(id).unwrap());
    let events = (0..count)
        .map(|x| PresentationEventView::Move {
            unit: unit.clone(),
            from: (x, 24),
            to: (x + 1, 24),
            duration: 1.0,
        })
        .collect();
    (events, id)
}

#[test]
fn an_event_and_its_sound_wait_for_the_view_to_arrive() {
    let (events, id) = steps(1);
    let mut playback = Playback::default();
    playback.enqueue(events, 10.0);
    playback.advance(10.0, Some(id), |_| Cue::Play { lead: 0.4 });
    assert!((playback.take_sound_requests()[0].delay_seconds - 0.4).abs() < 1e-9);
    playback.advance(10.2, Some(id), |_| unreachable!("asked once"));
    assert_eq!(playback.progress(), 0.0);
    playback.advance(10.9, Some(id), |_| unreachable!("asked once"));
    assert!((playback.progress() - 0.5).abs() < 1e-6);
    playback.advance(11.41, Some(id), |_| unreachable!("asked once"));
    assert!(playback.is_idle());
}

#[test]
fn an_unseen_event_takes_no_time_and_makes_no_sound() {
    let (events, id) = steps(2);
    let mut playback = Playback::default();
    playback.enqueue(events, 0.0);
    playback.advance(0.0, Some(id), |event| {
        if pacing::place(event) == Some((1, 24)) {
            Cue::Skip
        } else {
            Cue::Play { lead: 0.0 }
        }
    });
    assert_eq!(playback.events.len(), 1);
    assert_eq!(playback.take_sound_requests().len(), 1);
    playback.advance(0.5, Some(id), |_| unreachable!("already begun"));
    assert!((playback.progress() - 0.5).abs() < 1e-6);
}

#[test]
fn skipping_ends_one_event_or_all_of_them() {
    let (events, id) = steps(3);
    let mut playback = Playback::default();
    playback.update(events, 0.0, Some(id));
    playback.update(VecDeque::new(), 0.3, Some(id));
    playback.skip_current();
    playback.update(VecDeque::new(), 0.4, Some(id));
    assert_eq!(playback.events.len(), 2);
    assert!((playback.progress() - 0.1).abs() < 1e-6, "from its start");
    playback.skip_all();
    assert!(playback.is_idle() && playback.overrides().is_empty());
}

#[test]
fn unanimated_battle_steps_through_rounds_at_quarter_second_without_result_delay_or_sounds() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, _) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
    let attacker = sim.unit(id).unwrap().clone();
    let defender = sim
        .units()
        .iter()
        .find(|unit| unit.owner != HUMAN)
        .unwrap()
        .clone();
    let mut event =
        sim.presentation_event_view_for_test(VisualEvent::Combat(Box::new(CombatVisual {
            attacker,
            defender,
            hp: vec![(3, 3), (2, 3), (2, 0)],
            city: None,
            trajectory: Some(crate::sim::Trajectory::Hit(0)),
            battle_ended: true,
        })));
    super::apply_battle_animation_preference(&mut event, false);
    let mut events = VecDeque::from([event]);
    pacing::pace(&mut events, |_| true);
    let PresentationEventView::Combat(combat) = &events[0] else {
        unreachable!()
    };
    assert!(!combat.animated);
    assert_eq!(combat.round_durations, vec![0.25, 0.25]);
    assert_eq!(combat.result_duration, 0.0);
    assert!((combat.duration - 0.5).abs() < 1e-9);
    assert!(super::sounds::sound_requests(&events[0], None).is_empty());

    let mut playback = Playback::default();
    playback.update(events, 0.0, None);
    let active_r0 = playback.active();
    assert_eq!((active_r0[0].0.hp, active_r0[1].0.hp), (3, 3));
    playback.update(VecDeque::new(), 0.30, None);
    let active_r1 = playback.active();
    assert_eq!((active_r1[0].0.hp, active_r1[1].0.hp), (2, 3));
    playback.update(VecDeque::new(), 0.55, None);
    assert!(playback.is_idle());
}

#[test]
fn pending_rival_capture_waits_for_combat_against_our_city_until_override_clears() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    let (id, target) = civcraft_sim::review::ReviewFixture::new(&mut sim).animation_setup(true);
    let defender = sim.unit(id).unwrap().clone();
    let attacker = sim
        .units()
        .iter()
        .find(|unit| unit.owner != HUMAN)
        .unwrap()
        .clone();
    let mut city = sim
        .cities()
        .iter()
        .find(|city| (city.x, city.y) == target)
        .unwrap()
        .clone();
    city.owner = HUMAN;
    let city_id = city.city_id();
    let mut combat_event =
        sim.presentation_event_view_for_test(VisualEvent::Combat(Box::new(CombatVisual {
            attacker,
            defender,
            hp: vec![(3, 3), (2, 0)],
            city: Some(city),
            trajectory: None,
            battle_ended: true,
        })));
    let PresentationEventView::Combat(combat) = &mut combat_event else {
        unreachable!()
    };
    combat.duration = 1.0;

    let mut playback = Playback::default();
    playback.set_border_snapshot(vec![Some(HUMAN)]);
    playback.stage_turn(VecDeque::new(), VecDeque::from([combat_event]), 0.0);
    assert!(playback.has_pending_rival_capture());
    assert!(playback.city_overrides().contains_key(&city_id));
    assert_eq!(playback.border_owner(0), Some(Some(HUMAN)));

    playback.release_next(0.0);
    playback.update(VecDeque::new(), 0.5, None);
    assert!(playback.has_pending_rival_capture());
    assert!(playback.city_overrides().contains_key(&city_id));
    assert_eq!(playback.border_owner(0), Some(Some(HUMAN)));

    playback.update(VecDeque::new(), 1.1, None);
    assert!(!playback.has_pending_rival_capture());
    assert!(!playback.city_overrides().contains_key(&city_id));
    assert_eq!(playback.border_owner(0), None);
}
