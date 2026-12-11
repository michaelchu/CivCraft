//! Shared terrain and resource values used by generation and campaign state.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Terrain {
    /// Civ III water categories, kept in the old wire slots: old shallow Ocean
    /// became Sea, and old Deep Ocean became Ocean.
    Sea,
    Ocean,
    Lake,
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
    // Appended so existing bincode terrain discriminants remain stable.
    Coast,
    FloodPlains,
    Volcano,
    GrasslandShield,
}

/// Base terrain used by Civ III's transition sheets. This is separate from
/// `Terrain`, which currently also carries feature and landform state for the
/// legacy simulation model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TerrainBase {
    #[default]
    Grassland,
    Plains,
    Desert,
    Tundra,
    Coast,
    Sea,
    Ocean,
    Ice,
}

impl TerrainBase {
    pub fn is_feature_terrain(terrain: Terrain) -> bool {
        matches!(
            terrain,
            Terrain::Forest
                | Terrain::Jungle
                | Terrain::Hills
                | Terrain::Mountains
                | Terrain::Marsh
                | Terrain::Volcano
        )
    }
}

impl Terrain {
    pub const ALL: [Self; Self::GrasslandShield as usize + 1] = [
        Self::Sea,
        Self::Ocean,
        Self::Lake,
        Self::Glacier,
        Self::Jungle,
        Self::Desert,
        Self::Forest,
        Self::Grassland,
        Self::Hills,
        Self::Mountains,
        Self::Plains,
        Self::Marsh,
        Self::Tundra,
        Self::Coast,
        Self::FloodPlains,
        Self::Volcano,
        Self::GrasslandShield,
    ];

