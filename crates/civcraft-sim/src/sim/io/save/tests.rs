use super::*;
use crate::sim::HUMAN;
use crate::sim::diplomacy::record::Deed;
use crate::sim::{Base, CityId};
use crate::sim::{
    CityGovernor, Government, GovernorSettings, Leadership, Pact, TreatyMap, TreatyOffer,
    UnitOrder, diplomacy, fixtures, government, notifications,
};

// Independent wire headers for historical fixtures.
const HEADER_V76: &[u8] = b"CIVCRAFT\0\x4C";
const HEADER_V75: &[u8] = b"CIVCRAFT\0\x4B";
const HEADER_V74: &[u8] = b"CIVCRAFT\0\x4A";
const HEADER_V73: &[u8] = b"CIVCRAFT\0\x49";
const HEADER_V72: &[u8] = b"CIVCRAFT\0\x48";
const HEADER_V71: &[u8] = b"CIVCRAFT\0\x47";
const HEADER_V70: &[u8] = b"CIVCRAFT\0\x46";
const HEADER_V69: &[u8] = b"CIVCRAFT\0\x45";
const HEADER_V68: &[u8] = b"CIVCRAFT\0\x44";
const HEADER_V67: &[u8] = b"CIVCRAFT\0\x43";
const HEADER_V66: &[u8] = b"CIVCRAFT\0\x42";
const HEADER_V65: &[u8] = b"CIVCRAFT\0\x41";
const HEADER_V64: &[u8] = b"CIVCRAFT\0\x40";
const HEADER_V63: &[u8] = b"CIVCRAFT\0\x3F";
const HEADER_V62: &[u8] = b"CIVCRAFT\0\x3E";

pub(in crate::sim) fn temporary_save(label: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "civcraft-{label}-{}-{}.save",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

fn large_explored_campaign_saves_reloads_and_advances(dimension: i32) {
    {
        let wrap = MapWrap::with_dimensions(dimension, dimension).unwrap();
        let mut game = Simulation::new(crate::mapgen::generate_with_wrap(42, wrap));
        for tile in &mut game.tiles {
            tile.known_by.set(HUMAN, true);
            tile.known_by.set(PLAYER_SLOTS - 1, true);
        }
        for index in 0..game.tiles.len() {
            game.set_viewer_seen(index, true);
        }
        game.remember_render_map(&[vec![true; wrap.tile_count()]]);
        let path = temporary_save("large-map");
        game.save_campaign(&path).unwrap();
        drop(game);
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(loaded.map_wrap, wrap);
        assert!((0..loaded.tiles.len()).all(|index| {
            let tile = &loaded.tiles[index];
            loaded.viewer_has_seen(index) && tile.known_by[HUMAN] && tile.known_by[PLAYER_SLOTS - 1]
        }));
        assert!((0..wrap.tile_count()).all(|index| {
            let (x, y) = wrap.position(index);
            loaded.observed_route_tile(HUMAN, x, y).is_some()
        }));
        let turn = loaded.turn;
        loaded.simulate_turn();
        assert_eq!(loaded.turn, turn + 1);
    }
}

#[test]
fn large_explored_campaigns_save_reload_and_advance_at_256() {
    large_explored_campaign_saves_reloads_and_advances(256);
}

#[test]
fn large_explored_campaigns_save_reload_and_advance_at_512() {
    large_explored_campaign_saves_reloads_and_advances(512);
}

#[test]
fn current_campaign_round_trip_preserves_gameplay_and_topology_state() {
    let path = temporary_save("save-round-trip");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    game.create_city(1, 20, 20);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    let city_ids = [game.cities[0].id, game.cities[1].id];
    let pending_terms = diplomacy::Concessions::default()
        .set_city(Some(city_ids[0]))
        .set_city(Some(city_ids[1]))
        .set_map(Some(TreatyMap::World))
        .set_map(Some(TreatyMap::Territory));
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().offer = Some(TreatyOffer {
        terms: [pending_terms, diplomacy::Concessions::default()],
        ..TreatyOffer::default()
    });
    game.cities[0].size = 2;
    let veteran_unit = game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
    game.units
        .iter_mut()
        .find(|unit| unit.id == veteran_unit)
        .unwrap()
        .set_experience_rank(2);
    game.units
        .iter_mut()
        .find(|unit| unit.id == veteran_unit)
        .unwrap()
        .paradropped = true;
    game.units
        .iter_mut()
        .find(|unit| unit.id == veteran_unit)
        .unwrap()
        .order = Some(UnitOrder::Bombard { x: 13, y: 20 });
    let air_superiority_unit = game.spawn_unit(HUMAN, UnitKind::Fighter, 12, 20);
    let fighter = game.unit_by_id(air_superiority_unit).unwrap();
    let fighter_position = (fighter.x, fighter.y);
    let fighter = game
        .units
        .iter_mut()
        .find(|unit| unit.id == air_superiority_unit)
        .unwrap();
    fighter.order = Some(UnitOrder::AirSuperiority {
        x: fighter_position.0,
        y: fighter_position.1,
    });
    fighter.retired_air_superiority_shot = true;
    let precision_unit = game.spawn_unit(HUMAN, UnitKind::StealthBomber, 14, 20);
    game.units
        .iter_mut()
        .find(|unit| unit.id == precision_unit)
        .unwrap()
        .order = Some(UnitOrder::PrecisionBombard { x: 15, y: 20 });
    game.cities[0].history = 375;
    game.rebuild_city_ownership();
    // Older saves can carry a forced upkeep loss even though it no longer limits play.
    game.players[HUMAN].upkeep_loss_turn = Some(game.turn);
    game.players[HUMAN].history = 125;
    game.nation_scores[HUMAN].retired_culture = game.civilization_culture(HUMAN);
    game.nation_scores[HUMAN].retired_literacy = 67;
    game.cities[0].foreign_citizens = vec![(2, 1)];
    game.players[HUMAN].mobilized = true;
    game.players[HUMAN].government = Government::DEMOCRACY;
    game.players[HUMAN].revolution_target = Some(Government::REPUBLIC);
    game.players[HUMAN].revolution_turn = Some(game.turn + 2);
    game.players[HUMAN].research_turns = 3;
    game.cities[0].whip_turns = 53;
    game.cities[0].draft_turns = 27;
    let weariness = &mut game.diplomacy.weariness;
    weariness.points.insert((HUMAN, 1), -28);
    game.diplomacy.remember_many(1, HUMAN, Deed::Damage, 16);
    game.diplomacy.remember(HUMAN, 2, Deed::SpyCaught);
    game.tile_mut(12, 20).base = Some(Base::RadarTower);
    game.tile_mut(14, 20).base = Some(Base::Barricade);
    game.structures.insert((12, 20), HUMAN);
    game.forests.cleared.insert((14, 20));
    game.forests
        .planted
        .insert((16, 20), crate::sim::Terrain::Grassland);
    game.forests
        .planted
        .insert((18, 20), crate::sim::Terrain::GrasslandShield);
    game.government_adoptions[Government::REPUBLIC.index()] = 3;
    game.ai.memory.government_cache.insert(
        1,
        government::GovernmentAdvisorCache {
            evaluated_turn: game.turn,
            next_evaluation: game.turn + 5,
            scores: Vec::new(),
        },
    );
    game.global_advances = vec![Tech::SPACE_FLIGHT, Tech::SUPERCONDUCTOR];
    game.year = 1;
    game.set_random_seed(42);
    game.rand_below(1000);
    game.add_event("A routine notice.");
    game.notifications[0].read = true;
    game.add_contextual_notification(
        "A city was captured.",
        notifications::NotificationCategory::City,
        notifications::NotificationPriority::Important,
        Some(game.cities[0].city_id()),
        Some(1),
    );
    game.validate_campaign().unwrap();
    game.save_campaign(&path).unwrap();

    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.map_wrap, MapWrap::X);
    assert_eq!(loaded.map_seed, game.map_seed);
    assert_eq!(loaded.random_snapshot(), game.random_snapshot());
    assert_eq!(loaded.turn, game.turn);
    assert_eq!(loaded.unit_by_id(veteran_unit).unwrap().veteran_level, 2);
    assert!(loaded.unit_by_id(veteran_unit).unwrap().paradropped);
    assert_eq!(
        loaded.unit_by_id(veteran_unit).unwrap().order,
        Some(UnitOrder::Bombard { x: 13, y: 20 })
    );
    assert_eq!(
        loaded.unit_by_id(air_superiority_unit).unwrap().order,
        Some(UnitOrder::AirSuperiority { x: 12, y: 20 })
    );
    assert_eq!(
        loaded.unit_by_id(precision_unit).unwrap().order,
        Some(UnitOrder::PrecisionBombard { x: 15, y: 20 })
    );
    assert!(
        loaded
            .unit_by_id(air_superiority_unit)
            .unwrap()
            .retired_air_superiority_shot
    );
    assert_eq!(loaded.global_advances, game.global_advances);
    assert_eq!(loaded.year, game.year);
    assert_eq!(loaded.notifications, game.notifications);
    assert_eq!(
        loaded.ids.notification_bound(),
        game.ids.notification_bound()
    );
    assert_eq!(
        loaded.unread_notifications_view(),
        game.unread_notifications_view()
    );
    assert_eq!(loaded.players[HUMAN].upkeep_loss_turn, Some(game.turn));
    assert!(loaded.players[HUMAN].mobilized);
    assert_eq!(loaded.players[HUMAN].government, Government::DEMOCRACY);
    assert_eq!(
        loaded.players[HUMAN].revolution_target,
        Some(Government::REPUBLIC)
    );
    assert_eq!(loaded.players[HUMAN].revolution_turn, Some(game.turn + 2));
    assert_eq!(loaded.players[HUMAN].research_turns, 3);
    assert_eq!(loaded.cities[0].whip_turns, 53);
    assert_eq!(loaded.cities[0].draft_turns, 27);
    assert_eq!(loaded.diplomacy.weariness, game.diplomacy.weariness);
    assert_eq!(loaded.structures, game.structures);
    assert_eq!(loaded.forests, game.forests);
    assert_eq!(loaded.tile(12, 20).base, Some(Base::RadarTower));
    assert_eq!(loaded.tile(14, 20).base, Some(Base::Barricade));
    assert_eq!(loaded.government_adoptions[Government::REPUBLIC.index()], 3);
    assert_eq!(
        loaded.ai.memory.government_cache[&1].next_evaluation,
        game.turn + 5
    );
    assert_eq!(loaded.cities[0].history, 375);
    assert_eq!(loaded.players[HUMAN].history, 125);
    assert_eq!(loaded.nation_scores[HUMAN].retired_literacy, 67);
    assert_eq!(loaded.cities[0].foreign_citizens, vec![(2, 1)]);
    assert_eq!(
        loaded
            .diplomacy
            .relations
            .get(&(HUMAN, 1))
            .and_then(|relation| relation.offer.as_ref())
            .map(|offer| offer.terms[0].cities().to_vec()),
        Some(city_ids.to_vec())
    );
    assert_eq!(
        loaded
            .diplomacy
            .relations
            .get(&(HUMAN, 1))
            .and_then(|relation| relation.offer.as_ref())
            .map(|offer| offer.terms[0].maps().collect::<Vec<_>>()),
        Some(vec![TreatyMap::World, TreatyMap::Territory])
    );
    assert_eq!(
        loaded.encode_campaign().unwrap(),
        game.encode_campaign().unwrap()
    );
}

