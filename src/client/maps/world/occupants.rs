//! Retain the spatial tables between frames. Only the current frame holds
//! references into the simulation and playback, so a new turn can replace both.
use super::super::{Game, RenderedCityView};
use super::unit_draw_priority;
use crate::sim::{RenderedUnitView, UnitState};
use std::collections::{HashMap, HashSet};

type Tile = (i32, i32);

#[derive(Default)]
pub(super) struct Occupants {
    cities: HashMap<Tile, usize>,
    stacks: HashMap<Tile, (usize, usize)>,
    founding: HashSet<Tile>,
}

pub(super) struct Frame<'a> {
    positions: &'a Occupants,
    cities: Vec<&'a RenderedCityView>,
    units: Vec<&'a RenderedUnitView>,
}

impl Occupants {
    pub fn prepare<'a>(&'a mut self, game: &'a Game, visible: &HashSet<Tile>) -> Frame<'a> {
        let Self {
            cities,
            stacks,
            founding,
        } = self;
        cities.clear();
        stacks.clear();
        founding.clear();
        let playback = &game.presentation.playback;
        founding.extend(playback.founding());
        let city_overrides = playback.city_overrides();
        let mut observed = game.sim.viewport_cities(visible);
        if !city_overrides.is_empty() || !founding.is_empty() {
            observed.retain(|city| {
                !city_overrides.contains_key(&city.id) && !founding.contains(&(city.x, city.y))
            });
            observed.extend(
                city_overrides
                    .values()
                    .filter(|city| visible.contains(&(city.x, city.y))),
            );
        }
        for (i, city) in observed.iter().enumerate() {
            cities.entry((city.x, city.y)).or_insert(i);
        }

        let overrides = playback.overrides();
        let mut units = game.sim.viewport_units(visible);
        if !overrides.is_empty() {
            units.retain(|unit| !overrides.contains_key(&unit.id));
            units.extend(
                overrides
                    .values()
                    .filter(|unit| visible.contains(&(unit.x, unit.y))),
            );
        }
        for (i, unit) in units.iter().enumerate() {
            if !unit.visible
                || (unit.transport.is_some() && Some(unit.id) != game.play.selection.active_unit())
            {
                continue;
            }
            let priority = |u: &RenderedUnitView| {
                let city_tile = cities.contains_key(&(u.x, u.y));
                // A city's selected/playback unit wins; otherwise prefer its
                // fortified garrison over ordinary inactive units.
                (
                    u8::from(city_tile && Some(u.id) != game.play.selection.active_unit()),
                    u8::from(!game.presentation.playback.is_active(u.id)),
                    u8::from(!game.play.selection.units().contains(&u.id)),
                    u8::from(
                        city_tile
                            && !matches!(u.state, UnitState::Fortifying | UnitState::Fortified),
                    ),
                    unit_draw_priority(u, game.play.selection.active_unit()),
                )
            };
            let (top, count) = stacks.entry((unit.x, unit.y)).or_insert((i, 0));
            if *count != 0 && priority(unit) < priority(units[*top]) {
                *top = i;
            }
            *count += 1;
        }
        Frame {
            positions: self,
            cities: observed,
            units,
        }
    }
}

impl Frame<'_> {
    pub fn city(&self, tile: Tile) -> Option<&RenderedCityView> {
        self.positions.cities.get(&tile).map(|&i| self.cities[i])
    }

    pub fn stack(&self, tile: Tile) -> Option<(&RenderedUnitView, usize)> {
        self.positions
            .stacks
            .get(&tile)
            .map(|&(i, n)| (self.units[i], n))
    }

    pub fn city_count(&self) -> usize {
        self.positions.cities.len()
    }
    pub fn representatives(&self) -> impl Iterator<Item = &RenderedUnitView> {
        self.positions.stacks.values().map(|&(i, _)| self.units[i])
    }

    pub fn stack_count(&self) -> usize {
        self.positions.stacks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Simulation;

    #[test]
    fn changing_view_clears_occupants_and_reuses_tables() {
        let mut game = Game::from_simulation(Simulation::new(crate::test_support::seeded_map()));
        game.sim.review_fixture().touching_borders();
        for _ in 0..2 {
            game.sim.review_fixture().warrior(20, 24);
        }
        let mut scratch = Occupants::default();
        let tile = (20, 24);
        let city = game.sim.rendered_city_views().remove(0);
        let visible = HashSet::from([tile, (city.x, city.y)]);
        let frame = scratch.prepare(&game, &visible);
        assert!(frame.city((city.x, city.y)).is_some());
        assert_eq!(frame.stack(tile).unwrap().1, 2);
        let capacity = (scratch.cities.capacity(), scratch.stacks.capacity());
        let frame = scratch.prepare(&game, &HashSet::new());
        assert_eq!((frame.city_count(), frame.stack_count()), (0, 0));
        assert_eq!(
            capacity,
            (scratch.cities.capacity(), scratch.stacks.capacity())
        );
    }
}
