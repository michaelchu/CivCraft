//! Evaluates ruleset requirements against simulation state.

use super::{unit_class_flag, unit_class_rule_name, unit_has_class_flag, unit_type_flag};
#[cfg(test)]
use crate::rules::engine_rules::ActionId;
use crate::rules::engine_rules::{ExtraFlag, RequirementKind};
use crate::rules::engine_rules::{
    ExtraRule, Requirement, RequirementContext, RequirementEvaluationError, RequirementRange,
    RequirementValue, ResolvedRequirementValue, campaign_extras, requirements_met,
};
use crate::rules::{Building, Genus, Requirement as BuildingRequirement, Tech};
use crate::sim::{Base, City, Pact, Simulation, Tile, Unit, UnitKind, UnitState};
use crate::world::{Resource, Terrain};

/// Simulation state used by the campaign's requirements.
/// A projected move or disembarkation can evaluate `tile` at a position
/// different from the unit's current position.
#[derive(Clone, Copy)]
pub struct SimulationRequirementContext<'a> {
    simulation: &'a Simulation,
    owner: usize,
    unit: Option<&'a Unit>,
    city: Option<&'a crate::sim::City>,
    tile: Option<(i32, i32)>,
    tile_override: Option<((i32, i32), &'a Tile)>,
    relation_target: Option<usize>,
    output_type: Option<&'a str>,

    government: Option<crate::sim::Government>,
    granted_tech: Option<Tech>,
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
            "mine" => |state| state.mine,
            "road" => |state| state.road,
            "railroad" => |state| state.railroad,
            "river" => |state| state.river,
            "pollution" => |state| state.pollution,
            "fallout" => |state| state.fallout,
            "fortress" => |state| state.base.is_some_and(Base::has_fortress),
            "barricade" => |state| state.base == Some(Base::Barricade),
            "radar tower" => |state| state.base == Some(Base::RadarTower),
            "airfield" => |state| state.base == Some(Base::Airfield),
            "outpost" => |state| state.base == Some(Base::Outpost),
            "minor tribe village" => |state| state.hut,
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
            _ => |_| false,
        }
    }
}

impl<'a> SimulationRequirementContext<'a> {
    #[cfg(test)]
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
            relation_target: None,
            output_type: None,

