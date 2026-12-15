//! Genesis is its own baseline. Measure distributions rather than freezing exact tiles.
use super::*;

const SIZES: [MapSize; 5] = [
    MapSize::Tiny,
    MapSize::Small,
    MapSize::Standard,
    MapSize::Large,
    MapSize::Huge,
];
const FORMS: [Landform; 3] = [
    Landform::Pangaea,
    Landform::Continents,
    Landform::Archipelago,
];
const SEEDS: [u64; 33] = [
    1631989427, 1085067208, 1399636349, 252917091, 619285255, 430516360, 1179533047, 499656967,
    503350396, 739440564, 674901679, 1219215411, 421143222, 507731160, 757722281, 1665639843,
    148288871, 2008580523, 221177272, 419156100, 1519504337, 729842340, 881048186, 438675437,
    348218900, 1581758290, 174455281, 1016627324, 712119671, 198265345, 1126975582, 82173404,
    500234061,
];

#[derive(Default)]
struct Quality {
    rugged: f64,
    river: f64,
    contrast: f64,
    east_west: f64,
    uniform: f64,
    cramped: usize,
    capitals: usize,
    maps: usize,
}

fn deviation(shares: &[f64]) -> f64 {
    let n = shares.len() as f64;
    let avg = shares.iter().sum::<f64>() / n;
    (shares.iter().map(|x| (x - avg).powi(2)).sum::<f64>() / n).sqrt()
}

impl Quality {
    fn record(&mut self, map: &GeneratedMap) {
        let land = map.tiles.iter().filter(|t| !t.terrain.is_water()).count() as f64;
        let mut resources = Vec::new();
        let mut river = 0;
        let mut rugged = 0;
        for tile in &map.tiles {
            river += usize::from(tile.river);
            rugged += usize::from(matches!(tile.terrain, Terrain::Hills | Terrain::Mountains));
            if let Some(r) = tile
                .resource
                .filter(|r| r.is_strategic() && !resources.contains(r))
            {
                resources.push(r);
            }
        }
        assert_eq!(
            resources.len(),
            8,
            "seed {} on {:?} has {resources:?}",
            map.seed,
            map.map_wrap
        );
        self.maps += 1;
        self.rugged += rugged as f64 / land;
        self.river += river as f64 / land;
        let wrap = map.map_wrap;
        let mut worked = HashSet::new();
        for (slot, &start) in map.starts.iter().enumerate() {
            for &other in &map.starts[..slot] {
                assert!(
                    wrap.step_distance(start.0, start.1, other.0, other.1) >= 6,
                    "crowded capitals {start:?} {other:?}, seed {}",
                    map.seed
                );
            }
            for (_, _, x, y) in wrap.city_radius(start.0, start.1) {
                assert!(
                    worked.insert((x, y)),
                    "overlap at {x},{y}, seed {}",
                    map.seed
                );
            }
            let n = starts::expansion_room(map, start, start);
            assert!(n > 0, "no expansion site at {start:?}, seed {}", map.seed);
            self.cramped += usize::from(n < 3);
            self.capitals += 1;
        }
        self.regions(map);
    }

