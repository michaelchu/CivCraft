//! The campaign's terrain extras and roads.
//!
//! An extra is a tile feature: a road, a mine, a river, a base, a resource.
//! `requirements` say where it can be built, `native_to` which unit classes
//! can enter or defend on it, and `conflicts` which extras it replaces.

use super::Requirement;
use super::RequirementKind::{
    CityTile, Extra, MaxLatitude, MinLatitude, Tech, Terrain, TerrainClass, TerrainFlag, UnitClass,
    UnitTypeFlag,
};
use super::RequirementRange::{Local, Player, Tile};
use super::action_enablers::{Req, is, not, requirements};
use super::loader::resolve_requirements;
use std::sync::OnceLock;

/// An extra as written in the table. Omitted fields take the values in `BASE`.
struct ExtraSpec {
    /// Section suffix in the original ruleset, such as `oil_well`.
    id: &'static str,
    /// The rule name saves and requirements use, such as `Oil Well`.
    name: &'static str,
    /// A different player-facing name, when there is one.
    display_name: Option<&'static str>,
    flags: &'static [&'static str],
    /// Unit classes that can enter and defend on it. `None` for extras
    /// that are not terrain a unit can stand on.
    native_to: Option<&'static [&'static str]>,
    conflicts: &'static [&'static str],
    /// Extras this one can be built across, such as a road over a river.
    bridged_over: &'static [&'static str],
    /// Turns to build, overriding the terrain's. Zero defers to the terrain.
    build_time: i32,
    build_time_factor: i32,
    removal_time: i32,
    removal_time_factor: i32,
    /// Percent defense bonus for native units.
    defense_bonus: i32,
    requirements: &'static [Req],
}

const BASE: ExtraSpec = ExtraSpec {
    id: "",
    name: "",
    display_name: None,
    flags: &[],
    native_to: None,
    conflicts: &[],
    bridged_over: &[],
    build_time: 0,
    build_time_factor: 1,
    removal_time: 0,
    removal_time_factor: 1,
    defense_bonus: 0,
    requirements: &[],
};

pub struct ExtraRule {
    pub id: &'static str,
    pub name: &'static str,
    pub display_name: &'static str,
    pub flags: &'static [&'static str],
    pub native_to: Option<&'static [&'static str]>,
    pub conflicts: &'static [&'static str],
    pub bridged_over: &'static [&'static str],
    pub build_time: i32,
    pub build_time_factor: i32,
    pub removal_time: i32,
    pub removal_time_factor: i32,
    pub defense_bonus: i32,
    pub requirements: Vec<Requirement>,
}

impl ExtraRule {
    /// The section name this extra had in the original ruleset, used in
    /// diagnostics.
    pub fn section(&self) -> String {
        format!("extra_{}", self.id)
    }

    /// Whether this extra's record lists `flag` (Freeciv's case-insensitive
    /// flag lookup against the record's data strings).
    pub fn has_flag(&self, flag: super::ExtraFlag) -> bool {
        self.flags
            .iter()
            .any(|f| f.eq_ignore_ascii_case(flag.name()))
    }

    /// Whether `name` is this extra's rule name, id or display name.
    fn is_called(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
            || self.id.eq_ignore_ascii_case(name)
            || self.display_name.eq_ignore_ascii_case(name)
    }
}

/// A road-like extra: its movement cost and how units move along it.
pub struct RoadRule {
    pub id: &'static str,
    pub name: &'static str,
    /// Movement fragments to move along it, or -1 for none.
    pub move_cost: i32,
    /// `Cardinal`, `Relaxed` or `FastAlways` when set.
    pub move_mode: Option<&'static str>,
}