#[test]
fn captured_city_history_and_nationalities_survive_save_load() {
    let path = temporary_save("captured-history-nationalities");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(1, 10, 24);
    game.create_city(1, 20, 24);
    game.create_city(HUMAN, 30, 24);
    let captured_city_id = game.cities[1].id;
    game.cities[1].size = 6;
    game.cities[1].history = 300;
    game.cities[2].history = 375;
    game.sign_pact(HUMAN, 1, Pact::War);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
    game.capture_city_if_needed(attacker, 20, 24);

    let captured_city = game.city_index_by_id(captured_city_id).unwrap();
    assert_eq!(game.cities[captured_city].owner, HUMAN);
    assert_eq!(game.cities[captured_city].history, 0);
    assert_eq!(game.cities[captured_city].foreign_citizens, [(1, 5)]);
    game.reconcile_city_workers();
    game.save_campaign(&path).unwrap();

    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    let loaded_city = loaded.city_index_by_id(captured_city_id).unwrap();
    assert_eq!(loaded.cities[loaded_city].owner, HUMAN);
    assert_eq!(loaded.cities[loaded_city].history, 0);
    assert_eq!(loaded.cities[loaded_city].foreign_citizens, [(1, 5)]);
    assert_eq!(loaded.cities[2].history, 375);
    assert_eq!(loaded.civilization_culture(1), 300);
    assert_eq!(loaded.civilization_culture(HUMAN), 375);
    assert_eq!(
        bincode::serialize(&loaded.cities).unwrap(),
        bincode::serialize(&game.cities).unwrap()
    );
}

#[test]
fn player_history_survives_city_destruction_and_save_load() {
    let path = temporary_save("national-history");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.players[HUMAN].history = 300;
    game.cities.remove(0);
    game.rebuild_city_ownership();
    assert_eq!(game.civilization_culture(HUMAN), 300);
    game.save_campaign(&path).unwrap();

    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(loaded.cities.is_empty());
    assert_eq!(loaded.civilization_culture(HUMAN), 300);
}

/// Saves written before rank and level shared one mapping stored a Regular
/// at level 0. Loading re-derives the level from the rank (AD-1).
#[test]
fn loading_re_derives_the_veteran_level_from_the_rank() {
    let path = temporary_save("veteran-level");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 24);
    let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
    unit.veteran = 1;
    unit.veteran_level = 0;
    game.save_campaign(&path).unwrap();

    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    let unit = loaded.unit_by_id(id).unwrap();
    assert_eq!((unit.veteran, unit.veteran_level), (1, 1));
}

#[test]
fn old_save_headers_and_corrupt_current_payloads_are_rejected() {
    let path = temporary_save("save-invalid");
    for header in [
        b"CIVCRAFT\0\x4F".as_slice(),
        b"CIVCRAFT\0\x21".as_slice(),
        b"CIVCRAFT\0\x26".as_slice(),
        b"CIVCRAFT\0\x30".as_slice(),
        b"CIVCRAFT\0\x32".as_slice(),
        // Before Unit gained the Scientific Leader flag, which shifts the
        // positional layout of every saved unit.
        b"CIVCRAFT\0\x33".as_slice(),
        // Before Player gained the agent memory slot.
        b"CIVCRAFT\0\x3C".as_slice(),
        // Before Player gained the agent seat's diplomatic news.
        b"CIVCRAFT\0\x3D".as_slice(),
    ] {
        fs::write(&path, [header, b"previous payload"].concat()).unwrap();
        let error = match Simulation::load_campaign(&path) {
            Ok(_) => panic!("stale header unexpectedly loaded"),
            Err(error) => error,
        };
        assert!(
            error
                .to_string()
                .contains("Unsupported CivCraft save format")
        );
    }

    fs::write(&path, [HEADER, b"invalid payload"].concat()).unwrap();
    let error = match Simulation::load_campaign(&path) {
        Ok(_) => panic!("corrupt current payload was accepted"),
        Err(error) => error,
    };
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    fs::remove_file(path).unwrap();
}

#[test]
fn invalid_campaign_state_is_rejected_on_load() {
    let path = temporary_save("save-validation");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    game.climate
        .set_current([game.map_wrap.tile_count() as i32 + 1, 0]);
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());

    game.climate.set_current([0, 0]);
    game.cities[0].history = -1;
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());

    game.cities[0].history = 0;
    fs::remove_file(path).unwrap();
}

