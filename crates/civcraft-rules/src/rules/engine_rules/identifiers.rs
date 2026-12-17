//! Campaign identifier tables adapted from the pinned source enums.
//! Source revision: 9ff184b6eb128ca636c7ad6269e27aa959600006.
//! Sources: gen_headers/enums/*.def and common/fc_types.h, player.h, tech.h, road.h, extras.h, unittype.h, city.c.
//! Keep actions limited to the campaign vocabulary. Enum positions are internal indexes.

/// Declares a typed engine identifier with its Freeciv spelling. Rule files are
/// resolved to these values once at load so evaluation never compares strings.
macro_rules! identifier_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident, names = $names:ident {
            $($variant:ident => $text:literal,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $name {
            $($variant,)*
        }

        pub(super) const $names: &[&str] = &[$($text,)*];

        impl $name {
            #[allow(dead_code, reason = "enumerates every identifier")]
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            /// The identifier exactly as the Freeciv engine spells it.
            pub const fn name(self) -> &'static str {
                $names[self as usize]
            }
        }

        impl $name {
            /// Freeciv's case-insensitive identifier lookup.
            pub fn parse(value: &str) -> Option<Self> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|kind| kind.name().eq_ignore_ascii_case(value))
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.name())
            }
        }
    };
}

identifier_enum! {
    /// Freeciv universal (requirement source) types, in engine enum order.
    #[allow(dead_code, reason = "some requirements are only used during validation")]
    pub enum RequirementKind, names = REQUIREMENT_KINDS {
        None => "None",
        Activity => "Activity",
        Tech => "Tech",
        CityTile => "CityTile",
        DiplRel => "DiplRel",
        Extra => "Extra",
        ExtraFlag => "ExtraFlag",
        Gov => "Gov",
        Building => "Building",
        MinMoveFrags => "MinMoveFrags",
        MinSize => "MinSize",
        OutputType => "OutputType",
        Terrain => "Terrain",
        TerrainAlter => "TerrainAlter",
        TerrainClass => "TerrainClass",
        TerrainFlag => "TerrainFlag",
        UnitClassFlag => "UnitClassFlag",
        UnitClass => "UnitClass",
        UnitState => "UnitState",
        UnitTypeFlag => "UnitTypeFlag",
    }
}

identifier_enum! {
    /// Worker, fortification and transport orders checked in the simulation.
    pub enum ActionId, names = ACTION_NAMES {
        BuildRoad => "Build Road",
        BuildIrrigation => "Build Irrigation",
        BuildMine => "Build Mine",
        BuildBase => "Build Base",
        Pillage => "Pillage",
        TransportBoard => "Transport Board",
        TransportDeboard => "Transport Deboard",
        TransportEmbark => "Transport Embark",
        TransportUnload => "Transport Unload",
        Clean => "Clean",
        Fortify => "Fortify",
        Cultivate => "Cultivate",
        Plant => "Plant",
    }
}

pub(super) const TERRAIN_CLASS_NAMES: &[&str] = &["Land", "Oceanic"];

pub(super) const TERRAIN_ALTER_NAMES: &[&str] =
    &["CanBase", "CanIrrigate", "CanMine", "CanPlace", "CanRoad"];

identifier_enum! {
    /// Terrain flags: Freeciv's built-in `terrain_flag_id` values
    /// (gen_headers/enums/terrain_enums.def), then the user flags C2C3
    /// declares in `terrain.ruleset [control] flags`.
    pub enum TerrainFlag, names = TERRAIN_FLAG_NAMES {
        CanHaveRiver => "CanHaveRiver",
        EnterBorders => "EnterBorders",
        FreshWater => "FreshWater",
        Frozen => "Frozen",
        NotGenerated => "NotGenerated",
        NoBarbs => "NoBarbs",
        NoCities => "NoCities",
        NoZoc => "NoZoc",
        Starter => "Starter",
        UnsafeCoast => "UnsafeCoast",
        // Flags the campaign defines itself.
        Oil => "Oil",
        Sea => "Sea",
        NoPollution => "NoPollution",
        NoFortify => "NoFortify",
    }
}

