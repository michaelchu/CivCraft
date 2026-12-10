//! Static terrain, road, and climate rules catalog.

pub use crate::rules::engine_rules::TerrainFlag;
use crate::world::{Resource, Terrain};

/// One C2C3 terrain record, in [`TERRAIN_SPECS`] order. Terrain-change
/// results name these records; [`Self::civ3_terrain`] maps a result back to
/// the Civ III terrain it produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineTerrain {
    Inaccessible,
    Lake,
    Ocean,
    DeepOcean,
    Glacier,
    Desert,
    Forest,
    Grassland,
    Hills,
    Jungle,
    Mountains,
    Plains,
    Swamp,
    Tundra,
}

impl EngineTerrain {
    pub const ALL: [Self; 14] = [
        Self::Inaccessible,
        Self::Lake,
        Self::Ocean,
        Self::DeepOcean,
        Self::Glacier,
        Self::Desert,
        Self::Forest,
        Self::Grassland,
        Self::Hills,
        Self::Jungle,
        Self::Mountains,
        Self::Plains,
        Self::Swamp,
        Self::Tundra,
    ];

    /// The record's C2C3 rule name.
    pub const fn rule_name(self) -> &'static str {
        self.spec().rule_name
    }

    pub const fn spec(self) -> &'static TerrainSpec {
        &TERRAIN_SPECS[self as usize]
    }

    /// Case-insensitive lookup by C2C3 rule name.
    pub fn from_rule_name(rule_name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|terrain| terrain.rule_name().eq_ignore_ascii_case(rule_name))
    }

    /// The Civ III terrain a terrain change to this record produces. Civ
    /// III's Sea and Ocean are C2C3's Ocean and Deep Ocean, and Swamp is
    /// Marsh. Inaccessible is never a change result and has none.
    pub const fn civ3_terrain(self) -> Option<Terrain> {
        Some(match self {
            Self::Inaccessible => return None,
            Self::Lake => Terrain::Lake,
            Self::Ocean => Terrain::Sea,
            Self::DeepOcean => Terrain::Ocean,
            Self::Glacier => Terrain::Glacier,
            Self::Desert => Terrain::Desert,
            Self::Forest => Terrain::Forest,
            Self::Grassland => Terrain::Grassland,
            Self::Hills => Terrain::Hills,
            Self::Jungle => Terrain::Jungle,
            Self::Mountains => Terrain::Mountains,
            Self::Plains => Terrain::Plains,
            Self::Swamp => Terrain::Marsh,
            Self::Tundra => Terrain::Tundra,
        })
    }
}

// `EngineTerrain` discriminants index `TERRAIN_SPECS`, and each names its record.
const _: () = {
    assert!(EngineTerrain::ALL.len() == TERRAIN_SPECS.len());
    let mut i = 0;
    while i < EngineTerrain::ALL.len() {
        assert!(EngineTerrain::ALL[i] as usize == i);
        i += 1;
    }
};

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
    /// Terrain-change results; `None` is C2C3's "no".
    pub cultivate_result: Option<EngineTerrain>,
    pub plant_result: Option<EngineTerrain>,
    pub transform_result: Option<EngineTerrain>,
    pub warmer_wetter_result: Option<EngineTerrain>,
    pub warmer_drier_result: Option<EngineTerrain>,
    pub cooler_wetter_result: Option<EngineTerrain>,
    pub cooler_drier_result: Option<EngineTerrain>,
    pub native_to: &'static [&'static str],
    pub flags: &'static [TerrainFlag],
}

impl TerrainSpec {
    pub fn has_flag(&self, flag: TerrainFlag) -> bool {
        self.flags.contains(&flag)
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
            24
        } else {
            0
        }
    }
}

/// A terrain-control threshold from C2C3 `terrain.ruleset [parameters]`.
/// Freeciv stores each `*_requirement` as a percentage of the adjacent tiles
/// (`terrain_control.*_requirement_pct`, 0-101, where 101 means nowhere), so
/// the type records the unit and callers say what they compare it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainControlPercent(i32);

impl TerrainControlPercent {
    pub const fn new(percent: i32) -> Self {
        assert!(
            0 <= percent && percent <= 101,
            "terrain-control range is 0-101"
        );
        Self(percent)
    }

    pub const fn percent(self) -> i32 {
        self.0
    }

