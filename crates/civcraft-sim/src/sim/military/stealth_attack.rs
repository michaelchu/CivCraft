//! Stealth attack: a Submarine or Nuclear Submarine attacking a stack of
//! ships picks the one it fights (Civilopedia `GCON_Stealth_Attack`). A
//! person is shown the list, and fights the ship that would defend when none
//! is picked; a computer player takes the prize worth most.

use crate::sim::{Simulation, Unit, UnitId, UnitKind};

impl UnitKind {
    /// Whether it may pick its target (PRTO special action; the bombers that
    /// have it never attack this way).
    pub(in crate::sim) fn has_stealth_attack(self) -> bool {
        matches!(self, Self::Submarine | Self::NuclearSubmarine)
    }
}

impl Simulation {
    /// The ships on (x, y) `attacker` may pick from, the one that would
    /// defend first; none unless there are two or more that it sees. Both
    /// submarines may pick any ship.
    pub(in crate::sim) fn stealth_targets(&self, attacker: &Unit, x: i32, y: i32) -> Vec<&Unit> {
        if !attacker.kind.has_stealth_attack() || self.city_at(x, y).is_some() {
            return Vec::new();
        }
        let mut targets: Vec<&Unit> = self
            .tile_units_ordered(x, y)
            .filter(|unit| {
                unit.kind.is_naval()
                    && self.may_fight((attacker.owner, attacker.kind), unit)
                    && self.guards_its_tile(unit)
                    && self.attack_physically_possible(attacker.kind, unit.kind, x, y)
                    && self.unit_visible_to(attacker.owner, unit)
            })
            .collect();
        if targets.len() < 2 {
            return Vec::new();
        }
        targets.sort_by_key(|unit| std::cmp::Reverse(self.defender_rank(unit)));
        targets
    }

    /// The ship a computer player's submarine picks: the dearest it can
    /// match, dearer still when it carries units, enslaves or is another
    /// submarine. The first of equals in the stack's order.
    pub(in crate::sim) fn computer_stealth_target(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
    ) -> Option<UnitId> {
        let targets = self.stealth_targets(attacker, x, y);
        let mut best: Option<(i32, UnitId)> = None;
        for target in self.tile_units_ordered(x, y) {
            if targets.iter().all(|unit| unit.id != target.id) {
                continue;
            }
            let value = stealth_value(attacker.kind, target.kind);
            if best.is_none_or(|(current, _)| value > current) {
                best = Some((value, target.id));
            }
        }
        best.map(|(_, id)| id)
    }
}

fn stealth_value(attacker: UnitKind, target: UnitKind) -> i32 {
    let stats = target.stats();
    if stats.defense > attacker.stats().attack {
        return 1;
    }
    let mut value = 1 + stats.cost / 50 + i32::from(target.transport_capacity() > 0);
    if !target.conquests_rule().enslave_result.is_empty() {
        value += stats.attack * 3 / 2;
    }
    if target.has_stealth_attack() {
        value += stats.attack * 5 / 4;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Command, HUMAN, Pact, Terrain};

    const AT: (i32, i32) = (10, 20);

    /// Our Submarine beside an enemy stack at sea.
    fn at_sea(stack: &[UnitKind]) -> (Simulation, UnitId, (i32, i32), Vec<UnitId>) {
        let mut game = Simulation::flat_world(Terrain::Ocean);
        game.sign_pact(HUMAN, 1, Pact::War);
        let there = game.map_wrap.eight_way_neighbor(AT.0, AT.1, 2).unwrap();
        let submarine = game.spawn_unit(HUMAN, UnitKind::Submarine, AT.0, AT.1);
        let ships = stack
            .iter()
            .map(|&kind| game.spawn_unit(1, kind, there.0, there.1))
            .collect();
        game.refresh_visibility();
        (game, submarine, there, ships)
    }

    #[test]
    fn a_lone_ship_gives_no_choice() {
        let (game, submarine, there, _) = at_sea(&[UnitKind::Transport]);
        let submarine = game.unit_by_id(submarine).unwrap();
        assert!(game.stealth_targets(submarine, there.0, there.1).is_empty());
    }

    #[test]
    fn a_person_picks_the_ship_and_otherwise_meets_the_escort() {
        let (mut game, submarine, there, ships) =
            at_sea(&[UnitKind::Transport, UnitKind::Destroyer]);
        game.spawn_unit(HUMAN, UnitKind::Settler, 2, 2);
        game.spawn_unit(1, UnitKind::Settler, 4, 2);
        let attacker = game.unit_by_id(submarine).unwrap();
        let listed: Vec<_> = game
            .stealth_targets(attacker, there.0, there.1)
            .iter()
            .map(|unit| unit.id)
            .collect();
        // The Destroyer would defend, so it is listed first.
        assert_eq!(listed, [ships[1], ships[0]]);
        for (command, fought) in [
            (Command::StealthAttack(submarine, ships[0]), ships[0]),
            (Command::MoveByDirection(submarine, 2), ships[1]),
        ] {
            let mut game = game.clone();
            let other = ships[usize::from(fought == ships[0])];
            assert!(game.apply(command));
            let untouched = game.unit_by_id(other).expect("the other ship sat it out");
            assert_eq!(untouched.hp, untouched.max_hit_points());
            assert!(
                game.unit_by_id(fought)
                    .is_none_or(|ship| ship.hp < ship.max_hit_points())
                    || game.unit_by_id(submarine).is_none()
            );
        }
    }

    #[test]
    fn a_stranger_to_the_list_is_refused() {
        let (mut game, submarine, _, ships) = at_sea(&[UnitKind::Transport]);
        assert!(!game.apply(Command::StealthAttack(submarine, ships[0])));
    }

    /// The program's scores: the defense above our attack counts 1; cost over
    /// 50, one for a transporter, attack raised for slavers and submarines.
    #[test]
    fn a_computer_player_takes_the_dearest_prize() {
        let value = |kind| stealth_value(UnitKind::Submarine, kind);
        assert_eq!(UnitKind::Transport.stats().cost, 100);
        assert_eq!(value(UnitKind::Transport), 4);
        assert_eq!(value(UnitKind::Battleship), 1);
        assert_eq!(value(UnitKind::Submarine), 1 + 2 + 10);
        let (game, submarine, there, ships) = at_sea(&[UnitKind::Galley, UnitKind::Transport]);
        let submarine = game.unit_by_id(submarine).unwrap();
        assert_eq!(
            game.computer_stealth_target(submarine, there.0, there.1),
            Some(ships[1])
        );
    }
}
