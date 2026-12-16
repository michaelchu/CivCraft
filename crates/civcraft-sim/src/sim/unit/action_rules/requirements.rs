//! Evaluates ruleset requirements and effects against simulation state.

use super::{
    native_unit_capabilities, unit_class_flag, unit_class_rule_name, unit_has_class_flag,
    unit_type_flag,
};
#[cfg(test)]
use crate::rules::engine_rules::effect_value;
use crate::rules::engine_rules::{ActionId, ExtraFlag, RequirementKind, TechFlag};
use crate::rules::engine_rules::{
    EffectContext, EffectKind, EffectRecord, ExtraRule, Requirement, RequirementContext,
    RequirementEvaluationError, RequirementRange, RequirementValue, ResolvedRequirementValue,
    RulesetData, campaign_effect, campaign_extras, requirements_met, sum_effects,
};
use crate::rules::{Building, Genus, Requirement as BuildingRequirement, Tech};
use crate::sim::{Base, City, Pact, Simulation, Tile, Unit, UnitKind, UnitState};
use crate::world::{Resource, Terrain};
use std::sync::OnceLock;

/// A reusable view of simulation state for shared Freeciv requirement
/// evaluation. `tile` is the position at which a prospective action or effect
/// is evaluated, which may differ from the unit's current position for a
/// projected movement or transport disembark.
#[derive(Clone, Copy)]
pub struct SimulationRequirementContext<'a> {
    simulation: &'a Simulation,
    owner: usize,
    unit: Option<&'a Unit>,
    city: Option<&'a crate::sim::City>,
    tile: Option<(i32, i32)>,
    tile_override: Option<((i32, i32), &'a Tile)>,
    city_tile_center_override: Option<((i32, i32), bool)>,
    building_override: Option<Building>,
    relation_target: Option<usize>,
    output_type: Option<&'a str>,
    specialist: Option<&'a str>,
    action: Option<ActionId>,
    government: Option<crate::sim::Government>,
    granted_tech: Option<Tech>,
    celebrating: Option<bool>,
    disordered: Option<bool>,
    native_unit_capabilities: Option<&'static crate::sim::native_unit_rules::UnitCapabilities>,
    unbound_content_is_absent: bool,
}

struct TilePositions {
    coords: [(i32, i32); 9],
    len: usize,
}

impl TilePositions {
    fn as_slice(&self) -> &[(i32, i32)] {
        &self.coords[..self.len]
    }
}

struct CampaignExtra {
    record: &'static ExtraRule,
    present: fn(&Tile) -> bool,
}

impl CampaignExtra {
    /// Case-insensitive FNV-1a over the name, without allocating a lowercase copy.
    fn name_hash(name: &str) -> u64 {
        name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte.to_ascii_lowercase())).wrapping_mul(0x0100_0000_01b3)
        })
    }

    fn find(name: &str) -> Option<&'static Self> {
        struct Index {
            extras: Vec<(String, CampaignExtra)>,
            /// Positions in `extras` per name hash; a bucket holds more than
            /// one entry only on a hash collision.
            by_hash: std::collections::HashMap<u64, Vec<usize>>,
        }
        static EXTRAS: std::sync::OnceLock<Index> = std::sync::OnceLock::new();
        let index = EXTRAS.get_or_init(|| {
            let mut by_name = std::collections::BTreeMap::new();
            for record in campaign_extras() {
                for alias in [record.name, record.id, record.display_name] {
                    let name = alias.to_ascii_lowercase();
                    let present = Self::tile_test(&name);
                    // Keep the first loaded record when names or aliases collide.
                    by_name.entry(name).or_insert(Self { record, present });
                }
            }
            let extras: Vec<_> = by_name.into_iter().collect();
            let mut by_hash: std::collections::HashMap<u64, Vec<usize>> = Default::default();
            for (position, (key, _)) in extras.iter().enumerate() {
                by_hash
                    .entry(Self::name_hash(key))
                    .or_default()
                    .push(position);
            }
            Index { extras, by_hash }
        });
        index
            .by_hash
            .get(&Self::name_hash(name))?
            .iter()
            .map(|&position| &index.extras[position])
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, extra)| extra)
    }

    fn tile_test(name: &str) -> fn(&Tile) -> bool {
        match name {
            "irrigation" => |state| state.irrigation,
            "farmland" => |state| state.farmland,
            "mine" => |state| state.mine,
            "oil well" => |state| state.oil_well,
            "oil platform" => |state| state.oil_platform,
            "road" => |state| state.road,
            "railroad" => |state| state.railroad,
            "river" => |state| state.river,
            "pollution" => |state| state.pollution,
            "fallout" => |state| state.fallout,
            "fort" => |state| state.base.is_some_and(Base::is_fortification),
            "fortress" => |state| state.base.is_some_and(Base::has_fortress),
            "barricade" => |state| state.base == Some(Base::Barricade),
            "radar tower" => |state| state.base == Some(Base::RadarTower),
            "airstrip" => |state| {
                state.base == Some(Base::Airstrip)
                    || state.base.and_then(Base::underlying_after_removal) == Some(Base::Airstrip)
            },
            "airbase" => |state| state.base == Some(Base::Airbase),
            "minor tribe village" | "ruins" => |state| state.hut,
            "oasis" => |state| state.active_resource() == Some(Resource::Oasis),
            "oil" => |state| state.active_resource() == Some(Resource::Oil),
            "iron" => |state| state.active_resource() == Some(Resource::Iron),
            "coal" => |state| state.active_resource() == Some(Resource::Coal),
            "fish" => |state| state.active_resource() == Some(Resource::Fish),
            "whales" => |state| state.active_resource() == Some(Resource::Whales),
            "wheat" => |state| state.active_resource() == Some(Resource::Wheat),
            "icy ivory" | "ivory" => |state| state.active_resource() == Some(Resource::Ivory),
            "furs" => |state| state.active_resource() == Some(Resource::Furs),
            "gems" => |state| state.active_resource() == Some(Resource::Gems),
            "silk" => |state| state.active_resource() == Some(Resource::Silk),
            "spice" => |state| state.active_resource() == Some(Resource::Spice),
            "wine" => |state| state.active_resource() == Some(Resource::Wine),
            "game" => |state| state.active_resource() == Some(Resource::Game),
            "fruit" => |state| state.active_resource() == Some(Resource::TropicalFruit),
            "buffalo" | "cattle" => |state| state.active_resource() == Some(Resource::Cattle),
            // The tile model has no Buoy or other unmapped campaign extras.
            _ => |_| false,
        }
    }
}

impl<'a> SimulationRequirementContext<'a> {
    pub(crate) fn for_unit(simulation: &'a Simulation, unit: &'a Unit) -> Self {
        Self::for_unit_at(simulation, unit, (unit.x, unit.y))
    }

    /// An empty context for `owner`; the constructors below fill in what they know.
    fn base(simulation: &'a Simulation, owner: usize) -> Self {
        Self {
            simulation,
            owner,
            unit: None,
            city: None,
            tile: None,
            tile_override: None,
            city_tile_center_override: None,
            building_override: None,
            relation_target: None,
            output_type: None,
            specialist: None,
            action: None,
            government: None,
            granted_tech: None,
            celebrating: None,
            disordered: None,
            native_unit_capabilities: None,
            unbound_content_is_absent: false,
        }
    }

    pub(crate) fn for_unit_at(
        simulation: &'a Simulation,
        unit: &'a Unit,
        tile: (i32, i32),
    ) -> Self {
        Self {
            unit: Some(unit),
            tile: Some(tile),
            native_unit_capabilities: native_unit_capabilities(unit.kind),
            ..Self::base(simulation, unit.owner)
        }
    }

    pub(crate) fn for_player_at(
        simulation: &'a Simulation,
        owner: usize,
        tile: Option<(i32, i32)>,
    ) -> Self {
        Self {
            tile,
            ..Self::base(simulation, owner)
        }
    }

    pub(crate) fn for_city_at(
        simulation: &'a Simulation,
        city: &'a crate::sim::City,
        tile: Option<(i32, i32)>,
    ) -> Self {
        Self {
            city: Some(city),
            tile,
            unbound_content_is_absent: true,
            ..Self::base(simulation, city.owner)
        }
    }

