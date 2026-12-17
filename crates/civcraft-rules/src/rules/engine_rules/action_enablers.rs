//! Action enablers for the campaign's Freeciv-style action rules.
//!
//! Each enabler allows one action when every actor requirement and every
//! target requirement holds. Several enablers for one action are
//! alternatives. The table is in the order the evaluator visits them.

use super::{ActionEnabler, Requirement, RequirementKind, RequirementRange, RequirementValue};
use super::{ActionId, LoadError, ResolvedRequirementValue, RuleSourceLocation};
use RequirementKind::{
    Activity, BuildingGenus, CityTile, DiplRel, DiplRelTileOther, Extra, ExtraFlag, MaxUnitsOnTile,
    MinMoveFrags, Nation, PlayerState, Tech, TerrainAlter, TerrainClass, TerrainFlag, UnitClass,
    UnitClassFlag, UnitState, UnitTypeFlag,
};
use RequirementRange::{Local, Player, Tile};

/// A requirement as written in the table.
#[derive(Clone, Copy)]
pub(super) struct Req {
    pub(super) kind: RequirementKind,
    pub(super) name: &'static str,
    pub(super) range: RequirementRange,
    pub(super) present: bool,
    /// The requirement is omitted from help text.
    pub(super) quiet: bool,
}

/// The requirement holds.
pub(super) const fn is(kind: RequirementKind, name: &'static str, range: RequirementRange) -> Req {
    Req {
        kind,
        name,
        range,
        present: true,
        quiet: false,
    }
}

/// The requirement must not hold.
pub(super) const fn not(kind: RequirementKind, name: &'static str, range: RequirementRange) -> Req {
    Req {
        kind,
        name,
        range,
        present: false,
        quiet: false,
    }
}

impl Req {
    pub(super) const fn quietly(mut self) -> Self {
        self.quiet = true;
        self
    }
}

struct Enabler {
    rule_name: &'static str,
    action: &'static str,
    actor: &'static [Req],
    target: &'static [Req],
}

const fn enabler(
    rule_name: &'static str,
    action: &'static str,
    actor: &'static [Req],
    target: &'static [Req],
) -> Enabler {
    Enabler {
        rule_name,
        action,
        actor,
        target,
    }
}

