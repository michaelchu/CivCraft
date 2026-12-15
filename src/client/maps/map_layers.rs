//! Ordered Civ III map-painter passes, shared by the world and city work map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum MapLayer {
    Blend,
    Deltas,
    Terrain,
    Water,
    Roads,
    Special1,
    /// Airfields, then craters, then pollution.
    Contamination,
    Resources,
    Grid,
    City,
    Special2,
}
/// Borders lie under roads and buildings, and resource icons over pollution,
/// as in Civ III Conquests.
pub(in crate::client) const MAP_LAYERS: [MapLayer; 11] = [
    MapLayer::Blend,
    MapLayer::Deltas,
    MapLayer::Terrain,
    MapLayer::Water,
    MapLayer::Grid,
    MapLayer::Roads,
    MapLayer::Special1,
    MapLayer::Contamination,
    MapLayer::Resources,
    MapLayer::City,
    MapLayer::Special2,
];
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn water_roads_city_and_pollution_order_is_explicit() {
        let index = |layer| MAP_LAYERS.iter().position(|&l| l == layer).unwrap();
        assert!(index(MapLayer::Blend) < index(MapLayer::Deltas));
        assert!(index(MapLayer::Deltas) < index(MapLayer::Terrain));
        assert!(index(MapLayer::Terrain) < index(MapLayer::Water));
        assert!(index(MapLayer::Water) < index(MapLayer::Grid));
        assert!(index(MapLayer::Grid) < index(MapLayer::Roads));
        assert!(index(MapLayer::Roads) < index(MapLayer::Special1));
        assert!(index(MapLayer::Special1) < index(MapLayer::Contamination));
        assert!(index(MapLayer::Contamination) < index(MapLayer::Resources));
        assert!(index(MapLayer::Resources) < index(MapLayer::City));
        assert!(index(MapLayer::City) < index(MapLayer::Special2));
    }
}