    /// Build a target-city context evaluated on behalf of a different player.
    /// Freeciv uses this for effects such as `Inspire_Partisans`, where the
    /// transferred city supplies local requirements but the defeated owner
    /// supplies player requirements.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn for_player_in_city(
        simulation: &'a Simulation,
        owner: usize,
        city: &'a crate::sim::City,
    ) -> Self {
        let mut context = Self::for_city_at(simulation, city, Some((city.x, city.y)));
        context.owner = owner;
        context
    }

    pub(crate) fn with_output_type(mut self, output_type: &'a str) -> Self {
        self.output_type = Some(output_type);
        self
    }

    pub(crate) fn with_building_override(mut self, building: Option<Building>) -> Self {
        self.building_override = building;
        self
    }

    /// Reads the local city's requirements from `city` (when given) in place
    /// of the city on the context's tile: a copy at the same position that
    /// holds only what an observer knows of it.
    pub(crate) fn with_known_city(mut self, city: Option<&'a crate::sim::City>) -> Self {
        if city.is_some() {
            self.city = city;
        }
        self
    }

    pub(crate) fn with_unit(mut self, unit: &'a Unit) -> Self {
        self.owner = unit.owner;
        self.unit = Some(unit);
        self.native_unit_capabilities = native_unit_capabilities(unit.kind);
        self
    }

    /// Attach an actor unit while preserving the target-owner scope of a city
    /// or player context. Effects such as Unit_No_Lose_Pop evaluate both the
    /// target city's buildings and the attacking unit's class/type.
    pub(crate) fn with_unit_preserving_owner(mut self, unit: &'a Unit) -> Self {
        self.unit = Some(unit);
        self.native_unit_capabilities = native_unit_capabilities(unit.kind);
        self
    }

    pub(crate) fn with_specialist(mut self, specialist: &'a str) -> Self {
        self.specialist = Some(specialist);
        self
    }

    pub(crate) fn with_action(mut self, action: ActionId) -> Self {
        self.action = Some(action);
        self
    }

    pub(crate) fn with_government(mut self, government: crate::sim::Government) -> Self {
        self.government = Some(government);
        self
    }

    pub(crate) fn with_granted_tech(mut self, tech: Option<Tech>) -> Self {
        self.granted_tech = tech;
        self
    }

    pub(crate) fn with_celebrating(mut self, celebrating: bool) -> Self {
        self.celebrating = Some(celebrating);
        self
    }

    #[allow(dead_code)]
    pub(crate) fn with_disordered(mut self, disordered: bool) -> Self {
        self.disordered = Some(disordered);
        self
    }

    pub(crate) fn with_relation_target(mut self, owner: Option<usize>) -> Self {
        self.relation_target = owner;
        self
    }

    fn at_tile(&self, tile: (i32, i32)) -> Self {
        Self {
            tile: Some(tile),
            ..*self
        }
    }

    pub(in crate::sim) fn with_tile_override(mut self, tile: (i32, i32), state: &'a Tile) -> Self {
        self.tile_override = Some((tile, state));
        self
    }

    pub(super) fn with_city_tile_center_override(
        mut self,
        tile: (i32, i32),
        is_city_center: bool,
    ) -> Self {
        self.city_tile_center_override = Some((tile, is_city_center));
        self
    }

    fn tile_state(&self, tile: (i32, i32)) -> &Tile {
        self.tile_override
            .as_ref()
            .filter(|(position, _)| *position == tile)
            .map_or_else(|| self.simulation.tile(tile.0, tile.1), |(_, state)| state)
    }

    pub(super) fn extra_requirement(name: &str) -> Requirement {
        Requirement {
            kind: RequirementKind::Extra,
            name: RequirementValue::String(name.to_owned()),
            resolved: None,
            range: RequirementRange::Tile,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "terrain.ruleset".into(),
                section: format!("extra_{name}"),
                key: "reqs".to_owned(),
                line: 0,
            },
        }
    }

    pub(super) fn unsupported(requirement: &Requirement) -> RequirementEvaluationError {
        RequirementEvaluationError::Unsupported {
            kind: requirement.kind.name().to_owned(),
            name: requirement.name.clone(),
        }
    }

    fn string_name(requirement: &Requirement) -> Result<&str, RequirementEvaluationError> {
        match &requirement.name {
            RequirementValue::String(name) => Ok(name),
            _ => Err(Self::unsupported(requirement)),
        }
    }

    fn tile_positions(
        &self,
        requirement: &Requirement,
    ) -> Result<TilePositions, RequirementEvaluationError> {
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        let mut coords = [(0, 0); 9];
        let mut len = 0;
        match requirement.range {
            RequirementRange::Tile => {
                coords[0] = tile;
                len = 1;
            }
            RequirementRange::Adjacent => {
                for neighbor in self.simulation.map_wrap.eight_way_neighbors(tile.0, tile.1) {
                    coords[len] = neighbor;
                    len += 1;
                }
            }
            // Freeciv's CAdjacent range uses map_distance <= 1, so it includes
            // the target tile as well as its topology-adjacent neighbors.
            RequirementRange::CAdjacent => {
                coords[0] = tile;
                len = 1;
                for neighbor in self.simulation.map_wrap.eight_way_neighbors(tile.0, tile.1) {
                    coords[len] = neighbor;
                    len += 1;
                }
            }
            _ => return Err(Self::unsupported(requirement)),
        }
        Ok(TilePositions { coords, len })
    }

    fn terrain_alter(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        let terrain = self.tile_state(tile).terrain;
        let Some(spec) = terrain.engine_spec() else {
            return Ok(false);
        };
        let time = if name.eq_ignore_ascii_case("canroad") {
            spec.road_time
        } else if name.eq_ignore_ascii_case("canmine") {
            // Shares `Terrain::mine_time` with tile output, so the Conquests
            // mining rules hold for legality too.
            terrain.mine_time()
        } else if name.eq_ignore_ascii_case("canirrigate") {
            // Shares `Terrain::irrigation_time` with tile output, so the
            // Conquests irrigation rules hold for legality too.
            terrain.irrigation_time()
        } else if name.eq_ignore_ascii_case("canbase") {
            spec.base_time
        } else if name.eq_ignore_ascii_case("cancultivate") {
            spec.cultivate_time
        } else if name.eq_ignore_ascii_case("canplant") {
            spec.plant_time
        } else {
            return Err(Self::unsupported(requirement));
        };
        Ok(time > 0)
    }

    fn unit_class_rule_name(
        unit: UnitKind,
        requirement: &Requirement,
    ) -> Result<&'static str, RequirementEvaluationError> {
        unit_class_rule_name(unit).ok_or_else(|| Self::unsupported(requirement))
    }

    /// Uses the flag resolved at ruleset load; a requirement built without
    /// resolution falls back to its spelling.
    fn unit_class_flag(
        &self,
        unit: UnitKind,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let carried = match requirement.resolved {
            Some(ResolvedRequirementValue::UnitClassFlag(flag)) => unit_has_class_flag(unit, flag),
            _ => unit_class_flag(unit, Self::string_name(requirement)?),
        };
        carried.ok_or_else(|| Self::unsupported(requirement))
    }

    fn tech_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let tech = match requirement.resolved {
            Some(ResolvedRequirementValue::Tech(tech)) => tech,
            _ => match &requirement.name {
                RequirementValue::String(name) => {
                    Tech::from_name(name).ok_or_else(|| Self::unsupported(requirement))?
                }
                _ => return Err(Self::unsupported(requirement)),
            },
        };
        match requirement.range {
            RequirementRange::Player => {
                Ok(self.granted_tech == Some(tech) || self.simulation.has_tech(self.owner, tech))
            }
            RequirementRange::World if requirement.survives => {
                // Freeciv 9ff184b6 common/requirements.c::is_tech_req_active
                // resolves surviving World advances from game.info.global_advances,
                // a monotonic record that remains set after a player loses the tech.
                Ok(self.simulation.global_advances.contains(&tech))
            }
            RequirementRange::World => {
                // Freeciv 9ff184b6 common/requirements.c::is_tech_req_active
                // checks ordinary World advances with players_iterate_alive;
                // knowledge on the context player alone is insufficient.
                Ok((0..self.simulation.players.len()).any(|player| {
                    self.simulation.player_alive(player)
                        && (self.simulation.has_tech(player, tech)
                            || (player == self.owner && self.granted_tech == Some(tech)))
                }))
            }
            _ => Err(Self::unsupported(requirement)),
        }
    }

    fn building_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let building = match requirement.resolved {
            Some(ResolvedRequirementValue::Building(building)) => building,
            _ => match &requirement.name {
                RequirementValue::String(name) => {
                    let Some(building) = runtime_building_for_name(name) else {
                        return if self.unbound_content_is_absent {
                            Ok(false)
                        } else {
                            Err(Self::unsupported(requirement))
                        };
                    };
                    building
                }
                _ => return Err(Self::unsupported(requirement)),
            },
        };

        let local_city = self
            .city
            .or_else(|| self.tile.and_then(|(x, y)| self.simulation.city_at(x, y)));
        // The native building catalog owns the selected obsolescence advance.
        // Evaluate it before applying any Freeciv-style building range.
        if local_city.is_some_and(|city| {
            selected_building_is_obsolete(self.simulation, city, building, self.granted_tech)
                == Some(true)
        }) {
            return Ok(false);
        }
        let hypothetical_here = self.building_override == Some(building)
            && local_city.is_some_and(|city| city.owner == self.owner);
        match requirement.range {
            RequirementRange::City => Ok(hypothetical_here
                || local_city.is_some_and(|city| city.buildings.contains(&building))),
            RequirementRange::Continent => {
                if hypothetical_here {
                    return Ok(true);
                }
                self.building_on_continent(requirement, building, local_city)
            }
            RequirementRange::Player => {
                if hypothetical_here {
                    return Ok(true);
                }
                Ok(self
                    .simulation
                    .cities
                    .iter()
                    .any(|city| city.owner == self.owner && city.buildings.contains(&building)))
            }
            RequirementRange::World if requirement.survives => {
                // Freeciv common/requirements.c::is_building_req_active uses
                // num_world_buildings_total() for World+survives. CivCraft
                // persists completed Great Wonders and Apollo's completion
                // separately because its catalog classifies Apollo as a
                // Small Wonder.
                Ok(self.simulation.completed_wonders.contains(&building)
                    || (building == Building::APOLLO_PROGRAM
                        && self.simulation.space_race.apollo_completed()))
            }
            RequirementRange::World => Ok(hypothetical_here
                || self
                    .simulation
                    .cities
                    .iter()
                    .any(|city| city.buildings.contains(&building))),
            _ => Err(Self::unsupported(requirement)),
        }
    }

    /// Freeciv's Continent range for a building (`num_continent_buildings`):
    /// the context player owns it in a city on the target tile's landmass. A
    /// wonder counts only while active, so the Great Wall stops at Metallurgy.
    fn building_on_continent(
        &self,
        requirement: &Requirement,
        building: Building,
        local_city: Option<&crate::sim::City>,
    ) -> Result<bool, RequirementEvaluationError> {
        let Some((x, y)) = self
            .tile
            .or_else(|| local_city.map(|city| (city.x, city.y)))
        else {
            return Err(Self::unsupported(requirement));
        };
        let wonder = matches!(
            building.data().genus,
            Genus::GreatWonder | Genus::SmallWonder
        );
        let simulation = self.simulation;
        let mut holders = simulation
            .cities
            .iter()
            .filter(|city| city.owner == self.owner && city.buildings.contains(&building))
            .peekable();
        if holders.peek().is_none()
            || (wonder && !simulation.has_active_wonder(self.owner, building))
        {
            return Ok(false);
        }
        let labels = simulation.continent_labels();
        let continent = labels[simulation.map_wrap.index(x, y)];
        Ok(continent != 0
            && holders.any(|city| labels[simulation.map_wrap.index(city.x, city.y)] == continent))
    }

    fn building_flag_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let flag = Self::string_name(requirement)?;
        let mapped: &[Building] = if flag.eq_ignore_ascii_case("Barracks") {
            &[Building::BARRACKS]
        } else {
            if self.unbound_content_is_absent {
                return Ok(false);
            }
            return Err(Self::unsupported(requirement));
        };

        let local_city = self
            .city
            .or_else(|| self.tile.and_then(|(x, y)| self.simulation.city_at(x, y)));
        let building_is_owned = |building: Building, city: &crate::sim::City| {
            city.buildings.contains(&building)
                && (!matches!(
                    building.data().genus,
                    Genus::GreatWonder | Genus::SmallWonder
                ) || self.simulation.has_active_wonder(city.owner, building))
        };
        let in_city = |building: Building, city: &crate::sim::City| {
            (self.building_override == Some(building) && city.owner == self.owner)
                || building_is_owned(building, city)
        };

        match requirement.range {
            RequirementRange::City => Ok(local_city.is_some_and(|city| {
                mapped
                    .iter()
                    .copied()
                    .any(|building| in_city(building, city))
            })),
            RequirementRange::Player => Ok(self.simulation.cities.iter().any(|city| {
                city.owner == self.owner
                    && mapped
                        .iter()
                        .copied()
                        .any(|building| in_city(building, city))
            })),
            RequirementRange::World => Ok(self.simulation.cities.iter().any(|city| {
                mapped
                    .iter()
                    .copied()
                    .any(|building| in_city(building, city))
            })),
            _ => Err(Self::unsupported(requirement)),
        }
    }

    fn building_genus_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let expected = [
            (Genus::Improvement, "Improvement"),
            (Genus::SmallWonder, "SmallWonder"),
            (Genus::GreatWonder, "GreatWonder"),
            (Genus::Special, "Special"),
            (Genus::Convert, "Convert"),
        ]
        .into_iter()
        .find_map(|(genus, candidate)| name.eq_ignore_ascii_case(candidate).then_some(genus))
        .ok_or_else(|| Self::unsupported(requirement))?;
        let city = self
            .city
            .or_else(|| self.tile.and_then(|(x, y)| self.simulation.city_at(x, y)));
        Ok(city.is_some_and(|city| {
            matches!(city.production, crate::sim::Production::Building(building)
                if building.data().genus == expected)
        }))
    }

    fn extra_present(&self, name: &str, tile: (i32, i32)) -> bool {
        CampaignExtra::find(name).is_some_and(|extra| (extra.present)(self.tile_state(tile)))
    }

    fn player_has_technology_flag(
        &self,
        flag: TechFlag,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let mut found_flag = false;
        for record in &crate::rules::native::technologies().technologies {
            if !record
                .flags
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(flag.name()))
            {
                continue;
            }
            found_flag = true;
            let tech = Tech::all()
                .find(|tech| tech.name().eq_ignore_ascii_case(&record.name))
                .ok_or_else(|| Self::unsupported(requirement))?;
            if self.simulation.has_tech(self.owner, tech) {
                return Ok(true);
            }
        }
        if !found_flag {
            return Err(Self::unsupported(requirement));
        }
        Ok(false)
    }

    pub(super) fn build_extra_requirements_met(
        &self,
        extra_name: &str,
        tile: (i32, i32),
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let Some(extra) = CampaignExtra::find(extra_name) else {
            return Err(Self::unsupported(requirement));
        };
        if (extra.present)(self.tile_state(tile)) {
            return Ok(false);
        }
        if !requirements_met(&extra.record.requirements, &self.at_tile(tile))? {
            return Ok(false);
        }

        // Roads and railroads declare River in `bridged_over`. Freeciv checks
        // the player's technology flag, not Civ III Engineering. The selected
        // ruleset's tech binding resolves which Civ III tech grants that flag.
        for bridged_extra in extra.record.bridged_over {
            if self.extra_present(bridged_extra, tile)
                && !self.player_has_technology_flag(TechFlag::Bridge, requirement)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn extra_flag_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        // The loader accepts only known flag names, so an unknown one here is
        // an unsupported requirement, never a silent false.
        let flag = ExtraFlag::parse(Self::string_name(requirement)?)
            .ok_or_else(|| Self::unsupported(requirement))?;
        let positions = self.tile_positions(requirement)?;
        let positions = positions.as_slice();
        let mut known_flag = false;
        for record in campaign_extras() {
            if !record.has_flag(flag) {
                continue;
            }
            known_flag = true;
            for tile in positions {
                if self.extra_present(record.name, *tile) {
                    return Ok(true);
                }
            }
        }
        if !known_flag {
            return Err(Self::unsupported(requirement));
        }
        Ok(false)
    }

    fn unit_state(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let Some(unit) = self.unit else {
            return Ok(false);
        };
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        let is_native = || -> Result<bool, RequirementEvaluationError> {
            let state = self.tile_state(tile);
            let rules = crate::sim::movement_rules::MovementRules::campaign();
            let class = rules
                .unit_class_for_kind(unit.kind)
                .map_err(|_| Self::unsupported(requirement))?;
            rules
                // OnLivableTile asks whether the actor can stand here.
                // Use the movement crosswalk, including Volcano.
                .movement_tile_native_to_class(
                    state.terrain,
                    state.road,
                    state.railroad,
                    state.river,
                    state.base,
                    class,
                )
                .map_err(|_| Self::unsupported(requirement))
        };
        if name.eq_ignore_ascii_case("transported") {
            Ok(unit.transport.is_some())
        } else if name.eq_ignore_ascii_case("transporting") {
            Ok(self
                .simulation
                .units
                .iter()
                .any(|cargo| cargo.transport == Some(unit.id)))
        } else if name.eq_ignore_ascii_case("onnativetile") {
            is_native()
        } else if name.eq_ignore_ascii_case("onlivabletile") {
            Ok(is_native()? || self.simulation.city_at(tile.0, tile.1).is_some())
        } else if name.eq_ignore_ascii_case("hashomecity") {
            Ok(unit.home_city.is_some())
        } else if name.eq_ignore_ascii_case("movedthisturn") {
            Ok(unit.moved)
        } else {
            Err(Self::unsupported(requirement))
        }
    }

    fn diplomatic_relation(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let Some(other) = self.relation_target.or_else(|| {
            self.tile
                .and_then(|position| self.tile_state(position).owner)
        }) else {
            return Err(Self::unsupported(requirement));
        };
        self.diplomatic_relation_between(self.owner, other, name, requirement)
    }

    fn diplomatic_relation_tile_other(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let Some(tile) = self.tile else {
            return Err(Self::unsupported(requirement));
        };
        let Some(tile_owner) = self.tile_state(tile).owner else {
            return Ok(false);
        };
        let Some(other) = self.relation_target else {
            return Ok(false);
        };
        self.diplomatic_relation_between(tile_owner, other, name, requirement)
    }

    fn diplomatic_relation_between(
        &self,
        owner: usize,
        other: usize,
        name: &str,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let same = owner == other;
        let pact = || (!same).then(|| self.simulation.pact(owner, other));
        if name.eq_ignore_ascii_case("foreign") {
            Ok(!same)
        } else if name.eq_ignore_ascii_case("domestic") {
            Ok(same)
        } else if name.eq_ignore_ascii_case("never met") {
            let met = same
                || self.simulation.has_contact(owner, other)
                || self.simulation.has_embassy(owner, other)
                || self.simulation.has_embassy(other, owner)
                || self.simulation.pact(owner, other) != Pact::War;
            Ok(!met)
        } else if name.eq_ignore_ascii_case("war") {
            // Freeciv DiplRel=War asks for the diplomatic state itself; the
            // `Never Met` relation is a separate universal. Players may be at
            // war before the campaign has recorded a contact event.
            Ok(pact() == Some(Pact::War))
        } else if name.eq_ignore_ascii_case("peace") {
            Ok(pact() == Some(Pact::Peace))
        } else if name.eq_ignore_ascii_case("alliance") {
            // Civ III alliances share nothing on the map; only a player
            // stands in Freeciv's alliance relation with itself.
            Ok(same)
        } else if name.eq_ignore_ascii_case("has real embassy") {
            Ok(self.simulation.has_real_embassy(owner, other))
        } else if name.eq_ignore_ascii_case("team") {
            // The current single-player model has no team assignment state;
            // each player is its own Freeciv team. This is centralized here
            // so future explicit teams can replace the policy for every
            // shared requirement/effect/action consumer.
            Ok(same)
        } else {
            Err(Self::unsupported(requirement))
        }
    }
}