static ENABLERS: &[Enabler] = &[
    enabler(
        "help_build_wonder",
        "Help Wonder",
        &[
            is(UnitTypeFlag, "HelpWonder", Local),
            not(DiplRel, "War", Local),
            not(DiplRel, "Peace", Local),
            is(MinMoveFrags, "1", Local),
        ],
        &[is(BuildingGenus, "GreatWonder", Local)],
    ),
    enabler(
        "disband_unit_recover",
        "Disband Unit Recover",
        &[
            not(UnitTypeFlag, "EvacuateFirst", Local),
            not(DiplRel, "War", Local),
            not(DiplRel, "Peace", Local),
        ],
        &[],
    ),
    enabler(
        "disband_unit",
        "Disband Unit",
        &[not(UnitTypeFlag, "EvacuateFirst", Local)],
        &[],
    ),
    enabler(
        "capture",
        "Capture Units",
        &[
            is(UnitTypeFlag, "Capturer", Local),
            is(DiplRel, "War", Local),
            is(MinMoveFrags, "1", Local),
            is(DiplRel, "Foreign", Local),
        ],
        &[
            is(UnitTypeFlag, "Capturable", Local),
            not(UnitState, "Transporting", Local),
            not(CityTile, "Center", Tile),
        ],
    ),
    enabler(
        "bombard_city",
        "Bombard",
        &[
            is(UnitTypeFlag, "Bombarder", Local),
            not(UnitState, "Transported", Local),
            is(MinMoveFrags, "1", Local),
            is(DiplRel, "War", Local),
        ],
        &[
            not(TerrainClass, "Oceanic", Tile),
            is(DiplRelTileOther, "War", Local),
        ],
    ),
    enabler(
        "bombard_no_city",
        "Bombard",
        &[
            is(UnitTypeFlag, "Bombarder", Local),
            not(UnitState, "Transported", Local),
            is(MinMoveFrags, "1", Local),
            is(DiplRel, "War", Local),
        ],
        &[
            not(TerrainClass, "Oceanic", Tile),
            not(CityTile, "Center", Tile),
        ],
    ),
    enabler(
        "build_city_pioneer",
        "Found City",
        &[
            is(UnitTypeFlag, "Cities", Local),
            is(UnitState, "OnLivableTile", Local),
            is(MinMoveFrags, "1", Local),
        ],
        &[
            not(CityTile, "Claimed", Tile),
            not(TerrainFlag, "NoCities", Tile),
        ],
    ),
    enabler(
        "build_city_domestic",
        "Found City",
        &[
            is(UnitTypeFlag, "Cities", Local),
            is(UnitState, "OnLivableTile", Local),
            is(MinMoveFrags, "1", Local),
            not(DiplRel, "Foreign", Local),
        ],
        &[
            is(CityTile, "Claimed", Tile),
            not(TerrainFlag, "NoCities", Tile),
        ],
    ),
    enabler(
        "join_city",
        "Join City",
        &[
            is(UnitTypeFlag, "AddToCity", Local),
            not(DiplRel, "Foreign", Local),
            is(MinMoveFrags, "1", Local),
        ],
        &[],
    ),
    enabler(
        "nuke",
        "Explode Nuclear",
        &[is(UnitTypeFlag, "Nuclear", Local)],
        &[],
    ),
    enabler(
        "nuke_city",
        "Nuke City",
        &[
            is(UnitTypeFlag, "Nuclear", Local),
            is(MinMoveFrags, "1", Local),
            is(DiplRel, "War", Local),
        ],
        &[],
    ),
    enabler(
        "nuke_units",
        "Nuke Units",
        &[
            is(UnitTypeFlag, "Nuclear", Local),
            is(MinMoveFrags, "1", Local),
            is(DiplRel, "War", Local),
        ],
        &[not(CityTile, "Center", Tile)],
    ),
    enabler(
        "attack_from_native",
        "Attack",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitState, "OnNativeTile", Local),
            is(DiplRel, "War", Local),
        ],
        &[],
    ),
    enabler(
        "attack_marines",
        "Attack",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitTypeFlag, "Marines", Local),
            is(DiplRel, "War", Local),
        ],
        &[],
    ),
    enabler(
        "attack_att_from_non_native",
        "Attack",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitClassFlag, "AttFromNonNative", Local),
            is(DiplRel, "War", Local),
        ],
        &[],
    ),
    enabler(
        "ransom_from_native",
        "Collect Ransom",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitState, "OnNativeTile", Local),
            is(DiplRel, "War", Local),
        ],
        &[is(PlayerState, "Barbarian", Player)],
    ),
    enabler(
        "ransom_marines",
        "Collect Ransom",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitTypeFlag, "Marines", Local),
            is(DiplRel, "War", Local),
        ],
        &[is(PlayerState, "Barbarian", Player)],
    ),
    enabler(
        "ransom_att_from_non_native",
        "Collect Ransom",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitClassFlag, "AttFromNonNative", Local),
            is(DiplRel, "War", Local),
        ],
        &[is(PlayerState, "Barbarian", Player)],
    ),
    enabler(
        "explode_missile",
        "Suicide Attack",
        &[
            not(UnitTypeFlag, "NonMil", Local),
            is(UnitClassFlag, "Missile", Local),
            is(MinMoveFrags, "1", Local),
            is(DiplRel, "War", Local),
        ],
        &[],
    ),
    enabler(
        "conquer_city_native",
        "Conquer City Shrink",
        &[
            is(UnitClassFlag, "CanOccupyCity", Local),
            not(UnitTypeFlag, "NonMil", Local),
            is(DiplRel, "War", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitState, "OnLivableTile", Local),
            not(Nation, "Animal Kingdom", Player),
        ],
        &[is(MaxUnitsOnTile, "0", Tile)],
    ),
    enabler(
        "conquer_city_marines",
        "Conquer City Shrink 2",
        &[
            is(UnitClassFlag, "CanOccupyCity", Local),
            not(UnitTypeFlag, "NonMil", Local),
            is(DiplRel, "War", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitTypeFlag, "Marines", Local),
            not(UnitState, "OnLivableTile", Local),
            not(Nation, "Animal Kingdom", Player),
        ],
        &[is(MaxUnitsOnTile, "0", Tile)],
    ),
    enabler(
        "change_home_city",
        "Home City",
        &[
            not(UnitTypeFlag, "NoHome", Local),
            is(UnitState, "HasHomeCity", Local),
            not(DiplRel, "Foreign", Local),
        ],
        &[],
    ),
    enabler(
        "paradrop_base_to_claimed",
        "Paradrop Unit Enter",
        &[
            is(UnitTypeFlag, "Paratroopers", Local),
            is(MinMoveFrags, "6", Local),
            not(UnitState, "Transporting", Local),
            is(ExtraFlag, "ParadropFrom", Tile),
            not(DiplRel, "Peace", Local),
            not(DiplRel, "War", Local),
            not(UnitClassFlag, "HutFrighten", Local),
        ],
        &[is(CityTile, "Claimed", Tile)],
    ),
    enabler(
        "paradrop_base_to_unclaimed",
        "Paradrop Unit Enter",
        &[
            is(UnitTypeFlag, "Paratroopers", Local),
            is(MinMoveFrags, "6", Local),
            not(UnitState, "Transporting", Local),
            is(ExtraFlag, "ParadropFrom", Tile),
            not(UnitClassFlag, "HutFrighten", Local),
        ],
        &[not(CityTile, "Claimed", Tile)],
    ),
    enabler(
        "paradrop_base_to_war_conquer",
        "Paradrop Unit Enter Conquer",
        &[
            is(UnitTypeFlag, "Paratroopers", Local),
            is(MinMoveFrags, "6", Local),
            not(UnitState, "Transporting", Local),
            is(ExtraFlag, "ParadropFrom", Tile),
            is(DiplRel, "War", Local),
            is(UnitClassFlag, "CanOccupyCity", Local),
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "HutFrighten", Local),
            not(Nation, "Animal Kingdom", Player),
        ],
        &[is(CityTile, "Claimed", Tile)],
    ),
    enabler(
        "paradrop_city_to_claimed",
        "Paradrop Unit Enter",
        &[
            is(UnitTypeFlag, "Paratroopers", Local),
            is(MinMoveFrags, "6", Local),
            not(UnitState, "Transporting", Local),
            is(CityTile, "Center", Tile),
            not(DiplRel, "Peace", Local),
            not(DiplRel, "War", Local),
            not(UnitClassFlag, "HutFrighten", Local),
        ],
        &[is(CityTile, "Claimed", Tile)],
    ),
    enabler(
        "paradrop_city_to_unclaimed",
        "Paradrop Unit Enter",
        &[
            is(UnitTypeFlag, "Paratroopers", Local),
            is(MinMoveFrags, "6", Local),
            not(UnitState, "Transporting", Local),
            is(CityTile, "Center", Tile),
            not(UnitClassFlag, "HutFrighten", Local),
        ],
        &[not(CityTile, "Claimed", Tile)],
    ),
    enabler(
        "paradrop_city_to_war_conquer",
        "Paradrop Unit Enter Conquer",
        &[
            is(UnitTypeFlag, "Paratroopers", Local),
            is(MinMoveFrags, "6", Local),
            not(UnitState, "Transporting", Local),
            is(CityTile, "Center", Tile),
            is(DiplRel, "War", Local),
            is(UnitClassFlag, "CanOccupyCity", Local),
            not(UnitTypeFlag, "NonMil", Local),
            not(UnitClassFlag, "HutFrighten", Local),
            not(Nation, "Animal Kingdom", Player),
        ],
        &[is(CityTile, "Claimed", Tile)],
    ),
    enabler(
        "upgrade_unit",
        "Upgrade Unit",
        &[not(DiplRel, "Foreign", Local)],
        &[],
    ),
    enabler(
        "airlift_unit",
        "Airlift Unit",
        &[
            is(UnitClassFlag, "Airliftable", Local),
            not(UnitState, "Transporting", Local),
            is(MinMoveFrags, "1", Local),
        ],
        &[],
    ),
    enabler(
        "cultivate",
        "Cultivate",
        &[
            is(UnitTypeFlag, "Workers", Local),
            not(UnitClass, "Sea", Local),
        ],
        &[],
    ),
    enabler(
        "plant",
        "Plant",
        &[
            is(UnitTypeFlag, "Workers", Local),
            is(Tech, "Engineering", Player),
            not(UnitClass, "Sea", Local),
        ],
        &[],
    ),
    enabler(
        "pillage",
        "Pillage",
        &[
            is(UnitClassFlag, "CanPillage", Local),
            is(MinMoveFrags, "1", Local),
        ],
        &[],
    ),
    enabler("clean", "Clean", &[is(UnitTypeFlag, "Workers", Local)], &[]),
    enabler(
        "fortify_terrain",
        "Fortify",
        &[
            is(UnitClassFlag, "CanFortify", Local),
            not(UnitTypeFlag, "Cant_Fortify", Local),
            not(TerrainFlag, "NoFortify", Tile),
            not(Activity, "Fortified", Local),
        ],
        &[],
    ),
    enabler(
        "fortify_city",
        "Fortify",
        &[
            is(UnitClassFlag, "CanFortify", Local),
            not(UnitTypeFlag, "Cant_Fortify", Local),
            is(CityTile, "Center", Tile),
            not(Activity, "Fortified", Local),
        ],
        &[],
    ),
    enabler(
        "road",
        "Build Road",
        &[is(UnitTypeFlag, "Workers", Local)],
        &[is(TerrainAlter, "CanRoad", Tile)],
    ),
    enabler(
        "base",
        "Build Base",
        &[],
        &[is(TerrainAlter, "CanBase", Tile)],
    ),
    enabler(
        "mining",
        "Build Mine",
        &[
            is(UnitTypeFlag, "Workers", Local),
            not(UnitClass, "Sea", Local),
        ],
        &[is(TerrainAlter, "CanMine", Tile)],
    ),
    enabler(
        "irrigate_electricity_basic",
        "Build Irrigation",
        &[
            is(UnitTypeFlag, "Workers", Local),
            is(Tech, "Electricity", Player),
            not(UnitClass, "Sea", Local),
        ],
        &[
            not(Extra, "Irrigation", Tile),
            is(TerrainAlter, "CanIrrigate", Tile),
        ],
    ),
    enabler(
        "irrigate_water_basic",
        "Build Irrigation",
        &[
            is(UnitTypeFlag, "Workers", Local),
            is(UnitState, "HasWaterSource", Local),
            not(UnitClass, "Sea", Local),
        ],
        &[
            not(Extra, "Irrigation", Tile),
            is(TerrainAlter, "CanIrrigate", Tile),
        ],
    ),
    enabler(
        "deboard",
        "Transport Deboard",
        &[
            is(UnitState, "OnLivableTile", Local),
            is(UnitState, "Transported", Local),
        ],
        &[is(UnitState, "Transporting", Local)],
    ),
    enabler(
        "board",
        "Transport Board",
        &[
            not(DiplRel, "War", Local),
            not(DiplRel, "Peace", Local),
            not(DiplRel, "Never met", Local),
        ],
        &[],
    ),
    enabler(
        "unload",
        "Transport Unload",
        &[is(UnitState, "Transporting", Local)],
        &[
            is(UnitState, "OnLivableTile", Local),
            is(UnitState, "Transported", Local),
        ],
    ),
    enabler(
        "disembark_from_native_tile",
        "Transport Disembark",
        &[
            is(UnitState, "Transported", Local),
            is(MinMoveFrags, "1", Local),
            is(UnitState, "OnNativeTile", Local),
        ],
        &[],
    ),
    enabler(
        "disembark_from_native_city",
        "Transport Disembark",
        &[
            is(UnitState, "Transported", Local),
            is(MinMoveFrags, "1", Local),
            is(CityTile, "Center", Tile),
        ],
        &[],
    ),
    enabler(
        "disembark_from_non_native",
        "Transport Disembark 2",
        &[
            is(UnitState, "Transported", Local),
            is(MinMoveFrags, "1", Local),
            not(UnitState, "OnNativeTile", Local),
            not(CityTile, "Center", Tile),
        ],
        &[],
    ),
    enabler(
        "embark",
        "Transport Embark",
        &[
            is(MinMoveFrags, "1", Local),
            not(DiplRel, "War", Local),
            not(DiplRel, "Peace", Local),
            not(DiplRel, "Never met", Local),
        ],
        &[],
    ),
    enabler(
        "regular_move",
        "Unit Move",
        &[
            is(MinMoveFrags, "1", Local),
            not(UnitState, "Transported", Local),
        ],
        &[],
    ),
    enabler(
        "hut_enter_from_native_tile",
        "Enter Hut",
        &[
            is(MinMoveFrags, "1", Local),
            is(UnitState, "OnNativeTile", Local),
            not(UnitClassFlag, "HutFrighten", Local),
        ],
        &[],
    ),
    enabler(
        "hut_enter_from_native_city",
        "Enter Hut",
        &[
            is(MinMoveFrags, "1", Local),
            is(CityTile, "Center", Tile),
            not(UnitClassFlag, "HutFrighten", Local),
        ],
        &[],
    ),
    enabler(
        "gain_veterancy",
        "Gain Veterancy",
        &[not(UnitTypeFlag, "NoVeteran", Local)],
        &[],
    ),
];

