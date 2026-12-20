//! How far a unit sees, as in Conquests (`0x5c8ad0`, ENV-07): always one step,
//! and a second where the land between allows it.

use crate::rules::unit_capabilities::Capability;
use crate::sim::Base;
use crate::sim::{Simulation, Terrain, Unit, UnitKind, UnitState};

/// The farthest any unit sees: a resting ship, over water.
pub(in crate::sim) const FARTHEST_SIGHT: i32 = 3;

/// A unit, or one that might stand there, looking out from a tile.
#[derive(Clone, Copy)]
pub(in crate::sim) struct Lookout {
    at: (i32, i32),
    radar: bool,
    /// A ship lying fortified or on sentry.
    resting_ship: bool,
}

fn is_peak(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Mountains | Terrain::Volcano)
}

fn hides_from_hills(terrain: Terrain) -> bool {
    is_peak(terrain) || matches!(terrain, Terrain::Hills | Terrain::Forest | Terrain::Jungle)
}

impl Simulation {
    pub(in crate::sim) fn lookout(&self, unit: &Unit) -> Lookout {
        let at_rest = matches!(
            unit.state,
            UnitState::Fortifying | UnitState::Fortified | UnitState::Sentry
        );
        let mut lookout = self.lookout_of_kind(unit.kind, (unit.x, unit.y));
        lookout.resting_ship = at_rest && unit.kind.is_naval();
        // 0x5cb230: an Army also has the radar of the units in it.
        lookout.radar |= unit.kind == UnitKind::Army
            && self.army_members(unit).any(|member| has_radar(member.kind));
        lookout
    }

    /// A unit of `kind` standing ready at `at`.
    pub(in crate::sim) fn lookout_of_kind(&self, kind: UnitKind, at: (i32, i32)) -> Lookout {
        Lookout {
            at,
            radar: has_radar(kind),
            resting_ship: false,
        }
    }

    /// Whether the tile `between`, on the way from `from` to a tile two steps
    /// off, lets that tile be seen (`0x5e5980`).
    fn sees_past(&self, from: Terrain, between: Terrain, to: Terrain) -> bool {
        between.is_water()
            || (!is_peak(between) && (is_peak(from) || is_peak(to)))
            || (!hides_from_hills(between) && (from == Terrain::Hills || to == Terrain::Hills))
    }

    /// The tiles two steps off that `at` sees without radar. Each is reached
    /// through the neighbour straight ahead or one turned a single direction.
    pub(in crate::sim) fn second_step_in_sight(&self, at: (i32, i32)) -> Vec<(i32, i32)> {
        let from = self.tile(at.0, at.1).terrain;
        let mut seen = Vec::new();
        for direction in 0..8 {
            let Some(near) = self.map_wrap.eight_way_neighbor(at.0, at.1, direction) else {
                continue;
            };
            let between = self.tile(near.0, near.1).terrain;
            for turn in [0, 1, 7] {
                let onward = (direction + turn) % 8;
                let Some(far) = self.map_wrap.eight_way_neighbor(near.0, near.1, onward) else {
                    continue;
                };
                if !seen.contains(&far)
                    && self.sees_past(from, between, self.tile(far.0, far.1).terrain)
                {
                    seen.push(far);
                }
            }
        }
        seen
    }

    /// The water within a resting ship's sight that belongs to its own body.
    fn water_in_sight(&self, at: (i32, i32)) -> Vec<(i32, i32)> {
        let nearby = self
            .map_wrap
            .tiles_within_steps_shared(at.0, at.1, FARTHEST_SIGHT);
        let mut water: Vec<_> = nearby
            .iter()
            .filter(|&&(x, y, _)| self.tile(x, y).terrain.is_water())
            .map(|&(x, y, _)| (x, y))
            .collect();
        if !self.tile(at.0, at.1).terrain.is_water() {
            return Vec::new();
        }
        // Nearly all of it usually joins up close by; look further only for
        // what does not.
        let mut body = vec![at];
        let mut next = 0;
        while next < body.len() {
            let (x, y) = body[next];
            next += 1;
            for near in self.map_wrap.eight_way_neighbors(x, y) {
                if water.contains(&near) && !body.contains(&near) {
                    body.push(near);
                }
            }
        }
        if water.iter().any(|tile| !body.contains(tile)) {
            let labels = self.harbor_water_labels(2);
            let label = |(x, y): (i32, i32)| labels[self.map_wrap.index(x, y)];
            water.retain(|&tile| label(tile) == label(at));
        }
        water
    }