/// Evaluate selected-ruleset obsolescence for a mapped runtime building.
/// `None` means the selected ruleset has no mapped record, allowing the
/// caller to apply the explicit content fallback for that building.
pub(crate) fn selected_building_is_obsolete(
    simulation: &Simulation,
    city: &City,
    building: Building,
    granted: Option<Tech>,
) -> Option<bool> {
    if !crate::rules::native::building_rule(building.0)
        .is_some_and(|rule| rule.selected_obsolescence)
    {
        return None;
    }
    let obsolete_technology = building
        .data()
        .obsolete
        .iter()
        .find_map(|(requirement, present)| {
            if !present {
                return None;
            }
            let BuildingRequirement::Tech(index) = requirement else {
                return None;
            };
            Tech::from_index(*index)
        });
    Some(obsolete_technology.is_some_and(|technology| {
        granted == Some(technology) || simulation.has_tech(city.owner, technology)
    }))
}

impl RequirementContext for SimulationRequirementContext<'_> {
    fn is_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        use RequirementRange as Range;
        let range = requirement.range;
        let tile_scoped = matches!(range, Range::Tile | Range::Adjacent | Range::CAdjacent);
        match requirement.kind {
            RequirementKind::Action if range == Range::Local => self.action_present(requirement),
            RequirementKind::Building
                if matches!(
                    range,
                    Range::City | Range::Continent | Range::Player | Range::World
                ) =>
            {
                self.building_present(requirement)
            }
            RequirementKind::BuildingFlag
                if matches!(range, Range::City | Range::Player | Range::World) =>
            {
                self.building_flag_present(requirement)
            }
            RequirementKind::BuildingGenus if range == Range::Local => {
                self.building_genus_present(requirement)
            }
            RequirementKind::Tech if matches!(range, Range::Player | Range::World) => {
                self.tech_present(requirement)
            }
            RequirementKind::Gov if range == Range::Player => self.gov_present(requirement),
            RequirementKind::GovFlag if range == Range::Player => {
                self.gov_flag_present(requirement)
            }
            RequirementKind::OutputType if range == Range::Local => {
                Self::local_name_matches(requirement, self.output_type)
            }
            RequirementKind::Specialist if range == Range::Local => {
                Self::local_name_matches(requirement, self.specialist)
            }
            RequirementKind::MinSize if range == Range::City => self.min_size_present(requirement),
            RequirementKind::CityStatus if range == Range::City => {
                self.city_status_present(requirement)
            }
            RequirementKind::CityTile if range == Range::Tile => {
                self.city_tile_present(requirement)
            }
            RequirementKind::Ai if range == Range::Player => Self::ai_present(requirement),
            RequirementKind::UnitType if range == Range::Local => {
                self.unit_type_present(requirement)
            }
            RequirementKind::UnitClass if range == Range::Local => {
                self.unit_class_present(requirement)
            }
            RequirementKind::UnitClassFlag if range == Range::Local => {
                Self::string_name(requirement)?;
                let Some(unit) = self.unit else {
                    return Ok(false);
                };
                self.unit_class_flag(unit.kind, requirement)
            }
            RequirementKind::UnitTypeFlag if range == Range::Local => {
                self.unit_type_flag_present(requirement)
            }
            RequirementKind::Terrain if range == Range::Tile => self.terrain_present(requirement),
            RequirementKind::TerrainClass if tile_scoped => self.terrain_class_present(requirement),
            RequirementKind::TerrainFlag if range == Range::Tile => {
                self.terrain_flag_present(requirement)
            }
            RequirementKind::TerrainAlter if range == Range::Tile => {
                self.terrain_alter(requirement)
            }
            RequirementKind::NationGroup if range == Range::Player => {
                self.nation_group_present(requirement)
            }
            RequirementKind::Nation if range == Range::Player => Self::nation_present(requirement),
            RequirementKind::Extra => self.extra_requirement_present(requirement),
            RequirementKind::ExtraFlag if tile_scoped => self.extra_flag_present(requirement),
            RequirementKind::Activity if range == Range::Local => {
                self.activity_present(requirement)
            }
            RequirementKind::UnitState if range == Range::Local => self.unit_state(requirement),
            RequirementKind::MinMoveFrags if range == Range::Local => {
                let threshold: i32 = Self::numeric_value(requirement)?;
                Ok(self.unit.is_some_and(|unit| unit.moves_left >= threshold))
            }
            RequirementKind::MaxUnitsOnTile if range == Range::Tile => {
                self.max_units_on_tile_present(requirement)
            }
            RequirementKind::DiplRel if range == Range::Local => {
                self.diplomatic_relation(requirement)
            }
            RequirementKind::DiplRelTileOther if range == Range::Local => {
                self.diplomatic_relation_tile_other(requirement)
            }
            _ => Err(Self::unsupported(requirement)),
        }
    }
}