    /// The slots out of `slots` this percentage requires, rounded up, as
    /// `common/map.c::can_reclaim_ocean` computes `ceil(pct * slots)`.
    pub const fn slots_required(self, slots: i32) -> i32 {
        (self.0 * slots + 99) / 100
    }

    /// Whether `value` reaches the threshold (`value >= percent`). Freeciv
    /// passes a percentage of the adjacent tiles here; a caller that passes
    /// anything else must say so.
    pub const fn admits(self, value: i32) -> bool {
        value >= self.0
    }
}

/// `terrain.ruleset [parameters] ocean_reclaim_requirement`: percentage of
/// adjacent land needed before ocean can become land.
pub const OCEAN_RECLAIM_REQUIREMENT: TerrainControlPercent = TerrainControlPercent::new(30);
/// `terrain.ruleset [parameters] land_channel_requirement`: percentage of
/// adjacent ocean needed before land can become ocean.
pub const LAND_CHANNEL_REQUIREMENT: TerrainControlPercent = TerrainControlPercent::new(10);
/// `terrain.ruleset [parameters] thaw_requirement`: percentage of adjacent
/// unfrozen tiles needed before a `Frozen` terrain can thaw.
pub const THAW_REQUIREMENT: TerrainControlPercent = TerrainControlPercent::new(0);
/// `terrain.ruleset [parameters] freeze_requirement`: percentage of adjacent
/// frozen tiles needed before a terrain can become `Frozen`.
pub const FREEZE_REQUIREMENT: TerrainControlPercent = TerrainControlPercent::new(0);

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
            TerrainFlag::NotGenerated,
            TerrainFlag::NoPollution,
            TerrainFlag::NoCities,
            TerrainFlag::UnsafeCoast,
            TerrainFlag::Frozen,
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
        transform_result: Some(EngineTerrain::Grassland),
        warmer_wetter_result: Some(EngineTerrain::Swamp),
        warmer_drier_result: None,
        cooler_wetter_result: Some(EngineTerrain::Glacier),
        cooler_drier_result: None,
        native_to: &["Sea", "Air", "Missile", "Helicopter", "Trireme"],
        flags: &[
            TerrainFlag::NoCities,
            TerrainFlag::NoBarbs,
            TerrainFlag::NoPollution,
            TerrainFlag::FreshWater,
            TerrainFlag::NoZoc,
            TerrainFlag::NoFortify,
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
        transform_result: Some(EngineTerrain::Grassland),
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: Some(EngineTerrain::Glacier),
        cooler_drier_result: None,
        native_to: &["Sea", "Air", "Missile", "Helicopter", "Trireme"],
        flags: &[
            TerrainFlag::NoCities,
            TerrainFlag::UnsafeCoast,
            TerrainFlag::NoZoc,
            TerrainFlag::NoFortify,
            TerrainFlag::Sea,
        ],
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
        native_to: &["Sea", "Air", "Missile", "Helicopter", "Trireme"],
        flags: &[
            TerrainFlag::NoCities,
            TerrainFlag::NoPollution,
            TerrainFlag::UnsafeCoast,
            TerrainFlag::NoZoc,
            TerrainFlag::NoFortify,
            TerrainFlag::Sea,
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
        transform_result: Some(EngineTerrain::Lake),
        warmer_wetter_result: Some(EngineTerrain::Lake),
        warmer_drier_result: Some(EngineTerrain::Tundra),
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
        flags: &[
            TerrainFlag::NoBarbs,
            TerrainFlag::NoCities,
            TerrainFlag::CanHaveRiver,
            TerrainFlag::Oil,
            TerrainFlag::Frozen,
        ],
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
        transform_result: Some(EngineTerrain::Plains),
        warmer_wetter_result: Some(EngineTerrain::Swamp),
        warmer_drier_result: None,
        cooler_wetter_result: Some(EngineTerrain::Tundra),
        cooler_drier_result: Some(EngineTerrain::Tundra),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &[TerrainFlag::CanHaveRiver, TerrainFlag::Oil],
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
        cultivate_time: 4,
        plant_time: 15,
        transform_time: 24,
        cultivate_result: Some(EngineTerrain::Plains),
        plant_result: Some(EngineTerrain::Grassland),
        transform_result: Some(EngineTerrain::Hills),
        warmer_wetter_result: Some(EngineTerrain::Jungle),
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
        flags: &[TerrainFlag::Starter, TerrainFlag::CanHaveRiver],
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
        plant_result: Some(EngineTerrain::Forest),
        transform_result: Some(EngineTerrain::Lake),
        warmer_wetter_result: Some(EngineTerrain::Swamp),
        warmer_drier_result: Some(EngineTerrain::Swamp),
        cooler_wetter_result: Some(EngineTerrain::Swamp),
        cooler_drier_result: Some(EngineTerrain::Tundra),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &[TerrainFlag::Starter, TerrainFlag::CanHaveRiver],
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
        transform_result: Some(EngineTerrain::Plains),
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
        flags: &[TerrainFlag::Starter, TerrainFlag::CanHaveRiver],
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
        cultivate_time: 16,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: Some(EngineTerrain::Swamp),
        plant_result: None,
        transform_result: Some(EngineTerrain::Forest),
        warmer_wetter_result: None,
        warmer_drier_result: None,
        cooler_wetter_result: None,
        cooler_drier_result: Some(EngineTerrain::Forest),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &[TerrainFlag::CanHaveRiver],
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
        transform_result: Some(EngineTerrain::Hills),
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
        flags: &[TerrainFlag::NoCities, TerrainFlag::CanHaveRiver],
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
        plant_result: Some(EngineTerrain::Forest),
        transform_result: Some(EngineTerrain::Lake),
        warmer_wetter_result: Some(EngineTerrain::Swamp),
        warmer_drier_result: Some(EngineTerrain::Desert),
        cooler_wetter_result: Some(EngineTerrain::Desert),
        cooler_drier_result: Some(EngineTerrain::Desert),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &[TerrainFlag::Starter, TerrainFlag::CanHaveRiver],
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
        cultivate_time: 16,
        plant_time: 0,
        transform_time: 24,
        cultivate_result: Some(EngineTerrain::Grassland),
        plant_result: None,
        transform_result: Some(EngineTerrain::Grassland),
        warmer_wetter_result: Some(EngineTerrain::Desert),
        warmer_drier_result: None,
        cooler_wetter_result: Some(EngineTerrain::Tundra),
        cooler_drier_result: Some(EngineTerrain::Desert),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &[TerrainFlag::CanHaveRiver],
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
        transform_result: Some(EngineTerrain::Plains),
        warmer_wetter_result: Some(EngineTerrain::Swamp),
        warmer_drier_result: Some(EngineTerrain::Swamp),
        cooler_wetter_result: Some(EngineTerrain::Glacier),
        cooler_drier_result: Some(EngineTerrain::Desert),
        native_to: &[
            "Land",
            "Small Land",
            "Merchant",
            "Big Land",
            "Air",
            "Missile",
            "Helicopter",
        ],
        flags: &[TerrainFlag::NoBarbs, TerrainFlag::CanHaveRiver],
    },
];