    /// Every tile the lookout sees, its own included.
    pub(in crate::sim) fn tiles_in_sight(&self, lookout: Lookout) -> Vec<(i32, i32)> {
        let second = (!lookout.radar).then(|| self.second_step_in_sight(lookout.at));
        self.tiles_in_sight_with(lookout, second.as_deref().unwrap_or(&[]))
    }

    /// [`Self::tiles_in_sight`] for a caller that has the second steps of
    /// the lookout's tile at hand; they are unused with radar.
    pub(in crate::sim) fn tiles_in_sight_with(
        &self,
        lookout: Lookout,
        second_steps: &[(i32, i32)],
    ) -> Vec<(i32, i32)> {
        let (x, y) = lookout.at;
        let steps = if lookout.radar { 2 } else { 1 };
        let mut seen: Vec<_> = self
            .map_wrap
            .tiles_within_steps_shared(x, y, steps)
            .iter()
            .map(|&(tx, ty, _)| (tx, ty))
            .collect();
        let mut add = |tiles: &[(i32, i32)]| {
            for &tile in tiles {
                if !seen.contains(&tile) {
                    seen.push(tile);
                }
            }
        };
        if !lookout.radar {
            add(second_steps);
        }
        if lookout.resting_ship {
            add(&self.water_in_sight(lookout.at));
        }
        seen
    }

    /// Where the lookout stands, whether it has radar, and whether it is a
    /// resting ship: all that its sight depends on besides the terrain.
    pub(in crate::sim) fn lookout_parts(lookout: Lookout) -> ((i32, i32), bool, bool) {
        (lookout.at, lookout.radar, lookout.resting_ship)
    }

    pub(in crate::sim) fn lookout_sees(&self, lookout: Lookout, to: (i32, i32)) -> bool {
        let distance = self.map_distance(lookout.at.0, lookout.at.1, to.0, to.1);
        distance <= 1
            || (distance <= 2
                && (lookout.radar || self.second_step_in_sight(lookout.at).contains(&to)))
            || (distance <= FARTHEST_SIGHT
                && lookout.resting_ship
                && self.water_in_sight(lookout.at).contains(&to))
    }

    pub(in crate::sim) fn unit_sees(&self, unit: &Unit, to: (i32, i32)) -> bool {
        self.map_distance(unit.x, unit.y, to.0, to.1) <= FARTHEST_SIGHT
            && self.lookout_sees(self.lookout(unit), to)
    }

    /// What stands on its own and sees for its owner, with how far, unblocked:
    /// a Radar Tower two steps, an Airfield and a colony one. The Civilopedia
    /// gives an Outpost two, three on Hills and four on Mountains, where the
    /// program gives one less (`0x5ea800`).
    pub(in crate::sim) fn structure_lookouts(
        &self,
    ) -> impl Iterator<Item = (usize, (i32, i32), i32)> + '_ {
        let built = self.structures.iter().filter_map(|(&at, &owner)| {
            let tile = self.tile(at.0, at.1);
            let steps = match tile.base? {
                Base::RadarTower => 2,
                Base::Airfield => 1,
                Base::Outpost => match tile.terrain {
                    Terrain::Mountains => 4,
                    Terrain::Hills => 3,
                    _ => 2,
                },
                _ => return None,
            };
            Some((owner, at, steps))
        });
        let colonies = self.colonies.iter().map(|c| (c.owner, (c.x, c.y), 1));
        built.chain(colonies)
    }
}

