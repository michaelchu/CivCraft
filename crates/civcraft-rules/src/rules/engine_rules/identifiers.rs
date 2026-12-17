//! Campaign identifier tables adapted from the pinned source enums.
//! Source revision: 9ff184b6eb128ca636c7ad6269e27aa959600006.
//! Sources: gen_headers/enums/*.def and common/fc_types.h, player.h, tech.h, road.h, extras.h, unittype.h, city.c.
//! Keep actions and effects limited to the campaign vocabulary. Enum positions are internal indexes.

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
        Achievement => "Achievement",
        Action => "Action",
        Activity => "Activity",
        Tech => "Tech",
        Age => "Age",
        CityStatus => "CityStatus",
        CityTile => "CityTile",
        Counter => "Counter",
        DiplRel => "DiplRel",
        DiplRelTile => "DiplRelTile",
        DiplRelTileOther => "DiplRelTileOther",
        DiplRelUnitAny => "DiplRelUnitAny",
        DiplRelUnitAnyOther => "DiplRelUnitAnyOther",
        Extra => "Extra",
        ExtraFlag => "ExtraFlag",
        FormAge => "FormAge",
        FutureTechs => "FutureTechs",
        Good => "Good",
        Gov => "Gov",
        GovFlag => "GovFlag",
        Building => "Building",
        BuildingFlag => "BuildingFlag",
        BuildingGenus => "BuildingGenus",
        MaxLatitude => "MaxLatitude",
        MaxTopUnitsOnTile => "MaxTopUnitsOnTile",
        MaxUnitsOnTile => "MaxUnitsOnTile",
        MinCalFrag => "MinCalFrag",
        MinCities => "MinCities",
        MinForeignPct => "MinForeignPct",
        MinHitPoints => "MinHitPoints",
        MinLatitude => "MinLatitude",
        MinMoveFrags => "MinMoveFrags",
        MinSize => "MinSize",
        MinTechs => "MinTechs",
        MinVeteran => "MinVeteran",
        Nation => "Nation",
        Nationality => "Nationality",
        NationGroup => "NationGroup",
        OriginalOwner => "OriginalOwner",
        OutputType => "OutputType",
        PlayerFlag => "PlayerFlag",
        PlayerState => "PlayerState",
        RoadFlag => "RoadFlag",
        ServerSetting => "ServerSetting",
        Site => "Site",
        Specialist => "Specialist",
        Style => "Style",
        TechFlag => "TechFlag",
        Terrain => "Terrain",
        TerrainAlter => "TerrainAlter",
        TerrainClass => "TerrainClass",
        TerrainFlag => "TerrainFlag",
        Tiledef => "Tiledef",
        TiledefConnected => "TiledefConnected",
        Topology => "Topology",
        UnitClassFlag => "UnitClassFlag",
        UnitClass => "UnitClass",
        UnitState => "UnitState",
        UnitTypeFlag => "UnitTypeFlag",
        UnitType => "UnitType",
        Wrap => "Wrap",
    }
}

identifier_enum! {
    /// Actions referenced by campaign tables and simulation code.
    pub enum ActionId, names = ACTION_NAMES {
        HelpWonder => "Help Wonder",
        CaptureUnits => "Capture Units",
        FoundCity => "Found City",
        JoinCity => "Join City",
        ExplodeNuclear => "Explode Nuclear",
        NukeCity => "Nuke City",
        NukeUnits => "Nuke Units",
        DisbandUnitRecover => "Disband Unit Recover",
        DisbandUnit => "Disband Unit",
        HomeCity => "Home City",
        UpgradeUnit => "Upgrade Unit",
        AirliftUnit => "Airlift Unit",
        Attack => "Attack",
        SuicideAttack => "Suicide Attack",
        ConquerCityShrink => "Conquer City Shrink",
        ConquerCityShrink2 => "Conquer City Shrink 2",
        Bombard => "Bombard",
        BuildRoad => "Build Road",
        BuildIrrigation => "Build Irrigation",
        BuildMine => "Build Mine",
        BuildBase => "Build Base",
        Pillage => "Pillage",
        TransportBoard => "Transport Board",
        TransportDeboard => "Transport Deboard",
        TransportEmbark => "Transport Embark",
        TransportDisembark => "Transport Disembark",
        TransportDisembark2 => "Transport Disembark 2",
        TransportUnload => "Transport Unload",
        EnterHut => "Enter Hut",
        ParadropUnitEnter => "Paradrop Unit Enter",
        ParadropUnitEnterConquer => "Paradrop Unit Enter Conquer",
        UnitMove => "Unit Move",
        Clean => "Clean",
        CollectRansom => "Collect Ransom",
        Fortify => "Fortify",
        Cultivate => "Cultivate",
        Plant => "Plant",
        GainVeterancy => "Gain Veterancy",
    }
}

