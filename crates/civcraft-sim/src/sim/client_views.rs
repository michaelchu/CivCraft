//! Read-only projections for client screens.

use super::movement::TransportAction;
use super::{
    Base, Building, CityGovernor, Contamination, Government, Pact, PillageTarget, Production,
    Resource, Tech, Terrain, TerrainBase, TreatyOffer, UnitKind, UnitState, WorkKind,
    notifications,
};
use crate::rules::TechEra;

// Each screen's view types live beside the code that builds them; these
// re-exports keep their `client_views::X` paths.
#[cfg(feature = "desktop")]
mod build_order;
mod city;
mod culture;
mod demographics;
mod diplomacy;
mod domestic;
mod foreign;
mod map;
mod military;
mod navigation;
mod panels;
mod standings;
mod trade;
mod units;
#[cfg(feature = "desktop")]
pub use build_order::{BuildChoice, BuildSection};
#[cfg(feature = "desktop")]
pub use city::CityManagerView;
#[cfg(feature = "desktop")]
pub use culture::{CultureCity, CultureView};
#[cfg(feature = "desktop")]
pub use demographics::{DemographicsView, Statistic};
pub use diplomacy::{Attitude, DealItem, DealView, TreatySideView};
#[cfg(feature = "desktop")]
pub use diplomacy::{DiplomacyMeetingView, DiplomacyRivalView, Nation, TradeBarrier, TreatyWorker};
#[cfg(feature = "desktop")]
pub use domestic::{Citizen, CityListRow, DomesticView};
#[cfg(feature = "desktop")]
pub use foreign::{ForeignLeader, ForeignView, TreatyKind, TreatyLink};
#[cfg(feature = "desktop")]
pub use map::{
    CityGrowth, CityProduction, MinimapCityView, MinimapTileView, RenderTileView, TileFeature,
    TileInfoView,
};
pub use map::{RenderedCityView, RenderedUnitView};
pub use military::LeaderRole;
#[cfg(feature = "desktop")]
pub use military::{ArmyView, ListedUnit, MilitaryView, UnitGroup};
#[cfg(feature = "desktop")]
pub use panels::{
    GovernmentView, MusicCueView, ResearchProgressView, ScienceStandingView, SpaceshipAssemblyView,
    SpaceshipPartView, TechnologyResearchView, TopBarView,
};
#[cfg(feature = "desktop")]
pub use standings::{BestCity, NationStanding, Race, StandingsView};
#[cfg(feature = "desktop")]
pub use trade::{TradeAdvice, TradePartner, TradeView};
#[cfg(feature = "desktop")]
pub use units::{
    AirStatus, MovePoints, SelectableUnitView, UnitActionView, UnitActivity, UnitFidgetView,
};
pub use units::{UnitContextView, UnitDress, UnitLook};

#[cfg(test)]
mod tests {
    use super::super::{Command, HUMAN, Simulation, UnitOrder};
    use super::*;
    use crate::sim::{CityId, UnitId};