/// Per-kind evaluators behind [`RequirementContext::is_present`].
impl SimulationRequirementContext<'_> {
    /// Parse a numeric requirement value given as a string or an integer.
    fn numeric_value<T: std::str::FromStr + TryFrom<i64>>(
        requirement: &Requirement,
    ) -> Result<T, RequirementEvaluationError> {
        match &requirement.name {
            RequirementValue::String(value) => value.parse::<T>().ok(),
            RequirementValue::Integer(value) => T::try_from(*value).ok(),
            _ => None,
        }
        .ok_or_else(|| Self::unsupported(requirement))
    }

    /// Whether a local requirement's name equals the context's actual value.
    fn local_name_matches(
        requirement: &Requirement,
        actual: Option<&str>,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        Ok(actual.is_some_and(|actual| actual.eq_ignore_ascii_case(name)))
    }

    fn action_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        Self::local_name_matches(requirement, self.action.map(ActionId::name))
    }

    fn effective_government(&self) -> crate::sim::Government {
        self.government
            .unwrap_or(self.simulation.players[self.owner].government)
    }

    fn gov_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        Ok(self
            .effective_government()
            .rule_name()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(name)))
    }

    fn gov_flag_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        Ok(self.effective_government().has_flag(name))
    }

    fn min_size_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let city = self
            .city
            .or_else(|| self.tile.and_then(|(x, y)| self.simulation.city_at(x, y)));
        let Some(city) = city else {
            return Ok(false);
        };
        let minimum: i32 = Self::numeric_value(requirement)?;
        Ok(city.size >= minimum)
    }

    fn city_status_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        if name.eq_ignore_ascii_case("celebration") {
            Ok(self.celebrating.unwrap_or(false))
        } else if name.eq_ignore_ascii_case("disorder") {
            Ok(self.disordered.unwrap_or(false))
        } else {
            Err(Self::unsupported(requirement))
        }
    }

    fn city_tile_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        if name.eq_ignore_ascii_case("center") {
            if let Some((_, is_city_center)) = self
                .city_tile_center_override
                .filter(|(position, _)| *position == tile)
            {
                Ok(is_city_center)
            } else {
                let city = self
                    .city
                    .or_else(|| self.simulation.city_at(tile.0, tile.1));
                Ok(city.is_some_and(|city| (city.x, city.y) == tile))
            }
        } else if name.eq_ignore_ascii_case("claimed") {
            // common/requirements.c::is_citytile_req_active defines
            // CITYT_CLAIMED as tile ownership being present, including
            // the negated/unclaimed form used by C2C3 paradrop.
            Ok(self.tile_state(tile).owner.is_some())
        } else {
            Err(Self::unsupported(requirement))
        }
    }

    fn ai_present(requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        // CivCraft has no difficulty tier; the campaign uses the
        // normal rules and does not enable these Freeciv cheats.
        if name.eq_ignore_ascii_case("cheating") || name.eq_ignore_ascii_case("restricted") {
            Ok(false)
        } else {
            Err(Self::unsupported(requirement))
        }
    }

    fn unit_type_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        if let Some(native) = self.native_unit_capabilities {
            return Ok(native.id.eq_ignore_ascii_case(name)
                || (name.eq_ignore_ascii_case("Nuclear")
                    && native
                        .flags
                        .iter()
                        .any(|flag| flag.eq_ignore_ascii_case("Nuclear"))));
        }
        if !name.eq_ignore_ascii_case("Nuclear") {
            return Err(Self::unsupported(requirement));
        }
        // C2C3's single Nuclear type corresponds to both Civ III
        // nuclear identities; no other roster unit is inferred from
        // similarly named missiles or unit flags.
        Ok(self.unit.is_some_and(|unit| unit.kind.is_nuclear_weapon()))
    }

    fn unit_class_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let Some(unit) = self.unit else {
            return Ok(false);
        };
        Ok(Self::unit_class_rule_name(unit.kind, requirement)?.eq_ignore_ascii_case(name))
    }

    fn unit_type_flag_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        if let Some(native) = self.native_unit_capabilities {
            return Ok(native
                .flags
                .iter()
                .any(|flag| flag.eq_ignore_ascii_case(name)));
        }
        let Some(unit) = self.unit else {
            return Ok(false);
        };
        unit_type_flag(unit.kind, name).ok_or_else(|| Self::unsupported(requirement))
    }

    fn terrain_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        let actual = self.tile_state(tile).terrain;
        let Some(actual_name) = actual.engine_rule_name() else {
            return Ok(false);
        };
        match requirement.resolved {
            Some(ResolvedRequirementValue::Terrain(expected)) => {
                let expected_name = expected
                    .engine_rule_name()
                    .ok_or_else(|| Self::unsupported(requirement))?;
                Ok(actual_name.eq_ignore_ascii_case(expected_name))
            }
            _ => Ok(actual_name.eq_ignore_ascii_case(Self::string_name(requirement)?)),
        }
    }

    fn terrain_class_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let rules = crate::sim::movement_rules::MovementRules::campaign();
        for &tile in self.tile_positions(requirement)?.as_slice() {
            let class = rules
                .terrain_class(self.tile_state(tile).terrain)
                .map_err(|_| Self::unsupported(requirement))?;
            if class.eq_ignore_ascii_case(name) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn terrain_flag_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        let terrain = self.tile_state(tile).terrain;
        // Volcano has a land class but no C2C3 terrain flags.
        if terrain == Terrain::Volcano {
            return Ok(false);
        }
        // The loader accepts only known flag names, so an unknown one here is
        // an unsupported requirement, never a silent false.
        let flag = crate::sim::movement_rules::TerrainFlag::parse(Self::string_name(requirement)?)
            .ok_or_else(|| Self::unsupported(requirement))?;
        crate::sim::movement_rules::MovementRules::campaign()
            .terrain_has_flag(terrain, flag)
            .map_err(|_| Self::unsupported(requirement))
    }

    fn nation_group_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        if !name.eq_ignore_ascii_case("Barbarian") {
            return Err(Self::unsupported(requirement));
        }
        Ok(self.owner == crate::sim::BARBARIANS)
    }

    fn nation_present(requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        if !name.eq_ignore_ascii_case("Animal Kingdom") {
            return Err(Self::unsupported(requirement));
        }
        // The campaign uses the fixed Civ III roster and has no
        // Animal Kingdom nation. Its barbarian player is distinct
        // from Freeciv's Animal Kingdom nation as well.
        Ok(false)
    }

    fn extra_requirement_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let extra = CampaignExtra::find(name);
        let present = |tile| extra.is_some_and(|extra| (extra.present)(self.tile_state(tile)));
        match requirement.range {
            RequirementRange::Adjacent | RequirementRange::CAdjacent => Ok(self
                .tile_positions(requirement)?
                .as_slice()
                .iter()
                .copied()
                .any(present)),
            _ => Ok(present(
                self.tile.ok_or_else(|| Self::unsupported(requirement))?,
            )),
        }
    }

    fn activity_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let Some(unit) = self.unit else {
            return Ok(false);
        };
        if name.eq_ignore_ascii_case("fortified") {
            Ok(unit.state == UnitState::Fortified)
        } else {
            Err(Self::unsupported(requirement))
        }
    }

    fn max_units_on_tile_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        let maximum: usize = Self::numeric_value(requirement)?;
        // Units that cannot defend the tile do not keep anybody out.
        let only_defenders = self.action.is_some_and(|action| {
            matches!(
                action,
                ActionId::ConquerCityShrink | ActionId::ConquerCityShrink2 | ActionId::UnitMove
            )
        });
        let count = self
            .simulation
            .units
            .iter()
            .filter(|unit| {
                (unit.x, unit.y) == tile
                    && (!only_defenders || self.simulation.guards_its_tile(unit))
            })
            .count();
        // common/requirements.c::is_maxtotalunitsontile_req_active
        // compares the total tile-unit count with this maximum.
        Ok(count <= maximum)
    }
}