#[rustfmt::skip]
static EXTRAS: &[ExtraSpec] = &[
    ExtraSpec { id: "irrigation", name: "Irrigation", flags: &["IrrigationSource"], conflicts: &["Mine", "Oil Well"], ..BASE },
    ExtraSpec { id: "mine", name: "Mine", conflicts: &["Irrigation", "Farmland"], requirements: &[not(TerrainClass, "Oceanic", Tile).quietly(), not(UnitClass, "Sea", Local).quietly()], ..BASE },
    ExtraSpec { id: "oil_well", name: "Oil Well", conflicts: &["Irrigation", "Farmland"], requirements: &[is(Tech, "Refining", Player), is(TerrainFlag, "Oil", Tile).quietly(), is(Extra, "Mine", Tile), not(UnitClass, "Sea", Local).quietly()], ..BASE },
    ExtraSpec { id: "oil_platform", name: "Oil Platform", conflicts: &["Buoy"], requirements: &[is(Tech, "Miniaturization", Player), is(Terrain, "Deep Ocean", Tile)], ..BASE },
    ExtraSpec { id: "pollution", name: "Pollution", flags: &["GlobalWarming"], requirements: &[not(TerrainFlag, "NoPollution", Tile).quietly()], ..BASE },
    ExtraSpec { id: "hut", name: "Hut", display_name: Some("Minor Tribe Village"), requirements: &[is(TerrainClass, "Land", Tile), is(MaxLatitude, "980", Tile), is(MinLatitude, "-980", Tile)], ..BASE },
    ExtraSpec { id: "farmland", name: "Farmland", conflicts: &["Mine", "Oil Well"], requirements: &[is(Tech, "Sanitation", Player), is(Extra, "Irrigation", Tile)], ..BASE },
    ExtraSpec { id: "fallout", name: "Fallout", flags: &["NuclearWinter"], requirements: &[not(TerrainFlag, "NoPollution", Tile).quietly()], ..BASE },
    ExtraSpec { id: "fort", name: "Fort", flags: &["NativeTile", "DiplomatDefense"], native_to: Some(&["Land", "Small Land", "Merchant", "Big Land"]), build_time_factor: 2, requirements: &[is(Tech, "Construction", Player), is(TerrainClass, "Land", Tile), is(UnitTypeFlag, "Fortress", Local), not(CityTile, "Center", Tile).quietly(), not(Extra, "Radar Tower", Tile), not(Extra, "Airfield", Tile), not(Extra, "Outpost", Tile)], ..BASE },
    ExtraSpec { id: "fortress", name: "Fortress", flags: &["NativeTile", "DiplomatDefense"], native_to: Some(&["Land", "Small Land", "Merchant", "Big Land"]), build_time: 16, build_time_factor: 2, requirements: &[is(Extra, "Fort", Tile), is(Tech, "Construction", Player), is(TerrainClass, "Land", Tile), is(UnitTypeFlag, "Fortress", Local), not(CityTile, "Center", Tile).quietly(), not(Extra, "River", Tile)], ..BASE },
    // conquests.biq TFRM: 16 turns and Construction. Civilopedia: only on a Fortress.
    ExtraSpec { id: "barricade", name: "Barricade", flags: &["NativeTile", "DiplomatDefense"], native_to: Some(&["Land", "Small Land", "Merchant", "Big Land"]), build_time: 16, requirements: &[is(Extra, "Fortress", Tile), is(Tech, "Construction", Player), is(TerrainClass, "Land", Tile), is(UnitTypeFlag, "Fortress", Local), not(CityTile, "Center", Tile).quietly()], ..BASE },
    // conquests.biq TFRM: 1 turn and Flight. Civilopedia: only on a tile that is
    // empty or has a road or railroad. The rest of the site rule is
    // `base_site_allowed`.
    ExtraSpec { id: "airfield", name: "Airfield", flags: &["Refuel", "ParadropFrom"], native_to: Some(&["Air", "Helicopter", "Missile"]), build_time: 1, requirements: &[is(Tech, "Flight", Player), is(TerrainClass, "Land", Tile), is(UnitTypeFlag, "Workers", Local), not(CityTile, "Center", Tile).quietly(), not(Extra, "Irrigation", Tile), not(Extra, "Mine", Tile), not(Extra, "Fort", Tile), not(Extra, "Radar Tower", Tile), not(Extra, "Outpost", Tile)], ..BASE },
    // conquests.biq TFRM: 1 turn and Masonry. Civilopedia: mines, irrigation and
    // roads may share its tile.
    ExtraSpec { id: "outpost", name: "Outpost", native_to: Some(&[]), build_time: 1, requirements: &[is(Tech, "Masonry", Player), is(TerrainClass, "Land", Tile), is(UnitTypeFlag, "Workers", Local), not(CityTile, "Center", Tile).quietly(), not(Extra, "Fort", Tile), not(Extra, "Radar Tower", Tile), not(Extra, "Airfield", Tile)], ..BASE },
    // conquests.biq TFRM: 1 turn and Advanced Flight. The rest of the site
    // rule is `base_site_allowed`.
    ExtraSpec { id: "radar_tower", name: "Radar Tower", native_to: Some(&[]), build_time: 1, requirements: &[is(Tech, "Advanced Flight", Player), is(TerrainClass, "Land", Tile), is(UnitTypeFlag, "Workers", Local), not(CityTile, "Center", Tile).quietly(), not(Extra, "Fort", Tile), not(Extra, "Airfield", Tile), not(Extra, "Outpost", Tile)], ..BASE },
    ExtraSpec { id: "buoy", name: "Buoy", flags: &["ShowFlag"], conflicts: &["Oil Platform"], build_time: 3, requirements: &[is(Tech, "Flight", Player), is(TerrainClass, "Oceanic", Tile), is(UnitTypeFlag, "Workers", Local), not(CityTile, "Center", Tile).quietly()], ..BASE },
    ExtraSpec { id: "ruins", name: "Ruins", flags: &["TerrChangeRemoves"], requirements: &[is(TerrainClass, "Land", Tile), not(CityTile, "Center", Tile).quietly()], ..BASE },
    ExtraSpec { id: "road", name: "Road", flags: &["NativeTile", "AlwaysOnCityCenter"], native_to: Some(&["Land", "Small Land", "Big Land", "Merchant"]), bridged_over: &["River"], build_time: 6, requirements: &[is(UnitTypeFlag, "Workers", Local), not(UnitClass, "Sea", Local).quietly(), is(TerrainClass, "Land", Tile)], ..BASE },
    ExtraSpec { id: "railroad", name: "Railroad", flags: &["NativeTile", "AutoOnCityCenter"], native_to: Some(&["Land", "Small Land", "Big Land", "Merchant"]), bridged_over: &["River"], build_time: 12, requirements: &[is(Tech, "Steam Power", Player), is(Extra, "Road", Tile), is(UnitTypeFlag, "Workers", Local), not(UnitClass, "Sea", Local).quietly(), is(TerrainClass, "Land", Tile)], ..BASE },
    ExtraSpec { id: "maglev", name: "Maglev", flags: &["NativeTile", "AutoOnCityCenter"], native_to: Some(&["Land", "Small Land"]), bridged_over: &["River"], build_time: 3, requirements: &[is(Tech, "Superconductor", Player), is(Extra, "Railroad", Tile), is(UnitTypeFlag, "Workers", Local), not(UnitClass, "Sea", Local).quietly(), is(TerrainClass, "Land", Tile)], ..BASE },
    // defense_bonus: conquests.biq RULE riverDefensiveBonus (see
    // river_defense_bonus_matches_the_conquests_biq). native_to drops
    // civ2civ3's "Trireme": ships never sail rivers (owner decision, Civ III;
    // see AGENTS.md).
    ExtraSpec { id: "river", name: "River", flags: &["NativeTile", "IrrigationSource", "AllowsFarmlandOnDesert"], native_to: Some(&["Land", "Small Land", "Merchant"]), defense_bonus: 25, ..BASE },
    ExtraSpec { id: "gold", name: "Gold", ..BASE },
    ExtraSpec { id: "iron", name: "Iron", ..BASE },
    ExtraSpec { id: "game", name: "Game", ..BASE },
    ExtraSpec { id: "furs", name: "Furs", ..BASE },
    ExtraSpec { id: "coal", name: "Coal", ..BASE },
    ExtraSpec { id: "fish", name: "Fish", ..BASE },
    ExtraSpec { id: "fruit", name: "Fruit", ..BASE },
    ExtraSpec { id: "gems", name: "Gems", ..BASE },
    ExtraSpec { id: "buffalo", name: "Buffalo", ..BASE },
    ExtraSpec { id: "wheat", name: "Wheat", ..BASE },
    ExtraSpec { id: "oasis", name: "Oasis", flags: &["AllowsFarmlandOnDesert"], ..BASE },
    ExtraSpec { id: "peat", name: "Peat", ..BASE },
    ExtraSpec { id: "pheasant", name: "Pheasant", ..BASE },
    ExtraSpec { id: "resources", name: "Resources", ..BASE },
    ExtraSpec { id: "ivory", name: "Ivory", ..BASE },
    ExtraSpec { id: "silk", name: "Silk", ..BASE },
    ExtraSpec { id: "spice", name: "Spice", ..BASE },
    ExtraSpec { id: "whales", name: "Whales", ..BASE },
    ExtraSpec { id: "wine", name: "Wine", ..BASE },
    ExtraSpec { id: "oil", name: "Oil", ..BASE },
];