    #[test]
    fn unit_context_projection_includes_rule_and_map_values() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let unit = sim.units_owned_by(HUMAN).next().unwrap();
        let view = sim.unit_context_view(unit);
        assert_eq!(view.kind, unit.kind);
        assert_eq!(view.owner, unit.owner);
        assert_eq!(view.moves_left, unit.moves_left);
        assert_eq!(view.terrain_name, sim.tile(unit.x, unit.y).terrain.name());
    }

    #[test]
    fn selectable_units_skip_automated_sentry_and_fortifying_or_fortified_units() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        for unit in &mut sim.units {
            if unit.owner == HUMAN {
                unit.moves_left = 0;
            }
        }

        let automated = sim.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == automated)
            .unwrap()
            .automated = true;

        let sentry = sim.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == sentry)
            .unwrap()
            .state = UnitState::Sentry;

        let fortified_military = sim.spawn_unit(HUMAN, UnitKind::Warrior, 12, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == fortified_military)
            .unwrap()
            .state = UnitState::Fortified;

        let fortifying_worker = sim.spawn_unit(HUMAN, UnitKind::Worker, 15, 20);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == fortifying_worker)
            .unwrap()
            .state = UnitState::Fortifying;

        let worker = sim.spawn_unit(HUMAN, UnitKind::Worker, 13, 20);

        let ordinary_military = sim.spawn_unit(HUMAN, UnitKind::Warrior, 14, 20);

        let selectable: Vec<UnitId> = sim
            .selectable_units_view()
            .into_iter()
            .map(|unit| unit.id)
            .collect();

        assert!(!selectable.contains(&automated));
        assert!(!selectable.contains(&sentry));
        assert!(!selectable.contains(&fortified_military));
        assert!(!selectable.contains(&fortifying_worker));
        assert!(selectable.contains(&worker));
        assert!(selectable.contains(&ordinary_military));
    }

    #[test]
    fn selectable_units_skip_units_with_active_goto_orders() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let unit_id = sim.units_owned_by(HUMAN).next().unwrap().id;
        let unit = sim
            .units
            .iter_mut()
            .find(|unit| unit.id == unit_id)
            .unwrap();
        unit.moves_left = 1;
        unit.work_left = 0;
        unit.automated = false;
        unit.state = UnitState::Idle;
        sim.goto_orders.set(unit_id, (0, 0));

        assert!(
            !sim.selectable_units_view()
                .iter()
                .any(|unit| unit.id == unit_id)
        );

        sim.goto_orders.cancel(unit_id);
        sim.units
            .iter_mut()
            .find(|unit| unit.id == unit_id)
            .unwrap()
            .order = Some(UnitOrder::Patrol {
            origin: (1, 1),
            destination: (2, 2),
            returning: false,
        });
        assert!(
            !sim.selectable_units_view()
                .iter()
                .any(|unit| unit.id == unit_id)
        );
    }

    #[test]
    fn settlers_found_and_explore_while_workers_keep_terrain_work() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
        }
        for index in 0..sim.tiles.len() {
            sim.set_viewer_visible(index, true);
        }
        let settler = sim.spawn_unit(HUMAN, UnitKind::Settler, 12, 24);
        let worker = sim.spawn_unit(HUMAN, UnitKind::Worker, 14, 24);

        let view = sim.unit_action_view(settler).unwrap();
        assert!(view.found_city.is_some());
        assert!(
            view.automate && view.automate_explores,
            "Settlers explore, not work"
        );
        assert!(view.road_action.is_none());
        assert!(view.irrigation_action.is_none());
        assert!(view.mine_action.is_none());
        assert!(view.terrain_work.is_empty());

        let view = sim.unit_action_view(worker).unwrap();
        assert!(view.found_city.is_none());
        assert!(!view.automate_explores);
        assert!(view.road_action.is_some());
        assert!(view.irrigation_action.is_some());
        assert!(view.mine_action.is_some());

        // Exploring never founds a city.
        sim.units
            .iter_mut()
            .find(|u| u.id == settler)
            .unwrap()
            .automated = true;
        sim.run_automated_unit(settler);
        assert!(sim.cities.is_empty());
    }

    #[test]
    fn government_projection_carries_rates_cap_and_lock() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let player = &sim.players[HUMAN];
        let max = player.government.max_rate();
        let view = sim.government_view(HUMAN).unwrap();
        assert_eq!(view.rates, player.rates);
        assert_eq!(view.max_rate, max);
        assert!(!view.rates_locked);

        sim.players[HUMAN].government = Government::during_revolution();
        let view = sim.government_view(HUMAN).unwrap();
        assert_eq!(view.rates, sim.players[HUMAN].rates);
        assert!(view.rates_locked);
    }

    #[test]
    fn top_bar_projection_contains_display_values_and_control_state() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let player = &sim.players[HUMAN];
        let view = sim.top_bar_view(HUMAN).unwrap();
        assert_eq!(view.year, sim.year);
        assert_eq!(view.gold, player.gold);
        assert_eq!(view.government_name, player.government.name());
        assert_eq!(view.research_name, player.researching.name());
        assert_eq!(view.spaceship_status, sim.spaceship_status(HUMAN));
        assert!(sim.top_bar_view(usize::MAX).is_none());
    }

    #[test]
    fn leader_action_view_offers_complete_production_only_where_legal() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.players[HUMAN].known = Tech::all().collect();
        game.create_city(HUMAN, 20, 24);
        let city = game.cities[0].city_id();
        let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 20, 24);
        game.units
            .iter_mut()
            .find(|unit| unit.id == leader)
            .unwrap()
            .scientific = true;
        game.refresh_visibility();
        let offered = |game: &Simulation| {
            game.unit_action_view(leader)
                .unwrap()
                .cities
                .iter()
                .any(|entry| entry.id == city && entry.can_complete_production)
        };

        game.cities[0].production = Production::Building(Building::PYRAMIDS);
        game.cities[0].shields = 0;
        assert!(offered(&game), "a wonder in the Leader's own city");

        game.units
            .iter_mut()
            .find(|unit| unit.id == leader)
            .unwrap()
            .scientific = false;
        assert!(
            !offered(&game),
            "a military Leader is not offered a Great Wonder"
        );
        game.cities[0].production = Production::Building(Building::TEMPLE);
        assert!(
            offered(&game),
            "a military Leader is offered an improvement"
        );
        game.units
            .iter_mut()
            .find(|unit| unit.id == leader)
            .unwrap()
            .scientific = true;
        game.cities[0].production = Production::Building(Building::PYRAMIDS);

        game.cities[0].production = Production::Building(Building::COINAGE);
        assert!(!offered(&game), "Coinage is never offered");

        game.cities[0].production = Production::Unit(UnitKind::Warrior);
        assert!(!offered(&game), "units are never offered");

        game.cities[0].production = Production::Building(Building::PYRAMIDS);
        game.set_viewer_visible_at(20, 24, false);
        assert!(!offered(&game), "a city hidden by fog is not offered");
        game.set_viewer_visible_at(20, 24, true);

        assert!(game.apply(Command::CompleteProduction {
            unit_id: leader,
            city_id: city,
        }));
        assert!(
            game.unit_action_view(leader).is_none(),
            "the Leader is used up"
        );
    }

    #[test]
    fn minimap_city_projection_resolves_owner_civilization_identity() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let city = sim.cities.last().unwrap();
        let view = sim
            .minimap_city_views()
            .into_iter()
            .find(|view| view.id == city.city_id())
            .unwrap();
        assert_eq!((view.x, view.y, view.owner), (city.x, city.y, city.owner));
        assert_eq!(sim.player_team_palette_view(view.owner), Some(1));
    }

    #[test]
    fn city_manager_projection_resolves_forecast_and_production_controls() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let city = sim.cities.last().unwrap();
        let city_id = city.city_id();
        let forecast = sim.city_forecast(city);
        let view = sim.city_manager_view(city_id).unwrap();
        assert_eq!(view.name, city.name);
        assert_eq!(view.size, city.size);
        assert_eq!(view.food, city.food);
        assert_eq!(view.shields, city.shields);
        assert_eq!(view.production_name, city.production.name());
        assert_eq!(view.production_cost, city.production.cost());
        assert_eq!(view.food_net, forecast.food_surplus(city));
        assert_eq!(view.shield_net, forecast.shield_surplus());
        assert_eq!(view.growth_box, Simulation::growth_box(city.size));
        assert_eq!(view.growth_limited, city.size >= sim.city_size_limit(city));
        assert_eq!(view.map_tiles.len(), sim.map_city_radius(city).count());
        assert!(view.units.iter().any(|unit| unit.kind == UnitKind::Settler));
        assert!(sim.city_manager_view(CityId::new(u32::MAX)).is_none());
    }

    #[test]
    fn tiles_worked_by_a_neighbor_leave_the_workable_area() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let city_id = sim.cities.last().unwrap().city_id();
        sim.create_city(HUMAN, 22, 24);
        let neighbor_id = sim.cities.last().unwrap().id;
        let city = sim.city_by_id(city_id).unwrap();
        let neighbor = sim.city_by_id(neighbor_id).unwrap();
        let shared: Vec<_> = sim
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|&pos| {
                pos != (20, 24)
                    && pos != (22, 24)
                    && sim
                        .map_city_radius(neighbor)
                        .any(|(_, _, x, y)| (x, y) == pos)
            })
            .take(2)
            .collect();
        assert_eq!(shared.len(), 2, "the two cities' radii should overlap");
        for &(x, y) in &shared {
            let tile = sim.tile_mut(x, y);
            tile.terrain = Terrain::Plains;
            tile.owner = Some(HUMAN);
            sim.set_viewer_view_at(x, y, true, true);
        }
        for city in &mut sim.cities {
            city.worked_tiles.retain(|pos| !shared.contains(pos));
        }
        sim.cities
            .iter_mut()
            .find(|city| city.id == neighbor_id)
            .unwrap()
            .worked_tiles
            .push(shared[0]);
        let view = sim.city_manager_view(city_id).unwrap();
        let tile = |pos: (i32, i32)| {
            view.map_tiles
                .iter()
                .find(|tile| (tile.x, tile.y) == pos)
                .unwrap()
        };
        assert!(tile(shared[0]).worked_elsewhere);
        assert!(!tile(shared[0]).workable);
        assert!(!tile(shared[1]).worked_elsewhere);
        assert!(tile(shared[1]).workable);
        assert!(tile((20, 24)).workable);
    }

    #[test]
    fn city_map_labels_use_the_worked_tile_rules() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        sim.players[HUMAN].government = Government::DESPOTISM;
        let city_id = sim.cities.last().unwrap().city_id();
        let positions: Vec<_> = sim
            .map_city_radius(sim.city(city_id).unwrap())
            .filter(|&(dx, dy, _, _)| (dx, dy) != (0, 0))
            .take(4)
            .map(|(_, _, x, y)| (x, y))
            .collect();
        for (index, &(x, y)) in positions.iter().enumerate() {
            sim.set_viewer_view_at(x, y, index != 3, index != 3);
            let tile = sim.tile_mut(x, y);
            tile.terrain = if index == 0 {
                Terrain::Coast
            } else {
                Terrain::Plains
            };
            tile.resource = if index == 1 {
                Some(Resource::Wheat)
            } else {
                None
            };
            tile.road = index == 2;
            tile.irrigation = index == 2;
        }
        let city = sim.city(city_id).unwrap();
        let view = sim.city_manager_view(city_id).unwrap();
        let shown_yields = |(x, y)| {
            view.map_tiles
                .iter()
                .find(|tile| (tile.x, tile.y) == (x, y))
                .unwrap()
                .yields
        };
        for &(x, y) in &positions[..3] {
            assert_eq!(
                shown_yields((x, y)),
                sim.city_tile_yields(city, x, y, false, None)
            );
        }
        // Despotism cuts the Wheat Plains' three food to two; the raw tile
        // yield does not.
        let (x, y) = positions[1];
        assert_ne!(shown_yields((x, y)), sim.tile(x, y).yields());
        assert_eq!(shown_yields(positions[3]), (0, 0, 0));
    }

    #[test]
    fn movement_order_buttons_and_commands_share_actor_eligibility() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let start = (10, 24);
        let target = game
            .map_wrap
            .eight_way_neighbor(start.0, start.1, 1)
            .unwrap();
        for (x, y) in [start, target] {
            let tile = game.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.road = false;
        }
        let id = game.spawn_unit(HUMAN, UnitKind::Worker, start.0, start.1);
        game.refresh_visibility();

        assert!(!game.unit_action_view(id).unwrap().can_patrol);
        assert!(!game.apply(Command::Patrol(id, target.0, target.1)));
        assert!(game.unit_action_view(id).unwrap().can_connect);
        assert!(game.apply(Command::Work(id, WorkKind::Road)));
        assert!(!game.unit_action_view(id).unwrap().can_connect);
        assert!(!game.apply(Command::Connect(id, target.0, target.1)));
        assert_eq!(game.unit_by_id(id).unwrap().work_kind, Some(WorkKind::Road));

        game.units.clear();
        let guard = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
        game.refresh_visibility();
        assert!(game.unit_action_view(guard).unwrap().can_patrol);
        assert!(game.apply(Command::Patrol(guard, target.0, target.1)));
        assert!(!game.unit_action_view(guard).unwrap().can_patrol);
    }

    #[test]
    fn founding_clears_trees_and_pillaging_at_peace_is_war() {
        use crate::sim::{PillageTarget, Terrain, WorkKind};
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        sim.tile_mut(20, 24).terrain = Terrain::Jungle;
        let settler = sim.spawn_unit(HUMAN, UnitKind::Settler, 20, 24);
        assert!(sim.apply(Command::FoundCity(settler)));
        assert_eq!(sim.tile(20, 24).terrain, Terrain::Grassland);

        let theirs = sim.tile_mut(5, 9);
        theirs.terrain = Terrain::Grassland;
        theirs.road = true;
        theirs.owner = Some(1);
        let warrior = sim.spawn_unit(HUMAN, UnitKind::Warrior, 5, 9);
        sim.spawn_unit(1, UnitKind::Settler, 30, 30);
        sim.sign_pact(HUMAN, 1, Pact::Peace);
        let pillage = Command::Work(warrior, WorkKind::Pillage(PillageTarget::Road));
        assert_eq!(sim.peace_broken_on_land(&sim.units[0]), Some(1));
        assert!(sim.apply(pillage));
        assert_eq!(sim.pact(HUMAN, 1), Pact::War);
        assert!(!sim.tile(5, 9).road);
    }

    #[test]
    fn found_city_button_and_command_share_movement_and_treaty_checks() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.tile_mut(20, 24).terrain = Terrain::Grassland;
        let id = sim.spawn_unit(HUMAN, UnitKind::Settler, 20, 24);
        let moves = sim.units[0].moves_left;
        sim.units[0].moves_left = 0;
        assert_eq!(sim.unit_action_view(id).unwrap().found_city, Some(false));
        assert!(!sim.apply(Command::FoundCity(id)));

        sim.units[0].moves_left = moves;
        // Founding on another's land at peace is open to a person, and is
        // war.
        sim.spawn_unit(1, UnitKind::Settler, 5, 9);
        sim.sign_pact(HUMAN, 1, Pact::Peace);
        sim.tile_mut(20, 24).owner = Some(1);
        assert_eq!(sim.unit_action_view(id).unwrap().found_city, Some(true));
        assert!(sim.apply(Command::FoundCity(id)));
        assert_eq!(sim.pact(HUMAN, 1), Pact::War);
    }

    #[test]
    fn city_map_updates_on_discovery_and_remembers_tiles_until_seen_again() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.create_city(HUMAN, 20, 24);
        let id = sim.cities.last().unwrap().city_id();
        let (_, _, x, y) = sim
            .map_city_radius(sim.city(id).unwrap())
            .find(|&(dx, dy, _, _)| (dx, dy) != (0, 0))
            .unwrap();
        let tile = sim.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.resource = None;
        tile.river = false;
        sim.set_viewer_view_at(x, y, false, false);
        let city_tile = |sim: &Simulation| {
            sim.city_manager_view(id)
                .unwrap()
                .map_tiles
                .into_iter()
                .find(|tile| (tile.x, tile.y) == (x, y))
                .unwrap()
        };
        assert!(!city_tile(&sim).seen);
        assert!(!sim.render_tile_view(x, y).seen);
        sim.set_viewer_view_at(x, y, true, true);
        sim.remember_visible_viewer_tiles();
        let discovered = city_tile(&sim);
        assert!(discovered.seen);
        assert!(sim.render_tile_view(x, y).visible);
        sim.set_viewer_visible_at(x, y, false);
        sim.tile_mut(x, y).terrain = Terrain::Mountains;
        assert_eq!(sim.render_tile_view(x, y).terrain, Terrain::Grassland);
        let remembered = city_tile(&sim);
        assert!(remembered.seen);
        assert_eq!(remembered.yields, discovered.yields);
        sim.set_viewer_visible_at(x, y, true);
        assert_eq!(sim.render_tile_view(x, y).terrain, Terrain::Mountains);
        assert_ne!(city_tile(&sim).yields, discovered.yields);
    }

    #[test]
    fn map_painter_projection_filters_undiscovered_strategic_resources() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.players[HUMAN].known.clear();
        let tile = sim.tile_mut(20, 20);
        tile.terrain = Terrain::Hills;
        tile.resource = Some(Resource::Iron);
        tile.road = true;
        sim.set_viewer_view_at(20, 20, true, true);

        let hidden = sim.render_tile_view(20, 20);
        assert_eq!(hidden.resource, None);
        assert!(hidden.road);
        assert_eq!(hidden.terrain, Terrain::Hills);

        sim.players[HUMAN].known.push(Tech::IRON_WORKING);
        assert_eq!(sim.render_tile_view(20, 20).resource, Some(Resource::Iron));
    }

    /// Manual timing probe: `cargo test --release -- --ignored --nocapture projection_timing`.
    #[test]
    #[ignore]
    fn projection_timing_probe() {
        use std::time::Instant;
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let w = sim.map_wrap.width();
        let h = sim.map_wrap.height();
        let players = sim.players.len().max(1);
        let mut n = 0;
        for y in (2..h - 2).step_by(3) {
            for x in (0..w).step_by(3) {
                if sim.tile(x, y).terrain.is_water() {
                    continue;
                }
                sim.create_city(n % players, x, y);
                sim.spawn_unit(n % players, UnitKind::all_slice()[n % 20], x, y);
                sim.spawn_unit(n % players, UnitKind::all_slice()[(n + 7) % 20], x + 1, y);
                n += 1;
            }
        }
        crate::sim::ui_review::ReviewFixture::new(&mut sim).reveal_all_tiles();
        println!(
            "map {w}x{h}, cities {}, units {}",
            sim.cities.len(),
            sim.units.len()
        );
        let reps = 200u32;
        let time = |name: &str, f: &dyn Fn()| {
            let t = Instant::now();
            for _ in 0..reps {
                f();
            }
            println!(
                "{name:32} {:>9.1} us/call",
                t.elapsed().as_secs_f64() * 1e6 / reps as f64
            );
        };
        let id = sim.cities[0].city_id();
        time("city_manager_view", &|| {
            std::hint::black_box(sim.city_manager_view(id));
        });
        time("minimap_city_views", &|| {
            std::hint::black_box(sim.minimap_city_views());
        });
        time("render_cities", &|| {
            std::hint::black_box(sim.render_cities());
        });
        let tiles: std::collections::HashSet<(i32, i32)> = (0..40)
            .flat_map(|y| (0..60).map(move |x| (x % w, y % h)))
            .collect();
        let view: std::collections::HashSet<(i32, i32)> = (10..24)
            .flat_map(|y| (4..24).map(move |x| (x, y)))
            .collect();
        time("render_city_markers (sources)", &|| {
            std::hint::black_box(sim.render_city_markers());
        });
        time("rendered_city_views_in (20x14)", &|| {
            std::hint::black_box(sim.rendered_city_views_in(&view));
        });
        time("rendered_unit_views_in (20x14)", &|| {
            std::hint::black_box(sim.rendered_unit_views_in(&view));
        });
        time("rendered_unit_views_in (60x40)", &|| {
            std::hint::black_box(sim.rendered_unit_views_in(&tiles));
        });
        time("render_tile_view x(60x40)", &|| {
            for &(x, y) in &tiles {
                std::hint::black_box(sim.render_tile_view(x, y));
            }
        });
    }
}
