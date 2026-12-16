//! Civ III Great Leaders: a rare unit created when an elite land unit wins a
//! combat by killing. See `docs/superpowers/specs/2026-11-17-great-leader-design.md`.

use crate::rules::Genus;
use crate::rules::engine_rules::GreatLeaderSettings;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{
    BARBARIANS, Building, City, Production, Simulation, Tech, Unit, UnitKind, lifecycle,
    military_observation, veterancy,
};

impl Simulation {
    /// True when the unit sits at the top level of its veteran system.
    pub(in crate::sim) fn unit_is_elite(&self, unit: &Unit) -> bool {
        let levels = veterancy::selected_veteran_system(unit.kind).levels.len();
        levels > 1 && unit.veteran_level + 1 == levels
    }

    /// Reason a victorious unit is ineligible to create a Great Leader, or
    /// `None` when eligible. Cheap checks come first and nothing draws from RNG.
    pub(in crate::sim) fn great_leader_ineligibility_reason(
        &self,
        winner: &Unit,
        loser: &Unit,
        winner_attacked: bool,
    ) -> Option<&'static str> {
        if winner.kind == UnitKind::Army {
            return Some("army_winner");
        }
        if winner.created_leader {
            return Some("winner_already_created_leader");
        }
        if winner.owner == BARBARIANS {
            return Some("barbarian_winner");
        }
        if loser.owner == BARBARIANS {
            return Some("barbarian_loser");
        }
        if winner.kind.is_naval() || winner.kind.is_aircraft() || winner.kind.is_missile() {
            return Some("non_land_winner");
        }
        if !self.unit_is_elite(winner) {
            return Some("not_elite");
        }
        // Never create a Leader at sea. (What the program does there was not
        // read.)
        let (x, y) = self.leader_birth_tile(winner, loser, winner_attacked);
        if self.tile(x, y).terrain.is_water() {
            return Some("on_water");
        }
        let in_army = winner
            .transport
            .and_then(|id| self.unit_by_id(id))
            .is_some_and(|transport| transport.kind == UnitKind::Army);
        if in_army {
            return Some("in_army");
        }
        // A living Leader of either kind.
        if self
            .units
            .iter()
            .any(|unit| unit.owner == winner.owner && unit.kind == UnitKind::Leader)
        {
            return Some("already_has_leader");
        }
        None
    }

    /// Where a Leader born of this battle appears, with the loser still on
    /// the map: on the beaten defender's tile when he was the last there
    /// able to defend it (`0x5b4350`), otherwise beside the winner.
    fn leader_birth_tile(&self, winner: &Unit, loser: &Unit, winner_attacked: bool) -> (i32, i32) {
        let tile = (loser.x, loser.y);
        let water = self.tile(loser.x, loser.y).terrain.is_water();
        let defenders = self
            .units
            .iter()
            .filter(|unit| {
                (unit.x, unit.y) == tile
                    && !unit.kind.is_aircraft()
                    && unit.kind.is_naval() == water
                    && self.unit_defense_strength(unit) > 0
            })
            .count();
        if winner_attacked && defenders <= 1 {
            tile
        } else {
            (winner.x, winner.y)
        }
    }

    /// Once the battle is settled: a Leader born where enemies still stand,
    /// because the winner could not move in, joins the winner instead.
    pub(in crate::sim) fn settle_born_leader(&mut self, leader_id: UnitId, winner: &Unit) {
        let Some(leader) = self.unit_by_id(leader_id) else {
            return;
        };
        let (x, y) = (leader.x, leader.y);
        let foreign = self
            .cities
            .iter()
            .any(|city| (city.x, city.y) == (x, y) && city.owner != winner.owner)
            || self
                .units
                .iter()
                .any(|unit| (unit.x, unit.y) == (x, y) && unit.owner != winner.owner);
        if !foreign {
            return;
        }
        if self.tile(winner.x, winner.y).terrain.is_water() {
            self.bounce_unit(leader_id);
        } else if let Some(index) = self.unit_index_by_id(leader_id) {
            (self.units[index].x, self.units[index].y) = (winner.x, winner.y);
        }
    }

    /// The next name on the nation's list for a new Leader. The program
    /// walks each list in order and starts it again at its end. An empty
    /// entry, or a nation without a list, leaves the Leader unnamed.
    fn next_leader_name(&mut self, owner: usize, scientific: bool) -> Option<&'static str> {
        let id = self.players[owner].civilization_id.as_deref()?;
        let civilization = crate::rules::native::civilization(id)?;
        let own_list = scientific && !civilization.scientific_leaders.is_empty();
        let names = if own_list {
            &civilization.scientific_leaders
        } else {
            &civilization.military_leaders
        };
        let next = &mut self.players[owner].leadership.next_names[usize::from(own_list)];
        let name = names.get(*next)?;
        *next = (*next + 1) % names.len();
        (!name.is_empty()).then_some(name.as_str())
    }

    /// Whether this kill could create a Great Leader. Cheap checks come first
    /// and nothing here draws from the RNG.
    #[cfg(test)]
    pub(in crate::sim) fn great_leader_eligible(&self, winner: &Unit, loser: &Unit) -> bool {
        self.great_leader_ineligibility_reason(winner, loser, true)
            .is_none()
    }

    /// The "1 in N" denominator for the owner's next eligible kill.
    pub(in crate::sim) fn great_leader_denominator(&self, owner: usize, attacked: bool) -> i32 {
        let settings = GreatLeaderSettings::campaign();
        let heroic_epic = self
            .cities
            .iter()
            .any(|city| city.owner == owner && city.has_building(Building::HEROIC_EPIC));
        match (attacked, heroic_epic) {
            (true, false) => settings.attack_denominator,
            (true, true) => settings.attack_heroic_epic_denominator,
            (false, false) => settings.defense_denominator,
            (false, true) => settings.defense_heroic_epic_denominator,
        }
    }

    /// Rolls for a Great Leader after `winner_id` killed `loser`. Returns the
    /// new Leader's id. An ineligible kill consumes no random numbers.
    #[cfg(test)]
    pub(in crate::sim) fn roll_great_leader(
        &mut self,
        winner_id: UnitId,
        loser: &Unit,
        winner_attacked: bool,
    ) -> Option<UnitId> {
        let winner = self.unit_by_id(winner_id)?.clone();
        if self
            .great_leader_ineligibility_reason(&winner, loser, winner_attacked)
            .is_some()
        {
            return None;
        }
        self.draw_great_leader(winner_id, loser, winner_attacked)
    }

    /// Draws the odds for a winner already judged eligible. Combat decides
    /// eligibility from the units as they were before the fight, so a
    /// promotion earned in the same fight does not count.
    pub(in crate::sim) fn draw_great_leader(
        &mut self,
        winner_id: UnitId,
        loser: &Unit,
        winner_attacked: bool,
    ) -> Option<UnitId> {
        let winner = self.unit_by_id(winner_id)?.clone();
        let heroic_epic = self
            .cities
            .iter()
            .any(|city| city.owner == winner.owner && city.has_building(Building::HEROIC_EPIC));
        let denominator = self.great_leader_denominator(winner.owner, winner_attacked);
        if self.rand_below(denominator) != 0 {
            if self.trace.wants::<military_observation::LeaderEvent>() {
                self.trace_leader_event(military_observation::LeaderEvent {
                    owner: winner.owner,
                    action: "roll_missed",
                    unit_id: Some(winner_id),
                    leader_id: None,
                    army_id: None,
                    city_id: None,
                    kind: Some(winner.kind.name()),
                    building: None,
                    attacked: Some(winner_attacked),
                    denominator: Some(denominator),
                    heroic_epic: Some(heroic_epic),
                    shields_saved: None,
                    can_form_army: None,
                    members_now: None,
                    capacity: None,
                });
            }
            return None;
        }
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == winner_id) {
            unit.created_leader = true;
        }
        let (x, y) = self.leader_birth_tile(&winner, loser, winner_attacked);
        let leader_id = self.spawn_unit_with_origin(
            winner.owner,
            UnitKind::Leader,
            x,
            y,
            lifecycle::UnitOrigin::GreatLeader { winner_id },
        );
        let name = self.name_leader(leader_id);
        if self.is_viewer(winner.owner) {
            self.add_event(format!(
                "Our victory has produced a great military leader, {name}!"
            ));
            self.in_script_words("NEWMILLEADER", &[("$GREAT_LEADER0", name.to_owned())]);
        }
        if self.trace.wants::<military_observation::LeaderEvent>() {
            self.trace_leader_event(military_observation::LeaderEvent {
                owner: winner.owner,
                action: "spawned",
                unit_id: Some(winner_id),
                leader_id: Some(leader_id),
                army_id: None,
                city_id: None,
                kind: Some(winner.kind.name()),
                building: None,
                attacked: Some(winner_attacked),
                denominator: Some(denominator),
                heroic_epic: Some(heroic_epic),
                shields_saved: None,
                can_form_army: None,
                members_now: None,
                capacity: None,
            });
        }
        Some(leader_id)
    }

    /// Rolls for a Scientific Great Leader after `owner` researched `tech`
    /// first in the world. He is born in the capital; a nation without one
    /// gets none. A nation with the scientific trait has the better chance.
    /// Returns the new Leader's id.
    pub(in crate::sim) fn roll_scientific_leader(
        &mut self,
        owner: usize,
        tech: Tech,
    ) -> Option<UnitId> {
        if owner == BARBARIANS {
            return None;
        }
        let city = self
            .cities
            .iter()
            .find(|city| city.owner == owner && city.has_building(Building::PALACE))?;
        let (x, y) = (city.x, city.y);
        let settings = GreatLeaderSettings::campaign();
        let percent = if self
            .ai_civilization(owner)
            .is_some_and(|civ| civ.scientific)
        {
            settings.scientific_leader_trait_percent
        } else {
            settings.scientific_leader_percent
        };
        if self.rand_below(100) >= percent {
            return None;
        }
        let leader_id = self.spawn_unit_with_origin(
            owner,
            UnitKind::Leader,
            x,
            y,
            lifecycle::UnitOrigin::ScientificLeader {
                technology: tech.name(),
            },
        );
        if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == leader_id) {
            unit.scientific = true;
        }
        let name = self.name_leader(leader_id);
        if self.is_viewer(owner) {
            self.add_event(format!(
                "Our recent breakthrough in technology has proven the brilliance of a great scientific leader, {name}!"
            ));
            self.in_script_words("NEWSCILEADER", &[("$GREAT_LEADER0", name.to_owned())]);
        }
        Some(leader_id)
    }

    /// Gives a new Leader his name, and returns what to call him.
    fn name_leader(&mut self, leader_id: UnitId) -> &'static str {
        let Some(index) = self.unit_index_by_id(leader_id) else {
            return UnitKind::Leader.name();
        };
        let leader = &self.units[index];
        let name = self.next_leader_name(leader.owner, leader.scientific);
        self.units[index].leader_name = name;
        self.units[index].display_name()
    }

    /// Ids and owners of an owner's Leaders, taken before an operation that
    /// may reassign units.
    pub(in crate::sim) fn leaders_of(&self, owner: usize) -> Vec<(UnitId, usize)> {
        self.units
            .iter()
            .filter(|unit| unit.owner == owner && unit.kind == UnitKind::Leader)
            .map(|unit| (unit.id, unit.owner))
            .collect()
    }

    /// A Leader never changes owner. When a city trade, incitement or civil
    /// war reassigns one, it is lost instead.
    pub(in crate::sim) fn remove_leaders_that_changed_owner(&mut self, before: &[(UnitId, usize)]) {
        let lost: Vec<UnitId> = before
            .iter()
            .filter(|&&(id, owner)| self.unit_by_id(id).is_some_and(|unit| unit.owner != owner))
            .map(|&(id, _)| id)
            .collect();
        if !lost.is_empty() {
            self.remove_units_with_cargo_because(lost, lifecycle::UnitRemoval::CityLost);
        }
    }
}

