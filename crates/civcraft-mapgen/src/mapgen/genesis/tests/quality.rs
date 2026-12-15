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
const SEEDS: [u64; 24] = [
    1631989427, 1085067208, 1399636349, 252917091, 619285255, 430516360, 1179533047, 499656967,
    503350396, 739440564, 674901679, 1219215411, 421143222, 507731160, 757722281, 1665639843,
    148288871, 2008580523, 221177272, 419156100, 1519504337, 729842340, 881048186, 438675437,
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
        for &start in &map.starts {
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

    fn check(&self, size: MapSize) {
        let pct = 100. / self.maps as f64;
        let rugged = self.rugged * pct;
        let river = self.river * pct;
        let contrast = self.contrast * pct;
        let east_west = self.east_west * pct;
        let uniform = self.uniform * pct;
        let cramped = 100. * self.cramped as f64 / self.capitals as f64;
        let report = format!(
            "{size:?} maps={} rugged={rugged:.2} river={river:.2} contrast={contrast:.2} east-west={east_west:.2} uniform={uniform:.2} cramped={cramped:.2}",
            self.maps
        );
        eprintln!("{report}");
        // Tiny worlds have fewer full regions and less variation between them.
        let min_contrast = match size {
            MapSize::Tiny => 10.,
            MapSize::Small => 14.,
            _ => 18.,
        };
        assert!(
            (8.0..=22.0).contains(&rugged)
                && (9.0..=26.0).contains(&river)
                && (min_contrast..=36.0).contains(&contrast)
                && east_west >= min_contrast * 0.55
                && uniform <= 18.
                && cramped <= 5.,
            "{report}"
        );
    }
}

fn sweep(seeds: &[u64]) {
    for size in SIZES {
        let mut quality = Quality::default();
        for (i, &seed) in seeds.iter().enumerate() {
            for landform in FORMS {
                let mut settings = WorldSettings {
                    landform,
                    ..WorldSettings::default()
                };
                if i >= 12 {
                    settings.climate = [Climate::Normal, Climate::Wet, Climate::Arid][i % 3];
                    settings.temperature = [Temperature::Warm, Temperature::Cool][i / 3 % 2];
                    settings.ocean_coverage =
                        [OceanCoverage::Percent60, OceanCoverage::Percent80][i % 2];
                    settings.age = [WorldAge::Billion3, WorldAge::Billion5][i % 2];
                }
                let map = world(seed, size, settings);
                validate(&map, size, settings);
                quality.record(&map);
            }
        }
        quality.check(size);
    }
}

#[test]
fn genesis_quality_sample() {
    sweep(&SEEDS[..3]);
}

#[test]
#[ignore = "360 matched maps across all presets"]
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