#[rustfmt::skip]
pub static ROADS: &[RoadRule] = &[
    RoadRule { id: "road", name: "road", move_cost: 2, move_mode: None },
    RoadRule { id: "railroad", name: "railroad", move_cost: 0, move_mode: None },
    RoadRule { id: "maglev", name: "maglev", move_cost: 0, move_mode: None },
    RoadRule { id: "river", name: "river", move_cost: -1, move_mode: None },
];

/// Every extra, in the order Freeciv lists them.
pub fn campaign_extras() -> &'static [ExtraRule] {
    static BUILT: OnceLock<Vec<ExtraRule>> = OnceLock::new();
    BUILT.get_or_init(|| {
        EXTRAS
            .iter()
            .map(|spec| {
                let mut reqs =
                    requirements(&format!("extra_{}", spec.id), "reqs", spec.requirements);
                resolve_requirements(&mut reqs);
                ExtraRule {
                    id: spec.id,
                    name: spec.name,
                    display_name: spec.display_name.unwrap_or(spec.name),
                    flags: spec.flags,
                    native_to: spec.native_to,
                    conflicts: spec.conflicts,
                    bridged_over: spec.bridged_over,
                    build_time: spec.build_time,
                    build_time_factor: spec.build_time_factor,
                    removal_time: spec.removal_time,
                    removal_time_factor: spec.removal_time_factor,
                    defense_bonus: spec.defense_bonus,
                    requirements: reqs,
                }
            })
            .collect()
    })
}

