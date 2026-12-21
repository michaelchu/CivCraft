//! One outstanding army order for the Director. Persist the destination
//! and the local inventory at review, never terrain or planned unit IDs.
//! Each production prompt reads the current queues and our current map.
use super::{Land, can_assault, is_siege};
use crate::sonata::{constants::REVIEW_TURNS, memory::Memory, naval};
use bincode::Options;
use civcraft_sim::agent_api::{CityId, OwnCity, OwnUnit, Pact, Production, SeatView};
use serde::{Deserialize, Serialize};

type Tile = (i32, i32);
type Troops = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Muster {
    pub(crate) target: CityId,
    rival: u8,
    pub(crate) staging: Tile,
    pub(crate) by_sea: bool,
    peace: bool,
    pub(crate) expiry: Option<u32>,
    reviewed: u32,
    progress: u32,
    least_missing: u16,
    missing: u16,
    inventory: [u16; 2],
}

impl Muster {
    pub(crate) const MAX_BYTES: usize = 40;

    fn codec() -> impl Options {
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(Self::MAX_BYTES as u64)
    }

    pub(crate) fn save(self) -> Vec<u8> {
        Self::codec()
            .serialize(&self)
            .expect("bounded muster record")
    }

    pub(crate) fn restore(bytes: &[u8]) -> Option<Self> {
        let note: Self = Self::codec().deserialize(bytes).ok()?;
        (note.progress <= note.reviewed
            && note.least_missing > 0
            && note.least_missing <= note.missing
            && note
                .expiry
                .is_none_or(|t| !note.by_sea && !note.peace && t > note.reviewed)
            && note.staging.0 >= 0
            && note.staging.1 >= 0)
            .then_some(note)
    }

    pub(super) fn new(
        target: CityId,
        rival: u8,
        staging: Tile,
        by_sea: bool,
        peace: bool,
        expiry: Option<u32>,
    ) -> Self {
        Self {
            target,
            rival,
            staging,
            by_sea,
            peace,
            expiry,
            reviewed: 0,
            progress: 0,
            least_missing: 0,
            missing: 0,
            inventory: [0; 2],
        }
    }

    /// A batch is a request for additional units. Units already on site
    /// helped set that batch. Charge only additions after the last review.
    pub(super) fn register(
        mut self,
        view: &SeatView<'_>,
        memory: &mut Memory,
        missing: u16,
    ) -> bool {
        if !memory.director.enabled || missing == 0 {
            memory.muster = None;
            return true;
        }
        self.inventory = inventory(&Land::new(view), self.staging, &view.units());
        self.renew(memory, view.turn(), missing)
    }

    fn renew(mut self, m: &mut Memory, turn: u32, missing: u16) -> bool {
        self.reviewed = turn;
        self.least_missing = missing;
        self.missing = missing;
        self.progress = turn;
        if let Some(old) = m.muster
            && (
                self.target,
                self.rival,
                self.staging,
                self.by_sea,
                self.peace,
                self.expiry,
            ) == (
                old.target,
                old.rival,
                old.staging,
                old.by_sea,
                old.peace,
                old.expiry,
            )
            && missing >= old.least_missing
        {
            self.least_missing = old.least_missing;
            self.progress = old.progress;
        }
        // Allow a full build plus a strategic review. Count improvement
        // against the best shortfall, so oscillation never buys more time.
        let patience = m.profile.campaign.strike_max_build_turns as u32 + REVIEW_TURNS;
        if turn.saturating_sub(self.progress) >= patience || self.expiry.is_some_and(|t| t <= turn)
        {
            super::planning::bar_target(m, self.target, turn);
            m.muster = None;
            m.review_due = true;
            return false;
        }
        m.muster = Some(self);
        true
    }

    fn demand(self, memory: &Memory) -> Option<Troops> {
        let (wanted, guns) = if self.peace {
            let strike = memory.strike?;
            if strike.outmatched
                || strike.target != self.target
                || strike.staging != self.staging
                || strike.rival != self.rival
            {
                return None;
            }
            (strike.wanted, memory.siege.strike)
        } else {
            let (id, wanted) = memory.campaigns.demand?;
            if id != self.target {
                return None;
            }
            (wanted, memory.siege.demand)
        };
        (wanted > 0 || guns > 0).then_some((usize::from(wanted), usize::from(guns)))
    }

