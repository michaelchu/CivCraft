//! Static terrain, road, and climate rules catalog.

use crate::world::{Resource, Terrain};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainYields {
    pub base: [i32; 3],
    pub road_percent: [i32; 3],
    pub irrigation: i32,
    pub mining: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoadYields {
    pub increment: [i32; 3],
    pub constant: [i32; 3],
    pub bonus: [i32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainSpec {
    pub rule_name: &'static str,
    pub oceanic: bool,
    pub movement_cost: i32,
    pub defense_bonus: i32,
    pub yields: TerrainYields,
    pub base_time: i32,
    pub road_time: i32,
    pub irrigation_time: i32,
    pub mining_time: i32,
    pub cultivate_time: i32,
    pub plant_time: i32,
    pub transform_time: i32,
    pub cultivate_result: Option<&'static str>,
    pub plant_result: Option<&'static str>,
    pub transform_result: Option<&'static str>,
    pub warmer_wetter_result: Option<&'static str>,
    pub warmer_drier_result: Option<&'static str>,
    pub cooler_wetter_result: Option<&'static str>,
    pub cooler_drier_result: Option<&'static str>,
    pub native_to: &'static [&'static str],
    pub flags: &'static [&'static str],
}

impl TerrainSpec {
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags
            .iter()
            .any(|entry| entry.eq_ignore_ascii_case(flag))
    }

    pub fn class_name(&self) -> &'static str {
        if self.oceanic { "Oceanic" } else { "Land" }
    }

    /// The impassable filler terrain, which has no works or extras.
    pub fn is_inaccessible(&self) -> bool {
        self.rule_name == "Inaccessible"
    }

    pub fn pillage_time(&self) -> i32 {
        if self.is_inaccessible() { 0 } else { 1 }
    }

    pub fn extra_removal_time(&self, extra_rule_name: &str) -> i32 {
        if !self.is_inaccessible()
            && (extra_rule_name.eq_ignore_ascii_case("Pollution")
                || extra_rule_name.eq_ignore_ascii_case("Fallout"))
        {
            3
        } else {
            0
        }
    }
}

pub const OCEAN_RECLAIM_REQUIREMENT: i32 = 30;
pub const LAND_CHANNEL_REQUIREMENT: i32 = 10;
pub const THAW_REQUIREMENT: i32 = 0;
pub const FREEZE_REQUIREMENT: i32 = 0;