#[test]
fn a_worker_without_a_destination_still_has_an_automation_task_on_reload() {
    let path = temporary_save("worker-task");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.enable_all_civilizations_as_ai();
    let worker = game.spawn_unit(1, UnitKind::Worker, 10, 20);
    let founder = game.spawn_unit(1, UnitKind::Settler, 11, 20);
    game.ai.memory.worker_tasks.extend([worker, founder]);
    game.goto_orders.set(founder, (12, 20));
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign(&path).unwrap();
    assert_eq!(loaded.ai.memory.worker_tasks, game.ai.memory.worker_tasks);
    assert_eq!(loaded.goto_orders.get(worker), None);
    assert_eq!(loaded.goto_orders.get(founder), Some((12, 20)));
    assert!(!loaded.ai.memory.worker_tasks.insert(worker));
    assert!(loaded.encode_campaign().unwrap() == game.encode_campaign().unwrap());

    let explorer = game.spawn_unit(1, UnitKind::Explorer, 11, 21);
    game.ai.memory.worker_tasks.insert(explorer);
    game.save_campaign(&path).unwrap();
    let error = Simulation::load_campaign(&path)
        .err()
        .expect("non-worker task accepted");
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("Invalid worker task"));
    fs::remove_file(path).unwrap();
}

#[test]
fn only_all_computer_checkpoints_resume_routes_and_only_for_live_units() {
    let path = temporary_save("resume-routes");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let live = game.spawn_unit(1, UnitKind::Explorer, 10, 20);
    let lost = game.spawn_unit(1, UnitKind::Explorer, 11, 20);
    game.remove_units_with_cargo(vec![lost]);
    game.goto_orders.set(live, (12, 20));
    game.goto_orders.set(lost, (13, 20));
    game.save_campaign(&path).unwrap();
    assert!(
        Simulation::load_campaign(&path)
            .unwrap()
            .goto_orders
            .is_empty()
    );

    game.enable_all_civilizations_as_ai();
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.goto_orders.get(live), Some((12, 20)));
    assert_eq!(loaded.goto_orders.get(lost), None);
}

#[test]
fn older_checkpoints_discard_destinations_for_dead_units() {
    let path = temporary_save("stale-goto");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let lost = game.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
    game.remove_units_with_cargo(vec![lost]);

    game.goto_orders.set(lost, (10, 20));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    assert!(loaded.unit_by_id(lost).is_none());
    assert!(loaded.goto_orders.is_empty());

    game.goto_orders.set(lost, (-1, 20));
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());

    game.goto_orders.cancel_all();
    game.goto_orders.set(game.ids.unit_bound(), (10, 20));
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn civilization_identity_and_unit_access_survive_renaming_and_save_reload() {
    let path = temporary_save("civilization-id");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known = Tech::all()
        .filter(|tech| tech.is_researchable_advance())
        .collect();
    let leader = game.players[HUMAN].leader_name();
    assert_eq!(game.players[HUMAN].civilization_id.as_deref(), Some("rome"));
    assert!(game.unit_available(HUMAN, UnitKind::Worker));
    assert!(game.unit_available(HUMAN, UnitKind::Legionary));
    game.players[HUMAN].name = "Inca".into();
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        loaded.players[HUMAN].civilization_id.as_deref(),
        Some("rome")
    );
    assert_eq!(loaded.players[HUMAN].leader_name(), leader);
    assert!(loaded.unit_available(HUMAN, UnitKind::Worker));
    assert!(loaded.unit_available(HUMAN, UnitKind::Legionary));
}

#[test]
fn scientific_leader_flag_round_trips_through_save() {
    let path = temporary_save("scientific-leader");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let scientific = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 24);
    let military = game.spawn_unit(HUMAN, UnitKind::Leader, 12, 24);
    game.units
        .iter_mut()
        .find(|unit| unit.id == scientific)
        .unwrap()
        .scientific = true;
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(loaded.unit_by_id(scientific).unwrap().scientific);
    assert!(!loaded.unit_by_id(military).unwrap().scientific);
}

#[test]
fn a_pending_disease_second_hit_round_trips_through_save() {
    let path = temporary_save("disease-relapse");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 20, 24);
    game.create_city(HUMAN, 30, 24);
    use crate::sim::DiseaseSource;
    // 0x49 used a boolean. Locate the single changed byte independently of
    // the current Jungle encoding and write the old true value there.
    let legacy_payload = |game: &Simulation| {
        codec(MAX_PAYLOAD)
            .serialize(&(
                SavedCampaign::from_game(game),
                &game.forests,
                game.climate.nuclear_events(),
                &game.airfields_used,
                &game.diplomacy.trespasses,
                &game.ai.memory.land_targets,
                &game.diplomacy.records,
                &game.diplomacy.dealings,
                (
                    &game.ai.memory.second_role_orders,
                    &game.ai.memory.second_role_ships,
                ),
                &game.ai.memory.raiders,
            ))
            .unwrap()
    };
    let mut legacy = legacy_payload(&game);
    game.cities[0].disease_relapse = Some(DiseaseSource::Marsh);
    let marsh = legacy_payload(&game);
    assert_eq!(legacy.len(), marsh.len());
    let changed: Vec<_> = legacy
        .iter()
        .zip(&marsh)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert_eq!(changed.len(), 1);
    let slot = changed[0];
    assert_eq!((legacy[slot], marsh[slot]), (0, 2));
    legacy[slot] = 1;
    fs::write(&path, [HEADER_V73, &legacy].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert_eq!(
        previous.cities[0].disease_relapse,
        Some(DiseaseSource::Jungle)
    );
    assert_eq!(previous.cities[1].disease_relapse, None);
    for source in [
        DiseaseSource::Marsh,
        DiseaseSource::FloodPlains,
        DiseaseSource::Jungle,
    ] {
        game.cities[0].disease_relapse = Some(source);
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(loaded.cities[0].disease_relapse, Some(source));
        assert!(loaded.cities[1].disease_relapse.is_none());
    }
}

#[test]
fn created_leader_round_trips_through_save() {
    let path = temporary_save("created-leader");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let marked = game.spawn_unit(HUMAN, UnitKind::Knight, 10, 24);
    let unmarked = game.spawn_unit(HUMAN, UnitKind::Knight, 12, 24);
    game.units
        .iter_mut()
        .find(|unit| unit.id == marked)
        .unwrap()
        .created_leader = true;
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(loaded.unit_by_id(marked).unwrap().created_leader);
    assert!(!loaded.unit_by_id(unmarked).unwrap().created_leader);
}

#[test]
fn multiple_pending_technology_clauses_round_trip() {
    let path = temporary_save("multi-tech");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let terms = diplomacy::Concessions::default()
        .add_technology(Tech::ALPHABET)
        .add_technology(Tech::POTTERY)
        .add_technology(Tech::MONARCHY);
    game.diplomacy
        .relations
        .entry((HUMAN, 1))
        .or_default()
        .offer = Some(TreatyOffer {
        terms: [terms.clone(), diplomacy::Concessions::default()],
        ..TreatyOffer::default()
    });
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        loaded.diplomacy.relations[&(HUMAN, 1)]
            .offer
            .as_ref()
            .unwrap()
            .terms[0],
        terms
    );
    assert_eq!(
        loaded.encode_campaign().unwrap(),
        game.encode_campaign().unwrap()
    );
}

#[test]
fn rejects_duplicate_extra_treaty_technologies() {
    let path = temporary_save("invalid-multi-tech");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let mut terms = diplomacy::Concessions::default().add_technology(Tech::ALPHABET);
    terms.additional_technologies.push(Tech::ALPHABET);
    game.diplomacy
        .relations
        .entry((HUMAN, 1))
        .or_default()
        .offer = Some(TreatyOffer {
        terms: [terms, diplomacy::Concessions::default()],
        ..TreatyOffer::default()
    });
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn governor_settings_round_trip() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 12, 24);
    let id = game.cities[0].id;
    let settings = GovernorSettings {
        weight: [2, 3, 0, 1, 0, 19],
        ..GovernorSettings::FOUNDING
    };
    game.governors.cities.insert(
        id,
        CityGovernor {
            active: true,
            settings,
        },
    );

    let path = temporary_save("governor");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(loaded.governor_controls(id));
    assert_eq!(loaded.governors.cities[&id].settings, settings);
}