    fn delivery(
        self,
        land: &Land,
        cities: &[OwnCity],
        units: &[OwnUnit],
        arriving: Troops,
        turn: u32,
    ) -> Option<Delivery> {
        let home = land.component(self.staging);
        if home == 0 || !cities.iter().any(|c| (c.x, c.y) == self.staging) {
            return None;
        }
        let current = inventory(land, self.staging, units);
        let built = |i: usize| usize::from(current[i].saturating_sub(self.inventory[i]));
        Some(Delivery {
            staging: self.staging,
            workshops: cities
                .iter()
                .filter(|c| land.component((c.x, c.y)) == home)
                .map(|c| c.id)
                .collect(),
            completed: (built(0), built(1)),
            arriving,
            remaining: self.expiry.map(|t| t.saturating_sub(turn)),
        })
    }
}

fn inventory(land: &Land, staging: Tile, units: &[OwnUnit]) -> [u16; 2] {
    let home = land.component(staging);
    let mut count = [0u16; 2];
    for u in units.iter().filter(|u| land.component((u.x, u.y)) == home) {
        if can_assault(u.kind, true) {
            count[0] = count[0].saturating_add(1);
        } else if is_siege(u.kind) {
            count[1] = count[1].saturating_add(1);
        }
    }
    count
}

/// Raw local shortfall. A real ferry can reserve part of it, but a promise
/// to move units never makes an army launchable.
pub(crate) fn ground_destination(memory: &Memory) -> Option<(CityId, Tile, usize, usize)> {
    let route = memory.muster?;
    if !memory.director.enabled || route.by_sea {
        return None;
    }
    let (attackers, guns) = route.demand(memory)?;
    let full = usize::from(route.missing).saturating_sub(guns);
    Some((route.target, route.staging, attackers.max(full), guns))
}

#[cfg_attr(test, derive(Default))]
pub(crate) struct Delivery {
    pub(crate) staging: Tile,
    pub(crate) workshops: Vec<CityId>,
    pub(crate) completed: Troops,
    pub(crate) arriving: Troops,
    pub(crate) remaining: Option<u32>,
}

impl Delivery {
    pub(crate) fn read(
        view: &SeatView<'_>,
        memory: &Memory,
        cities: &[OwnCity],
        units: &[OwnUnit],
    ) -> Option<Self> {
        let route = memory.muster?;
        route.demand(memory)?;
        let rival = usize::from(route.rival);
        let pact = if route.peace { Pact::Peace } else { Pact::War };
        if !memory.director.enabled
            || route.expiry.is_some_and(|t| t <= view.turn())
            || !view
                .relations()
                .iter()
                .any(|r| r.rival == rival && r.pact == pact)
            || (route.peace && crate::sonata::strategy::at_war(view))
            || !view
                .known_cities()
                .iter()
                .any(|c| c.id == route.target && c.owner == rival)
        {
            return None;
        }
        let arriving = if route.by_sea {
            (0, 0)
        } else {
            naval::in_transit(memory, route.target)
        };
        route.delivery(&Land::new(view), cities, units, arriving, view.turn())
    }

    pub(crate) fn serves(&self, city: CityId) -> bool {
        self.workshops.contains(&city)
    }

    /// Never snapshot queues. An earlier allocation this turn may already
    /// have filled the last open slot, or released one by changing orders.
    pub(super) fn committed(&self, cities: &[OwnCity], except: CityId) -> Troops {
        let mut attackers = self.completed.0 + self.arriving.0;
        let mut guns = self.completed.1 + self.arriving.1;
        for city in cities
            .iter()
            .filter(|c| c.id != except && self.serves(c.id))
        {
            if let Production::Unit(kind) = city.production {
                attackers += usize::from(can_assault(kind, true));
                guns += usize::from(is_siege(kind));
            }
        }
        (attackers, guns)
    }

