//! Checks that a candidate landmass has the shape of the chosen [`Landform`].
//!
//! The idea of rejecting and rerolling comes from OpenCiv3's map generator.
//! The thresholds are CivCraft's own: OpenCiv3's Continents and Archipelago
//! limits are rarely or never met by CivCraft's landmass fields.

use super::landmass::{HeightField, Landmass};
use super::terrain::find_sea_level;
use super::{Generator, Landform, MapRng, Terrain};

/// Landmass candidates tried before settling for the closest one.
const SHAPE_CANDIDATES: u64 = 16;
/// Seed step between candidates, distinct from the generators' retry offsets.
const SHAPE_SEED_STEP: u64 = 0x5348_4150;

/// How far, in percentage points of all land rounded up, the masses are from
/// `landform`. Zero means the shape fits. `sizes` is ordered largest first.
pub(super) fn shortfall(landform: Landform, sizes: &[usize]) -> usize {
    let land = sizes.iter().sum::<usize>().max(1);
    let scaled = |index: usize| sizes.get(index).map_or(0, |size| size * 100);
    // Tile counts are compared before dividing, so no fraction is lost.
    let over = |index, limit: usize| scaled(index).saturating_sub(limit * land).div_ceil(land);
    let under = |index, limit: usize| (limit * land).saturating_sub(scaled(index)).div_ceil(land);
    match landform {
        // One mass dominates.
        Landform::Pangaea => under(0, 80),
        // No mass swallows the rest, and there is a real second continent.
        Landform::Continents => over(0, 70) + under(1, 15),
        // Even the largest island holds only a modest part of the land.
        Landform::Archipelago => over(0, 35),
    }
}

impl Generator {
    fn landmass_shortfall(&self, landform: Landform, field: &HeightField) -> usize {
        let sea_level = field
            .land_mask
            .is_none()
            .then(|| find_sea_level(field.water_heights(), field.ocean_coverage));
        let terrain: Vec<_> = (0..self.wrap.tile_count())
            .map(|tile| {
                let land = match (&field.land_mask, sea_level) {
                    (Some(mask), _) => mask[tile],
                    (None, Some(level)) => field.water_heights()[tile] > level,
                    (None, None) => unreachable!("one source of land is always present"),
                };
                // The polar cap is turned into ocean after generation.
                if land && !self.is_polar_cap_tile(tile) {
                    Terrain::Grassland
                } else {
                    Terrain::Ocean
                }
            })
            .collect();
        let mut sizes: Vec<_> = self
            .components(&terrain, false)
            .iter()
            .map(Vec::len)
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        shortfall(landform, &sizes)
    }

    /// Rerolls the landmass until it has the chosen shape, returning the field
    /// and the map stream to continue from. The first candidate uses
    /// `water_seed` itself, so maps that already fit are unchanged.
    pub(super) fn shaped_height_field(
        &self,
        landmass: &impl Landmass,
        water_seed: u64,
    ) -> (HeightField, MapRng) {
        let Some(landform) = landmass.landform() else {
            let mut rng = MapRng::new(water_seed);
            let field = landmass.height_field(self, water_seed, &mut rng);
            return (field, rng);
        };
        let mut best = None;
        for candidate in 0..SHAPE_CANDIDATES {
            let seed = water_seed.wrapping_add(SHAPE_SEED_STEP.wrapping_mul(candidate));
            let mut rng = MapRng::new(seed);
            let field = landmass.height_field(self, seed, &mut rng);
            let miss = self.landmass_shortfall(landform, &field);
            if miss == 0 {
                return (field, rng);
            }
            if best.as_ref().is_none_or(|(least, _, _)| miss < *least) {
                best = Some((miss, field, rng));
            }
        }
        let (_, field, rng) = best.expect("at least one candidate is generated");
        (field, rng)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortfall_measures_distance_from_each_landform() {
        assert_eq!(shortfall(Landform::Pangaea, &[80, 20]), 0);
        assert_eq!(shortfall(Landform::Pangaea, &[60, 40]), 20);
        assert_eq!(shortfall(Landform::Continents, &[70, 15, 15]), 0);
        assert_eq!(shortfall(Landform::Continents, &[90, 10]), 25);
        assert_eq!(shortfall(Landform::Archipelago, &[35, 35, 30]), 0);
        assert_eq!(shortfall(Landform::Archipelago, &[55, 45]), 20);
    }

    #[test]
    fn a_fraction_of_a_point_past_a_limit_is_a_miss() {
        assert_eq!(shortfall(Landform::Archipelago, &[359, 350, 291]), 1);
        assert_eq!(shortfall(Landform::Continents, &[709, 160, 131]), 1);
        assert_eq!(shortfall(Landform::Continents, &[700, 150, 150]), 0);
        assert_eq!(shortfall(Landform::Continents, &[700, 149, 149, 2]), 1);
        assert_eq!(shortfall(Landform::Pangaea, &[799, 201]), 1);
    }
}