    fn regions(&mut self, map: &GeneratedMap) {
        // Five columns by nine staggered rows have roughly square extent.
        // Count the underlying soil even where a feature covers it.
        let w = map.map_wrap;
        let mut shares = Vec::new();
        let mut solid = 0;
        let mut bands = Vec::new();
        for y in (4..w.height() - 4).step_by(4) {
            let start = shares.len();
            for x in (0..w.width()).step_by(3) {
                let (mut land, mut dry, mut trees) = (0, 0, 0);
                for row in y - 4..=y + 4 {
                    for col in x - 2..=x + 2 {
                        let t = &map.tiles[w.index(col.rem_euclid(w.width()), row)];
                        if t.terrain.is_water() {
                            continue;
                        }
                        land += 1;
                        dry += i32::from(matches!(
                            t.base_terrain,
                            TerrainBase::Plains | TerrainBase::Desert
                        ));
                        trees += i32::from(matches!(t.terrain, Terrain::Forest | Terrain::Jungle));
                    }
                }
                if land >= 23 {
                    shares.push(f64::from(dry) / f64::from(land));
                    solid += usize::from(10 * dry > 9 * land || 10 * trees > 7 * land);
                }
            }
            // Compare areas at the same latitude separately so uniform
            // horizontal climate bands cannot pass on global contrast alone.
            if shares.len() > start + 1 {
                bands.push(deviation(&shares[start..]));
            }
        }
        if !bands.is_empty() {
            self.east_west += bands.iter().sum::<f64>() / bands.len() as f64;
        }
        assert!(
            !shares.is_empty(),
            "no majority-land samples for seed {}",
            map.seed
        );
        let n = shares.len() as f64;
        self.contrast += deviation(&shares);
        self.uniform += solid as f64 / n;
    }

    fn check(&self, size: MapSize, form: Landform) {
        let pct = 100. / self.maps as f64;
        let rugged = self.rugged * pct;
        let river = self.river * pct;
        let contrast = self.contrast * pct;
        let east_west = self.east_west * pct;
        let uniform = self.uniform * pct;
        let cramped = 100. * self.cramped as f64 / self.capitals as f64;
        let report = format!(
            "{size:?} {form:?} maps={} rugged={rugged:.2} river={river:.2} contrast={contrast:.2} east-west={east_west:.2} uniform={uniform:.2} cramped={cramped:.2}",
            self.maps
        );
        eprintln!("{report}");
        // Matched 33-seed means, in percentage points. The small smoke
        // sample needs more headroom than the full distribution check.
        let baseline = match (size, form) {
            (MapSize::Tiny, Landform::Pangaea) => [16.97, 17.26, 18.75, 10.37, 1.48],
            (MapSize::Tiny, Landform::Continents) => [17.01, 15.68, 15.42, 8.33, 1.26],
            (MapSize::Tiny, Landform::Archipelago) => [15.24, 10.11, 12.56, 6.46, 3.26],
            (MapSize::Small, Landform::Pangaea) => [15.81, 17.97, 23.33, 12.55, 3.20],
            (MapSize::Small, Landform::Continents) => [16.03, 14.94, 20.28, 11.14, 3.01],
            (MapSize::Small, Landform::Archipelago) => [14.28, 11.49, 16.31, 8.52, 3.60],
            (MapSize::Standard, Landform::Pangaea) => [15.74, 19.47, 26.20, 15.24, 5.65],
            (MapSize::Standard, Landform::Continents) => [16.11, 16.73, 23.64, 13.93, 5.25],
            (MapSize::Standard, Landform::Archipelago) => [14.12, 10.31, 19.18, 11.33, 4.87],
            (MapSize::Large, Landform::Pangaea) => [13.32, 21.22, 29.09, 16.70, 9.55],
            (MapSize::Large, Landform::Continents) => [13.49, 19.40, 26.74, 15.75, 8.23],
            (MapSize::Large, Landform::Archipelago) => [12.02, 10.39, 23.70, 14.22, 7.46],
            (MapSize::Huge, Landform::Pangaea) => [11.45, 22.36, 31.13, 18.51, 13.28],
            (MapSize::Huge, Landform::Continents) => [11.81, 21.46, 29.65, 17.83, 11.95],
            (MapSize::Huge, Landform::Archipelago) => [10.11, 12.58, 26.49, 16.41, 10.78],
            (MapSize::Custom(..), _) => unreachable!("preset panel only"),
        };
        let [dr, df, dc, de, du] = if self.maps == SEEDS.len() {
            [1.5, 2., 2., 1.5, 2.]
        } else {
            [3., 4., 4., 3., 4.]
        };
        assert!(
            (rugged - baseline[0]).abs() <= dr
                && (river - baseline[1]).abs() <= df
                && (contrast - baseline[2]).abs() <= dc
                && (east_west - baseline[3]).abs() <= de
                && uniform <= baseline[4] + du
                && cramped <= 5.,
            "{report}"
        );
    }
}

