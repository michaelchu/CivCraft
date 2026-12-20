//! Client-only projection invalidation. The desktop uses the revision of the
//! data it draws, while panels may depend on the outcome of any command.
use super::{ClientSimulation, Command};
use crate::sim::{PillageTarget, WorkKind};

#[derive(Default)]
pub(super) struct Revisions {
    all: u64,
    map: u64,
    knowledge: u64,
}

enum Change {
    Cities,
    UnitsAndCities,
    Improvements,
    World,
}

impl ClientSimulation {
    pub fn view_revision(&self) -> u64 {
        self.revisions.all
    }

    /// Tile artwork and borders, including information revealed by sight.
    pub fn map_revision(&self) -> u64 {
        self.revisions.map
    }

    /// What the viewer knows, including the currently visible area.
    pub fn visibility_revision(&self) -> u64 {
        self.revisions.knowledge
    }

    /// Terrain, ownership, city markers and sight. All commands that can
    /// alter these currently also invalidate the pre-playback fog snapshot.
    pub fn minimap_revision(&self) -> u64 {
        self.revisions.knowledge
    }

    pub(super) fn invalidate_views(&mut self) {
        self.invalidate(Change::World);
    }

    pub(super) fn invalidate_for_command(&mut self, command: &Command) {
        // Only retain projections for commands whose entire execution,
        // including partial effects on refusal, leaves their inputs alone.
        // Every accepted command can reassign workers via city governors.
        let change = match command {
            Command::Produce(..)
            | Command::EditWorklist { .. }
            | Command::Specialist { .. }
            | Command::WorkCityTile { .. }
            | Command::SetCityGovernor { .. }
            | Command::OrderGovernor { .. }
            | Command::SetRates(_)
            | Command::Research(_)
            | Command::DismissOutbreak => Change::Cities,

            Command::Fortify(_)
            | Command::Sentry(_)
            | Command::Wake(_)
            | Command::StopWork(_)
            | Command::AirSuperiority(_)
            | Command::CancelOrder(_)
            | Command::HomeCity(_)
            // Starting a timed job changes the worker. The map changes on
            // completion, unlike founding a colony or pillaging immediately.
            | Command::Work(
                _,
                WorkKind::Road
                | WorkKind::Railroad
                | WorkKind::Irrigation
                | WorkKind::Cultivate
                | WorkKind::Plant
                | WorkKind::BuildBase(_)
                | WorkKind::Clean(_)
                | WorkKind::Mine,
            ) => Change::UnitsAndCities,

            // Only unowned tiles are safe here. Attacking a landowner can
            // trigger a mutual protection pact even during an existing war.
            Command::Work(id, WorkKind::Pillage(
                PillageTarget::Road | PillageTarget::Railroad
                | PillageTarget::Irrigation | PillageTarget::Mine,
            )) if self.simulation.unit_by_id(*id).is_some_and(|u| {
                self.simulation.tile(u.x, u.y).owner.is_none()
            }) => Change::Improvements,
            // Movement, discovery, diplomacy, turn changes and new commands.
            _ => Change::World,
        };
        self.invalidate(change);
    }