pub(super) fn requirements(label: &str, key: &str, reqs: &[Req]) -> Vec<Requirement> {
    let mut built: Vec<Requirement> = reqs
        .iter()
        .map(|req| Requirement {
            kind: req.kind,
            name: RequirementValue::String(req.name.to_owned()),
            resolved: None::<ResolvedRequirementValue>,
            range: req.range,
            present: req.present,
            survives: false,
            quiet: req.quiet,
            source: RuleSourceLocation {
                file: "action_enablers.rs".into(),
                section: label.to_owned(),
                key: key.to_owned(),
                line: 0,
            },
        })
        .collect();
    // Pre-sort conjunctions by evaluation cost tier so hot `requirements_met`
    // calls evaluate cheapest checks first in a single straight pass.
    built.sort_by_key(super::evaluator::requirement_cost_tier);
    built
}

/// The campaign's action enablers, in evaluation order. Each action name
/// resolves to its [`ActionId`] here; an unknown name is a load error.
pub(super) fn campaign_action_enablers() -> Result<Vec<ActionEnabler>, LoadError> {
    resolve_enablers(ENABLERS)
}

fn resolve_enablers(enablers: &[Enabler]) -> Result<Vec<ActionEnabler>, LoadError> {
    enablers
        .iter()
        .map(|enabler| {
            let label = format!("enabler_{}", enabler.rule_name);
            let action = ActionId::parse(enabler.action).ok_or_else(|| LoadError {
                file: Some("action_enablers.rs".into()),
                section: Some(label.clone()),
                key: Some("action".to_owned()),
                line: None,
                message: format!("unknown action {:?}", enabler.action),
            })?;
            Ok(ActionEnabler {
                rule_name: enabler.rule_name.to_owned(),
                action,
                actor_requirements: requirements(&label, "actor_reqs", enabler.actor),
                target_requirements: requirements(&label, "target_reqs", enabler.target),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{enabler, resolve_enablers};

    /// A misspelled action fails the load instead of leaving the action
    /// silently unavailable.
    #[test]
    fn an_unknown_enabler_action_is_a_load_error() {
        let error = resolve_enablers(&[enabler("typo", "Unit Moove", &[], &[])]).unwrap_err();
        assert_eq!(error.section.as_deref(), Some("enabler_typo"));
        assert!(error.message.contains("Unit Moove"), "{}", error.message);
        let resolved = resolve_enablers(&[enabler("move", "unit move", &[], &[])]).unwrap();
        assert_eq!(resolved[0].action, super::ActionId::UnitMove);
    }
}
