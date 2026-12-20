#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct OceanDepthSettings {
    pub lake_unsafe_coast: bool,
    pub ocean_unsafe_coast: bool,
    pub deep_ocean_unsafe_coast: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct HutPlacementSettings {
    pub land_only: bool,
    pub minimum_latitude: i32,
    pub maximum_latitude: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct MapGenerationSettings {
    /// Chance per thousand eligible, unreserved sites.
    pub specials_per_thousand: i32,
    /// Village placement attempts per thousand map tiles (Conquests `0x601fd0`
    /// uses `tile_count / 32`, ~31.25 per thousand, where water, resources and
    /// spacing collisions consume attempts).
    pub huts_per_thousand: i32,
    /// Terrain parameter controlling ocean-resource eligibility.
    pub ocean_resources: bool,
    pub hut_placement: HutPlacementSettings,
    pub ocean_depths: OceanDepthSettings,
}

pub fn default_map_generation_settings() -> MapGenerationSettings {
    MapGenerationSettings {
        specials_per_thousand: 250,
        huts_per_thousand: 31,
        ocean_resources: false,
        hut_placement: HutPlacementSettings {
            land_only: true,
            minimum_latitude: -980,
            maximum_latitude: 980,
        },
        ocean_depths: OceanDepthSettings {
            lake_unsafe_coast: false,
            ocean_unsafe_coast: true,
            deep_ocean_unsafe_coast: true,
        },
    }
}