#[test]
fn vassal_agreements_and_pending_submission_survive_save_and_resume() {
    use crate::sim::diplomacy::VassalKind;
    for pending in [false, true] {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let mut world = fixtures::WorldBuilder::new(&mut game);
        world.vassalage_campaign(VassalKind::Capitulation);
        world.finish();
        game.advance_diplomatic_offers_for(1);
        let offer = game.treaty_offer(1).expect("surrender offer");
        if !pending {
            assert!(game.accept_offer(1, offer));
        }
        let path = temporary_save("vassal-resume");
        game.save_campaign(&path).unwrap();
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(
            game.encode_campaign().unwrap(),
            loaded.encode_campaign().unwrap()
        );
        if pending {
            let offer = loaded.treaty_offer(1).unwrap();
            assert!(loaded.accept_offer(1, offer));
            let offer = game.treaty_offer(1).unwrap();
            assert!(game.accept_offer(1, offer));
        }
        game.simulate_turn();
        loaded.simulate_turn();
        assert_eq!(
            game.encode_campaign().unwrap(),
            loaded.encode_campaign().unwrap()
        );
    }
}

#[test]
fn corrupt_vassal_master_is_rejected_by_loader() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let mut world = fixtures::WorldBuilder::new(&mut game);
    world.vassalage_campaign(crate::sim::diplomacy::VassalKind::Capitulation);
    world.finish();
    let offer = game.vassal_offer_view(1).unwrap();
    assert!(game.propose_treaty(1, offer));
    game.diplomacy
        .vassalage
        .agreements
        .get_mut(&1)
        .unwrap()
        .master = 1;
    let path = temporary_save("invalid-vassal-master");
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn corrupt_pending_vassal_participants_are_rejected() {
    for master in [1, usize::MAX] {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let mut world = fixtures::WorldBuilder::new(&mut game);
        world.vassalage_campaign(crate::sim::diplomacy::VassalKind::Capitulation);
        world.finish();
        game.advance_diplomatic_offers_for(1);
        game.diplomacy
            .relations
            .get_mut(&(0, 1))
            .unwrap()
            .offer
            .as_mut()
            .unwrap()
            .vassalage
            .as_mut()
            .unwrap()
            .master = master;
        let path = temporary_save("invalid-pending-vassal");
        game.save_campaign(&path).unwrap();
        assert!(Simulation::load_campaign(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn loading_a_campaign_rebuilds_borders_from_culture() {
    let path = temporary_save("stale-borders");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = crate::world::Terrain::Grassland;
        tile.known_by.fill(true);
        tile.owner = None;
        tile.border_city = None;
    }
    game.create_city(HUMAN, 20, 24);
    game.rebuild_city_ownership();
    let city_id = game.cities[0].id;
    let square = game.city_border_extent(city_id).unwrap();
    assert_eq!(square, (1, 9));

    let (cx, cy) = (game.cities[0].x, game.cities[0].y);
    let mut stale = Vec::new();
    for index in 0..game.tiles.len() {
        let (x, y) = game.map_wrap.position(index);
        if game.map_wrap.step_distance(cx, cy, x, y) <= 2 {
            game.tiles[index].owner = Some(HUMAN);
            game.tiles[index].border_city = Some(city_id);
            stale.push((x, y));
        }
    }
    assert!(stale.len() > 9);
    game.save_campaign(&path).unwrap();

    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.city_border_extent(city_id), Some(square));
    for (x, y) in stale {
        let near = loaded.map_wrap.step_distance(cx, cy, x, y) <= 1;
        assert_eq!(
            loaded.tile(x, y).border_city,
            near.then_some(city_id),
            "tile ({x},{y})"
        );
    }
}

#[test]
fn climate_state_survives_save_and_reload() {
    let path = temporary_save("save-climate");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    for tile in game.tiles.iter_mut().take(3) {
        tile.pollution = true;
    }
    game.update_climate();
    game.climate.record_nuclear_event();
    let counted = game.climate.current();
    assert!(counted[0] > 0);
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    assert_eq!(loaded.climate.current(), counted);
    assert_eq!(loaded.climate.nuclear_events(), 1);
    fs::remove_file(path).unwrap();
}

#[test]
fn volcano_warnings_and_outbreak_reports_survive_save_and_reload() {
    let path = temporary_save("save-volcano-outbreak");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    // A volcano smoking on its last turn erupts on the next check after reload.
    game.tile_mut(20, 24).terrain = crate::sim::Terrain::Volcano;
    game.volcanoes.warn((20, 24), 2);
    let outbreak = crate::sim::Outbreak {
        city_id: game.cities[0].id,
        terrain: crate::sim::Terrain::Jungle,
    };
    game.outbreaks.report(outbreak);
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    assert_eq!(loaded.volcanoes.warnings().get(&(20, 24)), Some(&2));
    assert_eq!(loaded.outbreak(), Some(outbreak));
    fs::remove_file(path).unwrap();
}

#[test]
fn space_race_progress_survives_save_and_reload() {
    let path = temporary_save("save-space-race");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.space_race.add_part(1, 3);
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    assert_eq!(loaded.spaceship_progress(1), game.spaceship_progress(1));
    assert_eq!(loaded.spaceship_progress(1)[3], 1);
    fs::remove_file(path).unwrap();
}

/// A save and reload in the middle of a campaign must not change what happens
/// next. Interactive load cancels every route and the units replan,
/// so the reloaded copy gets the orders back before the
/// comparison. Everything else the simulation reads must come from the save or
/// be rebuilt exactly. Compares complete encoded campaigns every turn.
#[test]
fn reloaded_campaign_replays_identically_apart_from_cancelled_goto_orders() {
    for seed in [42, 7, 99] {
        let wrap = MapWrap::with_dimensions(36, 48).unwrap();
        let mut straight = Simulation::new(crate::mapgen::generate_with_wrap(seed, wrap));
        for _ in 0..30 {
            straight.simulate_turn();
        }
        let path = temporary_save("reload-replay");
        straight.save_campaign(&path).unwrap();
        let mut reloaded = Simulation::load_campaign(&path).unwrap();
        fs::remove_file(path).unwrap();
        reloaded.goto_orders = straight.goto_orders.clone();
        for step in 1..=10 {
            straight.simulate_turn();
            reloaded.simulate_turn();
            assert!(
                straight.encode_campaign().unwrap() == reloaded.encode_campaign().unwrap(),
                "seed {seed}: reloaded campaign diverged {step} turn(s) after the reload"
            );
        }
    }
}

#[test]
fn exploration_exhaustion_survives_reload_and_rejects_invalid_regions() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let land = *game.continent_labels().iter().find(|&&id| id != 0).unwrap();
    let sea = *game.ocean_labels().iter().find(|&&id| id != 0).unwrap();
    let path = temporary_save("exhaustion");
    game.ai.memory.exhausted_land.insert((1, land));
    for mask in [1, 3, 5, 7] {
        game.ai.memory.exhausted_seas.insert((1, sea), mask);
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        assert_eq!(
            loaded.ai.memory.exhausted_land,
            game.ai.memory.exhausted_land
        );
        assert_eq!(
            loaded.ai.memory.exhausted_seas,
            game.ai.memory.exhausted_seas
        );
    }
    let players = game.players.len();
    for key in [(players, land), (1, 0), (1, usize::MAX)] {
        game.ai.memory.exhausted_land.insert(key);
        game.save_campaign(&path).unwrap();
        assert!(Simulation::load_campaign(&path).is_err());
        game.ai.memory.exhausted_land.remove(&key);
    }
    for (key, mask) in [
        ((players, sea), 1),
        ((1, 0), 1),
        ((1, usize::MAX), 1),
        ((1, sea), 0),
        ((1, sea), 2),
        ((1, sea), 9),
    ] {
        game.ai.memory.exhausted_seas = [(key, mask)].into();
        game.save_campaign(&path).unwrap();
        assert!(Simulation::load_campaign(&path).is_err());
    }
    fs::remove_file(path).unwrap();
}

/// Counter-air production reads the last air raid on a nation (12 turns) and on
/// a city (10 turns), so a reload inside that window must not make the AI forget
/// a raid it had seen.
#[test]
fn air_threat_memory_survives_reload() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ids.reserve_city_ids_below(2); // city 1 has been issued
    game.ai.memory.air_raid_turn.insert((0, 1), game.turn);
    game.ai
        .memory
        .city_bombed_turn
        .insert(CityId::new(1), game.turn);
    let path = temporary_save("air-threat-memory");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.observed_air_raid_turn(0, 1), Some(game.turn));
    assert_eq!(loaded.city_bombed_turn(CityId::new(1)), Some(game.turn));
}

