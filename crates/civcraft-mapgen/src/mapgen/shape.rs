use super::Landform;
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