/// Great Leader commands: forming an Army and completing production. The
/// Leader AI (path search and target choice) stays in `agents/leaders.rs`.
impl Simulation {
    /// A combat-earned Great Leader can form an Army in an owned city,
    /// provided the empire can support another one (one Army per four cities).
    pub fn can_form_army(&self, unit: &Unit) -> bool {
        unit.kind == UnitKind::Leader
            && !unit.scientific
            && unit.moves_left > 0
            && unit.transport.is_none()
            && self
                .cities
                .iter()
                .any(|city| city.owner == unit.owner && (city.x, city.y) == (unit.x, unit.y))
            && self.army_cap_open(unit.owner)
    }

    /// One Army per `cities_per_army` owned cities (Conquests RULE
    /// `cities_for_army`), shared by Leader formation and Military Academy
    /// production.
    pub(crate) fn army_cap_open(&self, owner: usize) -> bool {
        self.cities
            .iter()
            .filter(|city| city.owner == owner)
            .count()
            / crate::rules::engine_rules::GreatLeaderSettings::campaign().cities_per_army
            > self
                .units
                .iter()
                .filter(|army| army.owner == owner && army.kind == UnitKind::Army)
                .count()
    }

    pub(in crate::sim) fn form_army(&mut self, unit_id: UnitId) -> bool {
        let Some(leader) = self
            .unit_by_id(unit_id)
            .filter(|unit| self.can_form_army(unit))
            .cloned()
        else {
            return false;
        };
        let city_id = self
            .cities
            .iter()
            .find(|city| city.owner == leader.owner && (city.x, city.y) == (leader.x, leader.y))
            .unwrap()
            .id;
        self.remove_units_with_cargo_because(vec![unit_id], lifecycle::UnitRemoval::Expended);
        let army_id = self.spawn_unit_with_origin(
            leader.owner,
            UnitKind::Army,
            leader.x,
            leader.y,
            lifecycle::UnitOrigin::ArmyFormed {
                leader_id: unit_id,
                city_id,
            },
        );
        assert!(
            self.settle_formed_army(army_id, city_id, leader.moves_left),
            "army exists"
        );
        if self.is_viewer(leader.owner) {
            self.add_event("A Great Leader formed an Army.");
        }
        if self.trace.wants::<military_observation::LeaderEvent>() {
            let capacity = self
                .unit_by_id(army_id)
                .map(|army| self.unit_transport_capacity(army));
            self.trace_leader_event(military_observation::LeaderEvent {
                owner: leader.owner,
                action: "formed_army",
                unit_id: Some(unit_id),
                leader_id: Some(unit_id),
                army_id: Some(army_id),
                city_id: Some(city_id),
                kind: Some(UnitKind::Army.name()),
                building: None,
                attacked: None,
                denominator: None,
                heroic_epic: None,
                shields_saved: None,
                can_form_army: Some(true),
                members_now: Some(0),
                capacity,
            });
        }
        true
    }