#[test]
fn corrupt_air_threat_memory_is_rejected_by_loader() {
    let corrupt: [fn(&mut Simulation); 4] = [
        |game| {
            game.ai.memory.air_raid_turn.insert((0, 0), 1);
        },
        |game| {
            game.ai.memory.air_raid_turn.insert((0, 1), game.turn + 1);
        },
        |game| {
            game.ai.memory.city_bombed_turn.insert(CityId::new(0), 1);
        },
        |game| {
            let unissued = game.ids.city_bound();
            game.ai.memory.city_bombed_turn.insert(unissued, 1);
        },
    ];
    for (index, apply) in corrupt.into_iter().enumerate() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        apply(&mut game);
        let path = temporary_save("corrupt-air-threat");
        game.save_campaign(&path).unwrap();
        let error = Simulation::load_campaign(&path).err();
        fs::remove_file(path).unwrap();
        assert!(
            error.is_some_and(|error| error.to_string().contains("air threat")),
            "case {index} was accepted"
        );
    }
}

/// Loading does not recompute sight, so the seat views are saved state: current
/// sight, stealth detection and remembered border owners must come back as
/// they were, and an owner that is not a player must be refused.
#[test]
fn human_view_survives_reload_and_corrupt_owners_are_rejected() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.refresh_visibility();
    let fogged = game.map_wrap.index(30, 30);
    game.set_viewer_visible(fogged, false);
    game.set_seat_last_seen_owner(HUMAN, fogged, Some(1));
    let sighted = game.map_wrap.index(5, 5);
    game.grant_seat_sight(HUMAN, sighted, true);
    let path = temporary_save("human-view");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(&path).unwrap();
    for index in 0..game.tiles.len() {
        let (x, y) = game.map_wrap.position(index);
        assert_eq!(loaded.viewer_sees(index), game.viewer_sees(index));
        assert_eq!(loaded.viewer_has_seen(index), game.viewer_has_seen(index));
        assert_eq!(
            loaded.viewer_detects_stealth(index),
            game.viewer_detects_stealth(index)
        );
        assert_eq!(
            loaded.viewer_last_seen_owner_at(x, y),
            game.viewer_last_seen_owner_at(x, y)
        );
    }
    assert!(loaded.viewer_detects_stealth(sighted));
    assert_eq!(loaded.viewer_last_seen_owner_at(30, 30), Some(1));

    let players = game.players.len();
    for (at, owner) in [((8, 8), players), ((-1, 8), HUMAN)] {
        game.structures.insert(at, owner);
        game.save_campaign(&path).unwrap();
        assert!(Simulation::load_campaign(&path).is_err());
        game.structures.clear();
    }
    game.set_seat_last_seen_owner(HUMAN, fogged, Some(players));
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    fs::remove_file(path).unwrap();
}

/// FNV-1a 64-bit, inlined so the golden needs no hashing dependency.
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn byte_stability_campaign() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 20);
    game.create_city(1, 20, 20);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    for _ in 0..8 {
        game.simulate_turn();
    }
    // Exercise the original positional payload with its historical culture
    // values. New games leave these reserved fields at their defaults.
    for owner in 0..game.players.len() {
        game.nation_scores[owner].retired_culture = game.civilization_culture(owner);
    }
    // Interactive load clears every goto order. Clear them here so the
    // test measures layout stability only.
    game.goto_orders.cancel_all();
    game
}

/// Encoded bytes of the campaign above. Regenerate only when a save-layout
/// change is deliberate (new or reordered saved fields, a rule change that
/// alters the first 8 turns, or a `seeded_map` change): run
/// `cargo test -p civcraft-sim save_bytes_match_golden -- --nocapture`,
/// copy the printed length and hash into the constants below, and say in the
/// commit why the layout changed. A pure code move must never need this.
// Genesis now scores starts using visible opening yields. Both hashes change with the generated map
// and its opening turns. The 0x3F layout still appends the worker task set.
// 2026-12-15: a nation without cities pays no unit upkeep, so a treasury differs; same layout.
// 2026-12-15: Civ III corruption takes one shield a turn from the second city; same layout.
// 2026-12-15: the 0x40 layout appends the Civil Engineers' stores, here an empty list.
// 2026-12-15: fresh water follows Civ III, which moves a generated start, and growth comes before
// production in a city's turn; same layout.
// 2026-12-15: the 0x41 layout appends the forced labor timers, here an empty list, each city's culture
// record, the pending conversions and the conversion option. `research_turns` counts up in a slot that
// was always 0. Cities no longer draw a nationality roll each turn, so random events differ. Then
// come the units that have attacked, those due a promotion, the barbarian camps, the draft timers and
// war weariness. City tiles have roads and moods combine as in Civ III, which changes the opening.
// Last come what each nation's Leaders and Armies have done and the Leaders' names.
// Radar Tower ownership completes 0x41. The opening campaign now caps switched
// production and writes neutral values in the retired switch-history slots.
// 0x42 appends two empty forest collections. Strategic deposits, village outcomes and
// unbridged river movement change the shared opening campaign in all five layouts.
// Technology quotes and village rolls change opening play again, with identical lengths.
// Tribal combat units now enter the opening at Conscript rank and health in all five layouts.
// 0x43 appends the nuclear event count. Volcanoes, disease and warming roll differently, and units
// see a second step where the land allows, so every layout holds more known map.
// 0x44 appends the Airfields that sent an airlift this turn, here none. The BIQ era requirements
// change the opening in every layout.
// 0x45 appends what each nation holds against units on its land, here nothing. Military units now
// cross foreign land in peace, and a person's units get their moves back after the computers moved.
// 2026-12-16: computer cities choose their orders as in Conquests (LAT-19), which changes the opening
// and leaves the city records' four slots of building and founder advice empty; same layouts.
// 2026-12-16: computer nations choose research as in Conquests (LAT-24), which changes the opening
// and leaves the city records' last three advice slots empty; same layouts.
// 2026-12-16: Settlers choose their sites as in Conquests (LAT-26) and no longer reserve a first
// worked tile; same layouts.
// 2026-12-16: Settlers travel with escorts and shun danger as in Conquests (LAT-27); same layouts.
// 2026-12-16: Conquests escort rules for Leaders, Armies and artillery (LAT-28), same layouts.
// 0x46 appends the cities nations march on, here none. Attackers and Armies move as in Conquests
// (LAT-29), which changes the opening in every layout.
// 2026-12-16: starts follow Conquests (MAP-03), which moves and reseats the nations; same layouts.
// 2026-12-16: computer nations review their government by chance as in Conquests (AI-01); same layouts.
// 2026-12-16: 0x47 appends what nations remember of each other and their cooldowns, budgets and
// demands (DIP-06), which replace trust and change the opening in every layout.
// 2026-12-16: 0x48 appends the cities that build a ship for its second role, and the ships built so,
// here none. The record of ferries and passengers (LAT-30) is empty now.
// 2026-12-16: 0x49 appends the units that raid the enemy's resources (LAT-33), here none.
// 2026-12-16: computer nations keep no timers between their offers any more (LAT-43); same layouts.
// 0x4A records a Flood Plains relapse (3 instead of true) in Athens and its observation.
// 2026-12-16: our religion system is gone, and with it its empty per-city records.
// 2026-12-17: computer Workers, defenders and clearing jungle follow Civ III; same layouts.
// 2026-12-17: Civ III terrain, founding and ship rules; same layouts.
// 0x4B appends exhausted land and sea regions, both empty here. The 0x4A prefix is unchanged.
// 0x4C appends active explorers, cached culture income and mixed peace IDs.
// Live exploration changes the eight-turn opening and power changes its
// history, including the same campaign encoded with legacy schemas.
// 0x4D appends the direction stacks and optional Turnless clock. The new
// route order changes the opening played for every schema.
// Conquests draws now consume bounds zero and one. All layouts use
// the resulting eight-turn game instead of a retired multiword save.
// Fixed center food changes jobs and growth in this eight-turn game.
// The same opening supplies the legacy fixtures. Wire layouts are unchanged.
// Retiring the turn-end position snapshot empties one map (39 bytes here).
// All versions below still carry the same two map slots.
// Genesis village placement now uses Conquests 0x601fd0's whole-map attempt
// budget (31/1000), changing placed villages in this eight-turn game; same layouts.
// 2026-12-20: propaganda's confusion count stops at zero, so the cities of this
// eight-turn game hold 0 where they held a negative count; same layouts.
const GOLDEN_SAVE_LEN: usize = 188_512;
const GOLDEN_SAVE_FNV1A64: u64 = 0x1f30_91c2_e810_d41b;
#[test]
fn an_older_saves_government_scores_hold_back_no_review() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai.memory.government_cache.insert(
        1,
        government::GovernmentAdvisorCache {
            evaluated_turn: game.turn,
            next_evaluation: game.turn + 20,
            scores: vec![17.5; Government::count()],
        },
    );
    let path = temporary_save("government-scores");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(loaded.ai.memory.government_cache.is_empty());
}