/// Look a C2C3 record up by rule name, case-insensitively. Use it for names
/// that come from data (ruleset requirements, terrain-change results); for a
/// `Terrain`, [`Terrain::engine_spec`] is an indexed read.
pub fn terrain_spec(rule_name: &str) -> Option<&'static TerrainSpec> {
    TERRAIN_SPECS
        .iter()
        .find(|spec| spec.rule_name.eq_ignore_ascii_case(rule_name))
}

/// `str::eq_ignore_ascii_case`, usable in const tables.
pub(crate) const fn rule_names_match(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if !a[i].eq_ignore_ascii_case(&b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

const fn const_terrain_spec(rule_name: &str) -> &'static TerrainSpec {
    let mut i = 0;
    while i < TERRAIN_SPECS.len() {
        if rule_names_match(TERRAIN_SPECS[i].rule_name, rule_name) {
            return &TERRAIN_SPECS[i];
        }
        i += 1;
    }
    panic!("terrain crosswalk names a missing C2C3 record")
}

/// Each terrain's C2C3 record ([`Terrain::engine_rule_name`]) and rugged
/// record ([`Terrain::engine_rugged_rule_name`]), indexed by `Terrain`
/// discriminant and resolved by name at compile time.
const ENGINE_SPECS_BY_TERRAIN: [(Option<&TerrainSpec>, &TerrainSpec); Terrain::ALL.len()] = {
    let mut table = [(None, &TERRAIN_SPECS[0]); Terrain::ALL.len()];
    let mut i = 0;
    while i < Terrain::ALL.len() {
        let terrain = Terrain::ALL[i];
        table[terrain as usize] = (
            match terrain.engine_rule_name() {
                Some(name) => Some(const_terrain_spec(name)),
                None => None,
            },
            const_terrain_spec(terrain.engine_rugged_rule_name()),
        );
        i += 1;
    }
    table
};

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

/// Freeciv crosswalk, used for what Civ III leaves undefined: nativity,
/// terrain flags, work times, terrain-change results and climate. Civ III's
/// Sea and Ocean correspond to Freeciv's Ocean and Deep Ocean; its coast and
/// inland-lake IDs both use C2C3's Lake record. Flood Plains and Grassland
/// Shield use the Desert and Grassland C2C3 records. Volcano has no C2C3
/// terrain. Yields, improvement bonuses, defense, movement cost and city
/// founding come from the Conquests records in `rules::civ3_terrain` instead.
impl Terrain {
    /// See the crosswalk notes on this impl; `None` only for Volcano.
    pub const fn engine_rule_name(self) -> Option<&'static str> {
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
    pub const fn engine_rugged_rule_name(self) -> &'static str {
        match self {
            Terrain::Volcano => "Mountains",
            terrain => terrain
                .engine_rule_name()
                .expect("every terrain except Volcano has a C2C3 record"),
        }
    }

    /// The C2C3 record named by [`Self::engine_rule_name`]; `None` only for
    /// Volcano. An indexed read, no name lookup.
    #[inline]
    pub const fn engine_spec(self) -> Option<&'static TerrainSpec> {
        ENGINE_SPECS_BY_TERRAIN[self as usize].0
    }

    /// The C2C3 record named by [`Self::engine_rugged_rule_name`]. An indexed
    /// read, no name lookup.
    #[inline]
    pub const fn engine_rugged_spec(self) -> &'static TerrainSpec {
        ENGINE_SPECS_BY_TERRAIN[self as usize].1
    }

    /// Glacier's C2C3 record, the only terrain without a Conquests record.
    fn civ2civ3_fallback(self) -> &'static TerrainSpec {
        self.engine_rugged_spec()
    }

    /// Food, shields, commerce, irrigation, mining and road percentages that
    /// city tile output uses. Conquests records are authoritative (see
    /// `rules::civ3_terrain`); Glacier keeps its C2C3 record.
    pub fn tile_yield_rules(self) -> TerrainYields {
        let Some(record) = self.civ3_record() else {
            return self.civ2civ3_fallback().yields;
        };
        let mut base = record.base;
        if self == Self::GrasslandShield {
            base[1] += crate::rules::civ3_terrain::GRASSLAND_SHIELD_BONUS;
        }
        TerrainYields {
            base,
            // A road adds one commerce (`road_yields("Road")`) where the
            // Conquests record has a road bonus.
            road_percent: [0, 0, 100 * record.road_bonus],
            irrigation: record.irrigation_bonus,
            mining: record.mining_bonus,
        }
    }

    /// Percent added to a defender's strength on this terrain, shared by
    /// combat and AI threat/exploration/settlement evaluators.
    pub fn defense_bonus(self) -> i32 {
        self.civ3_record().map_or_else(
            || self.civ2civ3_fallback().defense_bonus,
            |record| record.defense_bonus,
        )
    }

    /// Whole movement points needed to enter this terrain.
    pub fn movement_cost(self) -> i32 {
        self.civ3_record().map_or_else(
            || self.civ2civ3_fallback().movement_cost,
            |record| record.movement_cost,
        )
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

    pub fn irrigation_bonus(self) -> i32 {
        self.tile_yield_rules().irrigation
    }

    pub fn mine_bonus(self) -> i32 {
        self.tile_yield_rules().mining
    }

    pub fn road_trade_bonus(self) -> i32 {
        self.tile_yield_rules().road_percent[2] / 100
    }

    /// Worker time for irrigation; zero where irrigation adds nothing, which
    /// also makes it illegal. Civ III stores no per-terrain work times, so the
    /// time itself comes from the C2C3 record behind this terrain.
    pub fn irrigation_time(self) -> i32 {
        if self.irrigation_bonus() == 0 {
            return 0;
        }
        self.engine_spec().map_or(0, |spec| spec.irrigation_time)
    }

    /// Worker time for a mine; zero where a mine adds nothing. Grassland and
    /// Plains have no C2C3 mine time, so they take Desert's, provisionally.
    pub fn mine_time(self) -> i32 {
        if self.mine_bonus() == 0 {
            return 0;
        }
        let time = self.engine_spec().map_or(0, |spec| spec.mining_time);
        if time > 0 {
            time
        } else {
            Terrain::Desert.engine_rugged_spec().mining_time
        }
    }

    pub fn allows_city(self) -> bool {
        self.civ3_record().map_or_else(
            || !self.civ2civ3_fallback().has_flag(TerrainFlag::NoCities),
            |record| record.allows_city,
        )
    }

    pub fn base_yields(self) -> (i32, i32, i32) {
        let [food, shields, trade] = self.tile_yield_rules().base;
        (food, shields, trade)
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
    use crate::rules::civ3_terrain::GRASSLAND_SHIELD_BONUS;
    use crate::world::Terrain;

    /// Every terrain with a Conquests record takes its yields, improvement
    /// bonuses, defense, movement and city rule from that record.
    #[test]
    fn terrain_rules_follow_the_conquests_records() {
        for terrain in Terrain::ALL {
            let Some(record) = terrain.civ3_record() else {
                continue;
            };
            let mut base = record.base;
            if terrain == Terrain::GrasslandShield {
                base[1] += GRASSLAND_SHIELD_BONUS;
            }
            let (food, shields, commerce) = terrain.base_yields();
            assert_eq!([food, shields, commerce], base, "{terrain:?}");
            assert_eq!(
                (
                    terrain.irrigation_bonus(),
                    terrain.mine_bonus(),
                    terrain.road_trade_bonus(),
                    terrain.defense_bonus(),
                    terrain.movement_cost(),
                    terrain.allows_city(),
                ),
                (
                    record.irrigation_bonus,
                    record.mining_bonus,
                    record.road_bonus,
                    record.defense_bonus,
                    record.movement_cost,
                    record.allows_city,
                ),
                "{terrain:?}"
            );
        }
    }

    /// A worker may start exactly the improvements that add something.
    #[test]
    fn work_times_exist_only_where_the_improvement_adds_output() {
        for terrain in Terrain::ALL {
            assert_eq!(
                terrain.irrigation_time() > 0,
                terrain.irrigation_bonus() > 0,
                "{terrain:?} irrigation"
            );
            assert_eq!(
                terrain.mine_time() > 0,
                terrain.mine_bonus() > 0,
                "{terrain:?} mine"
            );
        }
    }

    #[test]
    fn conquests_terrain_changes_from_civ2civ3() {
        use Terrain::*;
        // Grassland and Plains take mines; their time is provisional
        // (Desert's C2C3 time) because Civ III stores no per-terrain time.
        for terrain in [Grassland, GrasslandShield, Plains] {
            assert_eq!(terrain.mine_bonus(), 1, "{terrain:?}");
            assert_eq!(terrain.mine_time(), Desert.mine_time(), "{terrain:?}");
        }
        assert_eq!(Hills.irrigation_bonus(), 0);
        assert_eq!(FloodPlains.base_yields(), (3, 0, 0));
        assert_eq!(FloodPlains.mine_bonus(), 0);
        assert_eq!(Volcano.base_yields(), (0, 3, 0));
        assert_eq!(Jungle.movement_cost(), 3);
        assert!(!Marsh.allows_city());
        assert_eq!(Grassland.defense_bonus(), 10);
        assert_eq!(Ocean.base_yields(), (0, 0, 0));
    }

    /// The discriminant-indexed C2C3 records are the ones the crosswalk names.
    #[test]
    fn indexed_engine_specs_match_the_named_records() {
        for terrain in Terrain::ALL {
            assert_eq!(
                terrain.engine_spec(),
                terrain.engine_rule_name().and_then(super::terrain_spec),
                "{terrain:?}"
            );
            assert_eq!(
                terrain.engine_rugged_spec(),
                super::terrain_spec(terrain.engine_rugged_rule_name()).unwrap(),
                "{terrain:?}"
            );
        }
    }

    /// Glacier has no Conquests record and keeps its C2C3 record.
    #[test]
    fn glacier_keeps_its_civ2civ3_record() {
        let spec = super::terrain_spec("Glacier").unwrap();
        let [food, shields, trade] = spec.yields.base;
        assert_eq!(Terrain::Glacier.base_yields(), (food, shields, trade));
        assert_eq!(Terrain::Glacier.mine_bonus(), spec.yields.mining);
        assert_eq!(Terrain::Glacier.mine_time(), spec.mining_time);
        assert_eq!(Terrain::Glacier.movement_cost(), spec.movement_cost);
        assert!(!Terrain::Glacier.allows_city());
    }

    /// Terrain-change results name C2C3 records by their rule name, and map
    /// to the Civ III terrains the old name crosswalk produced.
    #[test]
    fn terrain_change_results_resolve_to_civ3_terrains() {
        use super::EngineTerrain;
        for (name, expected) in [
            ("Ocean", Terrain::Sea),
            ("Deep Ocean", Terrain::Ocean),
            ("Lake", Terrain::Lake),
            ("Glacier", Terrain::Glacier),
            ("Jungle", Terrain::Jungle),
            ("Desert", Terrain::Desert),
            ("Forest", Terrain::Forest),
            ("Grassland", Terrain::Grassland),
            ("Hills", Terrain::Hills),
            ("Mountains", Terrain::Mountains),
            ("Plains", Terrain::Plains),
            ("Swamp", Terrain::Marsh),
            ("Tundra", Terrain::Tundra),
        ] {
            let record = EngineTerrain::from_rule_name(name).unwrap();
            assert_eq!(record.rule_name(), name);
            assert_eq!(record.civ3_terrain(), Some(expected), "{name}");
        }
        assert_eq!(EngineTerrain::Inaccessible.civ3_terrain(), None);
        assert_eq!(EngineTerrain::from_rule_name("Volcano"), None);
        for spec in super::TERRAIN_SPECS {
            for result in [
                spec.cultivate_result,
                spec.plant_result,
                spec.transform_result,
                spec.warmer_wetter_result,
                spec.warmer_drier_result,
                spec.cooler_wetter_result,
                spec.cooler_drier_result,
            ]
            .into_iter()
            .flatten()
            {
                assert!(
                    result.civ3_terrain().is_some(),
                    "{}: {result:?}",
                    spec.rule_name
                );
            }
        }
    }

    /// Typed flags keep the C2C3 spelling, so ruleset requirement names
    /// resolve to the same flags the catalog carries.
    #[test]
    fn terrain_flags_parse_from_their_ruleset_names() {
        use super::TerrainFlag;
        for &flag in TerrainFlag::ALL {
            assert_eq!(TerrainFlag::parse(flag.name()), Some(flag));
            assert_eq!(
                TerrainFlag::parse(&flag.name().to_ascii_lowercase()),
                Some(flag)
            );
        }
        assert_eq!(TerrainFlag::parse("Swmp"), None);
        let glacier = super::terrain_spec("Glacier").unwrap();
        assert!(glacier.has_flag(TerrainFlag::Frozen));
        assert!(glacier.has_flag(TerrainFlag::NoCities));
        assert!(!glacier.has_flag(TerrainFlag::Sea));
    }

    /// The C2C3 `terrain.ruleset [parameters]` values, and the reclaim
    /// rounding of `common/map.c::can_reclaim_ocean` (`ceil(pct * slots)`).
    #[test]
    fn terrain_control_thresholds_are_ruleset_percentages() {
        use super::{
            FREEZE_REQUIREMENT, LAND_CHANNEL_REQUIREMENT, OCEAN_RECLAIM_REQUIREMENT,
            THAW_REQUIREMENT, TerrainControlPercent,
        };
        assert_eq!(OCEAN_RECLAIM_REQUIREMENT.percent(), 30);
        assert_eq!(LAND_CHANNEL_REQUIREMENT.percent(), 10);
        assert_eq!(THAW_REQUIREMENT.percent(), 0);
        assert_eq!(FREEZE_REQUIREMENT.percent(), 0);
        // 30% of eight slots is 2.4, so three land slots are needed.
        assert_eq!(OCEAN_RECLAIM_REQUIREMENT.slots_required(8), 3);
        for percent in 0..=101 {
            let threshold = TerrainControlPercent::new(percent);
            for slots in 0..=8 {
                let expected = (f64::from(percent) / 100.0 * f64::from(slots)).ceil() as i32;
                assert_eq!(
                    threshold.slots_required(slots),
                    expected,
                    "{percent}% of {slots}"
                );
            }
        }
        assert!(LAND_CHANNEL_REQUIREMENT.admits(10));
        assert!(!LAND_CHANNEL_REQUIREMENT.admits(9));
        assert!(THAW_REQUIREMENT.admits(0) && FREEZE_REQUIREMENT.admits(0));
    }
}
