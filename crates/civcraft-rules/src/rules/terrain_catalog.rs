//! Campaign terrain yields and worker times from Conquests TERR and TFRM.
use crate::world::{Resource, Terrain};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainYields {
    pub base: [i32; 3],
    pub road_percent: [i32; 3],
    pub irrigation: i32,
    pub mining: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoadYields {
    pub increment: [i32; 3],
    pub constant: [i32; 3],
    pub bonus: [i32; 3],
}

/// `str::eq_ignore_ascii_case`, usable in const tables.
pub(crate) const fn rule_names_match(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if !a[i].eq_ignore_ascii_case(&b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

pub fn road_yields(name: &str) -> Option<RoadYields> {
    match name.to_ascii_lowercase().as_str() {
        "road" => Some(RoadYields {
            increment: [0, 0, 1],
            constant: [0, 0, 0],
            bonus: [0, 0, 0],
        }),
        "railroad" => Some(RoadYields {
            increment: [0, 0, 0],
            constant: [0, 0, 0],
            bonus: [0, 50, 0],
        }),
        "river" => Some(RoadYields {
            increment: [0, 0, 0],
            constant: [0, 0, 1],
            bonus: [0, 0, 0],
        }),
        _ => None,
    }
}

impl Terrain {
    /// Glacier is a custom map tile. Keep it barren, mineable and
    /// uninhabitable. Every standard terrain uses its TERR record.
    pub fn tile_yield_rules(self) -> TerrainYields {
        let Some(record) = self.civ3_record() else {
            debug_assert_eq!(self, Self::Glacier);
            return TerrainYields {
                base: [0; 3],
                road_percent: [0; 3],
                irrigation: 0,
                mining: 1,
            };
        };
        let mut base = record.base;
        if self == Self::GrasslandShield {
            base[1] += crate::rules::civ3_terrain::GRASSLAND_SHIELD_BONUS;
        }
        TerrainYields {
            base,
            // A road adds one commerce (`road_yields("Road")`) where the
            // Conquests record has a road bonus.
            road_percent: [0, 0, 100 * record.road_bonus],
            irrigation: record.irrigation_bonus,
            mining: record.mining_bonus,
        }
    }

    /// Percent added to a defender's strength on this terrain, shared by
    /// combat and AI threat/exploration/settlement evaluators.
    pub fn defense_bonus(self) -> i32 {
        self.civ3_record().map_or(0, |record| record.defense_bonus)
    }

    /// Whole movement points needed to enter this terrain.
    pub fn movement_cost(self) -> i32 {
        self.civ3_record().map_or(2, |record| record.movement_cost)
    }

    /// Fresh-tile yield before worker improvements, shared by generation's
    /// start-site scoring and campaign tile calculations.
    pub fn yields_with_resource(self, resource: Option<Resource>, river: bool) -> (i32, i32, i32) {
        let (mut food, mut shields, mut trade) = self.base_yields();
        if let Some(resource) = resource {
            let (extra_food, extra_shields, extra_trade) = resource.bonus();
            food += extra_food;
            shields += extra_shields;
            trade += extra_trade;
        }
        trade += i32::from(river);
        (food, shields, trade)
    }

    pub fn irrigation_bonus(self) -> i32 {
        self.tile_yield_rules().irrigation
    }

    pub fn mine_bonus(self) -> i32 {
        self.tile_yield_rules().mining
    }

    pub fn road_trade_bonus(self) -> i32 {
        self.tile_yield_rules().road_percent[2] / 100
    }

    /// Normal worker turns. TFRM points times TERR cost, two points
    /// per turn (0x4639c7 and 0x5d5550).
    pub fn irrigation_time(self) -> i32 {
        if self.irrigation_bonus() > 0 {
            4 * self.movement_cost()
        } else {
            0
        }
    }

    pub fn mine_time(self) -> i32 {
        if self.mine_bonus() > 0 && !self.is_water() {
            6 * self.movement_cost()
        } else {
            0
        }
    }

    pub fn allows_city(self) -> bool {
        self.civ3_record().is_some_and(|record| record.allows_city)
    }

    pub fn base_yields(self) -> (i32, i32, i32) {
        let [food, shields, trade] = self.tile_yield_rules().base;
        (food, shields, trade)
    }
}

impl Resource {
    /// Strategic resources are present from map generation, but their map icon
    /// stays hidden until the civilization discovers the revealing technology.
    /// Bonus and luxury resources are visible from the start.
    pub fn visibility_tech(self) -> Option<crate::rules::Tech> {
        use crate::rules::Tech;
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

#[cfg(test)]
mod tests {
    use crate::rules::civ3_terrain::GRASSLAND_SHIELD_BONUS;
    use crate::world::Terrain;

    /// Every terrain with a Conquests record takes its yields, improvement
    /// bonuses, defense, movement and city rule from that record.
    #[test]
    fn terrain_rules_follow_the_conquests_records() {
        for terrain in Terrain::ALL {
            let Some(record) = terrain.civ3_record() else {
                continue;
            };
            let mut base = record.base;
            if terrain == Terrain::GrasslandShield {
                base[1] += GRASSLAND_SHIELD_BONUS;
            }
            let (food, shields, commerce) = terrain.base_yields();
            assert_eq!([food, shields, commerce], base, "{terrain:?}");
            assert_eq!(
                (
                    terrain.irrigation_bonus(),
                    terrain.mine_bonus(),
                    terrain.road_trade_bonus(),
                    terrain.defense_bonus(),
                    terrain.movement_cost(),
                    terrain.allows_city(),
                ),
                (
                    record.irrigation_bonus,
                    record.mining_bonus,
                    record.road_bonus,
                    record.defense_bonus,
                    record.movement_cost,
                    record.allows_city,
                ),
                "{terrain:?}"
            );
        }
    }

    /// A worker may start exactly the improvements that add something.
    #[test]
    fn work_times_exist_only_where_the_improvement_adds_output() {
        for terrain in Terrain::ALL {
            assert_eq!(
                terrain.irrigation_time() > 0,
                terrain.irrigation_bonus() > 0,
                "{terrain:?} irrigation"
            );
            assert_eq!(
                terrain.mine_time() > 0,
                terrain.mine_bonus() > 0,
                "{terrain:?} mine"
            );
        }
    }

    #[test]
    fn conquests_yields_and_terrain_costs() {
        use Terrain::*;
        for terrain in [Grassland, GrasslandShield, Plains] {
            assert_eq!(terrain.mine_bonus(), 1, "{terrain:?}");
            assert_eq!(terrain.mine_time(), Desert.mine_time(), "{terrain:?}");
        }
        assert_eq!(Hills.irrigation_bonus(), 0);
        assert_eq!(FloodPlains.base_yields(), (3, 0, 0));
        assert_eq!(FloodPlains.mine_bonus(), 0);
        assert_eq!(Volcano.base_yields(), (0, 3, 0));
        assert_eq!(Jungle.movement_cost(), 3);
        assert!(!Marsh.allows_city());
        assert_eq!(Grassland.defense_bonus(), 10);
        assert_eq!(Ocean.base_yields(), (0, 0, 0));
    }

    #[test]
    fn custom_glacier_keeps_its_yield_and_uses_the_standard_work_rate() {
        assert_eq!(Terrain::Glacier.base_yields(), (0, 0, 0));
        assert_eq!(Terrain::Glacier.mine_bonus(), 1);
        assert_eq!(Terrain::Glacier.mine_time(), 12);
        assert_eq!(Terrain::Glacier.movement_cost(), 2);
        assert!(!Terrain::Glacier.allows_city());
    }
}