#[test]
fn save_round_trip_re_encodes_to_identical_bytes() {
    let game = byte_stability_campaign();
    // The scenario must actually exercise AI, diplomacy and notifications.
    assert!(game.turn >= 8);
    assert!(!game.diplomacy.relations.is_empty());
    assert!(!game.notifications.is_empty());
    let first = game.encode_campaign().unwrap();
    let path = temporary_save("save-bytes");
    game.save_campaign(&path).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(b"CIVCRAFT\0\x4E"));
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    let second = loaded.encode_campaign().unwrap();
    assert!(first == second, "decode + re-encode changed the save bytes");
    assert_eq!(first, byte_stability_campaign().encode_campaign().unwrap());
}

#[test]
fn saved_campaign_resumes_conquests_draws() {
    let mut game = byte_stability_campaign();
    game.set_random_seed(1);
    assert_eq!(game.rand_below(1024), 526);
    let path = temporary_save("resume-conquests-rng");
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    for expected in [179, 316, 547, 970] {
        assert_eq!(game.rand_below(1024), expected);
        assert_eq!(loaded.rand_below(1024), expected);
    }
}

#[test]
fn save_bytes_match_golden() {
    let bytes = byte_stability_campaign().encode_campaign().unwrap();
    let hash = fnv1a64(&bytes);
    println!(
        "GOLDEN_SAVE_LEN = {}; GOLDEN_SAVE_FNV1A64 = {hash:#018x};",
        bytes.len()
    );
    assert_eq!(
        (bytes.len(), hash),
        (GOLDEN_SAVE_LEN, GOLDEN_SAVE_FNV1A64),
        "encoded save layout changed; see the comment on GOLDEN_SAVE_LEN"
    );
}

#[test]
fn power_income_explorers_and_mixed_peace_survive_reload() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let id = game.spawn_unit(1, UnitKind::Warrior, 10, 20);
    game.ai.memory.explorers.insert(id);
    game.nation_scores[1].culture_income = 7;
    game.sign_pact(HUMAN, 1, Pact::Peace);
    let deal = game.add_deal(crate::sim::diplomacy::deals::Deal {
        parties: (HUMAN, 1),
        gold_per_turn: [1, 0],
        peace: true,
        started: game.turn,
        ..Default::default()
    });
    game.explorer_paths.insert(id, vec![8, 1, 4]);
    game.start_turnless(crate::sim::scenario::TurnlessSpeed::Fast);
    game.poll_turnless(77);
    game.poll_turnless(29);
    let path = temporary_save("turn-state");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    assert_eq!(loaded.turnless, game.turnless);
    game.explorer_paths.insert(id, vec![9]);
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    fs::remove_file(&path).unwrap();
    game.explorer_paths.insert(id, vec![8, 1, 4]);
    assert_eq!(loaded.explorer_paths, game.explorer_paths);
    assert!(loaded.ai.memory.explorers.contains(&id));
    assert_eq!(loaded.nation_scores[1].culture_income, 7);
    assert!(
        loaded
            .deals_between(HUMAN, 1)
            .any(|d| d.id == deal && d.peace)
    );
}

#[test]
fn attacks_promotions_due_and_camps_survive_reload() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let ids = [0, 2].map(|dx| game.spawn_unit(HUMAN, UnitKind::Warrior, 10 + dx, 20));
    game.units[0].attacked = true;
    game.units[1].promotion_due = true;
    game.camps.push(crate::sim::environment::camps::Camp {
        tribe: "Goth".into(),
        at: (14, 20),
    });
    let path = temporary_save("attacks-and-camps");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    let flags = ids.map(|id| {
        let unit = loaded.unit_by_id(id).unwrap();
        (unit.attacked, unit.promotion_due)
    });
    assert_eq!(flags, [(true, false), (false, true)]);
    assert_eq!(loaded.camps, game.camps);
}

#[test]
fn second_role_ships_survive_reload_and_old_ferry_records_are_dropped() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    let ship = game.spawn_unit(1, UnitKind::NuclearSubmarine, 10, 20);
    game.ai.memory.second_role_ships.insert(ship);
    let path = temporary_save("second-role");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.ai.memory.second_role_ships, [ship].into());
    // Two maps of an owner and whom it was bound to, if anyone.
    let record =
        |id: u32, other| std::collections::BTreeMap::from([(UnitId::new(id), (1_usize, other))]);
    let old = codec(MAX_PAYLOAD)
        .serialize(&(record(3, Some(UnitId::new(4))), record(4, None::<UnitId>)))
        .unwrap();
    codec(MAX_PAYLOAD)
        .deserialize::<schema::RetiredFerries>(&old)
        .unwrap();
}

#[test]
fn what_leaders_and_armies_did_and_leaders_names_survive_reload() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    let named = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 20);
    let unnamed = game.spawn_unit(HUMAN, UnitKind::Leader, 10, 20);
    let name = crate::rules::native::civilization("rome")
        .unwrap()
        .military_leaders[2]
        .as_str();
    game.units
        .iter_mut()
        .find(|unit| unit.id == named)
        .unwrap()
        .leader_name = Some(name);
    game.players[HUMAN].leadership = Leadership {
        age_of_science_ends: Some(game.turn + 7),
        won_with_army: true,
        next_names: [3, 1],
    };
    let path = temporary_save("leadership");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    for (old, new) in game.players.iter().zip(&loaded.players) {
        assert_eq!(old.leadership, new.leadership);
    }
    let names = [named, unnamed].map(|id| loaded.unit_by_id(id).unwrap().leader_name);
    assert_eq!(names, [Some(name), None]);
}