/// The extra with this rule name.
pub fn extra_by_name(name: &str) -> Option<&'static ExtraRule> {
    campaign_extras()
        .iter()
        .find(|extra| extra.name.eq_ignore_ascii_case(name))
}

/// The first extra called `name` by its rule name, id or display name.
pub fn extra_by_any_name(name: &str) -> Option<&'static ExtraRule> {
    campaign_extras().iter().find(|extra| extra.is_called(name))
}

pub fn road_by_name(name: &str) -> Option<&'static RoadRule> {
    ROADS
        .iter()
        .find(|road| road.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::super::{ExtraFlag, TechFlag};

    /// Code names extra and technology flags by type; the record strings stay
    /// data. Every typed flag keeps its Freeciv spelling, and every flag a
    /// campaign record carries resolves to a typed flag.
    #[test]
    fn extra_and_tech_flags_parse_from_their_record_names() {
        for &flag in ExtraFlag::ALL {
            assert_eq!(ExtraFlag::parse(flag.name()), Some(flag));
            assert_eq!(
                ExtraFlag::parse(&flag.name().to_ascii_lowercase()),
                Some(flag)
            );
        }
        for &flag in TechFlag::ALL {
            assert_eq!(TechFlag::parse(flag.name()), Some(flag));
        }
        for extra in super::campaign_extras() {
            for name in extra.flags {
                let flag = ExtraFlag::parse(name)
                    .unwrap_or_else(|| panic!("{}: unknown extra flag {name}", extra.name));
                assert!(extra.has_flag(flag));
            }
        }
        for record in &crate::rules::native::technologies().technologies {
            for name in &record.flags {
                assert!(
                    TechFlag::parse(name).is_some(),
                    "{}: unknown tech flag {name}",
                    record.name
                );
            }
        }
        let airfield = super::extra_by_name("Airfield").unwrap();
        assert!(airfield.has_flag(ExtraFlag::Refuel));
    }
}
