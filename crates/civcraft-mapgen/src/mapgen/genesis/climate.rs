//! Latitude, atmospheric transport and precipitation. Elevation is expressed
//! as a fraction of the available relief above sea level (water <= 0).

use super::super::{Climate, MapWrap, Temperature, WorldSettings};
use super::geology::Rock;

pub(super) struct Weather {
    pub temperature: Vec<i32>,
    pub rain: Vec<f32>,
    pub polar: Vec<bool>,
}

/// Air masses circle each latitude band. Spin up for one turn of the globe
/// before recording rain, starting at a water source when possible.
fn wind(row: &[f32], eastward: bool, rainfall: &mut [f32]) {
    let n = row.len();
    let start = row.iter().position(|&z| z <= 0.).unwrap_or(0);
    let at = |k: usize| {
        if eastward {
            (start + k) % n
        } else {
            (start + n - k % n) % n
        }
    };
    let mut moisture = 0.7;
    let mut last = 0.;
    for k in 0..2 * n {
        let i = at(k);
        let z = row[i].max(0.);
        if z == 0. {
            moisture += (1. - moisture) * 0.55;
        } else {
            let uplift = (z - last).max(0.);
            let fraction = (0.065 + 0.84 * uplift).min(0.6);
            let precipitation = moisture * fraction;
            if k >= n {
                rainfall[i] = precipitation / 0.065;
            }
            // Some evapotranspiration returns local moisture to the wind.
            moisture = moisture - precipitation + 0.015;
        }
        last = z;
    }
}

pub(super) fn simulate(
    wrap: MapWrap,
    settings: WorldSettings,
    rock: &[Rock],
    elevation: &[f32],
) -> Weather {
    let heat = match settings.temperature {
        Temperature::Cool => -0.13,
        Temperature::Temperate => 0.,
        Temperature::Warm => 0.13,
    };
    let moisture = match settings.climate {
        Climate::Arid => 0.72,
        Climate::Normal => 1.,
        Climate::Wet => 1.28,
    };
    let w = wrap.width() as usize;
    // Count the polar fringe from the first land in each hemisphere.
    // A wide polar ocean should not consume the whole tundra budget.
    let height = wrap.height() as usize;
    let north = elevation.iter().position(|&z| z > 0.).map_or(0, |i| i / w);
    let south = elevation
        .iter()
        .rposition(|&z| z > 0.)
        .map_or(height - 1, |i| i / w);
    let mut rain = vec![0.; elevation.len()];
    let mut polar = vec![false; elevation.len()];
    let mut temperature = vec![0; elevation.len()];
    for (y, row) in elevation.chunks_exact(w).enumerate() {
        let latitude = ((y as f32 + 0.5) * 2. / wrap.height() as f32 - 1.).abs();
        let depth = if y * 2 < height {
            y.saturating_sub(north)
        } else {
            south.saturating_sub(y)
        } as f32
            / height as f32;
        let from_west = (0.32..0.7).contains(&latitude);
        wind(row, from_west, &mut rain[y * w..(y + 1) * w]);
        for (x, &z) in row.iter().enumerate() {
            let i = y * w + x;
            let anomaly = rock[i].variation;
            let lat = (latitude + anomaly * 0.061).abs().min(1.);
            // Keep the boundary irregular, but never let an isolated
            // high peak or a low-latitude island create inland tundra.
            // On large, cool worlds keep the polar strip narrower than
            // a full two-step neighborhood, even across a flat continent.
            let fringe = (0.033 - heat * 0.12 + anomaly * 0.018)
                .min((6.0 + 1.5 * anomaly).clamp(4., 7.) / height as f32);
            polar[i] = latitude >= 0.70 && depth <= fringe;
            let warmth = 0.95 - lat * lat * 1.18 - lat * 0.21 + heat - z.max(0.) * 0.42;
            temperature[i] = (warmth.clamp(0., 1.) * 1000.) as i32;
            if z <= 0. {
                continue;
            }
            // Outside the polar fringe, cold land can sustain woodland and
            // meet the start-site temperature floor. It remains below the
            // threshold for hills and all but the tallest peaks.
            if !polar[i] {
                temperature[i] = temperature[i].max(180);
            }
            // Equatorial convergence, dry subtropics, temperate storm tracks.
            let equatorial = (1. - lat * 4.).max(0.);
            let subtropical = (1. - (lat - 0.33).abs() * 5.).max(0.);
            let circulation = 1. + 0.43 * equatorial - 0.44 * subtropical;
            let local = 1.02 + 0.21 * anomaly;
            rain[i] = moisture * circulation * local * (0.41 + 0.59 * rain[i].min(2.4));
        }
    }
    Weather {
        temperature,
        rain,
        polar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cool_huge_continent_keeps_a_narrow_polar_fringe() {
        let wrap = MapWrap::with_dimensions(160, 160).unwrap();
        let rock = vec![
            Rock {
                height: 0.,
                uplift: 0.,
                ridges: 0.,
                volcanic: 0.,
                variation: 0.5
            };
            wrap.tile_count()
        ];
        let settings = WorldSettings {
            temperature: Temperature::Cool,
            ..WorldSettings::default()
        };
        let weather = simulate(wrap, settings, &rock, &vec![0.1; wrap.tile_count()]);
        for y in [0, 159] {
            assert!(weather.polar[wrap.index(0, y)]);
        }
        for y in 8..152 {
            assert!(!weather.polar[wrap.index(0, y)]);
        }
    }

    #[test]
    fn tundra_tracks_both_land_extremes_and_spares_cold_inland_peaks() {
        let wrap = MapWrap::with_dimensions(100, 100).unwrap();
        let rock = vec![
            Rock {
                height: 0.,
                uplift: 0.,
                ridges: 0.,
                volcanic: 0.,
                variation: 0.
            };
            wrap.tile_count()
        ];
        let mut elevation = vec![-0.1; wrap.tile_count()];
        for y in 8..=93 {
            elevation[wrap.index(50, y)] = 0.1;
        }
        elevation[wrap.index(50, 20)] = 1.;
        let weather = simulate(wrap, WorldSettings::default(), &rock, &elevation);
        for y in [8, 93] {
            let i = wrap.index(50, y);
            assert!(weather.polar[i] && weather.temperature[i] < 285);
        }
        for y in [13, 20, 88] {
            let i = wrap.index(50, y);
            assert!(!weather.polar[i]);
            assert!(weather.temperature[i] >= super::super::super::COLD);
        }
    }

    #[test]
    fn reversing_wind_reverses_a_rain_shadow_across_the_seam() {
        let ridge = [0.9, 0.3, 0.1, 0., 0., 0., 0.1, 0.3];
        let mut rain = [0.; 8];
        wind(&ridge, true, &mut rain);
        assert!(rain[7] > rain[1] * 2.);
        wind(&ridge, false, &mut rain);
        assert!(rain[1] > rain[7] * 2.);
    }
}