impl SimulationRequirementContext<'_> {
    /// Sum the selected ruleset's active effects of one type for this context.
    ///
    /// This is the simulation entry point for effect values; see
    /// [`campaign_effect`] for the failure contract.
    pub fn effect(&self, kind: EffectKind) -> i64 {
        match self
            .output_type
            .and_then(|output| Self::effects_for_output(kind, output))
        {
            Some(effects) => sum_effects(effects.iter().copied(), self)
                .unwrap_or_else(|error| panic!("could not evaluate {kind} effect: {error:?}")),
            None => campaign_effect(kind, self),
        }
    }

    /// The effects of one kind that an output type does not rule out.
    ///
    /// Most output effects name the output they apply to, so two thirds or
    /// more of them are rejected by that test alone. The answer depends only
    /// on the ruleset; work it out once per kind and output.
    fn effects_for_output(
        kind: EffectKind,
        output: &str,
    ) -> Option<&'static [&'static EffectRecord]> {
        const OUTPUTS: [&str; 6] = ["Food", "Shield", "Trade", "Gold", "Luxury", "Science"];
        type ByOutput = [Vec<&'static EffectRecord>; OUTPUTS.len()];
        static BY_KIND: OnceLock<Vec<ByOutput>> = OnceLock::new();
        let index = OUTPUTS
            .iter()
            .position(|name| name.eq_ignore_ascii_case(output))?;
        let by_kind = BY_KIND.get_or_init(|| {
            let effects = &RulesetData::campaign_default().effects;
            EffectKind::ALL
                .iter()
                .map(|&kind| {
                    OUTPUTS.map(|output| {
                        effects
                            .of_kind(kind)
                            .filter(|effect| {
                                effect.requirements.iter().all(|requirement| {
                                    match (requirement.kind, requirement.range, &requirement.name) {
                                        (
                                            RequirementKind::OutputType,
                                            RequirementRange::Local,
                                            RequirementValue::String(name),
                                        ) => {
                                            name.eq_ignore_ascii_case(output) == requirement.present
                                        }
                                        _ => true,
                                    }
                                })
                            })
                            .collect()
                    })
                })
                .collect()
        });
        // `EffectKind::ALL` lists the kinds in discriminant order.
        debug_assert_eq!(EffectKind::ALL.get(kind as usize), Some(&kind));
        by_kind
            .get(kind as usize)
            .map(|lists| lists[index].as_slice())
    }

    /// The campaign's movement bonus for this context's unit.
    ///
    /// Most bonus rules name a unit class, type or flag, which a unit kind
    /// either satisfies for good or never does. Evaluate only the rules the
    /// kind can satisfy, which for most land units is none or one.
    pub(crate) fn move_bonus(&self, kind: UnitKind) -> i64 {
        static BY_KIND: OnceLock<Vec<OnceLock<Vec<&'static EffectRecord>>>> = OnceLock::new();
        let by_kind =
            BY_KIND.get_or_init(|| (0..UnitKind::count()).map(|_| OnceLock::new()).collect());
        let Some(candidates) = by_kind.get(kind.index()) else {
            return self.effect(EffectKind::MoveBonus);
        };
        let candidates = candidates.get_or_init(|| {
            let fixed_by_kind = |requirement: &Requirement| {
                requirement.range == RequirementRange::Local
                    && matches!(
                        requirement.kind,
                        RequirementKind::UnitClass
                            | RequirementKind::UnitClassFlag
                            | RequirementKind::UnitType
                            | RequirementKind::UnitTypeFlag
                    )
            };
            RulesetData::campaign_default()
                .effects
                .of_kind(EffectKind::MoveBonus)
                .filter(|effect| {
                    // Keep a rule whose test fails to resolve, so the error
                    // still surfaces when the rule is evaluated.
                    effect.requirements.iter().all(|requirement| {
                        !fixed_by_kind(requirement)
                            || self
                                .is_present(requirement)
                                .map_or(true, |present| present == requirement.present)
                    })
                })
                .collect()
        });
        sum_effects(candidates.iter().copied(), self)
            .unwrap_or_else(|error| panic!("could not evaluate Move_Bonus effect: {error:?}"))
    }

    /// [`Self::effect`] narrowed to the `i32` range used by most game values.
    pub(crate) fn effect_i32(&self, kind: EffectKind) -> i32 {
        i32::try_from(self.effect(kind))
            .unwrap_or_else(|_| panic!("{kind} effect value exceeds the i32 range"))
    }
}