pub const TERRAIN_SPECS: &[TerrainSpec] = &[
    TerrainSpec {
        rule_name: "Inaccessible",
        oceanic: false,
        movement_cost: 0,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [0, 0, 0],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 0,
        },
        base_time: 0,
        road_time: 0,
        irrigation_time: 0,
        mining_time: 0,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 0,
        cultivate_result: None,
        plant_result: None,
        transform_result: None,
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: None,
        native_to: &[],
        flags: &[
            "NotGenerated",
            "NoPollution",
            "NoCities",
            "UnsafeCoast",
            "Frozen",
        ],
    },
    TerrainSpec {
        rule_name: "Lake",
        oceanic: true,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [2, 0, 2],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 0,
        },
        base_time: 1,
        road_time: 0,
        irrigation_time: 0,
        mining_time: 0,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 36,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Grassland"),
        warmer_wetter_result: Some("Swamp"),
        warmer_drier_result: None,
        cooler_wetter_result: Some("Glacier"),
        cooler_drier_result: None,
        native_to: &["Sea", "Air", "Missile", "Helicopter", "Trireme"],
        flags: &[
            "NoCities",
            "NoBarbs",
            "NoPollution",
            "FreshWater",
            "NoZoc",
            "NoFortify",
        ],
    },
    TerrainSpec {
        rule_name: "Ocean",
        oceanic: true,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [1, 0, 2],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 0,
        },
        base_time: 1,
        road_time: 0,
        irrigation_time: 0,
        mining_time: 0,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 36,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Grassland"),
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: Some("Glacier"),
        cooler_drier_result: None,
        native_to: &["Sea", "Air", "Missile", "Helicopter", "Trireme"],
        flags: &["NoCities", "UnsafeCoast", "NoZoc", "NoFortify", "Sea"],
    },
    TerrainSpec {
        rule_name: "Deep Ocean",
        oceanic: true,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [1, 0, 2],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 0,
        },
        base_time: 1,
        road_time: 0,
        irrigation_time: 0,
        mining_time: 10,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 0,
        cultivate_result: None,
        plant_result: None,
        transform_result: None,
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: None,
        native_to: &["Sea", "Air", "Missile", "Helicopter"],
        flags: &[
            "NoCities",
            "NoPollution",
            "UnsafeCoast",
            "NoZoc",
            "NoFortify",
            "Sea",
        ],
    },
    TerrainSpec {
        rule_name: "Glacier",
        oceanic: false,
        movement_cost: 2,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [0, 0, 0],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 1,
        },
        base_time: 2,
        road_time: 4,
        irrigation_time: 0,
        mining_time: 10,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Lake"),
        warmer_wetter_result: Some("Lake"),
        warmer_drier_result: Some("Tundra"),
        cooler_wetter_result: None,
        cooler_drier_result: None,
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["NoBarbs", "NoCities", "CanHaveRiver", "Oil", "Frozen"],
    },
    TerrainSpec {
        rule_name: "Desert",
        oceanic: false,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [0, 1, 0],
            road_percent: [0, 0, 100],
            irrigation: 1,
            mining: 1,
        },
        base_time: 1,
        road_time: 2,
        irrigation_time: 5,
        mining_time: 5,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Plains"),
        warmer_wetter_result: Some("Swamp"),
        warmer_drier_result: None,
        cooler_wetter_result: Some("Tundra"),
        cooler_drier_result: Some("Tundra"),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["CanHaveRiver", "Oil"],
    },
    TerrainSpec {
        rule_name: "Forest",
        oceanic: false,
        movement_cost: 2,
        defense_bonus: 25,
        yields: TerrainYields {
            base: [1, 2, 0],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 0,
        },
        base_time: 2,
        road_time: 4,
        irrigation_time: 0,
        mining_time: 0,
        cultivate_time: 10,
        plant_time: 15,
        transform_time: 24,
        cultivate_result: Some("Plains"),
        plant_result: Some("Grassland"),
        transform_result: Some("Hills"),
        warmer_wetter_result: Some("Jungle"),
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: None,
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["Starter", "CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Grassland",
        oceanic: false,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [2, 0, 0],
            road_percent: [0, 0, 100],
            irrigation: 1,
            mining: 0,
        },
        base_time: 1,
        road_time: 2,
        irrigation_time: 5,
        mining_time: 0,
        cultivate_time: 0,
        plant_time: 15,
        transform_time: 36,
        cultivate_result: None,
        plant_result: Some("Forest"),
        transform_result: Some("Lake"),
        warmer_wetter_result: Some("Swamp"),
        warmer_drier_result: Some("Swamp"),
        cooler_wetter_result: Some("Swamp"),
        cooler_drier_result: Some("Tundra"),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["Starter", "CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Hills",
        oceanic: false,
        movement_cost: 2,
        defense_bonus: 50,
        yields: TerrainYields {
            base: [1, 1, 0],
            road_percent: [0, 0, 0],
            irrigation: 1,
            mining: 2,
        },
        base_time: 2,
        road_time: 4,
        irrigation_time: 10,
        mining_time: 10,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Plains"),
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: None,
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["Starter", "CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Jungle",
        oceanic: false,
        movement_cost: 2,
        defense_bonus: 25,
        yields: TerrainYields {
            base: [1, 1, 0],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 0,
        },
        base_time: 2,
        road_time: 4,
        irrigation_time: 0,
        mining_time: 0,
        cultivate_time: 10,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: Some("Swamp"),
        plant_result: None,
        transform_result: Some("Forest"),
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: Some("Forest"),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Mountains",
        oceanic: false,
        movement_cost: 3,
        defense_bonus: 100,
        yields: TerrainYields {
            base: [0, 1, 0],
            road_percent: [0, 0, 0],
            irrigation: 0,
            mining: 2,
        },
        base_time: 3,
        road_time: 6,
        irrigation_time: 0,
        mining_time: 10,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 36,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Hills"),
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: None,
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["NoCities", "CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Plains",
        oceanic: false,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [1, 1, 0],
            road_percent: [0, 0, 100],
            irrigation: 1,
            mining: 0,
        },
        base_time: 1,
        road_time: 2,
        irrigation_time: 5,
        mining_time: 0,
        cultivate_time: 0,
        plant_time: 10,
        transform_time: 36,
        cultivate_result: None,
        plant_result: Some("Forest"),
        transform_result: Some("Lake"),
        warmer_wetter_result: Some("Swamp"),
        warmer_drier_result: Some("Desert"),
        cooler_wetter_result: Some("Desert"),
        cooler_drier_result: Some("Desert"),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["Starter", "CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Swamp",
        oceanic: false,
        movement_cost: 2,
        defense_bonus: 25,
        yields: TerrainYields {
            base: [1, 0, 0],
            road_percent: [0, 0, 0],
            irrigation: 1,
            mining: 0,
        },
        base_time: 2,
        road_time: 4,
        irrigation_time: 5,
        mining_time: 0,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Grassland"),
        warmer_wetter_result: Some("Desert"),
        warmer_drier_result: None,
        cooler_wetter_result: Some("Tundra"),
        cooler_drier_result: Some("Desert"),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["CanHaveRiver"],
    },
    TerrainSpec {
        rule_name: "Tundra",
        oceanic: false,
        movement_cost: 1,
        defense_bonus: 0,
        yields: TerrainYields {
            base: [1, 0, 0],
            road_percent: [0, 0, 100],
            irrigation: 0,
            mining: 1,
        },
        base_time: 1,
        road_time: 2,
        irrigation_time: 0,
        mining_time: 5,
        cultivate_time: 0,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: None,
        plant_result: None,
        transform_result: Some("Plains"),
        warmer_wetter_result: Some("Swamp"),
        warmer_drier_result: Some("Swamp"),
        cooler_wetter_result: Some("Glacier"),
        cooler_drier_result: Some("Desert"),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &["NoBarbs", "CanHaveRiver"],
    },
];

pub fn terrain_spec(rule_name: &str) -> Option<&'static TerrainSpec> {
    TERRAIN_SPECS
        .iter()
        .find(|spec| spec.rule_name.eq_ignore_ascii_case(rule_name))
}

pub fn road_yields(name: &str) -> Option<RoadYields> {
    match name.to_ascii_lowercase().as_str() {
        "road" => Some(RoadYields {
            increment: [0, 0, 1],
            constant: [0, 0, 0],
            bonus: [0, 0, 0],
        }),
        "railroad" => Some(RoadYields {
            increment: [0, 0, 0],
            constant: [0, 0, 0],
            bonus: [0, 50, 0],
        }),
        "river" => Some(RoadYields {
            increment: [0, 0, 0],
            constant: [0, 0, 1],
            bonus: [0, 0, 0],
        }),
        _ => None,
    }
}

/// Civ III's Sea and Ocean correspond to Freeciv's Ocean and Deep Ocean. Its
/// coast and inland-lake IDs both use C2C3's Lake movement record. Flood Plains
/// and Grassland Shield retain their Civ III terrain identity while using the
/// Desert and Grassland C2C3 base records, respectively. Volcano has no C2C3
/// terrain equivalent and remains explicitly unsupported except for the
/// movement-only rugged-terrain adaptations in cost and native-tile lookups.
impl Terrain {
    /// See the crosswalk notes on this impl; `None` only for Volcano.
    pub fn engine_rule_name(self) -> Option<&'static str> {
        Some(match self {
            Terrain::Sea => "Ocean",
            Terrain::Ocean => "Deep Ocean",
            Terrain::Lake | Terrain::Coast => "Lake",
            Terrain::Glacier => "Glacier",
            Terrain::Jungle => "Jungle",
            Terrain::Desert | Terrain::FloodPlains => "Desert",
            Terrain::Forest => "Forest",
            Terrain::Grassland | Terrain::GrasslandShield => "Grassland",
            Terrain::Hills => "Hills",
            Terrain::Mountains => "Mountains",
            Terrain::Plains => "Plains",
            Terrain::Marsh => "Swamp",
            Terrain::Tundra => "Tundra",
            Terrain::Volcano => return None,
        })
    }

    /// [`Self::engine_rule_name`] with CivCraft's rugged-terrain adaptation:
    /// Volcano borrows the Mountains record for defense, output and terrain
    /// class. Its exact identity, terrain flags and worker actions stay distinct.
    pub fn engine_rugged_rule_name(self) -> &'static str {
        match self {
            Terrain::Volcano => "Mountains",
            terrain => terrain
                .engine_rule_name()
                .expect("every terrain except Volcano has a C2C3 record"),
        }
    }

    /// Single-authority terrain defense bonus from `TERRAIN_SPECS`, shared by
    /// combat and AI threat/exploration/settlement evaluators.
    pub fn defense_bonus(self) -> i32 {
        terrain_spec(self.engine_rugged_rule_name())
            .expect("terrain_catalog contains every rugged terrain mapping")
            .defense_bonus
    }

    /// Fresh-tile yield before worker improvements, shared by generation's
    /// start-site scoring and campaign tile calculations.
    pub fn yields_with_resource(self, resource: Option<Resource>, river: bool) -> (i32, i32, i32) {
        let (mut food, mut shields, mut trade) = self.base_yields();
        if let Some(resource) = resource.filter(|r| self.resource_options().contains(r)) {
            let (extra_food, extra_shields, extra_trade) = resource.bonus();
            food += extra_food;
            shields += extra_shields;
            trade += extra_trade;
        }
        trade += i32::from(river);
        (food, shields, trade)
    }

    /// The C2C3 record behind worker improvements and city founding. Water
    /// takes no works; Flood Plains and Volcano keep their Civ III overrides
    /// (Flood Plains irrigates but cannot be mined; Volcano takes no works).
    fn worker_spec(self) -> Option<&'static TerrainSpec> {
        match self {
            _ if self.is_water() => None,
            Self::FloodPlains | Self::Volcano => None,
            _ => terrain_spec(
                self.engine_rule_name()
                    .expect("all worker terrains map to terrain_catalog"),
            ),
        }
    }

    pub fn irrigation_bonus(self) -> i32 {
        match self {
            Self::FloodPlains => 1,
            _ => self.worker_spec().map_or(0, |spec| spec.yields.irrigation),
        }
    }

    pub fn mine_bonus(self) -> i32 {
        self.worker_spec().map_or(0, |spec| spec.yields.mining)
    }

    pub fn road_trade_bonus(self) -> i32 {
        match self {
            Self::FloodPlains => 1,
            _ => self
                .worker_spec()
                .map_or(0, |spec| spec.yields.road_percent[2] / 100),
        }
    }

    pub fn irrigation_time(self) -> i32 {
        match self {
            Self::FloodPlains => 5,
            _ => self.worker_spec().map_or(0, |spec| spec.irrigation_time),
        }
    }

    pub fn mine_time(self) -> i32 {
        self.worker_spec().map_or(0, |spec| spec.mining_time)
    }

    pub fn allows_city(self) -> bool {
        match self {
            Self::FloodPlains => true,
            _ => self
                .worker_spec()
                .is_some_and(|spec| !spec.has_flag("NoCities")),
        }
    }

    pub fn base_yields(self) -> (i32, i32, i32) {
        match self {
            Self::Coast => (1, 0, 2),
            Self::Sea => (1, 0, 1),
            Self::Ocean => (1, 0, 0),
            Self::FloodPlains => (3, 0, 0),
            Self::Volcano => (0, 3, 0),
            Self::GrasslandShield => (2, 1, 0),
            _ => {
                let rule_name = self
                    .engine_rule_name()
                    .expect("all non-override terrains map to terrain_catalog");
                let [food, shield, trade] = terrain_spec(rule_name)
                    .expect("terrain_catalog contains mapped terrain")
                    .yields
                    .base;
                (food, shield, trade)
            }
        }
    }
}