    pub fn resource_options(self) -> &'static [Resource] {
        use Resource::*;
        match self {
            Self::Lake => &[Fish],
            Self::Coast => &[Fish],
            Self::Sea => &[Fish, Whales],
            // conquests.biq TERR "Ocean" allows no resources.
            Self::Ocean => &[],
            Self::Glacier => &[], // legacy polar marker; not a Civ III terrain
            Self::FloodPlains => &[Wheat],
            Self::GrasslandShield => &[Cattle, Horses, Wine, Tobacco],
            Self::Volcano => &[],
            Self::Desert => &[Oasis, Oil, Incense, Saltpeter],
            Self::Forest => &[Furs, Silk, Horses, Coal, Rubber],
            Self::Grassland => &[Cattle, Horses, Wine, Tobacco],
            Self::Hills => &[Coal, Wine, Iron, Aluminum, Saltpeter],
            Self::Jungle => &[Gems, TropicalFruit, Dyes, Rubber, Sugar],
            Self::Mountains => &[Gold, Iron, Aluminum, Uranium],
            Self::Plains => &[Cattle, Wheat, Horses, Iron, Oil, Ivory],
            Self::Marsh => &[Spice, Oil, Sugar],
            Self::Tundra => &[Game, Furs, Oil],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sea => "Sea",
            Self::Ocean => "Ocean",
            Self::Coast => "Coast",
            Self::Lake => "Fresh Water Lake",
            Self::Glacier => "Glacier",
            Self::Jungle => "Jungle",
            Self::Desert => "Desert",
            Self::Forest => "Forest",
            Self::Grassland => "Grassland",
            Self::Hills => "Hills",
            Self::Mountains => "Mountains",
            Self::Plains => "Plains",
            Self::Marsh => "Marsh",
            Self::Tundra => "Tundra",
            Self::FloodPlains => "Flood Plains",
            Self::Volcano => "Volcano",
            Self::GrasslandShield => "Grassland (Shield)",
        }
    }

    pub fn is_water(self) -> bool {
        matches!(self, Self::Coast | Self::Sea | Self::Ocean | Self::Lake)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Resource {
    // Civilization III: Conquests catalog. Strategic resources gate what can
    // be built; luxuries raise city mood.
    Aluminum,
    Coal,
    Horses,
    Iron,
    Oil,
    Rubber,
    Saltpeter,
    Uranium,
    Dyes,
    Furs,
    Gems,
    Incense,
    Ivory,
    Silk,
    Spice,
    Wine,
    Cattle,
    Fish,
    Gold,
    Game,
    Oasis,
    Sugar,
    Tobacco,
    TropicalFruit,
    Whales,
    Wheat,
}

impl Resource {
    /// The player-facing name. Screens sort resource lists by it, so keep it
    /// rather than `Debug` output, which follows the variant spelling.
    pub fn name(self) -> &'static str {
        match self {
            Self::Aluminum => "Aluminum",
            Self::Coal => "Coal",
            Self::Horses => "Horses",
            Self::Iron => "Iron",
            Self::Oil => "Oil",
            Self::Rubber => "Rubber",
            Self::Saltpeter => "Saltpeter",
            Self::Uranium => "Uranium",
            Self::Dyes => "Dyes",
            Self::Furs => "Furs",
            Self::Gems => "Gems",
            Self::Incense => "Incense",
            Self::Ivory => "Ivory",
            Self::Silk => "Silk",
            Self::Spice => "Spice",
            Self::Wine => "Wine",
            Self::Cattle => "Cattle",
            Self::Fish => "Fish",
            Self::Gold => "Gold",
            Self::Game => "Game",
            Self::Oasis => "Oasis",
            Self::Sugar => "Sugar",
            Self::Tobacco => "Tobacco",
            Self::TropicalFruit => "Tropical Fruit",
            Self::Whales => "Whales",
            Self::Wheat => "Wheat",
        }
    }

    pub fn is_strategic(self) -> bool {
        matches!(
            self,
            Self::Aluminum
                | Self::Coal
                | Self::Horses
                | Self::Iron
                | Self::Oil
                | Self::Rubber
                | Self::Saltpeter
                | Self::Uranium
        )
    }

    /// The editor's Disappearance Probability for the resource, from
    /// conquests.biq: each turn a resource a city draws on has a one in this
    /// many chance of running out. Zero never does.
    pub fn disappearance_odds(self) -> i32 {
        match self {
            Self::Iron | Self::Saltpeter => 800,
            Self::Coal | Self::Aluminum => 400,
            Self::Oil => 200,
            Self::Uranium => 100,
            _ => 0,
        }
    }

    pub fn is_luxury(self) -> bool {
        matches!(
            self,
            Self::Dyes
                | Self::Furs
                | Self::Gems
                | Self::Incense
                | Self::Ivory
                | Self::Silk
                | Self::Spice
                | Self::Wine
        )
    }
}

impl Resource {
    pub fn bonus(self) -> (i32, i32, i32) {
        match self {
            Self::Aluminum => (0, 2, 0),
            Self::Coal => (0, 2, 0),
            Self::Horses => (0, 1, 0),
            Self::Iron => (0, 3, 0),
            Self::Oil => (0, 3, 0),
            Self::Rubber => (0, 1, 0),
            Self::Saltpeter => (0, 1, 0),
            Self::Uranium => (0, 2, 0),
            Self::Dyes => (0, 0, 3),
            Self::Furs => (1, 0, 3),
            Self::Gems => (0, 0, 4),
            Self::Incense => (0, 0, 3),
            Self::Ivory => (1, 1, 4),
            Self::Silk => (0, 0, 3),
            Self::Spice => (1, 0, 4),
            Self::Wine => (0, 0, 4),
            Self::Cattle => (2, 1, 0),
            Self::Fish => (2, 0, 0),
            Self::Gold => (0, 0, 6),
            Self::Game => (2, 1, 0),
            Self::Oasis => (3, 0, 0),
            Self::Sugar => (2, 0, 1),
            Self::Tobacco => (0, 0, 3),
            Self::TropicalFruit => (3, 0, 1),
            Self::Whales => (1, 1, 0),
            Self::Wheat => (2, 0, 0),
        }
    }
}