    /// Whether a Great Leader may complete `city`'s current production: it must
    /// be in its owner's city, and that city must be building an improvement,
    /// small wonder, spaceship part or (for a Scientific Leader) Great Wonder
    /// it can legally build. Coinage and units are excluded, and so is
    /// production already completed.
    pub fn can_complete_production(&self, unit: &Unit, city: &City) -> bool {
        unit.kind == UnitKind::Leader
            && unit.moves_left > 0
            && unit.owner == city.owner
            && (unit.x, unit.y) == (city.x, city.y)
            && self.leader_can_complete_in(unit, city)
    }

    /// Whether `leader` may complete the city's current production. Any Leader
    /// finishes improvements, Small Wonders and spaceship parts; only a Scientific Great Leader
    /// finishes Great Wonders (Conquests: military leaders no longer can).
    pub(in crate::sim) fn leader_can_complete_in(&self, leader: &Unit, city: &City) -> bool {
        matches!(city.production, Production::Building(building)
        if match building.data().genus {
            Genus::Improvement | Genus::SmallWonder | Genus::Special => true,
            Genus::GreatWonder => leader.scientific,
            _ => false,
        }) && self.can_produce(city, city.production)
            && city.build_progress() < self.production_cost(city.owner, city.production)
    }

    /// Sets the city's stock to the item's cost and consumes the Leader. The
    /// city counts as hurried, exactly as after a purchase.
    pub(in crate::sim) fn complete_production(&mut self, unit_id: UnitId, city_id: CityId) -> bool {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return false;
        };
        let Some(city_index) = self
            .cities
            .iter()
            .position(|city| city.id == city_id && self.can_complete_production(&unit, city))
        else {
            return false;
        };
        let can_form_army = self.can_form_army(&unit);
        let target = &self.cities[city_index];
        let needed = self.production_cost(target.owner, target.production);
        let city = &mut self.cities[city_index];
        let shields_saved = (needed - city.build_progress()).max(0);
        let building = match city.production {
            Production::Building(building) => Some(building.data().name),
            Production::Unit(_) => None,
        };
        city.fill_production(needed);
        city.bought_production = true;
        let city_name = city.name.clone();
        self.remove_units_with_cargo_because(vec![unit_id], lifecycle::UnitRemoval::Expended);
        if self.is_viewer(unit.owner) {
            self.add_event(format!("A Leader completed production in {city_name}."));
        }
        if self.trace.wants::<military_observation::LeaderEvent>() {
            self.trace_leader_event(military_observation::LeaderEvent {
                owner: unit.owner,
                action: "rushed_building",
                unit_id: Some(unit_id),
                leader_id: Some(unit_id),
                army_id: None,
                city_id: Some(city_id),
                kind: None,
                building,
                attacked: None,
                denominator: None,
                heroic_epic: None,
                shields_saved: Some(shields_saved),
                can_form_army: Some(can_form_army),
                members_now: None,
                capacity: None,
            });
        }
        true
    }
}

