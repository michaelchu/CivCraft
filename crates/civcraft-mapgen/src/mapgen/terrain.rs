use super::{Terrain, TerrainMapgenProperties};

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
    let mut starters: Vec<_> = terrains
        .iter()
        .filter(|terrain| terrain.starter)
        .filter_map(|terrain| terrain_for_rule_name(&terrain.rule_name))
        .collect();
    // Bonus grassland is assigned after allocation, before relocation.
    if starters.contains(&Terrain::Grassland) {
        starters.push(Terrain::GrasslandShield);
    }
    starters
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
                Terrain::GrasslandShield,
            ]
        );
    }
}