impl Simulation {
    /// The value of a city-range effect evaluated at the city's own tile.
    pub(crate) fn city_effect(&self, city: &crate::sim::City, kind: EffectKind) -> i64 {
        SimulationRequirementContext::for_city_at(self, city, Some((city.x, city.y))).effect(kind)
    }

    /// The value of a player-range effect with no city, unit, or tile.
    pub(crate) fn player_effect(&self, owner: usize, kind: EffectKind) -> i64 {
        SimulationRequirementContext::for_player_at(self, owner, None).effect(kind)
    }
}

impl EffectContext for SimulationRequirementContext<'_> {
    fn multiplier_percent(&self, _multiplier: &str) -> Option<i64> {
        // The selected C2C3 Move_Bonus effects used by movement have no
        // multiplier field. Leave unknown effect multipliers unresolved so
        // future consumers must add their rule-specific player factor.
        None
    }
}

/// Maps civ2civ3 building names to Civ III buildings.
fn building_name_aliases(runtime_name: &str) -> &'static [&'static str] {
    match runtime_name {
        "Harbor" => &["Harbour"],
        "Shakespeare's Theater" => &["Shakespeare's Theatre"],
        _ => &[],
    }
}

fn runtime_building_for_name(name: &str) -> Option<Building> {
    Building::all().find(|building| {
        building.data().name.eq_ignore_ascii_case(name)
            || building_name_aliases(building.data().name)
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::engine_rules::extra_by_any_name;
    use crate::sim::CityId;
    use crate::world::Terrain;

    #[test]
    fn citytile_claimed_uses_tile_ownership_and_supports_negation() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let position = (10, 20);
        let requirement = |present| Requirement {
            kind: RequirementKind::CityTile,
            name: RequirementValue::String("Claimed".to_owned()),
            resolved: None,
            range: RequirementRange::Tile,
            present,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: std::path::PathBuf::new(),
                section: "fixture".to_owned(),
                key: "target_reqs".to_owned(),
                line: 1,
            },
        };

        let unclaimed =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some(position));
        assert!(!unclaimed.is_present(&requirement(true)).unwrap());
        assert!(requirements_met(&[requirement(false)], &unclaimed).unwrap());

        game.tile_mut(position.0, position.1).owner = Some(crate::sim::HUMAN);
        let claimed =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some(position));
        assert!(claimed.is_present(&requirement(true)).unwrap());
        assert!(!requirements_met(&[requirement(false)], &claimed).unwrap());
    }

    /// Terrain flags resolve to the typed vocabulary: a known flag reads the
    /// tile's terrain record, and an unknown name is unsupported rather than
    /// silently false.
    #[test]
    fn terrain_flag_requirements_resolve_typed_flags_and_reject_unknown_names() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let position = (10, 20);
        game.tile_mut(position.0, position.1).terrain = Terrain::Glacier;
        let requirement = |name: &str| Requirement {
            kind: RequirementKind::TerrainFlag,
            name: RequirementValue::String(name.to_owned()),
            resolved: None,
            range: RequirementRange::Tile,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: std::path::PathBuf::new(),
                section: "fixture".to_owned(),
                key: "reqs".to_owned(),
                line: 1,
            },
        };
        let context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some(position));
        assert!(context.is_present(&requirement("Frozen")).unwrap());
        assert!(context.is_present(&requirement("frozen")).unwrap());
        assert!(!context.is_present(&requirement("Sea")).unwrap());
        assert!(context.is_present(&requirement("Frozn")).is_err());
    }

    #[test]
    fn campaign_extra_index_preserves_loaded_record_order_and_aliases() {
        for name in [
            "Road",
            "RiVeR",
            "buoy",
            "Fortress",
            "oil_well",
            "Minor Tribe Village",
            "extra_road",
            "missing_extra",
        ] {
            assert_eq!(
                CampaignExtra::find(name).map(|extra| extra.record.id),
                extra_by_any_name(name).map(|extra| extra.id),
                "{name}"
            );
        }
        assert!(CampaignExtra::find("extra_road").is_none());
        assert_eq!(
            CampaignExtra::find("oil_well").unwrap().record.name,
            "Oil Well"
        );
    }

    #[test]
    fn extra_requirements_support_adjacent_and_center_adjacent_ranges() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let center = (10, 20);
        let adjacent = game
            .map_wrap
            .eight_way_neighbor(center.0, center.1, 0)
            .unwrap();
        game.tile_mut(adjacent.0, adjacent.1).river = true;
        let requirement = |range| Requirement {
            kind: RequirementKind::Extra,
            name: RequirementValue::String("River".to_owned()),
            resolved: None,
            range,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: std::path::PathBuf::new(),
                section: "fixture".to_owned(),
                key: "reqs".to_owned(),
                line: 1,
            },
        };
        let context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some(center));

        assert!(
            context
                .is_present(&requirement(RequirementRange::Adjacent))
                .unwrap()
        );
        assert!(
            context
                .is_present(&requirement(RequirementRange::CAdjacent))
                .unwrap()
        );
        assert!(
            !context
                .is_present(&requirement(RequirementRange::Tile))
                .unwrap()
        );

        game.tile_mut(adjacent.0, adjacent.1).river = false;
        game.tile_mut(center.0, center.1).river = true;
        let context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some(center));
        assert!(
            !context
                .is_present(&requirement(RequirementRange::Adjacent))
                .unwrap()
        );
        assert!(
            context
                .is_present(&requirement(RequirementRange::CAdjacent))
                .unwrap()
        );
    }

    #[test]
    fn player_building_and_nuclear_unit_requirements_resolve_from_runtime_identity() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let mut city = crate::sim::City::new(
            CityId::new(1),
            crate::sim::HUMAN,
            x,
            y,
            "Test".to_owned(),
            0,
        );
        city.buildings.push(Building::LIGHTHOUSE);
        game.cities.push(city);
        let icbm = game.spawn_unit(crate::sim::HUMAN, UnitKind::ICBM, x, y);
        let worker = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, x, y);

        let requirement = |kind: &str, name: &str, range| Requirement {
            kind: RequirementKind::parse(kind).expect("known requirement type"),
            name: RequirementValue::String(name.to_owned()),
            resolved: None,
            range,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "effects.ruleset".into(),
                section: "test".to_owned(),
                key: "reqs".to_owned(),
                line: 1,
            },
        };
        let player_context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some((x, y)));
        assert!(
            player_context
                .is_present(&requirement(
                    "Building",
                    "Lighthouse",
                    RequirementRange::Player
                ))
                .unwrap()
        );
        assert!(
            !player_context
                .is_present(&requirement(
                    "Building",
                    "Magellan's Expedition",
                    RequirementRange::Player,
                ))
                .unwrap()
        );

        let icbm_context =
            SimulationRequirementContext::for_unit(&game, game.unit_by_id(icbm).unwrap());
        let nuclear = requirement("UnitType", "Nuclear", RequirementRange::Local);
        assert!(icbm_context.is_present(&nuclear).unwrap());
        let worker_context =
            SimulationRequirementContext::for_unit(&game, game.unit_by_id(worker).unwrap());
        assert!(!worker_context.is_present(&nuclear).unwrap());
        assert!(
            !worker_context
                .is_present(&requirement(
                    "UnitType",
                    "Cruise Missile",
                    RequirementRange::Local,
                ))
                .unwrap()
        );
    }

    /// Mirrors the civ2civ3 ruleset and Civ III behavior.
    #[test]
    fn ruleset_tech_requirement_is_satisfied_by_the_named_civ3_advance() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let requirement = Requirement {
            kind: RequirementKind::Tech,
            name: RequirementValue::String("Robotics".to_owned()),
            resolved: None,
            range: RequirementRange::Player,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "buildings.ruleset".into(),
                section: "building_great_wall".to_owned(),
                key: "obsolete_by".to_owned(),
                line: 1,
            },
        };

        let before = SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, None);
        assert!(!before.is_present(&requirement).unwrap());

        game.players[crate::sim::HUMAN].known.push(Tech::ROBOTICS);
        let native_context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, None);
        assert!(native_context.is_present(&requirement).unwrap());
    }

    #[test]
    fn world_building_requirements_use_selected_obsolescence_and_history() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        game.players[crate::sim::HUMAN].known.push(Tech::FISSION);
        let mut city = crate::sim::City::new(
            CityId::new(1),
            crate::sim::HUMAN,
            x,
            y,
            "Test".to_owned(),
            0,
        );
        city.buildings.extend([Building::UNITED_NATIONS]);
        game.cities.push(city);
        game.completed_wonders.push(Building::MANHATTAN_PROJECT);

        let requirement = |name: &str, present, survives| Requirement {
            kind: RequirementKind::Building,
            name: RequirementValue::String(name.to_owned()),
            resolved: None,
            range: RequirementRange::World,
            present,
            survives,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "effects.ruleset".into(),
                section: "test".to_owned(),
                key: "reqs".to_owned(),
                line: 1,
            },
        };
        let context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some((x, y)));

        assert!(
            context
                .is_present(&requirement("United Nations", true, false))
                .unwrap()
        );
        assert!(
            context
                .is_present(&requirement("Manhattan Project", true, true))
                .unwrap()
        );
        assert!(
            crate::rules::engine_rules::requirements_met(
                &[requirement("Apollo Program", false, true)],
                &context,
            )
            .unwrap()
        );

        // The Freeciv survives form remains true after its city is gone; its
        // ordinary World form only reports a building that exists now.
        game.cities[0].buildings.clear();
        game.completed_wonders.push(Building::UNITED_NATIONS);
        let context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some((x, y)));
        assert!(
            !context
                .is_present(&requirement("United Nations", true, false))
                .unwrap()
        );
        assert!(
            crate::rules::engine_rules::requirements_met(
                &[requirement("United Nations", false, false)],
                &context,
            )
            .unwrap()
        );
        assert!(
            context
                .is_present(&requirement("United Nations", true, true))
                .unwrap()
        );

        game.space_race.complete_apollo();
        let context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some((x, y)));
        assert!(
            context
                .is_present(&requirement("Apollo Program", true, true))
                .unwrap()
        );
        assert!(
            !crate::rules::engine_rules::requirements_met(
                &[requirement("Apollo Program", false, true)],
                &context,
            )
            .unwrap()
        );
    }

    #[test]
    fn local_team_relation_uses_the_campaigns_single_player_team_mapping() {
        let game = Simulation::flat_world(Terrain::Grassland);
        let context = || {
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, Some((10, 20)))
        };
        let requirement = |name: &str| Requirement {
            kind: RequirementKind::DiplRel,
            name: RequirementValue::String(name.to_owned()),
            resolved: None,
            range: RequirementRange::Local,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "effects.ruleset".into(),
                section: "test_team_relation".to_owned(),
                key: "reqs".to_owned(),
                line: 1,
            },
        };

        assert!(
            context()
                .with_relation_target(Some(crate::sim::HUMAN))
                .is_present(&requirement("Team"))
                .unwrap()
        );
        assert!(
            !context()
                .with_relation_target(Some(1))
                .is_present(&requirement("Team"))
                .unwrap()
        );
        assert!(
            context()
                .with_relation_target(Some(1))
                .is_present(&requirement("Foreign"))
                .unwrap()
        );
    }

    #[test]
    fn shared_effect_evaluator_resolves_sdi_nuke_proof_target_and_actor_contexts() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let mut city = crate::sim::City::new(CityId::new(1), 1, x, y, "SDI City".to_owned(), 0);
        city.buildings.push(Building::SDI_DEFENSE);
        game.cities.push(city);
        let rules = RulesetData::campaign_default();

        let city_context = SimulationRequirementContext::for_city_at(
            &game,
            game.cities.last().unwrap(),
            Some((x, y)),
        )
        .with_relation_target(Some(crate::sim::HUMAN));
        assert_eq!(
            effect_value(&rules.effects, EffectKind::NukeProof, &city_context).unwrap(),
            100
        );

        let same_player_context = SimulationRequirementContext::for_city_at(
            &game,
            game.cities.last().unwrap(),
            Some((x, y)),
        )
        .with_relation_target(Some(1));
        assert_eq!(
            effect_value(&rules.effects, EffectKind::NukeProof, &same_player_context).unwrap(),
            0
        );

        game.cities.last_mut().unwrap().buildings.clear();
        let no_sdi_context = SimulationRequirementContext::for_city_at(
            &game,
            game.cities.last().unwrap(),
            Some((x, y)),
        )
        .with_relation_target(Some(crate::sim::HUMAN));
        assert_eq!(
            effect_value(&rules.effects, EffectKind::NukeProof, &no_sdi_context).unwrap(),
            0
        );
    }

    #[test]
    fn borrowed_target_action_context_uses_specific_enemy_on_an_unowned_tile() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let target_xy = game.map_wrap.eight_way_offset(x, y, 2, 0).unwrap();
        game.sign_pact(crate::sim::HUMAN, 1, Pact::War);
        game.tile_mut(target_xy.0, target_xy.1).owner = None;
        let actor_id = game.spawn_unit(crate::sim::HUMAN, UnitKind::Bomber, x, y);
        let target_id = game.spawn_unit(1, UnitKind::Warrior, target_xy.0, target_xy.1);
        let actor = game.unit_by_id(actor_id).unwrap().clone();
        let target = game.unit_by_id(target_id).unwrap().clone();

        assert!(
            game.action_available_for_unit_against_unit(&actor, ActionId::Bombard, &target)
                .unwrap()
        );
        assert!(
            !game
                .action_available_for_unit(&actor, ActionId::Bombard, target_xy)
                .unwrap()
        );
    }

    #[test]
    fn borrowed_city_action_context_uses_city_owner_when_tile_owner_is_unset() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let target_xy = game.map_wrap.eight_way_offset(x, y, 2, 0).unwrap();
        game.sign_pact(crate::sim::HUMAN, 1, Pact::War);
        let actor_id = game.spawn_unit(crate::sim::HUMAN, UnitKind::ICBM, x, y);
        game.create_city(1, target_xy.0, target_xy.1);
        game.tile_mut(target_xy.0, target_xy.1).owner = None;
        let actor = game.unit_by_id(actor_id).unwrap().clone();
        let city = game.city_at(target_xy.0, target_xy.1).unwrap();

        assert!(
            !game
                .action_available_for_unit(&actor, ActionId::NukeCity, target_xy)
                .unwrap()
        );
        assert!(
            game.action_available_for_unit_against_city(&actor, ActionId::NukeCity, city)
                .unwrap()
        );
    }

    #[test]
    fn world_tech_requirement_uses_selected_catalog_binding_and_living_players() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.players[crate::sim::HUMAN].known.clear();
        game.players[1].known.clear();
        game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, 10, 20);
        game.spawn_unit(1, UnitKind::Warrior, 12, 20);
        game.players[1].control = crate::sim::ControlMode::Inert;
        // C2C3 calls this advance "Superconductor"; the Civ III catalog
        // identity is singular, so resolution must go through the selected
        // Freeciv content record and its explicit source binding.
        let tech = Tech::SUPERCONDUCTOR;
        game.global_advances.retain(|&known| known != tech);
        game.discover(1, tech);

        let requirement = |range, survives| Requirement {
            kind: RequirementKind::Tech,
            name: RequirementValue::String("Superconductor".to_owned()),
            resolved: None,
            range,
            present: true,
            survives,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "effects.ruleset".into(),
                section: "test_world_tech".to_owned(),
                key: "reqs".to_owned(),
                line: 1,
            },
        };

        let player_context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, None);
        assert!(
            !player_context
                .is_present(&requirement(RequirementRange::Player, false))
                .unwrap()
        );
        assert!(
            player_context
                .is_present(&requirement(RequirementRange::World, false))
                .unwrap()
        );
        assert!(
            player_context
                .is_present(&requirement(RequirementRange::World, true))
                .unwrap()
        );

        // The rival forgets the advance while it remains alive. Ordinary
        // World scope stops matching, while survives=TRUE stays in global history.
        game.players[1].known.retain(|&known| known != tech);
        assert!(!game.has_tech(1, tech));
        assert!(game.global_advances.contains(&tech));

        let player_context =
            SimulationRequirementContext::for_player_at(&game, crate::sim::HUMAN, None);
        assert!(
            !player_context
                .is_present(&requirement(RequirementRange::World, false))
                .unwrap()
        );
        assert!(
            player_context
                .is_present(&requirement(RequirementRange::World, true))
                .unwrap()
        );
    }

    #[test]
    fn unsupported_requirement_is_reported_instead_of_becoming_false() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let worker_id = game.spawn_unit(crate::sim::HUMAN, UnitKind::Worker, 10, 20);
        let worker = game.unit_by_id(worker_id).unwrap();
        let context = SimulationRequirementContext::for_unit(&game, worker);
        let requirement = Requirement {
            // A genuine engine universal that this resolver does not implement.
            // Unknown spellings can no longer reach evaluation: they are
            // rejected when the ruleset is loaded.
            kind: RequirementKind::Counter,
            name: RequirementValue::String("Something".to_owned()),
            resolved: None,
            range: RequirementRange::Local,
            present: true,
            survives: false,
            quiet: false,
            source: crate::rules::engine_rules::RuleSourceLocation {
                file: "actions.ruleset".into(),
                section: "test".to_owned(),
                key: "actor_reqs".to_owned(),
                line: 1,
            },
        };
        assert!(matches!(
            context.is_present(&requirement),
            Err(RequirementEvaluationError::Unsupported { .. })
        ));
        // An unknown action name has no ActionId, so it cannot be evaluated
        // (and so cannot be silently "not available"); the loader rejects it.
        assert_eq!(ActionId::parse("Not an action"), None);
    }

    #[test]
    fn action_requirement_context_applies_recycling_shield_value_effect() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let id = game.spawn_unit(crate::sim::HUMAN, UnitKind::Warrior, 10, 20);
        let unit = game.unit_by_id(id).unwrap();
        let context = SimulationRequirementContext::for_unit(&game, unit)
            .with_action(ActionId::DisbandUnitRecover);
        assert_eq!(
            crate::rules::engine_rules::effect_value(
                &RulesetData::campaign_default().effects,
                EffectKind::UnitShieldValuePct,
                &context,
            )
            .unwrap(),
            -50
        );
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_terrain_crosswalk_keeps_shallow_and_deep_water_distinct() {
        let rules = crate::sim::movement_rules::MovementRules::campaign();
        assert_eq!(
            rules.terrain_data(Terrain::Coast).unwrap().rule_name,
            "Lake"
        );
        assert_eq!(rules.terrain_data(Terrain::Sea).unwrap().rule_name, "Ocean");
        assert_eq!(
            rules.terrain_data(Terrain::Ocean).unwrap().rule_name,
            "Deep Ocean"
        );
        assert!(rules.terrain_data(Terrain::Volcano).is_err());
    }
}
