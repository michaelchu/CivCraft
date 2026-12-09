//! Civ III Conquests terrain rules, the gameplay authority for terrain under
//! the definite-source rule in `AGENTS.md`.
//!
//! Every record is the `TERR` section of the installed `conquests.biq`
//! (fields: food, shields, commerce, irrigation/mining/road bonus, defense
//! bonus, movement cost, allow cities). The extracted copy is
//! `tests/fixtures/civ3_terrain_records.json`, which the tests compare against.
//!
//! CivCraft identities without a record of their own:
//! - Grassland with Shield is a Grassland tile with an extra shield: the
//!   Conquests Civilopedia mine table lists it at "1 shields, 2 if mined".
//! - Lake has no Civ III terrain (inland water is Coast terrain), so it uses
//!   the Coast record.
//! - Glacier is not a Civ III terrain; it keeps its Freeciv C2C3 record.

use crate::world::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civ3TerrainRecord {
    /// The BIQ `TERR` record name.
    pub biq_name: &'static str,
    /// Food, shields and commerce before improvements.
    pub base: [i32; 3],
    pub irrigation_bonus: i32,
    pub mining_bonus: i32,
    /// Commerce a road adds.
    pub road_bonus: i32,
    /// Percent added to a defender's strength.
    pub defense_bonus: i32,
    /// Whole movement points to enter.
    pub movement_cost: i32,
    pub allows_city: bool,
}

const fn record(
    biq_name: &'static str,
    base: [i32; 3],
    [irrigation_bonus, mining_bonus, road_bonus]: [i32; 3],
    defense_bonus: i32,
    movement_cost: i32,
    allows_city: bool,
) -> Civ3TerrainRecord {
    Civ3TerrainRecord {
        biq_name,
        base,
        irrigation_bonus,
        mining_bonus,
        road_bonus,
        defense_bonus,
        movement_cost,
        allows_city,
    }
}

/// The 14 Conquests `TERR` records, in BIQ order.
pub const CIV3_TERRAIN_RECORDS: [Civ3TerrainRecord; 14] = [
    record("Desert", [0, 1, 0], [1, 1, 1], 10, 1, true),
    record("Plains", [1, 1, 0], [1, 1, 1], 10, 1, true),
    record("Grassland", [2, 0, 0], [1, 1, 1], 10, 1, true),
    record("Tundra", [1, 0, 0], [0, 1, 1], 10, 1, true),
    record("Flood Plain", [3, 0, 0], [1, 0, 1], 10, 1, true),
    record("Hills", [1, 1, 0], [0, 2, 1], 50, 2, true),
    record("Mountains", [0, 1, 0], [0, 2, 1], 100, 3, false),
    record("Forest", [1, 2, 0], [0, 0, 1], 25, 2, true),
    record("Jungle", [1, 0, 0], [0, 0, 1], 25, 3, true),
    record("Marsh", [1, 0, 0], [0, 0, 1], 20, 2, false),
    record("Volcano", [0, 3, 0], [0, 0, 0], 80, 3, false),
    record("Coast", [1, 0, 2], [0, 0, 0], 10, 1, false),
    record("Sea", [1, 0, 1], [0, 0, 0], 10, 1, false),
    record("Ocean", [0, 0, 0], [0, 0, 0], 10, 1, false),
];

/// Grassland with Shield's extra shield (Conquests Civilopedia, `TFRM_Mine`).
pub const GRASSLAND_SHIELD_BONUS: i32 = 1;

impl Terrain {
    /// The BIQ `TERR` record name behind this terrain; `None` only for Glacier.
    pub const fn civ3_record_name(self) -> Option<&'static str> {
        Some(match self {
            Terrain::Desert => "Desert",
            Terrain::Plains => "Plains",
            Terrain::Grassland | Terrain::GrasslandShield => "Grassland",
            Terrain::Tundra => "Tundra",
            Terrain::FloodPlains => "Flood Plain",
            Terrain::Hills => "Hills",
            Terrain::Mountains => "Mountains",
            Terrain::Forest => "Forest",
            Terrain::Jungle => "Jungle",
            Terrain::Marsh => "Marsh",
            Terrain::Volcano => "Volcano",
            Terrain::Coast | Terrain::Lake => "Coast",
            Terrain::Sea => "Sea",
            Terrain::Ocean => "Ocean",
            Terrain::Glacier => return None,
        })
    }

    /// This terrain's Conquests record; `None` only for Glacier. An indexed
    /// read of [`CIV3_RECORD_BY_TERRAIN`], resolved by name at compile time.
    #[inline]
    pub const fn civ3_record(self) -> Option<&'static Civ3TerrainRecord> {
        CIV3_RECORD_BY_TERRAIN[self as usize]
    }
}

/// Each terrain's Conquests record, indexed by `Terrain` discriminant. Built at
/// compile time from [`Terrain::civ3_record_name`]; a name missing from
/// [`CIV3_TERRAIN_RECORDS`] fails the build.
const CIV3_RECORD_BY_TERRAIN: [Option<&Civ3TerrainRecord>; Terrain::ALL.len()] = {
    let records: &'static [Civ3TerrainRecord] = &CIV3_TERRAIN_RECORDS;
    let mut table = [None; Terrain::ALL.len()];
    let mut i = 0;
    while i < Terrain::ALL.len() {
        let terrain = Terrain::ALL[i];
        if let Some(name) = terrain.civ3_record_name() {
            let mut found = None;
            let mut j = 0;
            while j < records.len() {
                if crate::rules::terrain_catalog::rule_names_match(records[j].biq_name, name) {
                    found = Some(&records[j]);
                }
                j += 1;
            }
            assert!(found.is_some(), "terrain names a missing Conquests record");
            table[terrain as usize] = found;
        }
        i += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_match_the_extracted_conquests_biq() {
        let fixture: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/civ3_terrain_records.json"
        ))
        .unwrap();
        assert_eq!(fixture.len(), CIV3_TERRAIN_RECORDS.len());
        for (source, record) in fixture.iter().zip(CIV3_TERRAIN_RECORDS) {
            let int = |field: &str| source[field].as_i64().unwrap() as i32;
            assert_eq!(source["name"], record.biq_name);
            assert_eq!(
                record.base,
                [int("food"), int("shields"), int("commerce")],
                "{}",
                record.biq_name
            );
            assert_eq!(
                (
                    record.irrigation_bonus,
                    record.mining_bonus,
                    record.road_bonus
                ),
                (
                    int("irrigation_bonus"),
                    int("mining_bonus"),
                    int("road_bonus")
                ),
                "{}",
                record.biq_name
            );
            assert_eq!(record.defense_bonus, int("defense_bonus"));
            assert_eq!(record.movement_cost, int("movement_cost"));
            assert_eq!(
                record.allows_city,
                source["allow_cities"].as_bool().unwrap()
            );
        }
    }

    /// The discriminant-indexed table returns the record the name designates.
    #[test]
    fn indexed_records_match_the_named_biq_records() {
        for terrain in Terrain::ALL {
            let by_name = terrain.civ3_record_name().map(|name| {
                CIV3_TERRAIN_RECORDS
                    .iter()
                    .find(|record| record.biq_name == name)
                    .unwrap()
            });
            assert_eq!(terrain.civ3_record(), by_name, "{terrain:?}");
        }
    }

    #[test]
    fn every_terrain_but_glacier_has_a_conquests_record() {
        for terrain in Terrain::ALL {
            assert_eq!(
                terrain.civ3_record().is_none(),
                terrain == Terrain::Glacier,
                "{terrain:?}"
            );
        }
    }
}
