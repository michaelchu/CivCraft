use super::{MapRng, Terrain, TerrainMapgenProperties};

fn terrain_for_rule_name(rule_name: &str) -> Option<Terrain> {
    if rule_name.eq_ignore_ascii_case("desert") {
        Some(Terrain::Desert)
    } else if rule_name.eq_ignore_ascii_case("forest") {
        Some(Terrain::Forest)
    } else if rule_name.eq_ignore_ascii_case("grassland") {
        Some(Terrain::Grassland)
    } else if rule_name.eq_ignore_ascii_case("hills") {
        Some(Terrain::Hills)
    } else if rule_name.eq_ignore_ascii_case("jungle") {
        Some(Terrain::Jungle)
    } else if rule_name.eq_ignore_ascii_case("mountains") {
        Some(Terrain::Mountains)
    } else if rule_name.eq_ignore_ascii_case("plains") {
        Some(Terrain::Plains)
    } else if rule_name.eq_ignore_ascii_case("swamp") {
        Some(Terrain::Marsh)
    } else if rule_name.eq_ignore_ascii_case("tundra") {
        Some(Terrain::Tundra)
    } else if rule_name.eq_ignore_ascii_case("glacier") {
        Some(Terrain::Glacier)
    } else {
        None
    }
}

/// Selects Civ III terrains by civ2civ3 starter flags.
pub(super) fn starter_terrains(terrains: &[TerrainMapgenProperties]) -> Vec<Terrain> {
    terrains
        .iter()
        .filter(|terrain| terrain.starter)
        .filter_map(|terrain| terrain_for_rule_name(&terrain.rule_name))
        .collect()
}

/// Resolve CivCraft's generated terrain identity back to the C2C3 terrain
/// record used to generate it. Flood Plains and Grassland (Shield) retain
/// Civ III presentation variants, while their Freeciv scoring base comes
/// from Desert and Grassland respectively.
pub(super) fn start_scoring_properties(
    terrain: Terrain,
    terrains: &[TerrainMapgenProperties],
) -> Option<(&TerrainMapgenProperties, Terrain)> {
    let source_terrain = match terrain {
        Terrain::FloodPlains => Terrain::Desert,
        Terrain::GrasslandShield => Terrain::Grassland,
        terrain => terrain,
    };
    terrains
        .iter()
        .find(|properties| terrain_for_rule_name(&properties.rule_name) == Some(source_terrain))
        .map(|properties| (properties, source_terrain))
}

impl super::Generator {
    /// Return the inland lake tiles so drainage can distinguish them from
    /// open water even though both use the same Coast terrain.
    pub(super) fn finish_water(&self, terrain: &mut [Terrain], _rng: &mut MapRng) -> Vec<usize> {
        // OpenCiv3's FixContinentalShelf pass converts water next to land to
        // Coast, then converts Ocean next to Coast to Sea. It preserves the
        // generator's initial depth classes beyond those two shelf rules.
        // This is an implementation reference; Civ III's original internal
        // algorithm is not documented in the manual.
        for tile in 0..terrain.len() {
            if !matches!(terrain[tile], Terrain::Sea | Terrain::Ocean) {
                continue;
            }
            if self.neighbors(tile).any(|next| !terrain[next].is_water()) {
                terrain[tile] = Terrain::Coast;
            }
        }
        for tile in 0..terrain.len() {
            if terrain[tile] == Terrain::Ocean
                && self
                    .neighbors(tile)
                    .any(|next| terrain[next] == Terrain::Coast)
            {
                terrain[tile] = Terrain::Sea;
            }
        }

        self.finish_lakes(terrain)
    }

    fn finish_lakes(&self, terrain: &mut [Terrain]) -> Vec<usize> {
        let mut lakes = Vec::new();
        let mut landmass = vec![None; self.wrap.tile_count()];
        for (id, group) in self.components(terrain, false).into_iter().enumerate() {
            for tile in group {
                landmass[tile] = Some(id);
            }
        }
        for basin in self
            .components(terrain, true)
            .into_iter()
            .filter(|group| group.len() <= 14)
        {
            let mut shore = basin
                .iter()
                .flat_map(|&tile| self.neighbors(tile))
                .filter_map(|tile| landmass[tile]);
            if let Some(continent) = shore.next()
                && shore.all(|id| id == continent)
            {
                for tile in basin {
                    // Civ III uses Coast for small inland water bodies; Lake
                    // is retained only to load older CivCraft saves.
                    terrain[tile] = Terrain::Coast;
                    lakes.push(tile);
                }
            }
        }
        lakes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ruleset_starter_flags_drive_native_terrain_eligibility() {
        let terrains = super::super::defaults::default_terrain_mapgen_properties();
        assert_eq!(
            starter_terrains(&terrains),
            [
                Terrain::Forest,
                Terrain::Grassland,
                Terrain::Hills,
                Terrain::Plains,
            ]
        );
    }
}