    fn invalidate(&mut self, change: Change) {
        let revision = self.revisions.all.wrapping_add(1);
        self.revisions.all = revision;
        let mut previous = std::mem::take(&mut self.views);
        match change {
            Change::Cities | Change::UnitsAndCities => {
                previous
                    .viewport
                    .invalidate_entities(matches!(change, Change::UnitsAndCities));
                self.views.viewport = previous.viewport;
            }
            Change::Improvements => self.revisions.map = revision,
            Change::World => {
                self.revisions.map = revision;
                self.revisions.knowledge = revision;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Production, Simulation, UnitKind, UnitState};
    use std::collections::HashSet;

    fn revisions(client: &ClientSimulation) -> [u64; 3] {
        [
            client.map_revision(),
            client.visibility_revision(),
            client.minimap_revision(),
        ]
    }

    #[test]
    fn management_and_stationary_orders_keep_the_map_but_refresh_their_entities() {
        let mut sim = Simulation::empty_grassland_world();
        let city = sim.create_city(HUMAN, 20, 20);
        sim.cities[0].production = Production::Unit(UnitKind::Warrior);
        sim.cities[0].size = 2;
        let unit = sim.spawn_unit(HUMAN, UnitKind::Warrior, 22, 20);
        sim.refresh_visibility();
        let mut client = ClientSimulation::from_simulation(sim);
        let positions = HashSet::from([(20, 20), (22, 20)]);
        let before = revisions(&client);
        let initial = client.viewport_cities(&positions)[0].production;
        assert_eq!(client.viewport_units(&positions)[0].state, UnitState::Idle);
        let wrap = client.map_wrap();
        for i in 0..wrap.tile_count() {
            let (x, y) = wrap.position(i);
            client.render_tile_view(x, y);
        }

        assert!(client.apply(Command::Produce(city, Production::Unit(UnitKind::Settler))));
        let production = client.viewport_cities(&positions)[0].production;
        assert_ne!(initial, production);
        assert_eq!(
            production,
            client.simulation.rendered_city_views_in(&positions)[0].production
        );
        assert_eq!(revisions(&client), before);

        assert!(client.apply(Command::Sentry(unit)));
        assert!(!client.apply_with_outcome(Command::Sentry(unit)).accepted);
        let after = client.viewport_units(&positions)[0];
        let direct = &client.simulation.rendered_unit_views_in(&positions)[0];
        assert_eq!(after.state, UnitState::Sentry);
        assert_eq!(
            (after.state, after.moves_left),
            (direct.state, direct.moves_left)
        );
        assert_eq!(revisions(&client), before);
        for i in 0..wrap.tile_count() {
            let (x, y) = wrap.position(i);
            assert_eq!(
                client.render_tile_view(x, y),
                client.simulation.render_tile_view(x, y)
            );
        }
    }

    #[test]
    fn pillaging_a_neutral_road_refreshes_art_but_keeps_fog_and_minimap() {
        let mut sim = Simulation::empty_grassland_world();
        sim.tile_mut(10, 20).road = true;
        let id = sim.spawn_unit(HUMAN, UnitKind::Cavalry, 10, 20);
        sim.refresh_visibility();
        let mut client = ClientSimulation::from_simulation(sim);
        let before = revisions(&client);
        let minimap = |client: &ClientSimulation| {
            let tile = client.minimap_tile_view(10, 20);
            (tile.terrain, tile.owner, tile.seen, tile.visible)
        };
        let color_inputs = minimap(&client);
        assert!(client.render_tile_view(10, 20).road);
        assert!(client.apply(Command::Work(id, WorkKind::Pillage(PillageTarget::Road))));
        assert!(!client.render_tile_view(10, 20).road);
        assert_eq!(minimap(&client), color_inputs);
        assert_ne!(client.map_revision(), before[0]);
        assert_eq!(&revisions(&client)[1..], &before[1..]);
    }

    #[test]
    fn pillaging_owned_land_invalidates_knowledge_even_if_the_order_fails() {
        let mut sim = Simulation::empty_grassland_world();
        sim.tile_mut(10, 20).owner = Some(1);
        sim.tile_mut(10, 20).road = false;
        let id = sim.spawn_unit(HUMAN, UnitKind::Cavalry, 10, 20);
        let mut client = ClientSimulation::from_simulation(sim);
        let before = client.view_revision();
        assert!(!client.apply(Command::Work(id, WorkKind::Pillage(PillageTarget::Road))));
        assert_ne!(client.view_revision(), before);
        assert_eq!(revisions(&client), [client.view_revision(); 3]);
    }

    #[test]
    fn movement_viewer_changes_and_fixtures_invalidate_every_map_projection() {
        let mut sim = Simulation::empty_grassland_world();
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        sim.refresh_visibility();
        let mut client = ClientSimulation::from_simulation(sim);
        let mut previous = client.view_revision();
        let mut check = |client: &ClientSimulation| {
            assert_ne!(previous, client.view_revision());
            previous = client.view_revision();
            assert_eq!(revisions(client), [previous; 3]);
        };
        assert!(client.apply(Command::MoveByDirection(id, 2)));
        check(&client);
        assert!(!client.apply(Command::MoveByDirection(id, usize::MAX)));
        check(&client);
        assert!(client.set_viewer(1));
        check(&client);
        client.review_fixture().reveal_all_tiles();
        check(&client);
    }
}