impl Resource {
    /// Strategic resources are present from map generation, but their map icon
    /// stays hidden until the civilization discovers the revealing technology.
    /// Bonus and luxury resources are visible from the start.
    pub fn visibility_tech(self) -> Option<crate::rules::Tech> {
        use crate::rules::Tech;
        match self {
            Self::Aluminum => Some(Tech::ROCKETRY),
            Self::Coal => Some(Tech::STEAM_POWER),
            Self::Horses => Some(Tech::THE_WHEEL),
            Self::Iron => Some(Tech::IRON_WORKING),
            Self::Oil => Some(Tech::REFINING),
            Self::Rubber => Some(Tech::REPLACEABLE_PARTS),
            Self::Saltpeter => Some(Tech::GUNPOWDER),
            Self::Uranium => Some(Tech::FISSION),
            Self::Dyes
            | Self::Furs
            | Self::Gems
            | Self::Incense
            | Self::Ivory
            | Self::Silk
            | Self::Spice
            | Self::Wine
            | Self::Cattle
            | Self::Fish
            | Self::Gold
            | Self::Game
            | Self::Oasis
            | Self::Sugar
            | Self::Tobacco
            | Self::TropicalFruit
            | Self::Whales
            | Self::Wheat => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::terrain_spec;
    use crate::world::Terrain;

    /// Every land terrain with its own C2C3 record takes its worker yields,
    /// work times and city legality from `TERRAIN_SPECS`. Flood Plains and
    /// Volcano are the Civ III overrides described on the crosswalk.
    #[test]
    fn worker_terrain_rules_follow_the_catalog() {
        use Terrain::*;
        for terrain in [
            Glacier,
            Jungle,
            Desert,
            Forest,
            Grassland,
            Hills,
            Mountains,
            Plains,
            Marsh,
            Tundra,
            GrasslandShield,
        ] {
            let spec = terrain_spec(terrain.engine_rule_name().unwrap()).unwrap();
            assert_eq!(
                (
                    terrain.irrigation_bonus(),
                    terrain.mine_bonus(),
                    terrain.road_trade_bonus(),
                    terrain.irrigation_time(),
                    terrain.mine_time(),
                    terrain.allows_city(),
                ),
                (
                    spec.yields.irrigation,
                    spec.yields.mining,
                    spec.yields.road_percent[2] / 100,
                    spec.irrigation_time,
                    spec.mining_time,
                    !spec.has_flag("NoCities"),
                ),
                "{terrain:?}"
            );
        }
    }

    #[test]
    fn civ3_overrides_and_water_keep_their_worker_rules() {
        use Terrain::*;
        let rules = |terrain: Terrain| {
            (
                terrain.irrigation_bonus(),
                terrain.mine_bonus(),
                terrain.road_trade_bonus(),
                terrain.irrigation_time(),
                terrain.mine_time(),
                terrain.allows_city(),
            )
        };
        assert_eq!(rules(FloodPlains), (1, 0, 1, 5, 0, true));
        assert_eq!(rules(Volcano), (0, 0, 0, 0, 0, false));
        for water in [Sea, Ocean, Lake, Coast] {
            assert_eq!(rules(water), (0, 0, 0, 0, 0, false), "{water:?}");
        }
    }

    #[test]
    fn grassland_and_plains_cannot_be_mined() {
        for terrain in [
            Terrain::Grassland,
            Terrain::GrasslandShield,
            Terrain::Plains,
        ] {
            assert_eq!(terrain.mine_bonus(), 0, "{terrain:?}");
            assert_eq!(terrain.mine_time(), 0, "{terrain:?}");
        }
    }
}