#[test]
fn previous_save_formats_load_but_a_truncated_new_one_does_not() {
    let mut game = byte_stability_campaign();
    // Recreate the old boolean for real and remembered cities. The legacy
    // true byte decodes as Jungle because it carried no terrain information.
    for city in game.cities.iter_mut().chain(
        game.observed_map
            .cities
            .values_mut()
            .map(|(_, seen)| &mut seen.city),
    ) {
        if city.disease_relapse.is_some() {
            city.disease_relapse = Some(crate::sim::DiseaseSource::Jungle);
        }
    }
    let without_worker_tasks = codec(MAX_PAYLOAD)
        .serialize(&schema::SavedCampaignV62::from_game(&game))
        .unwrap();
    let without_engineers = codec(MAX_PAYLOAD)
        .serialize(&schema::SavedCampaignV63::from_game(&game))
        .unwrap();
    let before_0x41 = codec(MAX_PAYLOAD)
        .serialize(&schema::SavedCampaignV64::from_game(&game))
        .unwrap();
    let path = temporary_save("previous-format");
    let v65 = codec(MAX_PAYLOAD)
        .serialize(&SavedCampaign::from_game(&game))
        .unwrap();
    // Reconstruct the retired turn-end snapshot. The original v65
    // fingerprint must still match and loading must ignore those positions.
    let old = codec(MAX_PAYLOAD)
        .serialize(&SavedCampaign::with_old_positions(&game))
        .unwrap();
    assert_eq!((old.len(), fnv1a64(&old)), (188_506, 0xf119_fb22_fbcc_5eab));
    fs::write(&path, [HEADER_V65, &old].concat()).unwrap();
    let legacy = Simulation::load_campaign(&path).unwrap();
    assert_eq!((v65.len(), fnv1a64(&v65)), (188_467, 0xaec7_5e01_c105_674c));
    fs::write(&path, [HEADER_V65, &v65].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert_eq!(
        legacy.encode_campaign().unwrap(),
        previous.encode_campaign().unwrap()
    );
    assert_eq!(previous.forests, Default::default());
    assert_eq!(previous.turn, game.turn);
    // 0x42 kept the forests but not the nuclear events.
    let v66 = codec(MAX_PAYLOAD)
        .serialize(&(SavedCampaign::from_game(&game), &game.forests))
        .unwrap();
    fs::write(&path, [HEADER_V66, &v66].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert_eq!(previous.forests, game.forests);
    assert_eq!(previous.climate.nuclear_events(), 0);
    // 0x43 kept the nuclear events but not the Airfields that sent an airlift.
    let v67 = codec(MAX_PAYLOAD)
        .serialize(&(
            SavedCampaign::from_game(&game),
            &game.forests,
            game.climate.nuclear_events(),
        ))
        .unwrap();
    fs::write(&path, [HEADER_V67, &v67].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert_eq!(previous.forests, game.forests);
    assert!(previous.airfields_used.is_empty());
    // 0x44 kept those but not what nations hold against trespassers.
    let v68 = codec(MAX_PAYLOAD)
        .serialize(&(
            SavedCampaign::from_game(&game),
            &game.forests,
            game.climate.nuclear_events(),
            &game.airfields_used,
        ))
        .unwrap();
    fs::write(&path, [HEADER_V68, &v68].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert!(previous.diplomacy.trespasses.is_empty());
    // 0x45 kept those but not the cities nations march on.
    let v69 = codec(MAX_PAYLOAD)
        .serialize(&(
            SavedCampaign::from_game(&game),
            &game.forests,
            game.climate.nuclear_events(),
            &game.airfields_used,
            &game.diplomacy.trespasses,
        ))
        .unwrap();
    fs::write(&path, [HEADER_V69, &v69].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert!(previous.ai.memory.land_targets.is_empty());
    // 0x46 kept those but not what nations remember about each other.
    game.diplomacy
        .remember(1, HUMAN, crate::sim::state::deeds::Deed::DeclaredWar);
    game.diplomacy.cool_down_from_peace(1, HUMAN, game.turn);
    let v70 = codec(MAX_PAYLOAD)
        .serialize(&(
            SavedCampaign::from_game(&game),
            &game.forests,
            game.climate.nuclear_events(),
            &game.airfields_used,
            &game.diplomacy.trespasses,
            &game.ai.memory.land_targets,
        ))
        .unwrap();
    fs::write(&path, [HEADER_V70, &v70].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert!(previous.diplomacy.records.is_empty());
    assert!(!previous.diplomacy.war_cooldown(1, HUMAN, game.turn));
    assert_eq!(previous.turn, game.turn);
    assert_eq!(previous.ai.memory.land_targets, game.ai.memory.land_targets);
    assert!(previous.ai.memory.second_role_ships.is_empty());
    // 0x47 kept those but not which ships were built for their second role.
    let v71 = codec(MAX_PAYLOAD)
        .serialize(&(
            SavedCampaign::from_game(&game),
            &game.forests,
            game.climate.nuclear_events(),
            &game.airfields_used,
            &game.diplomacy.trespasses,
            &game.ai.memory.land_targets,
            &game.diplomacy.records,
            &game.diplomacy.dealings,
        ))
        .unwrap();
    fs::write(&path, [HEADER_V71, &v71].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert_eq!(previous.diplomacy.records, game.diplomacy.records);
    assert!(previous.ai.memory.second_role_ships.is_empty());
    // 0x48 kept those but not the raiders.
    let raider = game.units[0].id;
    game.ai.memory.raiders.insert(raider);
    game.ai.memory.war_plans = [(1, 0), (2, 0)].into();
    let v72 = codec(MAX_PAYLOAD)
        .serialize(&(
            SavedCampaign::from_game(&game),
            &game.forests,
            game.climate.nuclear_events(),
            &game.airfields_used,
            &game.diplomacy.trespasses,
            &game.ai.memory.land_targets,
            &game.diplomacy.records,
            &game.diplomacy.dealings,
            (
                &game.ai.memory.second_role_orders,
                &game.ai.memory.second_role_ships,
            ),
        ))
        .unwrap();
    fs::write(&path, [HEADER_V72, &v72].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert_eq!(previous.diplomacy.records, game.diplomacy.records);
    assert!(previous.ai.memory.raiders.is_empty());
    // 0x49 stored pending outbreaks as a boolean in the same byte.
    let mut v73 = v72.clone();
    v73.extend(
        codec(MAX_PAYLOAD)
            .serialize(&game.ai.memory.raiders)
            .unwrap(),
    );
    assert!(game.encode_campaign().unwrap().starts_with(&v73));
    for header in [HEADER_V73, HEADER_V74] {
        fs::write(&path, [header, &v73].concat()).unwrap();
        let previous = Simulation::load_campaign(&path).unwrap();
        assert_eq!(previous.ai.memory.raiders, game.ai.memory.raiders);
        for city in &game.cities {
            assert_eq!(
                previous.city_by_id(city.id).unwrap().disease_relapse,
                city.disease_relapse
            );
        }
        assert!(previous.ai.memory.exhausted_land.is_empty());
        assert!(previous.ai.memory.exhausted_seas.is_empty());
    }
    let mut v75 = v73.clone();
    v75.extend(
        codec(MAX_PAYLOAD)
            .serialize(&(
                &game.ai.memory.exhausted_land,
                &game.ai.memory.exhausted_seas,
            ))
            .unwrap(),
    );
    assert!(game.encode_campaign().unwrap().starts_with(&v75));
    fs::write(&path, [HEADER_V75, &v75].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert!(previous.ai.memory.explorers.is_empty());
    assert_eq!(previous.nation_scores[HUMAN].culture_income, 0);
    let mut v76 = game.encode_campaign().unwrap();
    let extra = codec(MAX_PAYLOAD)
        .serialize(&(&game.explorer_paths, &game.turnless))
        .unwrap();
    v76.truncate(v76.len() - extra.len());
    fs::write(&path, [HEADER_V76, &v76].concat()).unwrap();
    let previous = Simulation::load_campaign(&path).unwrap();
    assert!(previous.turnless.is_none() && previous.explorer_paths.is_empty());
    fs::write(&path, [HEADER, &v76].concat()).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    fs::write(&path, [HEADER, &v75].concat()).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    // These historical wire layouts share the eight-turn opening with
    // the 0x41 fixture.
    // Versions 0x49 and 0x4A have the same payload with boolean outbreaks.
    let historical = [&v66, &v67, &v68, &v69, &v70, &v71, &v72, &v73, &v75, &v76];
    assert_eq!(
        historical.map(|payload| (payload.len(), fnv1a64(payload))),
        [
            (188_471, 0x3ba6_25f8_c864_75eb),
            (188_472, 0xbfc8_70bc_82b4_5e51),
            (188_473, 0x95f5_e152_187c_43a3),
            (188_474, 0x4d11_817f_9b26_edf9),
            (188_475, 0x1bad_04d4_a326_5e1b),
            (188_507, 0x7a08_f579_ab7b_276b),
            (188_515, 0xbb53_fde1_0102_7ac3),
            (188_517, 0xe383_7bf3_51c3_b0c5),
            (188_519, 0x099b_bcff_ff9f_fe8d),
            (188_541, 0x1bb5_711f_be67_1a65),
        ]
    );

    game.save_campaign(&path).unwrap();
    let same = Simulation::load_campaign(&path).unwrap();
    assert_eq!(same.ai.memory.raiders, [raider].into());
    assert_eq!(same.ai.memory.war_plans, [(1, 0), (2, 0)].into());
    // Freeze the old layouts independently of the current format.
    for (header, old, golden) in [
        (
            HEADER_V62,
            &without_worker_tasks,
            (188_314, 0x1350_55db_b15c_0d16),
        ),
        (
            HEADER_V63,
            &without_engineers,
            (188_320, 0xf4d0_9708_acd6_c2b7),
        ),
        (HEADER_V64, &before_0x41, (188_321, 0xd533_5abd_b0ec_dcf5)),
    ] {
        assert_eq!((old.len(), fnv1a64(old)), golden);
        fs::write(&path, [header, old].concat()).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        assert_eq!(loaded.turn, game.turn);
        assert!(loaded.camps.is_empty());
        assert!(
            loaded
                .players
                .iter()
                .all(|player| player.leadership == Leadership::default())
        );
        assert_eq!(
            loaded.ai.memory.worker_tasks.is_empty(),
            header == HEADER_V62 || game.ai.memory.worker_tasks.is_empty()
        );
        // Citizens without a record count as born with their city.
        assert!(loaded.game_rules.cultural_conversions);
        assert!(loaded.cities.iter().all(|city| {
            city.citizen_ages.iter().map(|age| age.count).sum::<i32>() == city.size
                && city
                    .citizen_ages
                    .iter()
                    .all(|age| age.born == city.founded_turn)
        }));
        fs::write(&path, [HEADER, old].concat()).unwrap();
        assert!(Simulation::load_campaign(&path).is_err());
        fs::write(&path, [header, &game.encode_campaign().unwrap()].concat()).unwrap();
        assert!(Simulation::load_campaign(&path).is_err());
    }
    for (header, payload) in [
        (HEADER_V62, &without_worker_tasks),
        (HEADER_V63, &without_engineers),
        (HEADER_V64, &before_0x41),
        (HEADER_V65, &v65),
        (HEADER_V66, &v66),
        (HEADER_V67, &v67),
        (HEADER_V68, &v68),
        (HEADER_V69, &v69),
        (HEADER_V70, &v70),
        (HEADER_V71, &v71),
        (HEADER_V72, &v72),
        (HEADER_V73, &v73),
        (HEADER_V74, &v73),
        (HEADER_V75, &v75),
        (HEADER_V76, &v76),
        (HEADER, &game.encode_campaign().unwrap()),
    ] {
        let mut bytes = [header, payload.as_slice()].concat();
        bytes.push(0);
        fs::write(&path, &bytes).unwrap();
        assert!(
            Simulation::load_campaign(&path).is_err(),
            "trailing byte {header:?}"
        );
        fs::write(&path, &bytes[..bytes.len() - 2]).unwrap();
        assert!(
            Simulation::load_campaign(&path).is_err(),
            "truncated {header:?}"
        );
    }
    fs::remove_file(path).unwrap();
}

/// All-AI checkpoints resume active orders and worker roles. Both loads
/// must match uninterrupted play without manually restoring any state.
#[test]
#[ignore = "100-turn generated campaigns, run with --release -- --include-ignored"]
fn reloaded_campaign_replays_generated_worlds() {
    use crate::mapgen::{Landform, MapSize, world_setup::WorldSetup};
    for landform in [
        Landform::Continents,
        Landform::Pangaea,
        Landform::Archipelago,
    ] {
        let mut setup = WorldSetup::default_for(MapSize::Tiny);
        setup.settings.landform = landform;
        let mut straight = Simulation::new(setup.generate(42));
        straight.enable_all_civilizations_as_ai();
        for _ in 0..100 {
            straight.simulate_turn();
        }
        let path = temporary_save("reload-generated");
        straight.save_campaign(&path).unwrap();
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        let mut repeat = Simulation::load_campaign(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(loaded.world_seed(), straight.world_seed());
        assert_eq!(loaded.turn(), straight.turn());
        assert_eq!(loaded.map_wrap(), straight.map_wrap());
        assert_eq!(loaded.cities().len(), straight.cities().len());
        assert_eq!(loaded.units().len(), straight.units().len());
        for step in 0..=20 {
            if step > 0 {
                loaded.simulate_turn();
                repeat.simulate_turn();
                straight.simulate_turn();
            }
            let uninterrupted = straight.encode_campaign().unwrap();
            assert!(
                loaded.encode_campaign().unwrap() == uninterrupted
                    && repeat.encode_campaign().unwrap() == uninterrupted,
                "{landform:?} reloaded campaign differed after {step} turns"
            );
        }
        eprintln!("{landform:?} both comparisons passed for 20 turns");
    }
}

#[test]
fn independent_wonder_gift_clocks_round_trip() {
    use crate::sim::Building;

    let path = temporary_save("wonder-gifts");
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.wonder_gifts.start(Building::KNIGHTS_TEMPLAR, 32);
    game.wonder_gifts.start(Building::STATUE_OF_ZEUS, 7);
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(loaded.wonder_gifts.since(Building::STATUE_OF_ZEUS), Some(7));
    assert_eq!(
        loaded.wonder_gifts.since(Building::KNIGHTS_TEMPLAR),
        Some(32)
    );
}

#[test]
fn turnless_snapshot_restarts_peer_session_without_stale_samples() {
    use crate::sim::scenario::{TurnlessMessage, TurnlessSpeed};
    let mut host = Simulation::new(crate::test_support::seeded_map());
    assert!(host.start_turnless(TurnlessSpeed::Normal));
    assert!(host.connect_turnless_peers(1, 1, &[1, 2]));
    let TurnlessMessage::Ready { tick, sample } = host.take_turnless_outbox()[0].message else {
        panic!()
    };
    assert!(host.receive_turnless(
        2,
        TurnlessMessage::Ready {
            tick,
            sample: sample ^ 1
        }
    ));
    assert!(!host.poll_turnless(500));
    let path = temporary_save("sync");
    host.save_campaign(&path).unwrap();
    let mut a = Simulation::load_campaign(&path).unwrap();
    let mut b = Simulation::load_campaign(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(a.turnless_sync_status().is_none());
    assert!(a.connect_turnless_peers(1, 1, &[1, 2]));
    assert!(b.connect_turnless_peers(2, 1, &[1, 2]));
    assert_eq!(a.take_turnless_outbox(), b.take_turnless_outbox());
    assert!(a.poll_turnless(50));
}
