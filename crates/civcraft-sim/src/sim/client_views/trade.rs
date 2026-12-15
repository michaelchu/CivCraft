//! The Trade Advisor: the goods we have, move and could buy, and which of our
//! cities share the capital's trade network.

use super::super::{BARBARIANS, Pact, Resource, Simulation};

pub struct TradeView {
    pub nation: String,
    /// One entry for each source on the capital's network.
    pub local: Vec<Resource>,
    pub imports: Vec<Resource>,
    pub exports: Vec<Resource>,
    pub trading_cities: Vec<String>,
    /// Each with the goods it has that cannot reach the capital.
    pub unconnected_cities: Vec<(String, Vec<Resource>)>,
    pub partners: Vec<TradePartner>,
    pub advice: TradeAdvice,
    pub era: usize,
}

pub struct TradePartner {
    pub name: String,
    /// Whether goods could move between us now.
    pub open: bool,
    /// What they could spare that we have none of.
    pub offers: Vec<Resource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TradeAdvice {
    NothingToTrade,
    /// Our only source of a luxury or strategic resource.
    OneSource(Resource),
    /// A civilization at peace with us that no route reaches, by its noun.
    NeedRoute(String),
    AcquireMore,
    TradeMore,
    /// A civilization at peace with us, by its noun, still trades with the
    /// one we are at war with, by its name: an embargo might help.
    Embargo {
        partner: String,
        enemy: String,
    },
}

fn traded(resource: Resource) -> bool {
    resource.is_luxury() || resource.is_strategic()
}

impl Simulation {
    /// A neighbor at peace with `owner` that still trades with one of its
    /// enemies, and that enemy.
    fn embargo_wanted(&self, owner: usize) -> Option<(usize, usize)> {
        let alive =
            |other: usize| other != owner && other != BARBARIANS && self.player_alive(other);
        (0..self.players.len())
            .filter(|&enemy| alive(enemy) && self.at_war(owner, enemy))
            .find_map(|enemy| {
                (0..self.players.len())
                    .find(|&partner| {
                        alive(partner)
                            && partner != enemy
                            && self
                                .contacted_pact(owner, partner)
                                .is_some_and(|pact| pact != Pact::War)
                            && !self.diplomacy.embargoes_target(partner, enemy)
                            && self
                                .deals_between(partner, enemy)
                                .any(|deal| deal.has_payments())
                    })
                    .map(|partner| (partner, enemy))
            })
    }
}

impl Simulation {
    /// The goods on the owner's capital network that they know how to use,
    /// with the number of sources of each.
    fn trade_goods(&self, owner: usize) -> Vec<(Resource, i32)> {
        let mut goods = self
            .capital_of(owner)
            .map(|capital| self.city_resource_flood(capital).0)
            .unwrap_or_default();
        goods
            .retain(|&(resource, _)| traded(resource) && self.resource_visible_to(owner, resource));
        goods.sort_by_key(|&(resource, _)| (resource.is_luxury(), resource.name()));
        goods
    }

