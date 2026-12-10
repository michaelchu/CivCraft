//! Player controlled citizen assignments, based on Freeciv's CMA.

use super::{HUMAN, Simulation, trace};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GovernorSettings {
    // Freeciv output order: food, shields, trade, gold, luxury, science.
    pub minimum: [i32; 6],
    pub weight: [i32; 6],
    pub celebration_weight: i32,
    pub require_celebration: bool,
    pub fastest_growth: bool,
}

impl GovernorSettings {
    pub(in crate::sim) const FOUNDING: Self = Self::preset(0, 0, [10, 5, 0, 4, 0, 4], 25);

    pub const PRESETS: [(&'static str, Self); 5] = [
        ("Very happy", Self::FOUNDING),
        ("Food", Self::preset(-20, 0, [25, 5, 0, 4, 0, 4], 0)),
        ("Production", Self::preset(0, -20, [10, 25, 0, 4, 0, 4], 0)),
        ("Gold", Self::preset(0, 0, [10, 5, 0, 25, 0, 4], 0)),
        ("Science", Self::preset(0, 0, [10, 5, 0, 4, 0, 25], 0)),
    ];

    const fn preset(food: i32, shields: i32, weight: [i32; 6], celebration_weight: i32) -> Self {
        Self {
            minimum: [food, shields, 0, -20, 0, 0],
            weight,
            celebration_weight,
            require_celebration: false,
            fastest_growth: false,
        }
    }

    pub(in crate::sim) fn valid(self) -> bool {
        self.minimum.iter().all(|value| (-20..=20).contains(value))
            && self.weight.iter().all(|value| (0..=25).contains(value))
            && (0..=50).contains(&self.celebration_weight)
    }
}

impl Default for GovernorSettings {
    fn default() -> Self {
        Self {
            minimum: [0; 6],
            weight: [1; 6],
            celebration_weight: 1,
            require_celebration: false,
            fastest_growth: false,
        }
    }
}

/// Every city governor and production order sheet in the campaign.
#[derive(Clone, Default)]
pub(in crate::sim) struct Governors {
    pub(in crate::sim) cities: std::collections::BTreeMap<u32, CityGovernor>,
    pub(in crate::sim) production:
        std::collections::BTreeMap<u32, super::governor_production::ProductionOrders>,
    /// The order sheet cities founded from now on start with.
    pub(in crate::sim) default: Option<super::governor_production::GovernorSheet>,
}

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct CityGovernor {
    pub active: bool,
    pub settings: GovernorSettings,
}

/// The citizen orders of Civ III's City Governor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GovernorOrders {
    pub moods: bool,
    pub food: bool,
    pub production: bool,
    pub commerce: bool,
}

/// How much an emphasized output counts.
const EMPHASIS: i32 = 25;

impl GovernorOrders {
    /// The governor that carries these out; with none given, it stays idle.
    pub fn governor(self) -> CityGovernor {
        let mut settings = GovernorSettings::FOUNDING;
        if !self.moods {
            settings.celebration_weight = 0;
        }
        // Commerce is what ends up as gold and science.
        for (wanted, output) in [
            (self.food, 0),
            (self.production, 1),
            (self.commerce, 3),
            (self.commerce, 5),
        ] {
            if wanted {
                settings.weight[output] = EMPHASIS;
            }
        }
        CityGovernor {
            active: self != Self::default(),
            settings,
        }
    }
}

impl CityGovernor {
    /// The orders an active governor is carrying out.
    pub fn orders(self) -> GovernorOrders {
        let emphasized = |output: usize| self.active && self.settings.weight[output] == EMPHASIS;
        GovernorOrders {
            moods: self.active && self.settings.celebration_weight > 0,
            food: emphasized(0),
            production: emphasized(1),
            commerce: emphasized(3),
        }
    }
}

#[derive(serde::Serialize)]
struct GovernorReleased {}

