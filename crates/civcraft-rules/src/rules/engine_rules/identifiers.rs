//! Freeciv engine identifier tables generated from the pinned source enums.
//! Source revision: 9ff184b6eb128ca636c7ad6269e27aa959600006.
//! Sources: gen_headers/enums/*.def and common/fc_types.h, player.h, tech.h, road.h, extras.h, unittype.h, city.c.
//! Regenerate these lists from their enum/identifier definitions when updating Freeciv.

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
    #[allow(dead_code, reason = "complete Freeciv vocabulary; the tables use a subset")]
    pub enum RequirementKind, names = REQUIREMENT_KINDS {
        None => "None",
        Achievement => "Achievement",
        Action => "Action",
        Activity => "Activity",
        Tech => "Tech",
        Age => "Age",
        Ai => "AI",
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
        MinCulture => "MinCulture",
        MinForeignPct => "MinForeignPct",
        MinHitPoints => "MinHitPoints",
        MinLatitude => "MinLatitude",
        MinMoveFrags => "MinMoveFrags",
        MinSize => "MinSize",
        MinTechs => "MinTechs",
        MinVeteran => "MinVeteran",
        MinYear => "MinYear",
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
    /// Freeciv action identifiers (`gen_headers/enums/actions_enums.def`),
    /// in engine enum order. Ruleset action names resolve to these at load;
    /// the simulation names actions only through this type.
    #[allow(dead_code, reason = "complete Freeciv vocabulary; the tables use a subset")]
    pub enum ActionId, names = ACTION_NAMES {
        EstablishEmbassy => "Establish Embassy",
        EstablishEmbassyStay => "Establish Embassy Stay",
        InvestigateCity => "Investigate City",
        InvestigateCitySpendUnit => "Investigate City Spend Unit",
        PoisonCity => "Poison City",
        PoisonCityEscape => "Poison City Escape",
        StealGold => "Steal Gold",
        StealGoldEscape => "Steal Gold Escape",
        SabotageCity => "Sabotage City",
        SabotageCityEscape => "Sabotage City Escape",
        TargetedSabotageCity => "Targeted Sabotage City",
        TargetedSabotageCityEscape => "Targeted Sabotage City Escape",
        SabotageCityProduction => "Sabotage City Production",
        SabotageCityProductionEscape => "Sabotage City Production Escape",
        StealTech => "Steal Tech",
        StealTechEscapeExpected => "Steal Tech Escape Expected",
        TargetedStealTech => "Targeted Steal Tech",
        TargetedStealTechEscapeExpected => "Targeted Steal Tech Escape Expected",
        InciteCity => "Incite City",
        InciteCityEscape => "Incite City Escape",
        EstablishTradeRoute => "Establish Trade Route",
        EnterMarketplace => "Enter Marketplace",
        HelpWonder => "Help Wonder",
        BribeUnit => "Bribe Unit",
        BribeStack => "Bribe Stack",
        CaptureUnits => "Capture Units",
        SabotageUnit => "Sabotage Unit",
        SabotageUnitEscape => "Sabotage Unit Escape",
        FoundCity => "Found City",
        JoinCity => "Join City",
        StealMaps => "Steal Maps",
        StealMapsEscape => "Steal Maps Escape",
        SuitcaseNuke => "Suitcase Nuke",
        SuitcaseNukeEscape => "Suitcase Nuke Escape",
        ExplodeNuclear => "Explode Nuclear",
        NukeCity => "Nuke City",
        NukeUnits => "Nuke Units",
        DestroyCity => "Destroy City",
        ExpelUnit => "Expel Unit",
        DisbandUnitRecover => "Disband Unit Recover",
        DisbandUnit => "Disband Unit",
        HomeCity => "Home City",
        UnitMakeHomeless => "Unit Make Homeless",
        UpgradeUnit => "Upgrade Unit",
        ConvertUnit => "Convert Unit",
        AirliftUnit => "Airlift Unit",
        Attack => "Attack",
        Attack2 => "Attack 2",
        SuicideAttack => "Suicide Attack",
        SuicideAttack2 => "Suicide Attack 2",
        SurgicalStrikeBuilding => "Surgical Strike Building",
        SurgicalStrikeProduction => "Surgical Strike Production",
        ConquerCityShrink => "Conquer City Shrink",
        ConquerCityShrink2 => "Conquer City Shrink 2",
        ConquerCityShrink3 => "Conquer City Shrink 3",
        ConquerCityShrink4 => "Conquer City Shrink 4",
        Bombard => "Bombard",
        Bombard2 => "Bombard 2",
        Bombard3 => "Bombard 3",
        Bombard4 => "Bombard 4",
        BombardLethal => "Bombard Lethal",
        BombardLethal2 => "Bombard Lethal 2",
        BuildRoad => "Build Road",
        BuildRoad2 => "Build Road 2",
        BuildIrrigation => "Build Irrigation",
        BuildIrrigation2 => "Build Irrigation 2",
        BuildMine => "Build Mine",
        BuildMine2 => "Build Mine 2",
        BuildBase => "Build Base",
        BuildBase2 => "Build Base 2",
        Pillage => "Pillage",
        Pillage2 => "Pillage 2",
        TransportBoard => "Transport Board",
        TransportBoard2 => "Transport Board 2",
        TransportBoard3 => "Transport Board_3",
        TransportDeboard => "Transport Deboard",
        TransportEmbark => "Transport Embark",
        TransportEmbark2 => "Transport Embark 2",
        TransportEmbark3 => "Transport Embark 3",
        TransportEmbark4 => "Transport Embark 4",
        TransportDisembark => "Transport Disembark",
        TransportDisembark2 => "Transport Disembark 2",
        TransportDisembark3 => "Transport Disembark 3",
        TransportDisembark4 => "Transport Disembark 4",
        TransportLoad => "Transport Load",
        TransportLoad2 => "Transport Load 2",
        TransportLoad3 => "Transport Load 3",
        TransportUnload => "Transport Unload",
        SpreadPlague => "Spread Plague",
        SpyAttack => "Spy Attack",
        ConquerExtras => "Conquer Extras",
        ConquerExtras2 => "Conquer Extras 2",
        ConquerExtras3 => "Conquer Extras 3",
        ConquerExtras4 => "Conquer Extras 4",
        EnterHut => "Enter Hut",
        EnterHut2 => "Enter Hut 2",
        EnterHut3 => "Enter Hut 3",
        EnterHut4 => "Enter Hut 4",
        FrightenHut => "Frighten Hut",
        FrightenHut2 => "Frighten Hut 2",
        FrightenHut3 => "Frighten Hut 3",
        FrightenHut4 => "Frighten Hut 4",
        HealUnit => "Heal Unit",
        HealUnit2 => "Heal Unit 2",
        ParadropUnit => "Paradrop Unit",
        ParadropUnitConquer => "Paradrop Unit Conquer",
        ParadropUnitFrighten => "Paradrop Unit Frighten",
        ParadropUnitFrightenConquer => "Paradrop Unit Frighten Conquer",
        ParadropUnitEnter => "Paradrop Unit Enter",
        ParadropUnitEnterConquer => "Paradrop Unit Enter Conquer",
        WipeUnits => "Wipe Units",
        SpyEscape => "Spy Escape",
        UnitMove => "Unit Move",
        UnitMove2 => "Unit Move 2",
        UnitMove3 => "Unit Move 3",
        Teleport => "Teleport",
        Teleport2 => "Teleport2",
        Teleport3 => "Teleport3",
        TeleportConquer => "Teleport Conquer",
        TeleportFrighten => "Teleport Frighten",
        TeleportFrightenConquer => "Teleport Frighten Conquer",
        TeleportEnter => "Teleport Enter",
        TeleportEnterConquer => "Teleport Enter Conquer",
        Clean => "Clean",
        Clean2 => "Clean 2",
        CollectRansom => "Collect Ransom",
        Fortify => "Fortify",
        Fortify2 => "Fortify 2",
        Cultivate => "Cultivate",
        Cultivate2 => "Cultivate 2",
        Plant => "Plant",
        Plant2 => "Plant 2",
        TransformTerrain => "Transform Terrain",
        TransformTerrain2 => "Transform Terrain 2",
        Scout => "Scout",
        GainVeterancy => "Gain Veterancy",
        Escape => "Escape",
        CivilWar => "Civil War",
        FinishUnit => "Finish Unit",
        FinishBuilding => "Finish Building",
        UserAction1 => "User Action 1",
        UserAction2 => "User Action 2",
        UserAction3 => "User Action 3",
        UserAction4 => "User Action 4",
    }
}

