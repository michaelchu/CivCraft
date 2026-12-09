//! Private-rule checks and fixtures used by ordinary Rust unit tests.

use super::super::super::{
    Building, Command, Government, Production, Terrain, UnitKind, offset_native_by_map,
};
use super::*;

impl Simulation {
    pub fn diplomacy_test_friendship(&mut self) {
        let relation = self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
        // Keep the AI above the native alliance clause threshold after
        // multi-turn scenarios have recorded earlier war incidents.
        relation.trust[1] = 6500;
        relation.offer = None;
        relation.cause_until[1] = 0;
        self.ai.memory.war_plans.retain(|&(owner, _), _| owner != 1);
        if let Some(memory) = self.ai.memory.diplomatic_memory.get_mut(&(1, HUMAN)) {
            memory.asked_peace = 0;
            memory.asked_alliance = 0;
        }
        self.units
            .retain(|unit| unit.owner != 1 || unit.kind.stats().attack == 0);
        for city in self.cities.iter_mut().filter(|city| city.owner == 1) {
            city.production = Production::Unit(UnitKind::Settler);
        }
        self.make_diplomatic_contact(HUMAN, 1);
        self.diplomacy_test_alternate_contact();
    }

    pub fn diplomacy_test_alliance_offer_setup(&mut self) {
        let relation = self.diplomacy.relations.entry((HUMAN, 1)).or_default();
        relation.trust[1] = 10000;
        relation.cause_until[1] = 0;
        relation.offer = None;
        // Treat this as a fresh alliance contact so the AI's old war-target
        // ranking does not suppress the offer being tested.
        relation.first_contact = Some(self.turn);
        self.ai.memory.war_plans.remove(&(1, HUMAN));
        self.ai
            .memory
            .diplomatic_memory
            .entry((1, HUMAN))
            .or_default()
            .asked_alliance = 0;
        self.make_diplomatic_contact(1, HUMAN);
    }

    fn diplomacy_test_alternate_contact(&mut self) {
        if !self.player_alive(2)
            && let Some((x, y)) = (0..self.tiles.len())
                .map(|index| self.map_wrap.position(index))
                .find(|&(x, y)| {
                    self.cities
                        .iter()
                        .all(|city| self.map_distance(city.x, city.y, x, y) > 5)
                        && self.units.iter().all(|unit| (unit.x, unit.y) != (x, y))
                })
        {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(2, x, y);
        }
        self.make_diplomatic_contact(1, 2);
        self.sign_pact(1, 2, Pact::Peace);
        let relation = self.diplomacy.relations.get_mut(&(1, 2)).unwrap();
        relation.pact = Pact::Peace;
        relation.first_contact = Some(self.turn - 20);
        relation.trust = [-2000, 6500];
        relation.cause_until = [0; 2];
        self.ai.memory.war_plans.remove(&(1, 2));
        self.ai.memory.war_plans.remove(&(2, 1));
    }

    pub fn diplomacy_test_allied_trade_baseline(&self) -> Option<i32> {
        let currency = Tech::all().find(|tech| tech.name() == "Currency")?;
        Some(
            self.tech_sell_price_with_advisor(HUMAN, 1, currency, false)?
                - self.tech_sell_price_with_advisor(1, HUMAN, Tech::WARRIOR_CODE, false)?,
        )
    }

    pub fn ai_treaty_policy_test(&mut self) {
        self.units.clear();
        for (owner, (x, y)) in [(HUMAN, (8, 20)), (1, (12, 24)), (2, (18, 30))] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(owner, x, y);
        }
        self.turn = 30;
        self.ai.memory.war_plans.clear();
        self.make_diplomatic_contact(HUMAN, 1);
        self.sign_pact(HUMAN, 1, Pact::Peace);
        self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().pact = Pact::Peace;
        self.sign_pact(1, 2, Pact::Alliance);
        self.diplomacy.relations.entry((HUMAN, 2)).or_default().pact = Pact::War;
        self.players[HUMAN].known = vec![Tech::POTTERY];
        self.players[1].known.clear();
        self.players[2].known.clear();
        let quote = self.tech_trade_quote(HUMAN, 1, Tech::POTTERY, true);
        let mut gift = TreatyOffer::default();
        gift.terms[0].technology = Some(Tech::POTTERY);
        let received = quote.is_some_and(|(_, danger)| danger)
            && self.execute_offer(HUMAN, 1, &gift)
            && self.has_tech(1, Tech::POTTERY);

        self.diplomacy.relations.get_mut(&(HUMAN, 2)).unwrap().pact = Pact::Peace;
        self.sign_pact(HUMAN, 1, Pact::Alliance);
        self.cancel_pact(HUMAN, 1);

