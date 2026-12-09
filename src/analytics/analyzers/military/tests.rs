use super::*;
use crate::sim::trace::Phase;

fn make_event(turn: i32, sequence: u64, kind: &str, payload: Value) -> Event {
    Event {
        sequence,
        turn,
        phase: Phase::AiPlanning,
        source: "military".into(),
        kind: kind.into(),
        schema_version: 1,
        entities: vec![],
        cause: None,
        payload,
    }
}

#[test]
fn tracks_combat_leaders_armies_bombard_air_and_nukes() {
    let mut analyzer = Military::default();
    analyzer.wars.push(WarEpisode::new(
        [1, 2],
        ["Attacker".to_owned(), "Defender".to_owned()],
        1,
    ));
    analyzer.active_wars.insert((1, 2), 0);
    let mut out = AnalysisOutput::default();
    out.context("military", 10, None, Some((1, true)));

    analyzer.on_event(
        &make_event(
            10,
            1,
            "military.combat",
            json!({
                "attacker_id": 1, "attacker_owner": 1, "attacker_kind": "Knight",
                "attacker_role": "attacker", "attacker_elite": true,
                "attacker_is_army": false, "attacker_army_members": 0,
                "attacker_hp_before": 5, "attacker_hp_after": 3, "attacker_cost": 70,
                "defender_id": 2, "defender_owner": 2, "defender_kind": "Spearman",
                "defender_role": "defender", "defender_elite": false,
                "defender_is_army": false, "defender_army_members": 0,
                "defender_hp_before": 2, "defender_hp_after": 0, "defender_cost": 20,
                "tile": [5, 5], "city_id": 10, "city_owner": 2,
                "attack_power": 40, "defense_power": 20, "rounds": 3,
                "winner": "attacker", "attacker_occupied_tile": true,
                "city_captured": true, "missile_expended": false,
                "powerless_combat": false, "defender_was_damaged": true,
                "leader_eligible": true, "leader_roll_denominator": 16,
                "leader_created_id": 99
            }),
        ),
        &mut out,
    );
    analyzer.on_event(
        &make_event(
            10,
            2,
            "military.leader",
            json!({
                "owner": 1, "action": "spawned", "unit_id": 1, "leader_id": 99,
                "kind": "Knight", "attacked": true, "denominator": 16, "heroic_epic": false
            }),
        ),
        &mut out,
    );
    analyzer.on_event(
        &make_event(
            10,
            3,
            "military.leader",
            json!({
                "owner": 1, "action": "formed_army", "unit_id": 99, "leader_id": 99,
                "army_id": 100, "city_id": 1, "can_form_army": true, "members_now": 0, "capacity": 3
            }),
        ),
        &mut out,
    );
    analyzer.on_event(
        &make_event(
            10,
            4,
            "military.leader",
            json!({
                "owner": 1, "action": "army_member_loaded", "unit_id": 1, "army_id": 100,
                "kind": "Knight", "members_now": 1, "capacity": 3
            }),
        ),
        &mut out,
    );
    analyzer.on_event(
        &make_event(
            10,
            5,
            "military.bombard",
            json!({
                "attacker_id": 3, "attacker_owner": 1, "attacker_kind": "Artillery",
                "attacker_role": "bombard", "precision": false, "tile": [5, 5],
                "city_id": 10, "target_owner": 2, "target_kind": "city_unit",
                "intercepted": false, "hp_damage": 2, "units_hit": 1, "units_killed": 0,
                "population_lost": 0, "terrain_destroyed": [], "missile_expended": false
            }),
        ),
        &mut out,
    );
    analyzer.on_event(
        &make_event(
            10,
            6,
            "military.bombard",
            json!({
                "attacker_id": 4, "attacker_owner": 1, "attacker_kind": "Destroyer",
                "attacker_role": "naval_combat", "precision": false, "tile": [5, 6],
                "city_id": null, "target_owner": 2, "target_kind": "field_units",
                "intercepted": false, "hp_damage": 1, "units_hit": 1, "units_killed": 0,
                "population_lost": 0, "terrain_destroyed": [], "missile_expended": false
            }),
        ),
        &mut out,
    );
    analyzer.on_event(
        &make_event(
            10,
            7,
            "military.nuclear_strike",
            json!({
                "owner": 1, "weapon_id": 50, "kind": "ICBM", "action": "nuke_city",
                "tile": [8, 8], "city_id": 11, "target_owner": 2,
                "units_killed": 4, "cities_hit": 1, "fallout_tiles": 3
            }),
        ),
        &mut out,
    );

    let totals = &out.metrics["military.totals"];
    assert_eq!(totals["combats"], 1);
    assert_eq!(totals["bombards"], 2);
    assert_eq!(totals["bombards_by_role"]["bombard"], 1);
    assert_eq!(totals["bombards_by_role"]["naval_combat"], 1);
    assert_eq!(totals["nuclear_strikes"], 1);
    assert_eq!(totals["eligible_leader_kills"], 1);
    assert_eq!(totals["leaders_spawned"], 1);
    assert_eq!(totals["armies_formed"], 1);

    let nations = out.metrics["military.nations"].as_array().unwrap();
    let civ1 = nations.iter().find(|n| n["id"] == 1).unwrap();
    assert_eq!(civ1["combat"]["city_captures"], 1);
    assert_eq!(civ1["combat"]["softened_city_attacks"], 1);
    assert_eq!(civ1["leaders_and_armies"]["leaders_spawned"], 1);
    assert_eq!(civ1["leaders_and_armies"]["armies_formed"], 1);
    assert_eq!(civ1["leaders_and_armies"]["army_members_loaded"], 1);
    assert_eq!(civ1["bombard"]["shots"], 2);
    assert_eq!(civ1["bombard"]["shots_by_role"]["bombard"], 1);
    assert_eq!(civ1["bombard"]["shots_by_role"]["naval_combat"], 1);
    assert_eq!(civ1["bombard"]["ground_naval_shots"], 2);
    assert_eq!(civ1["bombard"]["hp_damage"], 3);
    assert_eq!(civ1["air_and_missiles"]["nuclear_units_killed"], 4);
    assert_eq!(out.metrics["military.wars"][0]["bombards"], 2);
    assert_eq!(
        out.metrics["military.wars"][0]["bombards_by_role"]["bombard"],
        1
    );
    assert_eq!(
        out.metrics["military.wars"][0]["bombards_by_role"]["naval_combat"],
        1
    );
}

