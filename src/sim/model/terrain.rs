//! Campaign tile state and its simulation-specific helpers.

use crate::rules::Tech;
use crate::sim::PLAYER_SLOTS;
use crate::world::{Resource, Terrain, TerrainBase};

impl Resource {
    /// Strategic resources are present from map generation, but their map icon
    /// stays hidden until the civilization discovers the revealing technology.
    /// Bonus and luxury resources are visible from the start.
    pub(crate) fn visibility_tech(self) -> Option<Tech> {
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

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Tile {
    pub(crate) terrain: Terrain,
    /// Underlying Civ III ground for transition art. Feature/relief terrains
    /// use this field because the legacy `terrain` value does not retain it.
    #[serde(default)]
    pub(crate) base_terrain: TerrainBase,
    pub(crate) altitude: i32,
    pub(crate) hut: bool,
    pub(crate) river: bool,
    /// Reciprocal Civ III direction bits for river edges (N, NE, E, SE, S,
    /// SW, W, NW). `river` remains the legacy gameplay marker during migration.
    #[serde(default)]
    pub(crate) river_edges: u8,
    pub(crate) resource: Option<Resource>,
    pub(crate) road: bool,
    pub(crate) railroad: bool,
    pub(crate) irrigation: bool,
    pub(crate) farmland: bool,
    pub(crate) pollution: bool,
    pub(crate) fallout: bool,
    /// Bombardment damage that reduces this tile's food, shield, and trade
    /// output until a Worker clears it.
    #[serde(default)]
    pub(crate) craters: bool,
    pub(crate) base: Option<crate::sim::Base>,
    pub(crate) mine: bool,
    pub(crate) oil_well: bool,
    pub(crate) oil_platform: bool,
    pub(crate) owner: Option<usize>,
    pub(crate) border_city: Option<u32>,
    pub(crate) last_seen_owner: Option<usize>,
    pub(crate) seen: bool,
    pub(crate) visible: bool,
    pub(crate) stealth_visible: bool,
    pub(crate) known_by: crate::sim::KnownBy,
}

/// Every tile fact that can change a city tile's yield, packed exactly (no
/// hashing), so two equal states always give the same yield.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::sim) struct TileYieldState {
    packed: u64,
    owner: Option<usize>,
}

impl Tile {
    /// The part of this tile that ruleset yield effects read: terrain, river,
    /// resource, extras, base and claim. Visibility and altitude do not matter.
    pub(in crate::sim) fn yield_state(&self) -> TileYieldState {
        let flags = [
            self.hut,
            self.river,
            self.road,
            self.railroad,
            self.irrigation,
            self.farmland,
            self.pollution,
            self.fallout,
            self.craters,
            self.mine,
            self.oil_well,
            self.oil_platform,
        ]
        .into_iter()
        .enumerate()
        .fold(0_u64, |bits, (index, set)| bits | (u64::from(set) << index));
        let packed = self.terrain as u64
            | (self.base_terrain as u64) << 8
            | self.resource.map_or(0, |resource| resource as u64 + 1) << 16
            | self.base.map_or(0, |base| base as u64 + 1) << 24
            | flags << 32
            | u64::from(self.river_edges) << 48;
        TileYieldState {
            packed,
            owner: self.owner,
        }
    }
}

impl From<crate::world::GeneratedTile> for Tile {
    fn from(tile: crate::world::GeneratedTile) -> Self {
        Self {
            terrain: tile.terrain,
            base_terrain: tile.base_terrain,
            altitude: tile.altitude,
            hut: tile.hut,
            river: tile.river,
            river_edges: tile.river_edges,
            resource: tile.resource,
            road: false,
            railroad: false,
            irrigation: false,
            farmland: false,
            pollution: false,
            fallout: false,
            craters: false,
            base: None,
            mine: false,
            oil_well: false,
            oil_platform: false,
            owner: None,
            border_city: None,
            last_seen_owner: None,
            seen: false,
            visible: false,
            stealth_visible: false,
            known_by: [false; PLAYER_SLOTS].into(),
        }
    }
}

impl Tile {
    /// Removes one pillageable improvement or base.
    pub(crate) fn remove_improvement(&mut self, target: crate::sim::PillageTarget) {
        use crate::sim::PillageTarget as Target;
        match target {
            Target::Road => self.road = false,
            Target::Railroad => self.railroad = false,
            Target::Irrigation => self.irrigation = false,
            Target::Farmland => self.farmland = false,
            Target::Mine => self.mine = false,
            Target::OilWell => self.oil_well = false,
            Target::OilPlatform => self.oil_platform = false,
            Target::Base(base) => self.base = base.underlying_after_removal(),
        }
    }

    /// Strips every worker-built improvement, leaving bases and natural features.
    #[cfg(test)]
    pub(in crate::sim) fn clear_improvements(&mut self) {
        self.road = false;
        self.railroad = false;
        self.irrigation = false;
        self.farmland = false;
        self.mine = false;
        self.oil_well = false;
        self.oil_platform = false;
    }

    pub(crate) fn active_resource(&self) -> Option<Resource> {
        self.resource
            .filter(|resource| self.terrain.resource_options().contains(resource))
    }

    #[cfg(test)]
    pub(in crate::sim) fn irrigation_food(&self) -> i32 {
        let bonus = self.terrain.irrigation_bonus();
        if self.terrain == Terrain::Desert && self.river && self.resource != Some(Resource::Oasis) {
            bonus * 2
        } else {
            bonus
        }
    }

    #[cfg(test)]
    pub(crate) fn yields(&self) -> (i32, i32, i32) {
        let (mut food, mut shields, mut trade) = self
            .terrain
            .yields_with_resource(self.active_resource(), self.river);
        if self.irrigation {
            food += self.irrigation_food();
        }
        if self.mine {
            shields += self.terrain.mine_bonus() + i32::from(self.oil_well);
        }
        if self.road {
            trade += self.terrain.road_trade_bonus();
        }
        if self.railroad {
            shields += shields / 2;
        }
        (food, shields, trade)
    }
}

#[cfg(test)]
mod terrain_tests {
    use super::*;

    #[test]
    fn water_yields_and_resource_habitats_match_the_ruleset() {
        assert_eq!(Terrain::Coast.base_yields(), (1, 0, 2));
        assert_eq!(Terrain::Sea.base_yields(), (1, 0, 1));
        assert_eq!(Terrain::Ocean.base_yields(), (1, 0, 0));
        assert_eq!(Terrain::Coast.resource_options(), &[Resource::Fish]);
        for water in [Terrain::Sea, Terrain::Ocean] {
            assert_eq!(
                water.resource_options(),
                &[Resource::Fish, Resource::Whales]
            );
        }
    }

    #[test]
    fn special_land_terrains_keep_their_ruleset_yields() {
        assert_eq!(Terrain::FloodPlains.base_yields(), (3, 0, 0));
        assert_eq!(Terrain::GrasslandShield.base_yields(), (2, 1, 0));
        assert_eq!(Terrain::GrasslandShield.irrigation_bonus(), 1);
        assert_eq!(Terrain::GrasslandShield.mine_bonus(), 1);
        assert_eq!(Terrain::GrasslandShield.road_trade_bonus(), 1);
        assert!(Terrain::GrasslandShield.irrigation_time() > 0);
        assert!(Terrain::GrasslandShield.mine_time() > 0);
        assert_eq!(Terrain::FloodPlains.irrigation_bonus(), 1);
        assert!(Terrain::FloodPlains.irrigation_time() > 0);
        assert_eq!(Terrain::Marsh.name(), "Marsh");
    }
}