            government: None,
            granted_tech: None,
            native_unit_capabilities: None,
            unbound_content_is_absent: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn for_unit_at(
        simulation: &'a Simulation,
        unit: &'a Unit,
        tile: (i32, i32),
    ) -> Self {
        Self {
            unit: Some(unit),
            tile: Some(tile),
            native_unit_capabilities: crate::sim::unit_lookups::native_unit_capabilities(unit.kind),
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

    #[cfg(test)]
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
        use RequirementRange::{Adjacent, CAdjacent, Tile};
        let (center, ring) = match requirement.range {
            Tile => (true, false),
            Adjacent => (false, true),
            CAdjacent => (true, true),
            _ => return Err(Self::unsupported(requirement)),
        };
        let mut len = usize::from(center);
        if center {
            coords[0] = tile;
        }
        if ring {
            for neighbor in self.simulation.map_wrap.eight_way_neighbors(tile.0, tile.1) {
                coords[len] = neighbor;
                len += 1;
            }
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
        let knows = |seat| {
            (seat == self.owner && self.granted_tech == Some(tech))
                || self.simulation.has_tech(seat, tech)
        };
        match requirement.range {
            RequirementRange::Player => Ok(knows(self.owner)),
            // A historical discovery survives elimination. A preview grant
            // affects live knowledge only and never changes campaign history.
            RequirementRange::World if requirement.survives => {
                Ok(self.simulation.global_advances.contains(&tech))
            }
            RequirementRange::World => Ok((0..self.simulation.players.len())
                .any(|seat| self.simulation.player_alive(seat) && knows(seat))),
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
        match requirement.range {
            RequirementRange::City => {
                Ok(local_city.is_some_and(|city| city.buildings.contains(&building)))
            }
            RequirementRange::Continent => {
                self.building_on_continent(requirement, building, local_city)
            }
            RequirementRange::Player => Ok(self
                .simulation
                .cities
                .iter()
                .any(|city| city.owner == self.owner && city.buildings.contains(&building))),
            RequirementRange::World if requirement.survives => {
                // Freeciv common/requirements.c::is_building_req_active uses
                // num_world_buildings_total() for World+survives. CivCraft
                // persists completed Great Wonders.
                Ok(self.simulation.completed_wonders.contains(&building))
            }
            RequirementRange::World => Ok(self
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

    fn extra_present(&self, name: &str, tile: (i32, i32)) -> bool {
        CampaignExtra::find(name).is_some_and(|extra| (extra.present)(self.tile_state(tile)))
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

        // Engineering affects crossing an edge, never building on a bank.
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
            let class = unit.kind.unit_class();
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
        } else if name.eq_ignore_ascii_case("haswatersource") {
            Ok(self
                .simulation
                .has_water_source(tile, self.tile_state(tile)))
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

    fn diplomatic_relation_between(
        &self,
        owner: usize,
        other: usize,
        name: &str,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let game = self.simulation;
        let same = owner == other;
        // A military alliance grants no shared ownership or team identity.
        if ["domestic", "alliance", "team"]
            .iter()
            .any(|key| name.eq_ignore_ascii_case(key))
        {
            return Ok(same);
        }
        if name.eq_ignore_ascii_case("foreign") {
            return Ok(!same);
        }
        if name.eq_ignore_ascii_case("has real embassy") {
            return Ok(game.has_real_embassy(owner, other));
        }
        let pact = (!same).then(|| game.pact(owner, other));
        if name.eq_ignore_ascii_case("never met") {
            return Ok(pact == Some(Pact::War)
                && !game.has_contact(owner, other)
                && !game.has_embassy(owner, other)
                && !game.has_embassy(other, owner));
        }
        for (key, state) in [("war", Pact::War), ("peace", Pact::Peace)] {
            if name.eq_ignore_ascii_case(key) {
                return Ok(pact == Some(state));
            }
        }
        Err(Self::unsupported(requirement))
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
            RequirementKind::Building
                if matches!(
                    range,
                    Range::City | Range::Continent | Range::Player | Range::World
                ) =>
            {
                self.building_present(requirement)
            }
            RequirementKind::Tech if matches!(range, Range::Player | Range::World) => {
                self.tech_present(requirement)
            }
            RequirementKind::Gov if range == Range::Player => self.gov_present(requirement),
            RequirementKind::OutputType if range == Range::Local => {
                Self::local_name_matches(requirement, self.output_type)
            }
            RequirementKind::MinSize if range == Range::City => self.min_size_present(requirement),
            RequirementKind::CityTile if range == Range::Tile => {
                self.city_tile_present(requirement)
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
            RequirementKind::DiplRel if range == Range::Local => {
                self.diplomatic_relation(requirement)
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

    fn city_tile_present(
        &self,
        requirement: &Requirement,
    ) -> Result<bool, RequirementEvaluationError> {
        let name = Self::string_name(requirement)?;
        let tile = self.tile.ok_or_else(|| Self::unsupported(requirement))?;
        if name.eq_ignore_ascii_case("center") {
            let city = self
                .city
                .or_else(|| self.simulation.city_at(tile.0, tile.1));
            Ok(city.is_some_and(|city| (city.x, city.y) == tile))
        } else if name.eq_ignore_ascii_case("claimed") {
            // common/requirements.c::is_citytile_req_active defines
            // CITYT_CLAIMED as tile ownership being present, including
            // unclaimed tiles in projected map state.
            Ok(self.tile_state(tile).owner.is_some())
        } else {
            Err(Self::unsupported(requirement))
        }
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
}

fn runtime_building_for_name(name: &str) -> Option<Building> {
    Building::all().find(|building| building.data().name.eq_ignore_ascii_case(name))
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
            "Fortress",
            "radar_tower",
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
            CampaignExtra::find("radar_tower").unwrap().record.name,
            "Radar Tower"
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
        let nuclear = requirement("UnitTypeFlag", "Nuclear", RequirementRange::Local);
        assert!(icbm_context.is_present(&nuclear).unwrap());
        let worker_context =
            SimulationRequirementContext::for_unit(&game, game.unit_by_id(worker).unwrap());
        assert!(!worker_context.is_present(&nuclear).unwrap());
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
            // City size cannot be evaluated at local unit scope.
            kind: RequirementKind::MinSize,
            name: RequirementValue::String("2".to_owned()),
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