        // Test compensation independently of the preceding cancellation.
        // Recent betrayal is covered by the relationship-memory scenario.
        self.ai.memory.relationship_memory.remove(&(1, HUMAN));
        let relation = self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
        // Still at war: the alliance has to cover the missing peace as well.
        relation.pact = Pact::War;
        relation.trust[1] = 1000;
        self.ai.memory.diplomatic_intel.clear();
        self.players[HUMAN].gold = 2312;
        let mut alliance = TreatyOffer {
            pact: Some(Pact::Alliance),
            ..TreatyOffer::default()
        };
        alliance.terms[0].gold = 2311;
        let compensated = !self.execute_offer(HUMAN, 1, &alliance) && {
            alliance.terms[0].gold = 2312;
            self.execute_offer(HUMAN, 1, &alliance)
        };
        self.players[1].government = Government::DEMOCRACY;
        self.declare_prepared_ai_war(1, HUMAN, WarReason::Hatred);
        let declared = self.players[1].government == Government::ANARCHY
            && self.at_war(1, HUMAN)
            && !self.ai.memory.pending_war_targets.contains_key(&1);
        assert!(received);
        assert!(compensated);
        assert!(declared);
    }

    #[cfg(test)]
    pub fn ai_diplomatic_intelligence_test(&mut self) {
        self.units.clear();
        self.turn = 30;
        for (owner, (x, y)) in [(HUMAN, (8, 20)), (1, (12, 24)), (2, (18, 30))] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(owner, x, y);
        }
        // Peace that ends a war ignores enemy ties, so test the alliance.
        self.sign_pact(HUMAN, 1, Pact::Peace);
        self.make_diplomatic_contact(HUMAN, 1);
        let relation = self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
        relation.trust[1] = 4000;
        self.sign_pact(HUMAN, 2, Pact::Alliance);
        self.diplomacy
            .relations
            .entry((1, 2))
            .or_default()
            .first_contact = Some(1);
        self.refresh_diplomatic_intelligence();
        let remembered = self.diplomatic_intel(1, HUMAN).allied_with_enemy == Some(2);
        let broken = self.apply(Command::CancelPact(2));
        let held = !self.apply(Command::Negotiate(1, Pact::Alliance))
            && self.pact(HUMAN, 1) == Pact::Peace;
        self.refresh_diplomatic_intelligence();
        let agreed = self.apply(Command::Negotiate(1, Pact::Alliance))
            && self.pact(HUMAN, 1) == Pact::Alliance;
        assert!(remembered);
        assert!(broken);
        assert!(held);
        assert!(agreed);
    }

    #[cfg(test)]
    pub fn ai_observer_incident_cadence_test(&mut self) {
        self.units.clear();
        for (owner, (x, y)) in [(HUMAN, (8, 24)), (1, (18, 24)), (2, (28, 24))] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(owner, x, y);
        }
        self.turn = 30;
        let distant = self.spawn_unit(HUMAN, UnitKind::Warrior, 2, 24);
        self.tile_mut(2, 24).known_by.set(1, true);
        self.tile_mut(2, 24).owner = Some(1);
        let fogged = !self.unit_visible_to(1, self.unit_by_id(distant).unwrap());
        let hidden = self.spawn_unit(HUMAN, UnitKind::Submarine, 22, 24);
        let stealth = !self.unit_visible_to(1, self.unit_by_id(hidden).unwrap());
        self.spawn_unit(1, UnitKind::Destroyer, 21, 23);
        let detected = self.unit_visible_to(1, self.unit_by_id(hidden).unwrap());
        self.make_diplomatic_contact(HUMAN, 1);
        self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().trust[1] = 0;
        self.record_diplomatic_incident(HUMAN, Some(1), DiplomaticIncident::Theft, false);
        let offended = self.diplomacy.relations[&(HUMAN, 1)].trust[1] == -1420;
        self.sign_pact(HUMAN, 1, Pact::War);
        let relation = self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
        relation.trust[1] = 3000;
        self.advance_diplomatic_offers();
        let offered = self.pact_offer(1) == Some(Pact::Peace);
        self.decline_offer(1);
        self.advance_diplomatic_offers();
        let paced = self.pact_offer(1).is_none()
            && self.ai.memory.diplomatic_memory[&(1, HUMAN)].asked_peace == 11;
        assert!(fogged);
        assert!(stealth);
        assert!(detected);
        assert!(offended);
        assert!(offered);
        assert!(paced);
    }

    #[cfg(test)]
    pub fn ai_diplomatic_love_test(&mut self) {
        self.units.clear();
        for (owner, (x, y)) in [(HUMAN, (8, 20)), (1, (12, 24))] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(owner, x, y);
        }
        self.turn = 30;
        self.sign_pact(HUMAN, 1, Pact::Peace);
        let relation = self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
        relation.pact = Pact::Peace;
        relation.first_contact = Some(1);
        relation.trust[1] = 1000;
        self.advance_ai_love();
        let growth = self.diplomacy.relations[&(HUMAN, 1)].trust[1] == 1100;
        self.record_provocation(1, HUMAN);
        self.advance_ai_love();
        let resentment = self.diplomacy.relations[&(HUMAN, 1)].trust[1] == -1200;
        self.diplomacy
            .relations
            .get_mut(&(HUMAN, 1))
            .unwrap()
            .cause_until[1] = 0;
        self.players[HUMAN].gold = 1000;
        let mut gift = TreatyOffer::default();
        gift.terms[0].gold = 110;
        let accepted = self.execute_offer(HUMAN, 1, &gift);
        assert!(growth);
        assert!(resentment);
        assert!(accepted);
        assert_eq!(self.diplomacy.relations[&(HUMAN, 1)].trust[1], -200);
    }

    pub fn ai_space_strategy_test(&mut self) {
        self.units.clear();
        for (owner, (x, y)) in [(HUMAN, (8, 20)), (1, (12, 24))] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(owner, x, y);
        }
        self.turn = 30;
        self.sign_pact(HUMAN, 1, Pact::Alliance);
        let relation = self.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
        relation.first_contact = Some(self.turn);
        relation.trust[1] = 5000;
        self.spaceship_fixture();
        self.advance_ai_war_plans();
        let warned = self.diplomacy.relations[&(HUMAN, 1)].trust[1] == 4000
            && self.ai.memory.space_warnings[&(1, HUMAN)] >= 9
            && !self.ai_on_war_footing(1)
            && self.allied(HUMAN, 1);
        self.advance_ai_war_plans();
        let quiet = self.diplomacy.relations[&(HUMAN, 1)].trust[1] == 4000;
        assert!(warned);
        assert!(quiet);
    }

    pub fn city_clause_test(&mut self) {
        self.units.clear();
        // This fixture exercises server-side clause validation and transfer;
        // AI acceptance of city clauses has its own C2C3-specific checks.
        self.players[1].ai = false;
        for (owner, point) in [(HUMAN, (8, 24)), (1, (12, 24)), (1, (14, 24))] {
            self.tile_mut(point.0, point.1).terrain = Terrain::Grassland;
            self.create_city(owner, point.0, point.1);
        }
        let capital = self.cities[1].id;
        let id = self.cities[2].id;
        let value = self.city_clause_value(&self.cities[2], HUMAN);
        assert!(value > 0, "city clause has no value");
        let seller_gold = self.players[1].gold;
        self.players[HUMAN].gold = value;
        let mut offer = TreatyOffer::default();
        offer.terms[HUMAN].gold = value;
        offer.terms[1] = offer.terms[1].with_city(id);
        let mut capital_offer = offer.clone();
        capital_offer.terms[1] = capital_offer.terms[1].with_city(capital);
        self.diplomacy
            .relations
            .entry(Self::relation_key(HUMAN, 1))
            .or_default()
            .pact = Pact::War;
        let rejected = !self.execute_offer(HUMAN, 1, &capital_offer)
            && self.players[HUMAN].gold == value
            && self.cities[1].owner == 1;
        let executed = self.execute_offer(HUMAN, 1, &offer);
        assert!(rejected);
        assert!(executed);
        assert_eq!(self.players[HUMAN].gold, 0);
        assert_eq!(self.players[1].gold, seller_gold + value);
        assert_eq!(self.cities[2].owner, HUMAN);
    }

    pub fn treaty_map_test(&mut self) {
        self.units.clear();
        // Freeciv prices maps outside peace (pplayers_in_peace).
        self.sign_pact(HUMAN, 1, Pact::War);
        let land = (18, 35);
        let sea = self.map_wrap.eight_way_neighbor(land.0, land.1, 2).unwrap();
        let unexplored = self.map_wrap.eight_way_neighbor(land.0, land.1, 3).unwrap();
        for (point, terrain, known) in [
            (land, Terrain::Grassland, true),
            (sea, Terrain::Sea, true),
            (unexplored, Terrain::Sea, false),
        ] {
            let tile = self.tile_mut(point.0, point.1);
            tile.terrain = terrain;
            tile.known_by.set(1, known);
            tile.known_by.set(HUMAN, false);
            tile.visible = false;
            tile.seen = false;
        }
        let mut observed = vec![vec![false; self.tiles.len()]; self.players.len()];
        for (x, y) in [land, sea] {
            observed[1][self.map_wrap.index(x, y)] = true;
        }
        self.remember_render_map(&observed);
        self.create_city(HUMAN, 3, 3);
        // Meet away from the map probes so contact reveals none of the test tiles.
        self.tile_mut(22, 10).terrain = Terrain::Grassland;
        self.create_city(1, 22, 10);
        let envoy = offset_native_by_map(22, 10, 1, 0);
        self.tile_mut(envoy.0, envoy.1).terrain = Terrain::Grassland;
        self.make_diplomatic_contact(HUMAN, 1);

        let price = self.map_trade_price(1, HUMAN, TreatyMap::Sea, Pact::War);
        let mut sea_offer = TreatyOffer::default();
        sea_offer.terms[HUMAN].gold = price;
        sea_offer.terms[1] = sea_offer.terms[1].set_map(Some(TreatyMap::Sea));
        self.players[HUMAN].gold = price - 1;
        let refused = !self.execute_offer(HUMAN, 1, &sea_offer)
            && !self.tile(sea.0, sea.1).seen
            && self.players[HUMAN].gold == price - 1;
        self.players[HUMAN].gold = price;
        let paid = self.execute_offer(HUMAN, 1, &sea_offer)
            && self.players[HUMAN].gold == 0
            && self.tile(sea.0, sea.1).seen
            && !self.tile(land.0, land.1).seen;

        self.sign_pact(HUMAN, 1, Pact::Alliance);
        let mut world_offer = TreatyOffer::default();
        world_offer.terms[1] = world_offer.terms[1].set_map(Some(TreatyMap::World));
        let world = self.execute_offer(HUMAN, 1, &world_offer)
            && self.tile(land.0, land.1).seen
            && !self.tile(unexplored.0, unexplored.1).seen
            && !self.tile(sea.0, sea.1).visible
            && !self.tile(land.0, land.1).visible
            && self.diplomacy.vision_recipients(1) == [1];
        assert!(refused);
        assert!(paid);
        assert!(world);
    }

    pub fn city_clause_bundle_test(&mut self) {
        self.units.clear();
        // Keep this fixture focused on atomic server validation/transfer;
        // C2C3 AI refusal rules are tested separately.
        self.players[1].ai = false;
        for (owner, (x, y)) in [(HUMAN, (8, 24)), (1, (14, 24)), (HUMAN, (10, 24))] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(owner, x, y);
        }
        self.transfer_traded_city(2, 1);
        for (x, y) in [(16, 24), (20, 24)] {
            self.tile_mut(x, y).terrain = Terrain::Grassland;
            self.create_city(1, x, y);
        }

        let point = (23, 36);
        let tile = self.tile_mut(point.0, point.1);
        tile.known_by.set(1, true);
        tile.known_by.set(HUMAN, false);
        tile.seen = false;
        let mut observed = vec![vec![false; self.tiles.len()]; self.players.len()];
        observed[1][self.map_wrap.index(point.0, point.1)] = true;
        self.remember_render_map(&observed);
        let key = (HUMAN, 1);
        self.diplomacy.relations.entry(key).or_default().pact = Pact::War;
        self.players[HUMAN].known.clear();
        self.players[1].known.clear();
        self.players[HUMAN].gold = 20_000;
        self.make_diplomatic_contact(HUMAN, 1);
        let city_value = self.city_clause_value(&self.cities[2], HUMAN);
        let map_value = self.map_trade_price(1, HUMAN, TreatyMap::World, Pact::War);
        let total = city_value + map_value;
        let mut offer = TreatyOffer::default();
        offer.terms[0].gold = total;
        offer.terms[1] = offer.terms[1]
            .with_city(self.cities[2].id)
            .set_map(Some(TreatyMap::World));

        self.cities[2].buildings.push(Building::PALACE);
        let rejected = !self.execute_offer(HUMAN, 1, &offer)
            && self.players[HUMAN].gold == 20_000
            && self.cities[2].owner == 1
            && !self.tile(point.0, point.1).seen;
        self.cities[2]
            .buildings
            .retain(|building| *building != Building::PALACE);
        assert!(rejected);
        assert!(self.execute_offer(HUMAN, 1, &offer));
        assert_eq!(self.players[HUMAN].gold, 20_000 - total);
        assert_eq!(self.cities[2].owner, HUMAN);
        assert!(self.tile(point.0, point.1).seen);
    }
}