fn sweep(seeds: &[u64]) {
    for size in SIZES {
        for landform in FORMS {
            let mut quality = Quality::default();
            for (i, &seed) in seeds.iter().enumerate() {
                let mut settings = WorldSettings {
                    landform,
                    ..WorldSettings::default()
                };
                if i >= 24 {
                    // Cross all nine age/water combinations, retaining the
                    // original 360 worlds for comparisons with earlier runs.
                    let row = (i - 24) / 3;
                    let col = (i - 24) % 3;
                    settings.age =
                        [WorldAge::Billion3, WorldAge::Billion4, WorldAge::Billion5][row];
                    settings.ocean_coverage = [
                        OceanCoverage::Percent60,
                        OceanCoverage::Percent70,
                        OceanCoverage::Percent80,
                    ][col];
                    settings.climate =
                        [Climate::Normal, Climate::Arid, Climate::Wet][(row + col) % 3];
                    settings.temperature =
                        [Temperature::Cool, Temperature::Warm, Temperature::Temperate]
                            [(2 * row + col) % 3];
                } else if i >= 12 {
                    settings.climate = [Climate::Normal, Climate::Wet, Climate::Arid][i % 3];
                    settings.temperature = [Temperature::Warm, Temperature::Cool][i / 3 % 2];
                    settings.ocean_coverage =
                        [OceanCoverage::Percent60, OceanCoverage::Percent80][i % 2];
                    settings.age = [WorldAge::Billion3, WorldAge::Billion5][i % 2];
                }
                let map = world(seed, size, settings);
                validate(&map, size, settings);
                assert_eq!(miss(&map, settings), 0, "seed {seed} {size:?} {landform:?}");
                quality.record(&map);
            }
            quality.check(size, landform);
        }
    }
}

#[test]
fn genesis_quality_sample() {
    sweep(&SEEDS[..3]);
}

#[test]
#[ignore = "495 matched maps across all presets"]
fn genesis_quality_sweep() {
    sweep(&SEEDS);
}

#[test]
fn regional_drying_leaves_open_land_on_the_northern_peninsula() {
    let settings = WorldSettings {
        landform: Landform::Archipelago,
        ..WorldSettings::default()
    };
    let map = world(619_285_255, MapSize::Huge, settings);
    // Center (7, 62). The local model produced 23 desert tiles here, and
    // untapered regional drying nearly doubled that to 44.
    let mut desert = 0;
    let mut land = 0;
    for y in 54..=70 {
        for x in 3..=11 {
            let t = map.tiles[map.map_wrap.index(x, y)].terrain;
            land += usize::from(!t.is_water());
            desert += usize::from(t == Terrain::Desert);
        }
    }
    assert!(
        land > 0 && desert * 4 < land,
        "{desert} desert tiles on {land} land tiles"
    );
}

#[test]
fn tiny_old_world_recovery() {
    use Climate::*;
    use Landform::*;
    use Temperature::*;
    for (seed, landform, climate, temperature) in [
        (22_456_096, Continents, Normal, Cool),
        (22_456_928, Pangaea, Wet, Cool),
        (22_456_281, Archipelago, Wet, Cool),
        (22_456_074, Archipelago, Wet, Temperate),
        (22_456_121, Pangaea, Arid, Cool),
        (22_456_686, Archipelago, Wet, Cool),
        (22_456_434, Archipelago, Wet, Warm),
    ] {
        let settings = WorldSettings {
            landform,
            climate,
            temperature,
            ocean_coverage: OceanCoverage::Percent80,
            age: WorldAge::Billion5,
        };
        let map = world(seed, MapSize::Tiny, settings);
        validate(&map, MapSize::Tiny, settings);
        Quality::default().record(&map);
    }
}
