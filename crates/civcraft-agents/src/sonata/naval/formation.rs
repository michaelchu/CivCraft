//! Price ships where they can actually serve. A Galley on one coast
//! should neither bar an ocean voyage elsewhere nor provide imaginary
//! capacity across that ocean. Warships have to make both legs as well.
use super::{OwnUnit, Reached, Sea, SeaSafety, SeatView, UnitKind, safety_of, ship_speed};
use crate::sonata::constants::REVIEW_TURNS;
use std::collections::BTreeMap;

pub(super) type Tile = (i32, i32);

pub(super) struct Chart {
    pub(super) sea: Sea,
    pub(super) kind: UnitKind,
    pub(super) moves: i32,
    pub(super) floods: BTreeMap<Tile, Reached>,
}

pub(super) fn charts(
    view: &SeatView<'_>,
    transports: &[&OwnUnit],
    build: Option<UnitKind>,
    directed: bool,
    seafaring: bool,
) -> Vec<Chart> {
    let mut kinds: Vec<_> = transports.iter().map(|s| s.kind).collect();
    if directed || kinds.is_empty() {
        kinds.extend(build)
    }
    let mut charts: Vec<Chart> = Vec::new();
    // One chart per distinct safe water depth (at most three). Reuse a
    // flood for all of that port's targets. The original policy uses one
    // conservative chart for every ship, even in different regions.
    let common = (!directed).then(|| safety_of(view, kinds.iter().copied()));
    for &kind in &kinds {
        let safety = common.unwrap_or_else(|| view.sea_safety(kind));
        let moves = ship_speed(kind, seafaring);
        if let Some(existing) = charts.iter_mut().find(|c| c.sea.safety == safety) {
            existing.moves = existing.moves.min(moves);
        } else {
            charts.push(Chart {
                sea: Sea::new(view, safety),
                kind,
                moves,
                floods: BTreeMap::new(),
            });
        }
    }
    charts
}

/// Verify both the approach to port and the crossing on the actual
/// chart. If either needs deeper water, the narrower chart may still
/// discover a longer coastal alternative.
pub(super) fn fits(view: &SeatView<'_>, kind: UnitKind, chart: &Sea, route: &[Tile]) -> bool {
    let safety = view.sea_safety(kind);
    covers(safety, chart.safety)
        || route
            .iter()
            .all(|&at| chart.terrain(at).is_some_and(|t| safety.allows(t)))
}

fn covers(own: SeaSafety, required: SeaSafety) -> bool {
    (!required.sea || own.sea) && (!required.ocean || own.ocean)
}

pub(super) fn reaches(
    view: &SeatView<'_>,
    ship: &OwnUnit,
    sea: &Sea,
    reached: &Reached,
    route: &[Tile],
) -> bool {
    let safety = view.sea_safety(ship.kind);
    covers(safety, sea.safety)
        || (fits(view, ship.kind, sea, route)
            && Sea::route(reached, (ship.x, ship.y))
                .is_some_and(|leg| fits(view, ship.kind, sea, &leg)))
}

pub(super) fn turns(steps: i32, speed: i32) -> i32 {
    (steps + speed - 1) / speed
}

/// Favor a timely escort. Waiting several reviews for a theoretically
/// stronger ship can leave the opportunity gone by embarkation.
pub(super) fn escort_in_time(muster: i32, arrival: i32) -> bool {
    arrival <= muster.max(REVIEW_TURNS as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_depths_and_slow_escorts_affect_departure() {
        let coast = SeaSafety {
            sea: false,
            ocean: false,
        };
        let blue_water = SeaSafety {
            sea: true,
            ocean: true,
        };
        assert!(covers(blue_water, coast));
        assert!(!covers(coast, blue_water));
        assert!(escort_in_time(1, turns(5, 3)));
        assert!(!escort_in_time(1, turns(30, 3)));
        assert_eq!(turns(13, 3), 5);
        assert_eq!(turns(13, 5), 3);
    }
}