pub(super) const ACTIVITY_NAMES: &[&str] = &[
    "Idle",
    "Cultivate",
    "Mine",
    "Irrigate",
    "Fortified",
    "Pillage",
    "Transform",
    "Fortifying",
    "Clean",
    "Base",
    "Road",
    "Convert",
    "Plant",
];

pub(super) const CITY_TILE_NAMES: &[&str] = &[
    "Center",
    "Claimed",
    "Extras Owned",
    "Worked",
    "Same Continent",
    "Bordering TClass Region",
];

pub(super) const UNIT_STATE_NAMES: &[&str] = &[
    "Transported",
    "OnLivableTile",
    "HasWaterSource",
    "Transporting",
    "HasHomeCity",
    "OnNativeTile",
    "InNativeExtra",
    "MovedThisTurn",
];

identifier_enum! {
    /// Technology flags (Freeciv `tech_flag_id`, gen_headers/enums/tech_enums.def).
    /// The flag strings in tech records stay data; code names a flag by this type.
    pub enum TechFlag, names = TECH_FLAG_NAMES {
        BonusTech => "Bonus_Tech",
        Bridge => "Bridge",
        BuildAirborne => "Build_Airborne",
    }
}

identifier_enum! {
    /// Extra flags: Freeciv's built-in `extra_flag_id` values
    /// (gen_headers/enums/terrain_enums.def), then the flags the campaign
    /// defines itself. Extra records keep their flag strings as data; code
    /// names a flag by this type.
    pub enum ExtraFlag, names = EXTRA_FLAG_NAMES {
        NativeTile => "NativeTile",
        Refuel => "Refuel",
        AutoOnCityCenter => "AutoOnCityCenter",
        AlwaysOnCityCenter => "AlwaysOnCityCenter",
        ConnectLand => "ConnectLand",
        GlobalWarming => "GlobalWarming",
        NuclearWinter => "NuclearWinter",
        NaturalDefense => "NaturalDefense",
        NoStackDeath => "NoStackDeath",
        CauseZoC => "CauseZoC",
        // Flags the campaign defines itself.
        ParadropFrom => "ParadropFrom",
        IrrigationSource => "IrrigationSource",
    }
}

pub(super) const UNIT_TYPE_FLAG_NAMES: &[&str] = &[
    "HasNoZOC",
    "NonMil",
    "IgTer",
    "Provoking",
    "Workers",
    "Coast",
    "Only_Native_Attack",
    "Fanatic",
    "GameLoss",
    "NoHome",
    "Unreserved",
    "NoBuild",
    "BarbarianOnly",
    "NewCityGamesOnly",
    "CanKillEscaping",
    "RandomMovement",
    "Flagless",
    "ProvidesRansom",
    // Flags the campaign defines itself (Freeciv's custom unit flags).
    "Fortress",
    "Transform",
    "AirAttacker",
    "Submarine",
    "Unbribable",
    "Capturer",
    "Capturable",
    "Bombarder",
    "Cities",
    "AddToCity",
    "Nuclear",
    "Paratroopers",
    "Marines",
    "Cant_Fortify",
    "OneAttack",
    "NoVeteran",
];

/// The campaign's unit classes, matching `UnitClass` in the simulation.
pub(super) const UNIT_CLASS_NAMES: &[&str] = &[
    "Land",
    "Small Land",
    "Big Land",
    "Sea",
    "Trireme",
    "Air",
    "Missile",
];

pub(super) const DIPLO_REL_NAMES: &[&str] = &[
    "War",
    "Peace",
    "Alliance",
    "Never met",
    "Team",
    "Gives shared vision",
    "Receives shared vision",
    "Hosts embassy",
    "Has embassy",
    "Hosts real embassy",
    "Has real embassy",
    "Has Casus Belli",
    "Provided Casus Belli",
    "Foreign",
    "Has team embassy",
    "Hosts team embassy",
];

pub(super) const OUTPUT_TYPE_NAMES: &[&str] =
    &["Food", "Shield", "Trade", "Gold", "Luxury", "Science"];

pub(super) fn contains_case_insensitive(names: &[&str], value: &str) -> bool {
    names.iter().any(|known| known.eq_ignore_ascii_case(value))
}
