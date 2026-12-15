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
    /// Freeciv server `specials` setting, parts per thousand.
    pub specials_per_thousand: i32,
    /// Freeciv server `huts` setting, huts per thousand tiles.
    pub huts_per_thousand: i32,
    /// Terrain parameter controlling ocean-resource eligibility.
    pub ocean_resources: bool,
    pub hut_placement: HutPlacementSettings,
    pub ocean_depths: OceanDepthSettings,
}

/// Map-generation properties attached to one non-ocean terrain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainMapgenProperties {
    pub rule_name: String,
    pub starter: bool,
    pub unsafe_coast: bool,
    pub food: i32,
    pub shield: i32,
    pub trade: i32,
    pub road_trade_incr_pct: i32,
    pub road_time: i32,
    pub irrigation_food_incr: i32,
    pub irrigation_time: i32,
    pub mining_shield_incr: i32,
    pub mining_time: i32,
}

/// Output modifiers used while evaluating start sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartPositionScoringSettings {
    pub road_trade_increment: i32,
    pub irrigation_percent: i32,
    pub desert_river_irrigation_percent: i32,
    pub mining_percent: i32,
}

pub fn default_map_generation_settings() -> MapGenerationSettings {
    MapGenerationSettings {
        specials_per_thousand: 250,
        huts_per_thousand: 15,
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

pub fn default_start_position_scoring_settings() -> StartPositionScoringSettings {
    StartPositionScoringSettings {
        road_trade_increment: 1,
        irrigation_percent: 100,
        desert_river_irrigation_percent: 100,
        mining_percent: 100,
    }
}

pub fn default_terrain_mapgen_properties() -> Vec<TerrainMapgenProperties> {
    vec![
        TerrainMapgenProperties {
            rule_name: "Inaccessible".into(),
            starter: false,
            unsafe_coast: true,
            food: 0,
            shield: 0,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 0,
            irrigation_food_incr: 0,
            irrigation_time: 0,
            mining_shield_incr: 0,
            mining_time: 0,
        },
        TerrainMapgenProperties {
            rule_name: "Glacier".into(),
            starter: false,
            unsafe_coast: false,
            food: 0,
            shield: 0,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 4,
            irrigation_food_incr: 0,
            irrigation_time: 0,
            mining_shield_incr: 1,
            mining_time: 10,
        },
        TerrainMapgenProperties {
            rule_name: "Desert".into(),
            starter: false,
            unsafe_coast: false,
            food: 0,
            shield: 1,
            trade: 0,
            road_trade_incr_pct: 100,
            road_time: 2,
            irrigation_food_incr: 1,
            irrigation_time: 5,
            mining_shield_incr: 1,
            mining_time: 5,
        },
        TerrainMapgenProperties {
            rule_name: "Forest".into(),
            starter: true,
            unsafe_coast: false,
            food: 1,
            shield: 2,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 4,
            irrigation_food_incr: 0,
            irrigation_time: 0,
            mining_shield_incr: 0,
            mining_time: 0,
        },
        TerrainMapgenProperties {
            rule_name: "Grassland".into(),
            starter: true,
            unsafe_coast: false,
            food: 2,
            shield: 0,
            trade: 0,
            road_trade_incr_pct: 100,
            road_time: 2,
            irrigation_food_incr: 1,
            irrigation_time: 5,
            mining_shield_incr: 0,
            mining_time: 0,
        },
        TerrainMapgenProperties {
            rule_name: "Hills".into(),
            starter: true,
            unsafe_coast: false,
            food: 1,
            shield: 1,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 4,
            irrigation_food_incr: 1,
            irrigation_time: 10,
            mining_shield_incr: 2,
            mining_time: 10,
        },
        TerrainMapgenProperties {
            rule_name: "Jungle".into(),
            starter: false,
            unsafe_coast: false,
            food: 1,
            shield: 1,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 4,
            irrigation_food_incr: 0,
            irrigation_time: 0,
            mining_shield_incr: 0,
            mining_time: 0,
        },
        TerrainMapgenProperties {
            rule_name: "Mountains".into(),
            starter: false,
            unsafe_coast: false,
            food: 0,
            shield: 1,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 6,
            irrigation_food_incr: 0,
            irrigation_time: 0,
            mining_shield_incr: 2,
            mining_time: 10,
        },
        TerrainMapgenProperties {
            rule_name: "Plains".into(),
            starter: true,
            unsafe_coast: false,
            food: 1,
            shield: 1,
            trade: 0,
            road_trade_incr_pct: 100,
            road_time: 2,
            irrigation_food_incr: 1,
            irrigation_time: 5,
            mining_shield_incr: 0,
            mining_time: 0,
        },
        TerrainMapgenProperties {
            rule_name: "Swamp".into(),
            starter: false,
            unsafe_coast: false,
            food: 1,
            shield: 0,
            trade: 0,
            road_trade_incr_pct: 0,
            road_time: 4,
            irrigation_food_incr: 1,
            irrigation_time: 5,
            mining_shield_incr: 0,
            mining_time: 0,
        },
        TerrainMapgenProperties {
            rule_name: "Tundra".into(),
            starter: false,
            unsafe_coast: false,
            food: 1,
            shield: 0,
            trade: 0,
            road_trade_incr_pct: 100,
            road_time: 2,
            irrigation_food_incr: 0,
            irrigation_time: 0,
            mining_shield_incr: 1,
            mining_time: 5,
        },
    ]
}