pub(in crate::sim) fn has_radar(kind: UnitKind) -> bool {
    kind.conquests_rule().has_capability(Capability::Radar)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    const AT: (i32, i32) = (12, 24);

    /// The tile straight ahead at one and two steps.
    fn ahead(game: &Simulation) -> ((i32, i32), (i32, i32)) {
        let near = game.map_wrap.eight_way_neighbor(AT.0, AT.1, 2).unwrap();
        let far = game.map_wrap.eight_way_neighbor(near.0, near.1, 2).unwrap();
        (near, far)
    }

    fn sees_ahead(from: Terrain, between: Terrain, to: Terrain) -> bool {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (near, far) = ahead(&game);
        for (at, terrain) in [(AT, from), (near, between), (far, to)] {
            game.tile_mut(at.0, at.1).terrain = terrain;
        }
        let lookout = game.lookout_of_kind(UnitKind::Warrior, AT);
        let sees = game.lookout_sees(lookout, far);
        assert_eq!(game.tiles_in_sight(lookout).contains(&far), sees);
        assert!(game.lookout_sees(lookout, near));
        sees
    }

    #[test]
    fn the_land_between_decides_the_second_step() {
        use Terrain::*;
        for (from, between, to, sees) in [
            (Grassland, Grassland, Grassland, false),
            (Grassland, Forest, Mountains, true),
            (Grassland, Mountains, Mountains, false),
            (Grassland, Hills, Volcano, true),
            (Grassland, Marsh, Hills, true),
            (Grassland, Forest, Hills, false),
            (Hills, Grassland, Grassland, true),
            (Hills, Jungle, Grassland, false),
            (Hills, Hills, Grassland, false),
            (Mountains, Hills, Grassland, true),
            (Volcano, Forest, Grassland, true),
            (Mountains, Volcano, Grassland, false),
            (Grassland, Coast, Grassland, true),
            (Coast, Sea, Sea, true),
        ] {
            let case = format!("{from:?} over {between:?} to {to:?}");
            assert_eq!(sees_ahead(from, between, to), sees, "{case}");
        }
    }

    #[test]
    fn a_tile_off_the_straight_line_has_two_ways_to_be_seen() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.tile_mut(AT.0, AT.1).terrain = Terrain::Mountains;
        let lookout = game.lookout_of_kind(UnitKind::Warrior, AT);
        assert_eq!(game.tiles_in_sight(lookout).len(), 25);
        let (near, far) = ahead(&game);
        let aside = game.map_wrap.eight_way_neighbor(near.0, near.1, 3).unwrap();
        game.tile_mut(near.0, near.1).terrain = Terrain::Mountains;
        assert!(!game.lookout_sees(lookout, far));
        assert!(game.lookout_sees(lookout, aside));
        let other = game.map_wrap.eight_way_neighbor(AT.0, AT.1, 3).unwrap();
        game.tile_mut(other.0, other.1).terrain = Terrain::Mountains;
        assert!(!game.lookout_sees(lookout, aside));
    }

    #[test]
    fn radar_and_armies_see_two_steps_past_anything() {
        let game = Simulation::flat_world(Terrain::Mountains);
        let count = |kind| game.tiles_in_sight(game.lookout_of_kind(kind, AT)).len();
        assert_eq!(count(UnitKind::Warrior), 9);
        assert_eq!(count(UnitKind::Army), 25);
        assert_eq!(count(UnitKind::all().find(|&k| has_radar(k)).unwrap()), 25);
    }

    #[test]
    fn a_resting_ship_sees_its_own_water_three_steps_off() {
        let mut game = Simulation::flat_world(Terrain::Sea);
        let (_, far) = ahead(&game);
        let third = game.map_wrap.eight_way_neighbor(far.0, far.1, 2).unwrap();
        let id = game.spawn_unit(HUMAN, UnitKind::Galley, AT.0, AT.1);
        let set = |game: &mut Simulation, state| {
            game.units.iter_mut().find(|u| u.id == id).unwrap().state = state;
        };
        let sees = |game: &Simulation| game.unit_sees(game.unit_by_id(id).unwrap(), third);
        set(&mut game, UnitState::Idle);
        assert!(!sees(&game));
        for state in [UnitState::Fortified, UnitState::Sentry] {
            set(&mut game, state);
            assert!(sees(&game));
        }
        // A lake of its own, and dry land, stay out of that third step.
        for near in game
            .map_wrap
            .eight_way_neighbors(third.0, third.1)
            .collect::<Vec<_>>()
        {
            game.tile_mut(near.0, near.1).terrain = Terrain::Grassland;
        }
        assert!(!sees(&game));
        game.tile_mut(third.0, third.1).terrain = Terrain::Grassland;
        assert!(!sees(&game));
    }
}
