//! Diplomacy, treaty and trade fixtures.

use super::super::TreatyMap;
use super::{
    HUMAN, PLAYER_COUNT, Pact, Resource, ReviewFixture, Simulation, Tech, Terrain, TreatyOffer,
};
use crate::sim::diplomacy::Concessions;

impl ReviewFixture<'_> {
    /// A plain gold proposal from `other`, waiting on the table.
    pub fn proposal_from(&mut self, other: usize) {
        self.0.make_diplomatic_contact(HUMAN, other);
        let mut offer = TreatyOffer::default();
        offer.terms[1] = crate::sim::diplomacy::Concessions::default().set_gold(10);
        self.0
            .diplomacy
            .relations
            .get_mut(&Simulation::relation_key(HUMAN, other))
            .expect("contact exists")
            .offer = Some(offer);
    }

    /// `other` makes its last demand that our units leave its land.
    pub fn border_demand_from(&mut self, other: usize) {
        self.0.make_diplomatic_contact(HUMAN, other);
        self.0.sign_pact(HUMAN, other, Pact::Peace);
        self.0.set_border_demand(other, HUMAN);
    }

    /// `other` threatens us for 10 gold.
    pub fn tribute_demand_from(&mut self, other: usize) {
        self.0.make_diplomatic_contact(HUMAN, other);
        self.0.sign_pact(HUMAN, other, Pact::Peace);
        self.0.players[HUMAN].gold = 10;
        self.0.set_tribute_demand(other, HUMAN, 10);
    }

    /// `other` declares war on us, queuing `SUMMARY_THEY_DECLARE_WAR_ON_US`.
    pub fn rival_declares_war(&mut self, other: usize) {
        self.0.make_diplomatic_contact(HUMAN, other);
        self.0.sign_pact(HUMAN, other, Pact::Peace);
        self.0.declare_ai_war_now(other, HUMAN);
    }

    /// Goods at home, a running swap, a cut-off city and a rival with spares.
    pub fn trade(&mut self, long_lists: bool) {
        let sim = &mut self.0;
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.resource = None;
            tile.road = false;
        }
        for (owner, x, y) in [(HUMAN, 8, 20), (HUMAN, 30, 20), (1, 12, 24)] {
            sim.tile_mut(x, y).terrain = Terrain::Grassland;
            sim.create_city(owner, x, y);
        }
        // More cities than either column can show. Founded before the goods are
        // laid out, since founding redraws the borders.
        if long_lists {
            for x in 8..=62 {
                sim.tile_mut(x, 20).terrain = Terrain::Grassland;
                sim.tile_mut(x, 20).road = true;
            }
            for x in (14..=62).step_by(2) {
                sim.create_city(HUMAN, x, 20);
            }
            for x in (4..=52).step_by(2) {
                sim.tile_mut(x, 40).terrain = Terrain::Grassland;
                sim.create_city(HUMAN, x, 40);
            }
        }
        sim.make_diplomatic_contact(HUMAN, 1);
        sim.sign_pact(HUMAN, 1, Pact::Peace);
        // In the long lists, the first cut-off city has two kinds of goods and
        // the third has one.
        let stranded = [
            (HUMAN, 3, 40, Resource::Wine),
            (HUMAN, 5, 40, Resource::Spice),
            (HUMAN, 9, 40, Resource::Furs),
        ];
        for (owner, x, y, resource) in [
            (HUMAN, 7, 20, Resource::Wine),
            (HUMAN, 6, 20, Resource::Wine),
            (HUMAN, 5, 20, Resource::Spice),
            (HUMAN, 29, 20, Resource::Wine),
            (1, 13, 24, Resource::Furs),
            (1, 14, 24, Resource::Furs),
        ]
        .into_iter()
        .chain(stranded.into_iter().filter(|_| long_lists))
        {
            let terrain = [
                Terrain::Grassland,
                Terrain::Forest,
                Terrain::Marsh,
                Terrain::Jungle,
            ]
            .into_iter()
            .find(|terrain| terrain.resource_options().contains(&resource))
            .unwrap_or(Terrain::Grassland);
            let tile = sim.tile_mut(x, y);
            tile.terrain = terrain;
            tile.resource = Some(resource);
            tile.road = true;
            tile.owner = Some(owner);
        }
        sim.add_deal(crate::sim::diplomacy::deals::Deal {
            id: crate::sim::DealId::default(),
            parties: (HUMAN, 1),
            gold_per_turn: [0, 0],
            resources: [vec![Resource::Wine], vec![Resource::Silk]],
            started: sim.turn,
            ..Default::default()
        });
    }

    pub fn embassy(&mut self, host: usize) {
        self.0.grant_scenario_embassy(HUMAN, host);
    }

    pub fn first_contact(&mut self) {
        let sim = &mut *self.0;
        sim.clear_notifications();
        sim.diplomacy.relations.remove(&(HUMAN, 1));
        sim.make_diplomatic_contact(HUMAN, 1);
    }

    /// Controlled war-ending scenario for the diplomacy interaction gallery.
    ///
    /// The human suffered the most in this war, so peace costs gold, which
    /// the human has (`pact_clause_value`).
    pub fn compensation_negotiation(&mut self, other: usize) {
        let sim = &mut *self.0;
        sim.players[HUMAN].gold = 250;
        let relation = sim
            .diplomacy
            .relations
            .get_mut(&Simulation::relation_key(HUMAN, other))
            .expect("the diplomacy fixture establishes contact");
        relation.pact = Pact::War;
        sim.diplomacy
            .remember_many(HUMAN, other, crate::sim::state::deeds::Deed::Damage, 3);
    }

    /// Worst-case concessions for the isolated, opt-in screenshot gallery.
    pub fn offer(&mut self) -> TreatyOffer {
        let sim = &mut *self.0;
        let city = sim.cities_owned_by(1).next().unwrap().id;
        let terms = Concessions::default()
            .set_gold(12345)
            .set_technology(Some(Tech::AMPHIBIOUS_WARFARE))
            .set_map(Some(TreatyMap::World))
            .set_city(Some(city));
        let offer = TreatyOffer {
            vassalage: None,
            pact: Some(Pact::Peace),
            terms: [terms.clone(), terms],
        };
        sim.diplomacy
            .relations
            .get_mut(&Simulation::relation_key(HUMAN, 1))
            .unwrap()
            .offer = Some(offer.clone());
        offer
    }

    pub fn contacts(&mut self) {
        let sim = &mut *self.0;
        for other in 1..PLAYER_COUNT {
            sim.make_diplomatic_contact(HUMAN, other);
            // Established peace lets the gallery exercise city purchase controls.
            let relation = sim
                .diplomacy
                .relations
                .get_mut(&Simulation::relation_key(HUMAN, other))
                .unwrap();
            relation.pact = Pact::Peace;
        }
    }
}

impl ReviewFixture<'_> {
    /// We are at war with player 1, while player 2, at peace with us, still
    /// pays it gold: the Trade Advisor's `TRADEADVICEEMBARGO`.
    pub fn embargo_wanted(&mut self) {
        let sim = &mut *self.0;
        for other in [1, 2] {
            sim.make_diplomatic_contact(HUMAN, other);
        }
        sim.make_diplomatic_contact(1, 2);
        sim.sign_pact(HUMAN, 2, Pact::Peace);
        sim.sign_pact(1, 2, Pact::Peace);
        sim.sign_pact(HUMAN, 1, Pact::War);
        sim.add_deal(crate::sim::diplomacy::deals::Deal {
            parties: (1, 2),
            gold_per_turn: [0, 5],
            started: sim.turn,
            ..Default::default()
        });
    }
}
