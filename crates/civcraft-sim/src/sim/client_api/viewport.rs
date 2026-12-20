//! Viewer-specific indexes. See revisions for the invalidation rules.
//! Planning membership is temporary and uses arrival order; the painter needs
//! stable simulation order to break ties between units on the same tile.
use super::{
    CityId, ClientSimulation, MinimapCityView, RenderTileView, RenderedCityView, RenderedUnitView,
};
use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
};

type Position = (i32, i32);
const SIDE: usize = 8;
type Block = [OnceCell<RenderTileView>; SIDE * SIDE];

#[derive(Default)]
pub(super) struct Viewport {
    blocks: OnceCell<Vec<OnceCell<Box<Block>>>>,
    cities: OnceCell<Index<CitySource, RenderedCityView>>,
    units: OnceCell<Index<usize, RenderedUnitView>>,
}

impl Viewport {
    pub(super) fn invalidate_entities(&mut self, units_changed: bool) {
        // A governor may change a city forecast after any accepted order.
        self.cities.take();
        if units_changed {
            self.units.take();
        }
    }
}

struct CitySource {
    id: CityId,
    remembered: bool,
    owner: usize,
}

struct Entry<K, V> {
    position: Position,
    key: K,
    view: OnceCell<Option<V>>,
}

struct Index<K, V> {
    entries: Vec<Entry<K, V>>,
    by_tile: HashMap<Position, Vec<usize>>,
}

impl<K, V> Index<K, V> {
    fn new(items: impl Iterator<Item = (Position, K)>) -> Self {
        let mut by_tile = HashMap::<Position, Vec<usize>>::new();
        let entries = items
            .enumerate()
            .map(|(n, (position, key))| {
                by_tile.entry(position).or_default().push(n);
                Entry {
                    position,
                    key,
                    view: OnceCell::new(),
                }
            })
            .collect();
        Self { entries, by_tile }
    }

    fn visible(&self, tiles: &HashSet<Position>, build: impl Fn(&K) -> Option<V>) -> Vec<&V> {
        let resolve = |i: usize| {
            let entry = &self.entries[i];
            entry.view.get_or_init(|| build(&entry.key)).as_ref()
        };
        if self.entries.len() <= tiles.len() {
            return (0..self.entries.len())
                .filter(|&i| tiles.contains(&self.entries[i].position))
                .filter_map(resolve)
                .collect();
        }
        let mut indices: Vec<_> = tiles
            .iter()
            .filter_map(|p| self.by_tile.get(p))
            .flatten()
            .copied()
            .collect();
        indices.sort_unstable();
        indices.into_iter().filter_map(resolve).collect()
    }
}

impl ClientSimulation {
    /// Pre-playback fog snapshots need only the visibility bits, not full tile art.
    pub fn fog_state(&self, x: i32, y: i32) -> (bool, bool) {
        (
            self.simulation.viewer_known_tile(x, y).is_some(),
            self.simulation.viewer_sees_at(x, y),
        )
    }

    /// Allocate tile storage in blocks and project only cells actually read.
    pub fn render_tile_view(&self, x: i32, y: i32) -> RenderTileView {
        let wrap = self.map_wrap();
        let (x, y) = wrap.position(wrap.index(x, y));
        let stride = (wrap.width() as usize).div_ceil(SIDE);
        let blocks = self.views.viewport.blocks.get_or_init(|| {
            let count = stride * (wrap.height() as usize).div_ceil(SIDE);
            (0..count).map(|_| OnceCell::new()).collect()
        });
        let (col, row) = (x as usize, y as usize);
        let block = blocks[row / SIDE * stride + col / SIDE]
            .get_or_init(|| Box::new(std::array::from_fn(|_| OnceCell::new())));
        *block[row % SIDE * SIDE + col % SIDE]
            .get_or_init(|| self.simulation.render_tile_view(x, y))
    }

    fn city_sources(&self) -> &Index<CitySource, RenderedCityView> {
        self.views.viewport.cities.get_or_init(|| {
            Index::new(self.simulation.render_city_sources().into_iter().map(
                |(id, (city, memory))| {
                    (
                        (city.x, city.y),
                        CitySource {
                            id,
                            remembered: memory.is_some(),
                            owner: city.owner,
                        },
                    )
                },
            ))
        })
    }

    pub fn minimap_city_views(&self) -> Vec<MinimapCityView> {
        self.minimap_city_markers().collect()
    }