    pub fn trade_view(&self, owner: usize) -> TradeView {
        let goods = self.trade_goods(owner);
        let local = goods
            .iter()
            .flat_map(|&(resource, copies)| std::iter::repeat_n(resource, copies as usize))
            .collect();
        let (mut imports, mut exports) = (Vec::new(), Vec::new());
        for deal in &self.diplomacy.deals.deals {
            let ours = match deal.parties {
                (a, _) if a == owner => 0,
                (_, b) if b == owner => 1,
                _ => continue,
            };
            exports.extend_from_slice(&deal.resources[ours]);
            imports.extend_from_slice(&deal.resources[1 - ours]);
        }

        let components = self.connected_trade_city_components();
        let capital = self.capital_of(owner).map(|city| city.id);
        let hub = capital.and_then(|id| components.get(&id));
        let (mut trading_cities, mut unconnected_cities) = (Vec::new(), Vec::new());
        for city in self.cities_owned_by(owner) {
            if Some(city.id) == capital || hub.is_some() && components.get(&city.id) == hub {
                trading_cities.push(city.name.clone());
            } else {
                let mut stranded: Vec<_> = self
                    .city_resource_flood(city)
                    .0
                    .into_iter()
                    .map(|(resource, _)| resource)
                    .filter(|&resource| {
                        traded(resource) && self.resource_visible_to(owner, resource)
                    })
                    .collect();
                stranded.sort_by_key(|resource| resource.name());
                unconnected_cities.push((city.name.clone(), stranded));
            }
        }

        let mut partners = Vec::new();
        let mut unreached = None;
        for other in 0..self.players.len() {
            if other == owner || other == BARBARIANS || !self.player_alive(other) {
                continue;
            }
            let Some(pact) = self.contacted_pact(owner, other) else {
                continue;
            };
            let connected = self.capitals_connected(owner, other);
            if !connected && pact != Pact::War && unreached.is_none() {
                unreached = Some(self.nation(other).noun);
            }
            let offers = self
                .trade_goods(other)
                .into_iter()
                .map(|(resource, _)| resource)
                .filter(|&resource| {
                    self.spare_copies(other, resource) > 0
                        && self.resource_visible_to(owner, resource)
                        && !imports.contains(&resource)
                        && goods.iter().all(|&(ours, _)| ours != resource)
                })
                .collect();
            partners.push(TradePartner {
                name: self.players[other].name.clone(),
                open: connected && pact != Pact::War,
                offers,
            });
        }

        let advice = if let Some((partner, enemy)) = self.embargo_wanted(owner) {
            TradeAdvice::Embargo {
                partner: self.nation(partner).noun,
                enemy: self.nation(enemy).name,
            }
        } else if goods.is_empty() {
            TradeAdvice::NothingToTrade
        } else if let Some(&(resource, _)) = goods.iter().find(|&&(_, copies)| copies == 1) {
            TradeAdvice::OneSource(resource)
        } else if let Some(name) = unreached {
            TradeAdvice::NeedRoute(name)
        } else if goods.len() < 3 {
            TradeAdvice::AcquireMore
        } else {
            TradeAdvice::TradeMore
        };

        TradeView {
            nation: self.players[owner].name.clone(),
            local,
            imports,
            exports,
            trading_cities,
            unconnected_cities,
            partners,
            advice,
            era: self.advisor_era(owner),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{HUMAN, Terrain};
    use super::*;
    use crate::sim::diplomacy::war_planning_game;

    /// Us and player 1 at peace with no roads anywhere.
    fn game() -> Simulation {
        let mut game = war_planning_game();
        for tile in &mut game.tiles {
            tile.resource = None;
            tile.road = false;
            tile.railroad = false;
        }
        game
    }

    fn source(game: &mut Simulation, x: i32, y: i32, owner: usize, resource: Resource) {
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.road = true;
        tile.owner = Some(owner);
        tile.resource = Some(resource);
    }

    #[test]
    fn a_neighbor_trading_with_our_enemy_is_worth_an_embargo() {
        let mut game = game();
        game.make_diplomatic_contact(HUMAN, 2);
        game.make_diplomatic_contact(1, 2);
        game.sign_pact(HUMAN, 2, Pact::Peace);
        game.sign_pact(1, 2, Pact::Peace);
        game.sign_pact(HUMAN, 1, Pact::War);
        assert!(game.at_war(HUMAN, 1));
        assert!(!matches!(
            game.trade_view(HUMAN).advice,
            TradeAdvice::Embargo { .. }
        ));
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            parties: (1, 2),
            gold_per_turn: [5, 0],
            ..Default::default()
        });
        assert_eq!(
            game.trade_view(HUMAN).advice,
            TradeAdvice::Embargo {
                partner: game.nation(2).noun,
                enemy: game.nation(1).name,
            }
        );
    }

    #[test]
    fn local_goods_are_listed_once_for_each_source() {
        let mut game = game();
        source(&mut game, 7, 20, HUMAN, Resource::Wine);
        source(&mut game, 6, 20, HUMAN, Resource::Wine);
        let view = game.trade_view(HUMAN);
        assert_eq!(view.local, [Resource::Wine, Resource::Wine]);
        assert_eq!(view.advice, TradeAdvice::NeedRoute(game.nation(1).noun));
    }

    #[test]
    fn a_single_source_and_none_at_all_are_pointed_out() {
        let mut game = game();
        assert_eq!(game.trade_view(HUMAN).advice, TradeAdvice::NothingToTrade);
        source(&mut game, 7, 20, HUMAN, Resource::Wine);
        let view = game.trade_view(HUMAN);
        assert_eq!(view.advice, TradeAdvice::OneSource(Resource::Wine));
    }

    #[test]
    fn running_deals_fill_imports_and_exports() {
        let mut game = game();
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            id: crate::sim::DealId::default(),
            parties: (HUMAN, 1),
            gold_per_turn: [0, 0],
            resources: [vec![Resource::Wine], vec![Resource::Silk]],
            started: game.turn,
            ..Default::default()
        });
        let view = game.trade_view(HUMAN);
        assert_eq!(view.exports, [Resource::Wine]);
        assert_eq!(view.imports, [Resource::Silk]);
    }

    #[test]
    fn a_city_off_the_capitals_network_is_unconnected() {
        let mut game = game();
        game.tile_mut(30, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 30, 20);
        let view = game.trade_view(HUMAN);
        assert_eq!(view.trading_cities.len(), 1);
        assert_eq!(view.unconnected_cities.len(), 1);
    }

    #[test]
    fn an_unconnected_city_shows_the_goods_stranded_there() {
        let mut game = game();
        game.tile_mut(30, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 30, 20);
        source(&mut game, 29, 20, HUMAN, Resource::Wine);
        let view = game.trade_view(HUMAN);
        assert_eq!(view.unconnected_cities[0].1, [Resource::Wine]);
        assert!(view.local.is_empty());
    }

    #[test]
    fn partners_offer_their_spares_that_we_lack() {
        let mut game = game();
        source(&mut game, 13, 24, 1, Resource::Wine);
        assert!(game.trade_view(HUMAN).partners[0].offers.is_empty());
        source(&mut game, 14, 24, 1, Resource::Wine);
        let view = game.trade_view(HUMAN);
        assert_eq!(view.partners[0].offers, [Resource::Wine]);
        assert!(!view.partners[0].open);
    }
}