#[cfg(test)]
mod army_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::UnitId;
    use crate::sim::veterancy::selected_veteran_system;
    use crate::sim::{Command, Pact, Terrain, trace};

    fn elite_level(kind: UnitKind) -> usize {
        selected_veteran_system(kind).levels.len() - 1
    }

    fn game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        for x in 10..=16 {
            game.tile_mut(x, 24).terrain = Terrain::Grassland;
        }
        game
    }

    fn spawn_elite(game: &mut Simulation, owner: usize, kind: UnitKind, x: i32, y: i32) -> UnitId {
        let id = game.spawn_unit(owner, kind, x, y);
        let level = elite_level(kind);
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .set_experience_rank(level);
        id
    }

    fn unit(game: &Simulation, id: UnitId) -> Unit {
        game.unit_by_id(id).unwrap().clone()
    }

    #[test]
    fn eligibility_requires_an_elite_land_winner() {
        let mut game = game();
        let loser_id = game.spawn_unit(1, UnitKind::Pikeman, 11, 24);
        let loser = unit(&game, loser_id);
        let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
        assert!(game.great_leader_eligible(&unit(&game, winner), &loser));

        let out_of_range = game.spawn_unit(HUMAN, UnitKind::Knight, 13, 24);
        game.units
            .iter_mut()
            .find(|u| u.id == out_of_range)
            .unwrap()
            .veteran_level = u8::MAX as usize;
        assert!(
            !game.great_leader_eligible(&unit(&game, out_of_range), &loser),
            "only the top level is elite, not any level beyond the table"
        );

        let veteran = game.spawn_unit(HUMAN, UnitKind::Knight, 12, 24);
        game.units
            .iter_mut()
            .find(|u| u.id == veteran)
            .unwrap()
            .set_experience_rank(elite_level(UnitKind::Knight) - 1);
        assert!(!game.great_leader_eligible(&unit(&game, veteran), &loser));

        for kind in [UnitKind::AegisCruiser, UnitKind::Fighter] {
            let id = spawn_elite(&mut game, HUMAN, kind, 14, 24);
            assert!(
                !game.great_leader_eligible(&unit(&game, id), &loser),
                "{kind:?} winners never create Leaders"
            );
        }

        let barbarian = game.spawn_unit(BARBARIANS, UnitKind::Warrior, 11, 26);
        assert!(!game.great_leader_eligible(&unit(&game, winner), &unit(&game, barbarian)));

        let army = game.spawn_unit(HUMAN, UnitKind::Army, 16, 24);
        let loaded = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 16, 24);
        game.units
            .iter_mut()
            .find(|u| u.id == loaded)
            .unwrap()
            .transport = Some(army);
        assert!(!game.great_leader_eligible(&unit(&game, loaded), &loser));

        game.units
            .iter_mut()
            .find(|u| u.id == winner)
            .unwrap()
            .created_leader = true;
        assert!(!game.great_leader_eligible(&unit(&game, winner), &loser));
        game.units
            .iter_mut()
            .find(|u| u.id == winner)
            .unwrap()
            .created_leader = false;

        game.spawn_unit(HUMAN, UnitKind::Leader, 18, 24);
        assert!(
            !game.great_leader_eligible(&unit(&game, winner), &loser),
            "an owner with a living Leader cannot make another"
        );
    }

    #[test]
    fn the_losers_strength_does_not_matter() {
        let mut game = game();
        let winner = spawn_elite(&mut game, HUMAN, UnitKind::Tank, 10, 24);
        let warrior = game.spawn_unit(1, UnitKind::Warrior, 11, 24);
        assert!(game.great_leader_eligible(&unit(&game, winner), &unit(&game, warrior)));
    }

    fn scientific_civilization() -> String {
        crate::rules::native::civilizations()
            .civilizations
            .iter()
            .find(|civ| civ.scientific)
            .expect("the catalog has a scientific civilization")
            .id
            .clone()
    }

    /// Fresh games over many seeds: how many first discoveries yield a Leader.
    fn scientific_leaders_in(trials: u32, civilization: Option<&str>) -> u32 {
        let mut created = 0;
        let base = game();
        for seed in 0..trials {
            let mut game = base.clone();
            game.set_random_seed(seed);
            game.players[HUMAN].civilization_id = civilization.map(str::to_owned);
            game.create_city(HUMAN, 20, 24);
            if let Some(id) = game.roll_scientific_leader(HUMAN, Tech::POTTERY) {
                let leader = unit(&game, id);
                assert!(leader.scientific && leader.kind == UnitKind::Leader);
                let capital = game
                    .cities
                    .iter()
                    .find(|city| city.owner == HUMAN && city.has_building(Building::PALACE))
                    .map_or((20, 24), |city| (city.x, city.y));
                assert_eq!((leader.x, leader.y), capital, "born in the capital");
                created += 1;
            }
        }
        created
    }

    #[test]
    fn a_first_discovery_creates_a_scientific_leader_at_about_three_percent() {
        let created = scientific_leaders_in(4000, None);
        assert!(
            (70..=170).contains(&created),
            "3% of 4000 is about 120, got {created}"
        );
    }

    #[test]
    fn scientific_civilizations_get_the_higher_five_percent_chance() {
        let id = scientific_civilization();
        let created = scientific_leaders_in(4000, Some(&id));
        assert!(
            (140..=260).contains(&created),
            "5% of 4000 is about 200, got {created}"
        );
    }

    fn spawn_leader(game: &mut Simulation, owner: usize, scientific: bool) -> UnitId {
        let id = game.spawn_unit(owner, UnitKind::Leader, 16, 24);
        let leader = game.units.iter_mut().find(|u| u.id == id).unwrap();
        leader.scientific = scientific;
        id
    }

    /// Discoveries until one brings `owner` a Scientific Leader.
    fn discover_until_leader(game: &mut Simulation, owner: usize) -> UnitId {
        (0..4000)
            .find_map(|_| game.roll_scientific_leader(owner, Tech::POTTERY))
            .expect("3% succeeds within 4000 discoveries")
    }

    #[test]
    fn any_living_leader_stops_a_military_one_and_none_stops_a_scientific_one() {
        for scientific in [false, true] {
            let mut game = game();
            game.create_city(HUMAN, 20, 24);
            spawn_leader(&mut game, HUMAN, scientific);
            let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
            let loser = game.spawn_unit(1, UnitKind::Knight, 11, 24);
            assert_eq!(
                game.great_leader_ineligibility_reason(
                    &unit(&game, winner),
                    &unit(&game, loser),
                    true
                ),
                Some("already_has_leader")
            );
            discover_until_leader(&mut game, HUMAN);
            discover_until_leader(&mut game, HUMAN);
        }
    }

    #[test]
    fn a_nation_without_a_capital_gets_no_scientific_leader() {
        let mut game = game();
        game.create_city(HUMAN, 20, 24);
        game.cities[0].buildings.clear();
        for _ in 0..1000 {
            assert_eq!(game.roll_scientific_leader(HUMAN, Tech::POTTERY), None);
        }
    }

    #[test]
    fn leaders_take_the_names_of_their_nations_lists_in_order() {
        let mut game = game();
        game.create_city(HUMAN, 20, 24);
        game.players[HUMAN].civilization_id = Some("rome".into());
        let name = |game: &Simulation, id| unit(game, id).leader_name;
        let first = spawn_leader(&mut game, HUMAN, false);
        assert_eq!(game.name_leader(first), "Trajan");
        // Rome has no scientific trait, but every nation has scientists.
        let mut named = Vec::new();
        for _ in 0..2 {
            let id = discover_until_leader(&mut game, HUMAN);
            named.push(name(&game, id).unwrap());
        }
        assert_eq!(named, ["Leonardo da Vinci", "Galileo Galilei"]);
        let wanted = [
            "Hadrian",
            "Maximus",
            "Germanicus",
            "Claudius",
            "Anthony",
            "Octavian",
            "Titus",
            "Trajan",
        ];
        for wanted in wanted {
            let id = spawn_leader(&mut game, HUMAN, false);
            game.name_leader(id);
            assert_eq!(name(&game, id), Some(wanted), "the list starts again");
        }
        // Without a nation's list he is only "Leader".
        game.players[HUMAN].civilization_id = None;
        let id = spawn_leader(&mut game, HUMAN, false);
        assert_eq!(game.name_leader(id), "Leader");
        assert_eq!(name(&game, id), None);
    }

    #[test]
    fn a_leader_appears_on_the_beaten_defenders_tile_when_he_stood_alone() {
        let birth = |others: &[UnitKind], attacked: bool| {
            let mut game = game();
            let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
            let loser = game.spawn_unit(1, UnitKind::Pikeman, 11, 24);
            for &kind in others {
                game.spawn_unit(1, kind, 11, 24);
            }
            let (winner, loser) = (unit(&game, winner), unit(&game, loser));
            game.leader_birth_tile(&winner, &loser, attacked)
        };
        assert_eq!(birth(&[], true), (11, 24));
        // A Worker cannot defend the tile, so he does not count.
        assert_eq!(birth(&[UnitKind::Worker], true), (11, 24));
        assert_eq!(birth(&[UnitKind::Spearman], true), (10, 24));
        assert_eq!(birth(&[], false), (10, 24), "the winner was defending");
    }

    #[test]
    fn a_leader_born_where_enemies_still_stand_joins_the_winner() {
        let mut game = game();
        let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
        let winner = unit(&game, winner);
        let leader = game.spawn_unit(HUMAN, UnitKind::Leader, 11, 24);
        game.settle_born_leader(leader, &winner);
        assert_eq!((unit(&game, leader).x, unit(&game, leader).y), (11, 24));
        game.spawn_unit(1, UnitKind::Worker, 11, 24);
        game.settle_born_leader(leader, &winner);
        assert_eq!((unit(&game, leader).x, unit(&game, leader).y), (10, 24));
    }

    /// The audit's worked example: the chance of at least one Leader in
    /// twenty winning battles.
    #[test]
    fn twenty_victories_give_the_documented_chance_of_a_leader() {
        let chance = |game: &Simulation, attacked| {
            let miss = 1.0 - 1.0 / f64::from(game.great_leader_denominator(HUMAN, attacked));
            ((1.0 - miss.powi(20)) * 1000.0).round() / 10.0
        };
        let mut game = game();
        game.create_city(HUMAN, 20, 24);
        assert_eq!((chance(&game, true), chance(&game, false)), (72.5, 47.0));
        game.cities[0].buildings.push(Building::HEROIC_EPIC);
        assert_eq!((chance(&game, true), chance(&game, false)), (82.5, 57.3));
    }

    #[test]
    fn ineligible_combat_draws_no_rng() {
        let mut game = game();
        let loser = game.spawn_unit(1, UnitKind::Pikeman, 11, 24);
        let loser = unit(&game, loser);
        let green = game.spawn_unit(HUMAN, UnitKind::Knight, 10, 24);
        let before = game.random_snapshot();
        assert_eq!(game.roll_great_leader(green, &loser, true), None);
        assert_eq!(game.random_snapshot(), before);

        let elite = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 12, 24);
        let before = game.random_snapshot();
        game.roll_great_leader(elite, &loser, true);
        assert_ne!(game.random_snapshot(), before, "an eligible roll draws");
    }

    #[test]
    fn roll_eventually_creates_one_leader() {
        let mut game = game();
        let loser = game.spawn_unit(1, UnitKind::Pikeman, 11, 24);
        let loser = unit(&game, loser);
        let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
        let mut created = None;
        for _ in 0..2000 {
            created = game.roll_great_leader(winner, &loser, true);
            if created.is_some() {
                break;
            }
        }
        let id = created.expect("1 in 16 succeeds within 2000 rolls");
        let leader = unit(&game, id);
        assert_eq!(leader.kind, UnitKind::Leader);
        assert_eq!((leader.owner, leader.x, leader.y), (HUMAN, 11, 24));
        assert!(unit(&game, winner).created_leader);
        for _ in 0..200 {
            assert_eq!(game.roll_great_leader(winner, &loser, true), None);
        }
        let leaders = game
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Leader)
            .count();
        assert_eq!(leaders, 1);
    }

    #[test]
    fn heroic_epic_uses_the_better_odds() {
        let mut game = game();
        assert_eq!(game.great_leader_denominator(HUMAN, true), 16);
        assert_eq!(game.great_leader_denominator(HUMAN, false), 32);
        game.create_city(1, 30, 24);
        game.cities[0].buildings.push(Building::HEROIC_EPIC);
        assert_eq!(
            game.great_leader_denominator(HUMAN, true),
            16,
            "another civilization's Heroic Epic does not help"
        );
        game.create_city(HUMAN, 20, 24);
        let ours = game.cities.iter().position(|c| c.owner == HUMAN).unwrap();
        game.cities[ours].buildings.push(Building::HEROIC_EPIC);
        assert_eq!(game.great_leader_denominator(HUMAN, true), 12);
        assert_eq!(game.great_leader_denominator(HUMAN, false), 24);
    }

    #[test]
    fn created_leader_is_recorded_in_lifecycle() {
        let mut game = game();
        game.trace = trace::Collector::enabled(std::collections::BTreeSet::from(["*".into()]), 64);
        game.start_lifecycle_observation();
        let loser = game.spawn_unit(1, UnitKind::Pikeman, 11, 24);
        let loser = unit(&game, loser);
        let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
        while game.roll_great_leader(winner, &loser, true).is_none() {}
        let changes = serde_json::to_string(&game.observe_lifecycle().changes).unwrap();
        assert!(changes.contains("\"source\":\"great_leader\""), "{changes}");
    }

    /// Fights until the unit `attacker` or the unit `defender` has won.
    fn battle(game: &mut Simulation, attacker: UnitId, defender: UnitId) {
        let (x, y) = {
            let defender = game.unit_by_id(defender).unwrap();
            (defender.x, defender.y)
        };
        game.resolve_combat(attacker, defender, x, y, None);
    }

    fn army_of(game: &mut Simulation, owner: usize, kind: UnitKind, at: (i32, i32)) -> UnitId {
        let army = game.spawn_unit(owner, UnitKind::Army, at.0, at.1);
        for _ in 0..3 {
            let member = game.spawn_unit(owner, kind, at.0, at.1);
            assert!(game.board_specific_ship(member, army));
        }
        army
    }

    #[test]
    fn the_heroic_epic_and_military_academy_need_a_victorious_army() {
        for (enemy, army_attacks) in [(1, true), (1, false), (BARBARIANS, true)] {
            let mut game = game();
            game.sign_pact(HUMAN, 1, Pact::War);
            game.create_city(HUMAN, 20, 24);
            game.players[HUMAN].known = Tech::all().collect();
            let city = game.cities[0].clone();
            let wonders = [Building::HEROIC_EPIC, Building::MILITARY_ACADEMY];
            let refused = |game: &Simulation| {
                wonders.map(|wonder| game.building_blocker(&city, wonder).is_some())
            };
            // Neither an elite unit nor an Army that has not fought will do.
            spawn_elite(&mut game, HUMAN, UnitKind::Knight, 14, 24);
            let army = army_of(&mut game, HUMAN, UnitKind::ModernArmor, (10, 24));
            assert_eq!(refused(&game), [true, true]);
            let blocker = game.building_blocker(&city, Building::HEROIC_EPIC);
            assert!(blocker.unwrap().contains("a victorious Army"));
            let foe = game.spawn_unit(enemy, UnitKind::Warrior, 11, 24);
            if army_attacks {
                battle(&mut game, army, foe);
            } else {
                battle(&mut game, foe, army);
            }
            assert!(game.unit_by_id(foe).is_none() && game.unit_by_id(army).is_some());
            assert_eq!(refused(&game), [false, false], "{enemy} {army_attacks}");
        }
    }

    #[test]
    fn a_unique_unit_fighting_in_an_army_starts_the_golden_age() {
        for attacks in [true, false] {
            let mut game = game();
            game.sign_pact(HUMAN, 1, Pact::War);
            game.players[HUMAN].civilization_id = Some("rome".into());
            game.players[1].civilization_id = Some("germany".into());
            let army = army_of(&mut game, HUMAN, UnitKind::Legionary, (10, 24));
            let foe = game.spawn_unit(1, UnitKind::Warrior, 11, 24);
            if attacks {
                battle(&mut game, army, foe);
            } else {
                battle(&mut game, foe, army);
            }
            assert!(game.unit_by_id(army).is_some());
            assert!(game.in_golden_age(HUMAN), "attacks: {attacks}");
        }
    }

    #[test]
    fn no_leader_is_born_at_sea() {
        let mut game = game();
        let loser = game.spawn_unit(1, UnitKind::Marine, 11, 24);
        let loser = unit(&game, loser);
        game.tile_mut(10, 24).terrain = Terrain::Ocean;
        let marine = spawn_elite(&mut game, HUMAN, UnitKind::Marine, 10, 24);
        assert!(
            game.great_leader_eligible(&unit(&game, marine), &loser),
            "he appears ashore, where the defender fell"
        );
        game.spawn_unit(1, UnitKind::Marine, 11, 24);
        assert!(
            !game.great_leader_eligible(&unit(&game, marine), &loser),
            "a Leader would appear on an ocean tile"
        );
        game.tile_mut(10, 24).terrain = Terrain::Grassland;
        assert!(game.great_leader_eligible(&unit(&game, marine), &loser));
    }

    #[test]
    fn creating_a_leader_tells_the_human_player() {
        let mut game = game();
        let loser = game.spawn_unit(1, UnitKind::Pikeman, 11, 24);
        let loser = unit(&game, loser);
        let winner = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
        while game.roll_great_leader(winner, &loser, true).is_none() {}
        assert!(
            game.events
                .iter()
                .any(|event| event.contains("great military leader")),
            "{:?}",
            game.events
        );
        assert_eq!(game.script_tags_since(0), ["NEWMILLEADER"]);
        game.create_city(HUMAN, 20, 24);
        discover_until_leader(&mut game, HUMAN);
        assert!(game.script_tags_since(0).contains(&"NEWSCILEADER"));
    }

    #[test]
    fn promotion_in_the_same_fight_does_not_make_the_winner_eligible() {
        let base = game();
        for seed in 0..4000u32 {
            let mut game = base.clone();
            game.set_random_seed(seed);
            let (nx, ny) = game.map_wrap.offset(10, 24, 1, 0).unwrap();
            for (x, y) in [(10, 24), (nx, ny)] {
                game.tile_mut(x, y).terrain = Terrain::Grassland;
            }
            game.sign_pact(HUMAN, 1, Pact::War);
            let attacker = game.spawn_unit(HUMAN, UnitKind::Knight, 10, 24);
            let top = elite_level(UnitKind::Knight);
            game.units
                .iter_mut()
                .find(|u| u.id == attacker)
                .unwrap()
                .set_experience_rank(top - 1);
            game.spawn_unit(1, UnitKind::Pikeman, nx, ny);
            let direction = game.direction_for_unit_offset(attacker, 1, 0).unwrap();
            game.apply(Command::MoveByDirection(attacker, direction));
            let promoted = game
                .unit_by_id(attacker)
                .is_some_and(|unit| unit.veteran_level == top);
            let leader = game.units.iter().any(|u| u.kind == UnitKind::Leader);
            assert!(
                !(promoted && leader),
                "seed {seed}: a unit promoted to elite in this fight created a Leader"
            );
        }
    }

    fn attack_until_leader(attacker_is_elite: bool) -> bool {
        let base = game();
        for seed in 0..3000u32 {
            let mut game = base.clone();
            game.set_random_seed(seed);
            let (nx, ny) = game.map_wrap.offset(10, 24, 1, 0).unwrap();
            for (x, y) in [(10, 24), (nx, ny)] {
                game.tile_mut(x, y).terrain = Terrain::Grassland;
            }
            game.sign_pact(HUMAN, 1, Pact::War);
            let attacker = if attacker_is_elite {
                let id = spawn_elite(&mut game, HUMAN, UnitKind::Knight, 10, 24);
                game.spawn_unit(1, UnitKind::Pikeman, nx, ny);
                id
            } else {
                // Commands only drive the human player's units, so the human
                // attacks and the other civilization's elite defender wins.
                spawn_elite(&mut game, 1, UnitKind::Pikeman, nx, ny);
                game.spawn_unit(HUMAN, UnitKind::Horseman, 10, 24)
            };
            let direction = game.direction_for_unit_offset(attacker, 1, 0).unwrap();
            game.apply(Command::MoveByDirection(attacker, direction));
            if game.units.iter().any(|u| u.kind == UnitKind::Leader) {
                return true;
            }
        }
        false
    }

    #[test]
    fn combat_victory_by_an_elite_attacker_can_create_a_leader() {
        assert!(attack_until_leader(true));
    }

    #[test]
    fn combat_victory_by_an_elite_defender_can_create_a_leader() {
        assert!(attack_until_leader(false));
    }
}