#[test]
fn raises_findings_for_unused_unlocked_role_and_empty_army() {
    let mut analyzer = Military::default();
    let mut out = AnalysisOutput::default();
    for turn in 1..=8 {
        out.context("military", turn, None, Some((turn as u64, true)));
        analyzer.on_event(
            &make_event(
                turn,
                turn as u64,
                "military.turn_summary",
                json!({
                    "owner": 1,
                    "at_war": true,
                    "war_enemies": [2],
                    "on_war_footing": true,
                    "cities": 4,
                    "army_limit": 1,
                    "armies_owned": 1,
                    "leaders_owned": 0,
                    "elite_land_units": 1,
                    "unlocked_roles": ["defender", "attacker", "bombard"],
                    "units_by_role": {"attacker": 4, "army": 1},
                    "dispatch_counts": {"fallback_explore": 4, "city_defender": 1},
                    "idle_wartime_military": 4,
                    "assault_transports_dispatched": 0,
                    "armies": [{
                        "id": 77, "members": 0, "capacity": 3, "hp": 1, "max_hp": 1,
                        "tile": [1, 1], "dispatch": "fallback_explore",
                        "moved": false, "spent_moves": false
                    }]
                }),
            ),
            &mut out,
        );
    }
    assert!(out.findings.iter().any(|f| f.kind == "war_army_idle"));
    assert!(out.findings.iter().any(|f| f.kind == "army_underutilized"));
    assert!(
        out.findings
            .iter()
            .any(|f| f.kind == "unlocked_role_unused_in_war")
    );
}