impl trace::Payload for GovernorReleased {
    const KIND: &'static str = "cities.governor_released";
}

impl Simulation {
    pub fn governor_controls(&self, id: u32) -> bool {
        self.governors
            .cities
            .get(&id)
            .is_some_and(|state| state.active)
    }

    pub(in crate::sim) fn set_city_governor(&mut self, id: u32, state: CityGovernor) -> bool {
        if !state.settings.valid()
            || self
                .city_by_id(id)
                .is_none_or(|city| !self.is_viewer(city.owner))
        {
            return false;
        }
        self.governors.cities.insert(id, state);
        true
    }

    #[cfg(test)]
    pub(in crate::sim) fn city_governor_preview(&self, id: u32) -> Option<[i32; 6]> {
        let city = self
            .city_by_id(id)
            .filter(|city| self.is_viewer(city.owner))?;
        let state = self.governors.cities.get(&id).copied().unwrap_or_default();
        if state.active {
            return Some(self.city_manager_surplus(city, &self.city_forecast(city)));
        }
        let occupied = self
            .cities
            .iter()
            .filter(|other| other.id != id)
            .flat_map(|other| other.worked_tiles.iter().copied())
            .collect();
        let result = self.governor_assignment(city, &occupied, state.settings)?;
        Some(self.city_manager_surplus(&result, &self.city_forecast(&result)))
    }

    pub(in crate::sim) fn refresh_city_governors(&mut self) {
        if self.game_over.is_some()
            || !self.is_human_controlled(self.viewer())
            || !self.governors.cities.values().any(|state| state.active)
        {
            return;
        }
        let ids: Vec<_> = self
            .player_cities_ordered(HUMAN)
            .filter(|city| self.governor_controls(city.id))
            .map(|city| city.id)
            .collect();
        let mut occupied: std::collections::HashSet<_> = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied())
            .collect();
        for id in ids {
            let Some(index) = self.city_index_by_id(id) else {
                continue;
            };
            let city = &self.cities[index];
            for tile in &city.worked_tiles {
                occupied.remove(tile);
            }
            let settings = self.governors.cities[&id].settings;
            if let Some(result) = self.governor_assignment(city, &occupied, settings) {
                self.cities[index].worked_tiles = result.worked_tiles;
                self.cities[index].specialists = result.specialists;
            } else {
                self.governors.cities.get_mut(&id).unwrap().active = false;
                let name = city.name.clone();
                self.trace.emit(
                    self.turn,
                    || vec![trace::Entity::City(id), trace::Entity::Civilization(HUMAN)],
                    || GovernorReleased {},
                );
                self.add_event(format!("The governor could not meet the requirements for {name}. City returned to manual control."));
            }
            occupied.extend(self.cities[index].worked_tiles.iter().copied());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Resource, Terrain, UnitKind};
    use super::*;
    use crate::sim::{CityId, UnitId};

    #[test]
    fn human_founding_enables_governor_and_allows_releasing_control() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.flatten_terrain(Terrain::Grassland);
        let settler = game.spawn_unit(HUMAN, UnitKind::Settler, 12, 24);
        assert!(game.apply(Command::FoundCity(UnitId::new(settler))));
        let city_id = game.cities[0].id;
        let governor = game.city_manager_view(city_id).unwrap().governor;
        assert!(governor.active);
        assert_eq!(governor.settings, GovernorSettings::FOUNDING);
        assert!(game.city_governor_preview(city_id).unwrap()[0] >= 0);