identifier_enum! {
    /// Effect queries supported by the campaign.
    pub enum EffectKind, names = EFFECT_NAMES {
        Airlift => "Airlift",
        AnyGovernment => "Any_Government",
        SpecialistOutput => "Specialist_Output",
        OutputBonus => "Output_Bonus",
        OutputAddTile => "Output_Add_Tile",
        OutputIncTile => "Output_Inc_Tile",
        OutputPerTile => "Output_Per_Tile",
        OutputWastePct => "Output_Waste_Pct",
        ForceContent => "Force_Content",
        HaveEmbassies => "Have_Embassies",
        MakeContent => "Make_Content",
        NoAnarchy => "No_Anarchy",
        NukeProof => "Nuke_Proof",
        RevealCities => "Reveal_Cities",
        RevealMap => "Reveal_Map",
        MoveBonus => "Move_Bonus",
        UnitNoLosePop => "Unit_No_Lose_Pop",
        UpgradeUnit => "Upgrade_Unit",
        UpkeepFree => "Upkeep_Free",
        CityVisionRadiusSq => "City_Vision_Radius_Sq",
        DefendBonus => "Defend_Bonus",
        EmpireSizeBase => "Empire_Size_Base",
        MaxRates => "Max_Rates",
        MartialLawByUnit => "Martial_Law_By_Unit",
        MartialLawMax => "Martial_Law_Max",
        RaptureGrow => "Rapture_Grow",
        RevolutionUnhappiness => "Revolution_Unhappiness",
        HappinessToGold => "Happiness_To_Gold",
        NoDiplomacy => "No_Diplomacy",
        OutputWaste => "Output_Waste",
        OutputWasteByDistance => "Output_Waste_By_Distance",
        OutputPenaltyTile => "Output_Penalty_Tile",
        CityRadiusSq => "City_Radius_Sq",
        IrrigationPct => "Irrigation_Pct",
        MiningPct => "Mining_Pct",
        Performance => "Performance",
        History => "History",
        NationalPerformance => "National_Performance",
        NationalHistory => "National_History",
        AttackBonus => "Attack_Bonus",
        ActionSuccessActorMoveCost => "Action_Success_Actor_Move_Cost",
        FortifyDefenseBonus => "Fortify_Defense_Bonus",
        CulturePct => "Culture_Pct",
    }
}

pub(super) const CITY_STATUS_NAMES: &[&str] = &[
    "OwnedByOriginal",
    "Starved",
    "Disorder",
    "Celebration",
    "Transferred",
    "CapitalConnected",
];

pub(super) const BUILDING_FLAG_NAMES: &[&str] = &[
    "VisibleByOthers",
    "SaveSmallWonder",
    "Gold",
    "Infra",
    "Indestructible",
    "Barracks",
];

pub(super) const GOV_FLAG_NAMES: &[&str] = &[
    "ShieldToGold",
    // BIQ GOVT `commerceBonus` (extra commerce on productive tiles).
    "CommerceBonus",
];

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

pub(super) const PLAYER_STATE_NAMES: &[&str] = &["Barbarian", "HasCapital"];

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

pub(super) const IMPR_GENUS_NAMES: &[&str] = &[
    "GreatWonder",
    "SmallWonder",
    "Improvement",
    "Special",
    "Convert",
];

pub(super) const PLAYER_FLAG_NAMES: &[&str] = &["ai", "ScenarioReserved", "FirstCity"];

pub(super) const TOPOLOGY_NAMES: &[&str] = &["ISO", "Hex", "WrapX", "WrapY"];

pub(super) const WRAP_NAMES: &[&str] = &["WrapX", "WrapY"];

identifier_enum! {
    /// Technology flags (Freeciv `tech_flag_id`, gen_headers/enums/tech_enums.def).
    /// The flag strings in tech records stay data; code names a flag by this type.
    pub enum TechFlag, names = TECH_FLAG_NAMES {
        BonusTech => "Bonus_Tech",
        Bridge => "Bridge",
        BuildAirborne => "Build_Airborne",
    }
}

pub(super) const ROAD_FLAG_NAMES: &[&str] = &["River", "UnrestrictedInfra", "JumpFrom", "JumpTo"];

identifier_enum! {
    /// Extra flags: Freeciv's built-in `extra_flag_id` values
    /// (gen_headers/enums/terrain_enums.def), then the flags the campaign
    /// defines itself. Extra records keep their flag strings as data; code
    /// names a flag by this type.
    pub enum ExtraFlag, names = EXTRA_FLAG_NAMES {
        NativeTile => "NativeTile",
        Refuel => "Refuel",
        TerrChangeRemoves => "TerrChangeRemoves",
        AutoOnCityCenter => "AutoOnCityCenter",
        AlwaysOnCityCenter => "AlwaysOnCityCenter",
        ConnectLand => "ConnectLand",
        GlobalWarming => "GlobalWarming",
        NuclearWinter => "NuclearWinter",
        ShowFlag => "ShowFlag",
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
    "IgZOC",
    "NonMil",
    "IgTer",
    "FieldUnit",
    "Provoking",
    "NeverProtects",
    "Workers",
    "CoastStrict",
    "Coast",
    "Only_Native_Attack",
    "Fanatic",
    "GameLoss",
    "Unique",
    "EvacuateFirst",
    "NoHome",
    "Unreserved",
    "CityBuster",
    "NoBuild",
    "BadWallAttacker",
    "BadCityDefender",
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
    "HelpWonder",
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
    "ShieldToGold",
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