    pub fn minimap_city_markers(&self) -> impl Iterator<Item = MinimapCityView> + '_ {
        self.city_sources().entries.iter().map(|e| MinimapCityView {
            id: e.key.id,
            x: e.position.0,
            y: e.position.1,
            owner: e.key.owner,
        })
    }

    /// Borrow projected labels and sprites until the campaign changes.
    pub fn viewport_cities(&self, tiles: &HashSet<Position>) -> Vec<&RenderedCityView> {
        let sim = &self.simulation;
        self.city_sources().visible(tiles, |source| {
            let current;
            let observed = if source.remembered {
                &sim.observed_map.cities.get(&(sim.viewer(), source.id))?.1
            } else {
                current = sim.observed_city(sim.city_by_id(source.id)?);
                &current
            };
            Some(sim.rendered_city_view_from_observed(observed))
        })
    }

    pub fn viewport_units(&self, tiles: &HashSet<Position>) -> Vec<&RenderedUnitView> {
        let sim = &self.simulation;
        let index =
            self.views.viewport.units.get_or_init(|| {
                Index::new(sim.units.iter().enumerate().map(|(i, u)| ((u.x, u.y), i)))
            });
        index.visible(tiles, |&i| {
            let unit = &sim.units[i];
            sim.unit_visible_to_viewer(unit)
                .then(|| sim.rendered_unit_view(unit))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Command, HUMAN, Simulation, UnitKind};

    fn compare(client: &ClientSimulation, tiles: &HashSet<Position>) {
        let sim = &client.simulation;
        let unit = |u: &RenderedUnitView| (u.id, u.x, u.y, u.visible, u.hp);
        let city = |c: &RenderedCityView| (c.id, c.name.clone(), c.size, c.owner, c.x, c.y);
        assert_eq!(
            client
                .viewport_units(tiles)
                .into_iter()
                .map(unit)
                .collect::<Vec<_>>(),
            sim.rendered_unit_views_in(tiles)
                .iter()
                .map(unit)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            client
                .viewport_cities(tiles)
                .into_iter()
                .map(city)
                .collect::<Vec<_>>(),
            sim.rendered_city_views_in(tiles)
                .iter()
                .map(city)
                .collect::<Vec<_>>()
        );
        let marker = |c: MinimapCityView| (c.id, c.x, c.y, c.owner);
        assert_eq!(
            client
                .minimap_city_views()
                .into_iter()
                .map(marker)
                .collect::<Vec<_>>(),
            sim.minimap_city_views()
                .into_iter()
                .map(marker)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn panel_commands_retain_warm_blocks_and_only_drop_affected_entities() {
        let mut sim = Simulation::empty_grassland_world();
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        sim.refresh_visibility();
        let mut client = ClientSimulation::from_simulation(sim);
        let tiles = HashSet::from([(10, 20)]);
        client.render_tile_view(10, 20);
        compare(&client, &tiles);
        assert!(!client.apply(Command::DismissOutbreak));
        let view = &client.views.viewport;
        assert!(view.blocks.get().is_some());
        assert!(view.units.get().is_some());
        assert!(view.cities.get().is_none());
        assert!(client.apply(Command::Sentry(id)));
        let view = &client.views.viewport;
        assert!(view.blocks.get().is_some());
        assert!(view.units.get().is_none());
        compare(&client, &tiles);
        assert!(client.set_viewer(1));
        let view = &client.views.viewport;
        assert!(view.blocks.get().is_none());
        assert!(view.units.get().is_none());
        assert!(view.cities.get().is_none());
    }

    #[test]
    fn indexes_preserve_stacks_and_invalidate_on_viewer_and_memory_changes() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        for x in [20, 24, 20, 24, 20] {
            sim.spawn_unit(HUMAN, UnitKind::Warrior, x, 24);
        }
        for x in [20, 24, 28] {
            sim.create_city(HUMAN, x, 24);
        }
        let mut client = ClientSimulation::from_simulation(sim);
        let tiles = HashSet::from([(20, 24), (24, 24)]);
        compare(&client, &tiles);
        compare(&client, &HashSet::new());
        assert!(client.set_viewer(1));
        compare(&client, &tiles);
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        client.review_fixture().observed_map();
        compare(&client, &tiles);
        assert_eq!(client.viewport_cities(&tiles)[0].name, "Remembered Athens");
        client.review_fixture().reobserve_map();
        compare(&client, &tiles);
        assert_eq!(client.viewport_cities(&tiles)[0].name, "Rebuilt Athens");
    }

    #[test]
    fn fog_snapshot_matches_rendered_knowledge_without_projecting_tiles() {
        let mut client = ClientSimulation::new(crate::test_support::seeded_map());
        client.review_fixture().observed_map();
        for viewer in [HUMAN, 1] {
            client.set_viewer(viewer);
            for index in 0..client.map_wrap().tile_count() {
                let (x, y) = client.map_wrap().position(index);
                let tile = client.simulation.render_tile_view(x, y);
                assert_eq!(client.fog_state(x, y), (tile.seen, tile.visible));
            }
            assert!(client.views.viewport.blocks.get().is_none());
        }
    }

    #[test]
    fn one_wrapped_read_projects_only_one_tile() {
        let client = ClientSimulation::new(crate::test_support::seeded_map());
        assert_eq!(
            client.render_tile_view(-1, 2),
            client.render_tile_view(client.map_wrap().width() - 1, 2)
        );
        let blocks = client.views.viewport.blocks.get().unwrap();
        let active: Vec<_> = blocks.iter().filter_map(OnceCell::get).collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].iter().filter(|c| c.get().is_some()).count(), 1);
    }

    #[test]
    #[ignore = "manual viewport cost comparison"]
    fn viewport_timing_probe() {
        use std::{hint::black_box, time::Instant};
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let width = sim.map_wrap().width();
        let height = sim.map_wrap().height();
        for i in 0..1500 {
            sim.spawn_unit(HUMAN, UnitKind::Warrior, i % width, (i / width) % height);
        }
        let tiles: HashSet<_> = (0..14).flat_map(|y| (0..20).map(move |x| (x, y))).collect();
        let client = ClientSimulation::from_simulation(sim);
        compare(&client, &tiles);
        let time = |label: &str, f: &dyn Fn()| {
            let t = Instant::now();
            for _ in 0..200 {
                f();
            }
            println!("{label}: {:.1} us/view", t.elapsed().as_secs_f64() * 5000.);
        };
        time("unit scan", &|| {
            black_box(client.simulation.rendered_unit_views_in(&tiles));
        });
        time("warm unit index", &|| {
            black_box(client.viewport_units(&tiles));
        });
        time("full render grid", &|| {
            black_box(client.simulation.render_tile_grid());
        });
        let mut client = client;
        let t = Instant::now();
        for _ in 0..200 {
            client.invalidate_views();
            for &(x, y) in &tiles {
                black_box(client.render_tile_view(x, y));
            }
        }
        println!(
            "cold 20x14 tile view: {:.1} us/view",
            t.elapsed().as_secs_f64() * 5000.
        );
    }
}