identifier_enum! {
    /// Freeciv engine effect types, in engine enum order.
    #[allow(dead_code, reason = "complete Freeciv vocabulary; the tables use a subset")]
    pub enum EffectKind, names = EFFECT_NAMES {
        TechParasite => "Tech_Parasite",
        Airlift => "Airlift",
        AnyGovernment => "Any_Government",
        CapitalCity => "Capital_City",
        EnableNuke => "Enable_Nuke",
        EnableSpace => "Enable_Space",
        SpecialistOutput => "Specialist_Output",
        OutputBonus => "Output_Bonus",
        OutputBonus2 => "Output_Bonus_2",
        OutputAddTile => "Output_Add_Tile",
        OutputIncTile => "Output_Inc_Tile",
        OutputPerTile => "Output_Per_Tile",
        OutputWastePct => "Output_Waste_Pct",
        ForceContent => "Force_Content",
        GiveImmTech => "Give_Imm_Tech",
        GrowthFood => "Growth_Food",
        ShrinkFood => "Shrink_Food",
        HaveEmbassies => "Have_Embassies",
        MakeContent => "Make_Content",
        MakeContentMil => "Make_Content_Mil",
        MakeContentMilPer => "Make_Content_Mil_Per",
        MakeHappy => "Make_Happy",
        NoAnarchy => "No_Anarchy",
        NukeProof => "Nuke_Proof",
        PolluPopPct => "Pollu_Pop_Pct",
        PolluPopPct2 => "Pollu_Pop_Pct_2",
        PolluProdPct => "Pollu_Prod_Pct",
        RevealCities => "Reveal_Cities",
        RevealMap => "Reveal_Map",
        InciteCostPct => "Incite_Cost_Pct",
        SizeAdj => "Size_Adj",
        SizeUnlimit => "Size_Unlimit",
        SsStructural => "SS_Structural",
        SsComponent => "SS_Component",
        SsModule => "SS_Module",
        SpyResistant => "Spy_Resistant",
        MoveBonus => "Move_Bonus",
        UnitNoLosePop => "Unit_No_Lose_Pop",
        UnitRecover => "Unit_Recover",
        UpgradeUnit => "Upgrade_Unit",
        UpkeepFree => "Upkeep_Free",
        NoUnhappy => "No_Unhappy",
        VeteranBuild => "Veteran_Build",
        VeteranCombat => "Veteran_Combat",
        VeteranWork => "Veteran_Work",
        HpRegen => "HP_Regen",
        CityVisionRadiusSq => "City_Vision_Radius_Sq",
        UnitVisionRadiusSq => "Unit_Vision_Radius_Sq",
        DefendBonus => "Defend_Bonus",
        TraderoutePct => "Traderoute_Pct",
        GainAiLove => "Gain_AI_Love",
        TurnYears => "Turn_Years",
        SlowDownTimeline => "Slow_Down_Timeline",
        CivilWarChance => "Civil_War_Chance",
        CivilWarCityBonus => "Civil_War_City_Bonus",
        MigrationPct => "Migration_Pct",
        EmpireSizeBase => "Empire_Size_Base",
        EmpireSizeStep => "Empire_Size_Step",
        MaxRates => "Max_Rates",
        MartialLawByUnit => "Martial_Law_By_Unit",
        MartialLawMax => "Martial_Law_Max",
        RaptureGrow => "Rapture_Grow",
        RevolutionUnhappiness => "Revolution_Unhappiness",
        InspirePartisans => "Inspire_Partisans",
        HappinessToGold => "Happiness_To_Gold",
        Fanatics => "Fanatics",
        NoDiplomacy => "No_Diplomacy",
        TradeRevenueBonus => "Trade_Revenue_Bonus",
        UnhappyFactor => "Unhappy_Factor",
        UpkeepPct => "Upkeep_Pct",
        UnitUpkeepFreePerCity => "Unit_Upkeep_Free_Per_City",
        OutputWaste => "Output_Waste",
        OutputWasteByDistance => "Output_Waste_By_Distance",
        OutputPenaltyTile => "Output_Penalty_Tile",
        OutputIncTileCelebrate => "Output_Inc_Tile_Celebrate",
        CityUnhappySize => "City_Unhappy_Size",
        CityRadiusSq => "City_Radius_Sq",
        CityBuildSlots => "City_Build_Slots",
        UpgradePricePct => "Upgrade_Price_Pct",
        VisibleWalls => "Visible_Walls",
        TechCostPct => "Tech_Cost_Pct",
        Shield2GoldPct => "Shield2Gold_Pct",
        TileWorkable => "Tile_Workable",
        CityImage => "City_Image",
        BuildingBuildCostPct => "Building_Build_Cost_Pct",
        MaxTradeRoutes => "Max_Trade_Routes",
        GovCenter => "Gov_Center",
        CombatRounds => "Combat_Rounds",
        BuildingBuyCostPct => "Building_Buy_Cost_Pct",
        UnitBuildCostPct => "Unit_Build_Cost_Pct",
        UnitBuyCostPct => "Unit_Buy_Cost_Pct",
        NotTechSource => "Not_Tech_Source",
        EnemyCitizenUnhappyPct => "Enemy_Citizen_Unhappy_Pct",
        IrrigationPct => "Irrigation_Pct",
        MiningPct => "Mining_Pct",
        OutputTilePunishPct => "Output_Tile_Punish_Pct",
        UnitBribeCostPct => "Unit_Bribe_Cost_Pct",
        Victory => "Victory",
        Performance => "Performance",
        History => "History",
        NationalPerformance => "National_Performance",
        NationalHistory => "National_History",
        TurnFragments => "Turn_Fragments",
        MaxStolenGoldPm => "Max_Stolen_Gold_Pm",
        ThiefsSharePm => "Thiefs_Share_Pm",
        RetirePct => "Retire_Pct",
        IllegalActionMoveCost => "Illegal_Action_Move_Cost",
        HaveContacts => "Have_Contacts",
        CasusBelliCaught => "Casus_Belli_Caught",
        CasusBelliSuccess => "Casus_Belli_Success",
        ActionOddsPct => "Action_Odds_Pct",
        BorderVision => "Border_Vision",
        StealingsIgnore => "Stealings_Ignore",
        OutputWasteByRelDistance => "Output_Waste_By_Rel_Distance",
        BuildingSaboteurResistant => "Building_Saboteur_Resistant",
        UnitSlots => "Unit_Slots",
        AttackBonus => "Attack_Bonus",
        ConquestTechPct => "Conquest_Tech_Pct",
        ActionSuccessActorMoveCost => "Action_Success_Actor_Move_Cost",
        ActionSuccessTargetMoveCost => "Action_Success_Target_Move_Cost",
        InfraPoints => "Infra_Points",
        FortifyDefenseBonus => "Fortify_Defense_Bonus",
        MapsStolenPct => "Maps_Stolen_Pct",
        UnitShieldValuePct => "Unit_Shield_Value_Pct",
        CasusBelliComplete => "Casus_Belli_Complete",
        IllegalActionHpCost => "Illegal_Action_HP_Cost",
        PopcostFree => "Popcost_Free",
        HealUNitPct => "Heal_UNit_Pct",
        NukeBlastRadius1Sq => "Nuke_Blast_Radius_1_Sq",
        ActionResistPct => "Action_Resist_Pct",
        OutputBonusAbsolute => "Output_Bonus_Absolute",
        MinHpPct => "Min_HP_Pct",
        HpRegen2 => "HP_Regen_2",
        TechParasitePctMax => "Tech_Parasite_Pct_Max",
        HealthPct => "Health_Pct",
        ActivityTime => "Activity_Time",
        SurplusWastePct => "Surplus_Waste_Pct",
        SurplusWastePctByRelDistance => "Surplus_Waste_Pct_By_Rel_Distance",
        TechLeakage => "Tech_Leakage",
        ImprUpkeepReduction => "Impr_Upkeep_Reduction",
        CulturePct => "Culture_Pct",
        UserEffect1 => "User_Effect_1",
        UserEffect2 => "User_Effect_2",
        UserEffect3 => "User_Effect_3",
        UserEffect4 => "User_Effect_4",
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
    "DisasterProof",
    "Indestructible",
    "Barracks",
];

pub(super) const GOV_FLAG_NAMES: &[&str] = &[
    "ShieldToGold",
    // BIQ GOVT `commerceBonus` (the celebration trade bonus).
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

pub(super) const AI_LEVEL_NAMES: &[&str] = &[
    "Restricted",
    "Novice",
    "Easy",
    "Normal",
    "Hard",
    "Cheating",
    "Experimental",
    "Away",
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
        DiplomatDefense => "DiplomatDefense",
        IrrigationSource => "IrrigationSource",
        AllowsFarmlandOnDesert => "AllowsFarmlandOnDesert",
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
    "Diplomat",
    "CoastStrict",
    "Coast",
    "Spy",
    "Only_Native_Attack",
    "Fanatic",
    "GameLoss",
    "Unique",
    "EvacuateFirst",
    "SuperSpy",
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
    "TradeRoute",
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
    "Helicopter",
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