    pub(crate) fn report(&self, memory: &Memory, cities: &[OwnCity]) -> Option<String> {
        let route = memory.muster?;
        let (wanted, guns) = route.demand(memory)?;
        let (all, all_guns) = self.committed(cities, CityId::new(u32::MAX));
        Some(format!(
            "target={} stage={},{} sea={} peace={} workshops={}/{} wanted={wanted},{guns} gap={} queued={},{} completed={},{} ferry={},{} progress={}",
            route.target.get(),
            self.staging.0,
            self.staging.1,
            route.by_sea,
            route.peace,
            self.workshops.len(),
            cities.len(),
            route.missing,
            all - self.completed.0 - self.arriving.0,
            all_guns - self.completed.1 - self.arriving.1,
            self.completed.0,
            self.completed.1,
            self.arriving.0,
            self.arriving.1,
            route.progress
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::geometry::{Grid, TileGrid};
    use crate::sonata::memory::StrikeNote;
    use civcraft_sim::agent_api::{Building, UnitId, UnitKind};

    fn request() -> Muster {
        Muster::new(CityId::new(15), 1, (2, 2), false, true, None)
    }

    fn city(id: u32, x: i32, production: Production) -> OwnCity {
        OwnCity {
            id: CityId::new(id),
            x,
            y: 2,
            size: 5,
            production,
            build_choices: vec![],
        }
    }

    #[test]
    fn a_directed_order_counts_only_deliverable_queues_and_new_local_completions() {
        let mut map = TileGrid::with_grid(Grid::wrapping(12, 8), 12, 8, false);
        for x in [1, 2, 3, 7, 8] {
            map.set((x, 2), true);
        }
        let land = Land::from_land_grid(&map);
        let bow = Production::Unit(UnitKind::Archer);
        let mut cities = [
            city(1, 2, Production::Building(Building::COINAGE)),
            city(2, 3, bow),
            city(3, 7, bow),
            city(4, 8, Production::Unit(UnitKind::Catapult)),
        ];
        let gun = |id, x| OwnUnit {
            id: UnitId::new(id),
            kind: UnitKind::Catapult,
            x,
            y: 2,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: false,
        };
        let mut note = request();
        note.inventory = inventory(&land, note.staging, &[gun(1, 1)]);
        let units = [gun(1, 1), gun(2, 2), gun(3, 8)];
        let d = note.delivery(&land, &cities, &units, (1, 0), 0).unwrap();
        assert!(d.serves(cities[0].id));
        assert!(!d.serves(cities[2].id));
        assert_eq!(d.committed(&cities, cities[0].id), (2, 1));
        assert_eq!(d.committed(&cities, cities[1].id), (1, 1));
        cities[1].production = Production::Unit(UnitKind::Catapult);
        assert_eq!(d.committed(&cities, cities[0].id), (1, 2));
        assert!(
            note.delivery(&land, &cities[1..], &units, (1, 0), 0)
                .is_none()
        );
    }

    #[test]
    fn an_unfilled_request_cools_down_even_if_the_shortfall_oscillates() {
        let mut m = Memory::default();
        m.director.enabled = true;
        let mut route = request();
        route.expiry = Some(250);
        route.peace = false;
        assert!(route.renew(&mut m, 100, 3));
        let first = m.muster.unwrap();
        m.campaigns.demand = Some((route.target, 1));
        assert_eq!(
            ground_destination(&m),
            Some((route.target, route.staging, 3, 0))
        );
        assert_eq!(Muster::restore(&first.save()), Some(first));
        assert!(Muster::restore(&first.save()[..7]).is_none());
        assert!(route.renew(&mut m, 101, 5));
        assert!(route.renew(&mut m, 102, 3));
        assert_eq!(m.muster.unwrap().progress, 100);
        assert!(route.renew(&mut m, 103, 2));
        assert_eq!(m.muster.unwrap().progress, 103);
        assert!(!route.renew(&mut m, 135, 2));
        assert!(m.muster.is_none() && m.review_due);
        assert!(
            m.campaigns
                .barred
                .iter()
                .any(|&(id, until)| id == route.target && until > 135)
        );
    }

    #[test]
    fn only_a_current_ground_request_can_book_a_ferry() {
        let mut m = Memory::default();
        m.director.enabled = true;
        let route = request();
        m.strike = Some(StrikeNote {
            target: route.target,
            staging: route.staging,
            rival: 1,
            wanted: 3,
            afford: 2,
            outmatched: false,
        });
        m.siege.strike = 1;
        assert!(ground_destination(&m).is_none());
        assert!(route.renew(&mut m, 5, 4));
        assert_eq!(
            ground_destination(&m),
            Some((route.target, route.staging, 3, 1))
        );
        m.muster.as_mut().unwrap().by_sea = true;
        assert!(ground_destination(&m).is_none());
        m.muster = Some(route);
        m.strike = None;
        assert!(ground_destination(&m).is_none());
    }
}