        let (x, y) = game.cities[0].worked_tiles[0];
        assert!(!game.apply(Command::WorkCityTile {
            city_id: CityId::new(city_id),
            x,
            y
        }));
        assert!(game.apply(Command::SetCityGovernor {
            city_id: CityId::new(city_id),
            state: CityGovernor {
                active: false,
                ..governor
            },
        }));
        assert!(game.apply(Command::WorkCityTile {
            city_id: CityId::new(city_id),
            x,
            y
        }));
    }

    #[test]
    fn managing_moods_alone_is_the_founding_governor() {
        let orders = GovernorOrders {
            moods: true,
            ..Default::default()
        };
        let governor = orders.governor();
        assert!(governor.active);
        assert_eq!(governor.settings, GovernorSettings::FOUNDING);
    }

    #[test]
    fn no_orders_leave_the_city_to_its_player() {
        assert!(!GovernorOrders::default().governor().active);
        assert_eq!(CityGovernor::default().orders(), GovernorOrders::default());
    }

    #[test]
    fn each_emphasis_raises_its_own_outputs() {
        let weights = |food, production, commerce| {
            GovernorOrders {
                food,
                production,
                commerce,
                moods: false,
            }
            .governor()
            .settings
            .weight
        };
        assert_eq!(weights(true, false, false), [25, 5, 0, 4, 0, 4]);
        assert_eq!(weights(false, true, false), [10, 25, 0, 4, 0, 4]);
        assert_eq!(weights(false, false, true), [10, 5, 0, 25, 0, 25]);
    }

    #[test]
    fn orders_survive_the_trip_through_a_governor() {
        for bits in 0..16 {
            let orders = GovernorOrders {
                moods: bits & 1 != 0,
                food: bits & 2 != 0,
                production: bits & 4 != 0,
                commerce: bits & 8 != 0,
            };
            assert_eq!(orders.governor().orders(), orders);
            assert!(orders.governor().settings.valid());
        }
    }

    fn fixture() -> (Simulation, u32, (i32, i32)) {
        let mut game = Simulation::flat_world(Terrain::Plains);
        game.create_city(HUMAN, 12, 24);
        let city = &game.cities[0];
        let id = city.id;
        let tile = game
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .find(|&(x, y)| game.tile_can_support_worker(city, x, y))
            .unwrap();
        game.cities[0].worked_tiles = vec![tile];
        game.cities[0].specialists = [0; 3];
        (game, id, tile)
    }

    #[test]
    fn governor_prioritizes_science_and_releases_when_requirements_fail() {
        let (mut game, id, tile) = fixture();
        let mut settings = GovernorSettings {
            minimum: [-20; 6],
            weight: [0, 0, 0, 0, 0, 25],
            celebration_weight: 0,
            ..Default::default()
        };
        let initial = game.city_forecast(&game.cities[0]).science;
        let state = CityGovernor {
            active: true,
            settings,
        };
        assert!(game.apply(Command::SetCityGovernor {
            city_id: CityId::new(id),
            state
        }));
        assert!(game.governor_controls(id));
        assert!(game.city_forecast(&game.cities[0]).science > initial);
        assert_eq!(game.cities[0].specialists, [1, 0, 0]);
        assert!(!game.apply(Command::WorkCityTile {
            city_id: CityId::new(id),
            x: tile.0,
            y: tile.1
        }));
        assert!(!game.apply(Command::Specialist {
            city_id: CityId::new(id),
            index: 0,
            delta: -1
        }));

        settings.minimum[crate::sim::output_slot::SCIENCE] = 20;
        let state = CityGovernor {
            active: true,
            settings,
        };
        assert!(game.apply(Command::SetCityGovernor {
            city_id: CityId::new(id),
            state
        }));
        assert!(!game.governor_controls(id));
        assert_eq!(game.governors.cities[&id].settings, settings);
        assert_eq!(game.cities[0].specialists, [1, 0, 0]);
        assert!(game.apply(Command::WorkCityTile {
            city_id: CityId::new(id),
            x: tile.0,
            y: tile.1
        }));
    }

    #[test]
    fn governor_respects_neighbor_tiles_and_reacts_to_tile_changes() {
        let (mut game, id, _) = fixture();
        game.create_city(HUMAN, 14, 24);
        let shared = (13, 24);
        game.tile_mut(shared.0, shared.1).owner = Some(HUMAN);
        game.tile_mut(shared.0, shared.1).resource = Some(Resource::Wheat);
        game.cities[0].worked_tiles.clear();
        game.cities[0].specialists = [0, 0, 1];
        game.cities[1].worked_tiles = vec![shared];
        game.cities[1].specialists = [0; 3];
        let settings = GovernorSettings::PRESETS[1].1;
        let state = CityGovernor {
            active: true,
            settings,
        };
        assert!(game.apply(Command::SetCityGovernor {
            city_id: CityId::new(id),
            state
        }));
        assert!(game.governor_controls(id));
        assert!(!game.cities[0].worked_tiles.contains(&shared));
        assert_eq!(game.cities[1].worked_tiles, [shared]);

        assert!(game.apply(Command::WorkCityTile {
            city_id: game.cities[1].city_id(),
            x: shared.0,
            y: shared.1,
        }));
        assert!(game.cities[0].worked_tiles.contains(&shared));
    }

    /// The governor's own objective: the weighted sum of the city's real
    /// surplus, or `None` when the arrangement breaks a minimum or riots.
    /// It reads the full city forecast, so it checks the search's internal
    /// candidate evaluator rather than trusting it.
    fn governor_score(
        game: &Simulation,
        city: &super::super::City,
        settings: &GovernorSettings,
    ) -> Option<i64> {
        let forecast = game.city_forecast(city);
        if forecast.disorder {
            return None;
        }
        let surplus = game.city_manager_surplus(city, &forecast);
        if (0..6).any(|i| surplus[i] < settings.minimum[i]) {
            return None;
        }
        Some(
            (0..6)
                .map(|i| i64::from(surplus[i]) * i64::from(settings.weight[i]))
                .sum(),
        )
    }

    /// Every way to work up to `size` of `tiles` and make specialists of the
    /// remaining citizens; the best score among the arrangements that pass.
    fn brute_force_best(
        game: &Simulation,
        city: &super::super::City,
        tiles: &[(i32, i32)],
        settings: &GovernorSettings,
    ) -> Option<i64> {
        fn walk(
            game: &Simulation,
            city: &mut super::super::City,
            tiles: &[(i32, i32)],
            from: usize,
            settings: &GovernorSettings,
            best: &mut Option<i64>,
        ) {
            let idle = city.size - city.worked_tiles.len() as i32;
            for scientists in 0..=idle {
                for taxmen in 0..=idle - scientists {
                    city.specialists = [scientists, taxmen, idle - scientists - taxmen];
                    if let Some(score) = governor_score(game, city, settings) {
                        *best = Some(best.map_or(score, |b| b.max(score)));
                    }
                }
            }
            if idle == 0 {
                return;
            }
            for next in from..tiles.len() {
                city.worked_tiles.push(tiles[next]);
                walk(game, city, tiles, next + 1, settings, best);
                city.worked_tiles.pop();
            }
        }
        let mut candidate = city.clone();
        candidate.worked_tiles.clear();
        let mut best = None;
        walk(game, &mut candidate, tiles, 0, settings, &mut best);
        best
    }

    /// A city on a varied, deterministic patch of land with a few specials.
    fn varied_city(seed: u64, size: i32) -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        let terrains = [
            Terrain::Grassland,
            Terrain::Plains,
            Terrain::Hills,
            Terrain::Forest,
            Terrain::Desert,
            Terrain::Marsh,
            Terrain::Mountains,
            Terrain::Grassland,
        ];
        let mut state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        let around: Vec<_> = game
            .map_city_radius(&game.cities[0])
            .map(|(_, _, x, y)| (x, y))
            .collect();
        for (x, y) in around {
            let terrain = terrains[next() % terrains.len()];
            let tile = game.tile_mut(x, y);
            tile.terrain = terrain;
            tile.road = true;
            tile.owner = Some(HUMAN);
            tile.resource = match (terrain, next() % 6) {
                (Terrain::Grassland, 0) => Some(Resource::Wheat),
                (Terrain::Hills, 0) => Some(Resource::Coal),
                (Terrain::Forest, 0) => Some(Resource::Game),
                _ => None,
            };
        }
        game.players[HUMAN].government = super::super::Government::MONARCHY;
        game.cities[0].size = size;
        game.cities[0].buildings.extend([
            super::super::Building::TEMPLE,
            super::super::Building::COLOSSEUM,
        ]);
        game.cities[0].worked_tiles.clear();
        game.cities[0].specialists = [0; 3];
        game
    }

    /// Compare the governor with the brute-force best for one city; true
    /// when some arrangement was feasible. `occupied` tiles belong to
    /// neighbors, so neither side may work them.
    fn assert_governor_is_optimal(
        game: &Simulation,
        city: &super::super::City,
        occupied: &std::collections::HashSet<(i32, i32)>,
        governor: &GovernorSettings,
        oracle: &GovernorSettings,
        label: &str,
    ) -> bool {
        let tiles: Vec<_> = game
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|tile| {
                !occupied.contains(tile) && game.tile_can_support_worker(city, tile.0, tile.1)
            })
            .collect();
        let best = brute_force_best(game, city, &tiles, oracle);
        let chosen = game
            .governor_assignment(city, occupied, *governor)
            .and_then(|result| {
                assert!(
                    result
                        .worked_tiles
                        .iter()
                        .all(|tile| !occupied.contains(tile)),
                    "{label}: worked an occupied tile"
                );
                governor_score(game, &result, oracle)
            });
        assert_eq!(
            chosen, best,
            "{label}: the governor scored {chosen:?} but the best assignment scores {best:?}"
        );
        best.is_some()
    }

    /// The presets' minimums are demanding on poor land; the larger and
    /// crowded cases compare the weighted objective alone.
    fn without_minimums(
        settings: Vec<(&'static str, GovernorSettings)>,
    ) -> Vec<(&'static str, GovernorSettings)> {
        settings
            .into_iter()
            .map(|(name, mut preset)| {
                preset.minimum = [-20; 6];
                (name, preset)
            })
            .collect()
    }

    fn comparison_settings() -> Vec<(&'static str, GovernorSettings)> {
        let custom = GovernorSettings {
            minimum: [0, 1, 0, -20, 0, 0],
            weight: [3, 12, 0, 7, 0, 18],
            celebration_weight: 0,
            ..Default::default()
        };
        let mut settings: Vec<_> = GovernorSettings::PRESETS
            .iter()
            .map(|&(name, mut preset)| {
                // Celebration is a separate objective; compare on outputs.
                preset.celebration_weight = 0;
                (name, preset)
            })
            .collect();
        settings.push(("Custom", custom));
        settings
    }

    #[test]
    fn governor_matches_a_brute_force_search_for_the_best_assignment() {
        let (mut compared, mut feasible) = (0, 0);
        for seed in 0..6 {
            for size in [3, 4, 5] {
                let game = varied_city(seed, size);
                let city = game.cities[0].clone();
                for (name, preset) in comparison_settings() {
                    let label = format!("{name} at size {size}, seed {seed}");
                    feasible += usize::from(assert_governor_is_optimal(
                        &game,
                        &city,
                        &Default::default(),
                        &preset,
                        &preset,
                        &label,
                    ));
                    compared += 1;
                }
            }
        }
        // A vacuous pass, where nothing was ever feasible, proves nothing.
        assert!(
            feasible * 2 > compared,
            "only {feasible} of {compared} cases were feasible"
        );
    }

    #[test]
    fn governor_stays_optimal_in_larger_cities() {
        let (mut compared, mut feasible) = (0, 0);
        for (seed, size) in [(0, 6), (1, 6), (2, 7)] {
            let game = varied_city(seed, size);
            let city = game.cities[0].clone();
            for (name, preset) in without_minimums(comparison_settings())
                .into_iter()
                .filter(|(name, _)| ["Food", "Production", "Custom"].contains(name))
            {
                let label = format!("{name} at size {size}, seed {seed}");
                feasible += usize::from(assert_governor_is_optimal(
                    &game,
                    &city,
                    &Default::default(),
                    &preset,
                    &preset,
                    &label,
                ));
                compared += 1;
            }
        }
        assert!(
            feasible * 2 > compared,
            "only {feasible} of {compared} cases were feasible"
        );
    }

    #[test]
    fn governor_stays_optimal_when_neighbors_hold_tiles() {
        let (mut compared, mut feasible) = (0, 0);
        for seed in 0..4 {
            let game = varied_city(seed, 4);
            let city = game.cities[0].clone();
            let around: Vec<_> = game
                .map_city_radius(&city)
                .map(|(_, _, x, y)| (x, y))
                .collect();
            // Neighbors hold the tiles with the best food or most shields.
            let mut ranked = around.clone();
            ranked.sort_by_key(|&(x, y)| {
                let (food, shields, _) = game.city_tile_yields(&city, x, y, false, None);
                std::cmp::Reverse(food * 10 + shields)
            });
            for held in [3, 7] {
                let occupied: std::collections::HashSet<_> =
                    ranked.iter().copied().take(held).collect();
                for (name, preset) in without_minimums(comparison_settings()) {
                    let label = format!("{name}, seed {seed}, {held} tiles held");
                    feasible += usize::from(assert_governor_is_optimal(
                        &game, &city, &occupied, &preset, &preset, &label,
                    ));
                    compared += 1;
                }
            }
        }
        assert!(
            feasible * 2 > compared,
            "only {feasible} of {compared} cases were feasible"
        );
    }

    /// Fastest growth asks for the smallest food surplus that still grows
    /// the city as quickly as possible: derive it from the best food any
    /// arrangement could make, then compare against the brute force.
    #[test]
    fn fastest_growth_demands_the_fastest_reachable_growth() {
        let (mut compared, mut feasible) = (0, 0);
        for seed in 0..6 {
            for size in [3, 4] {
                let mut game = varied_city(seed, size);
                game.cities[0].food = 0;
                let city = game.cities[0].clone();
                let center_food = game.city_tile_yields(&city, city.x, city.y, true, None).0;
                let mut food: Vec<_> = game
                    .map_city_radius(&city)
                    .map(|(_, _, x, y)| (x, y))
                    .filter(|&(x, y)| game.tile_can_support_worker(&city, x, y))
                    .map(|(x, y)| game.city_tile_yields(&city, x, y, false, None).0)
                    .collect();
                food.sort_by_key(|&f| std::cmp::Reverse(f));
                let center = center_food - size * Simulation::citizen_food_cost();
                let maximum = center + food.iter().take(size as usize).sum::<i32>();
                let needed = Simulation::growth_box(size) - city.food;
                let required = if center <= 0 {
                    center
                } else {
                    let turns = (needed + maximum - 1) / maximum;
                    (needed + turns - 1) / turns
                };
                for (name, mut preset) in comparison_settings() {
                    let mut oracle = preset;
                    oracle.minimum[crate::sim::output_slot::FOOD] = required;
                    preset.fastest_growth = true;
                    let label = format!(
                        "{name} with fastest growth at size {size}, seed {seed} (needs +{required} food)"
                    );
                    feasible += usize::from(assert_governor_is_optimal(
                        &game,
                        &city,
                        &Default::default(),
                        &preset,
                        &oracle,
                        &label,
                    ));
                    compared += 1;
                }
            }
        }
        assert!(
            feasible * 2 > compared,
            "only {feasible} of {compared} cases were feasible"
        );
    }
}
