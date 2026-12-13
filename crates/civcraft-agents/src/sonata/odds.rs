//! Combat odds (design E1) and the expected-kills walk of a campaign launch
//! (E5). Pure functions: the powers come from the caller.

/// Below this a running total is taken to have reached a whole kill, so that
/// sums such as 0.6 + 0.4 count as one.
const WHOLE: f64 = 1.0 - 1e-9;

/// The chance an attacker wins a battle (E1), as `fight_combat_rounds` in
/// `crates/civcraft-sim/src/sim/military/combat.rs` fights it: each round
/// the attacker wins with probability `p = attack / (attack + defence)`, the
/// loser of a round loses one hit point, and the battle ends when either side
/// has none left.
///
/// ```text
/// P_win = Σ_{k=0}^{a-1} C(d-1+k, k) · p^d · (1-p)^k
/// ```
///
/// As in the game, an attacker without attack power loses and a defender
/// without defence power loses. Retreat is ignored.
pub fn p_win(attack: f64, defence: f64, attacker_hp: i32, defender_hp: i32) -> f64 {
    if attack.is_nan() || attack <= 0.0 || attacker_hp <= 0 {
        return 0.0;
    }
    if defence.is_nan() || defence <= 0.0 || defender_hp <= 0 {
        return 1.0;
    }
    let p = attack / (attack + defence);
    let q = 1.0 - p;
    // The k-th term is the chance of winning after losing exactly k rounds.
    let mut term = p.powi(defender_hp);
    let mut sum = term;
    for k in 1..attacker_hp {
        term *= f64::from(defender_hp - 1 + k) / f64::from(k) * q;
        sum += term;
    }
    sum.clamp(0.0, 1.0)
}

/// E1 against a defender expected to have lost `removed` hit points to
/// bombardment first (E18): linear between the chances against the two
/// whole hit point counts either side of `defender_hp - removed`. A
/// defender bombarded to nothing (lethal bombard) counts as beaten.
pub fn p_win_softened(
    attack: f64,
    defence: f64,
    attacker_hp: i32,
    defender_hp: i32,
    removed: f64,
) -> f64 {
    if removed.is_nan() || removed <= 0.0 {
        return p_win(attack, defence, attacker_hp, defender_hp);
    }
    let left = (f64::from(defender_hp) - removed).max(0.0);
    let lower = left.floor();
    let share = left - lower;
    let at = |hp: f64| p_win(attack, defence, attacker_hp, hp as i32);
    ((1.0 - share) * at(lower) + share * at(lower + 1.0)).clamp(0.0, 1.0)
}

/// `E[min(hits, cap)]` for `hits` ~ Binomial(`shots`, `p`): the hit points a
/// bombard run of `shots` shots, each hitting with chance `p`, is expected
/// to take from a unit it can bring down by at most `cap`.
pub fn expected_capped_hits(shots: i32, p: f64, cap: i32) -> f64 {
    let shots = shots.max(0);
    let p = p.clamp(0.0, 1.0);
    if p >= 1.0 {
        return f64::from(shots.min(cap.max(0)));
    }
    let mut expected = 0.0;
    // The chance of exactly k hits, built up term by term.
    let mut probability = (1.0 - p).powi(shots);
    for k in 0..=shots {
        if k > 0 {
            probability *= f64::from(shots - k + 1) / f64::from(k) * p / (1.0 - p);
        }
        expected += probability * f64::from(k.min(cap.max(0)));
    }
    expected
}

/// The expected kills `K` of a force against a city's defenders (E5).
///
/// `p_win(attacker, defender)` is the chance that attacker beats defender;
/// defenders are numbered best first (the order the game would send them).
/// Each step takes the remaining attacker with the best chance against the
/// current defender and adds that chance to a running carry; each time the
/// carry reaches one, the current defender is counted as killed and the next
/// one faces the following attackers. `K` is the defenders killed plus what
/// is left of the carry.
///
/// Once every defender is counted, the remaining attackers keep adding their
/// chance against the last one, so a force with more than enough reads above
/// the number of defenders, which the launch margin (`UNSEEN_MARGIN`) needs.
/// No defenders gives zero.
pub fn expected_kills(
    attackers: usize,
    defenders: usize,
    p_win: impl Fn(usize, usize) -> f64,
) -> f64 {
    if defenders == 0 {
        return 0.0;
    }
    let mut remaining: Vec<usize> = (0..attackers).collect();
    let mut killed = 0;
    let mut carry = 0.0;
    while !remaining.is_empty() {
        let defender = killed.min(defenders - 1);
        let (place, chance) = remaining
            .iter()
            .enumerate()
            .map(|(place, &attacker)| (place, p_win(attacker, defender).clamp(0.0, 1.0)))
            .fold((0, f64::NEG_INFINITY), |best, next| {
                if next.1 > best.1 { next } else { best }
            });
        remaining.remove(place);
        carry += chance;
        while carry >= WHOLE && killed < defenders {
            killed += 1;
            carry = (carry - 1.0).max(0.0);
        }
    }
    killed as f64 + carry
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSE: f64 = 1e-12;

    #[test]
    fn small_battles_match_hand_counts() {
        // One round decides a 1-hp battle.
        assert!((p_win(1.0, 1.0, 1, 1) - 0.5).abs() < CLOSE);
        assert!((p_win(3.0, 1.0, 1, 1) - 0.75).abs() < CLOSE);
        // 2 hp each at p = 1/2: win two rounds before losing two, 1/2.
        assert!((p_win(2.0, 2.0, 2, 2) - 0.5).abs() < CLOSE);
        // Attacker 2 hp, defender 1 hp: lose at most once, 1 - q^2.
        let p: f64 = 2.0 / 3.0;
        assert!((p_win(2.0, 1.0, 2, 1) - (1.0 - (1.0 - p).powi(2))).abs() < CLOSE);
        // Attacker 1 hp, defender 2 hp: must win twice in a row, p^2.
        assert!((p_win(2.0, 1.0, 1, 2) - p * p).abs() < CLOSE);
        // 3 v 2 at p = 1/2: p^2 (1 + 2q + 3q^2) = 11/16.
        assert!((p_win(1.0, 1.0, 3, 2) - 11.0 / 16.0).abs() < CLOSE);
    }

    #[test]
    fn a_side_without_power_or_hit_points_loses() {
        assert_eq!(p_win(0.0, 1.0, 3, 3), 0.0);
        assert_eq!(p_win(1.0, 0.0, 3, 3), 1.0);
        assert_eq!(p_win(0.0, 0.0, 3, 3), 0.0);
        assert_eq!(p_win(1.0, 1.0, 0, 3), 0.0);
        assert_eq!(p_win(1.0, 1.0, 3, 0), 1.0);
        assert_eq!(p_win(f64::NAN, 1.0, 3, 3), 0.0);
    }

    #[test]
    fn the_two_sides_chances_add_to_one() {
        for (a, d) in [(1.0, 1.0), (2.0, 3.0), (6.0, 1.5), (0.5, 9.0)] {
            for ah in 1..=6 {
                for dh in 1..=6 {
                    let sum = p_win(a, d, ah, dh) + p_win(d, a, dh, ah);
                    assert!((sum - 1.0).abs() < 1e-9, "{a} {d} {ah} {dh}: {sum}");
                }
            }
        }
        // Equal sides are an even battle.
        assert!((p_win(4.0, 4.0, 5, 5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn more_strength_or_health_never_lowers_the_chance() {
        let mut last = 0.0;
        for tenth in 1..=100 {
            let chance = p_win(f64::from(tenth) / 10.0, 2.0, 3, 3);
            assert!(chance >= last);
            last = chance;
        }
        for hp in 1..=10 {
            assert!(p_win(1.0, 1.0, hp + 1, 3) >= p_win(1.0, 1.0, hp, 3));
            assert!(p_win(1.0, 1.0, 3, hp + 1) <= p_win(1.0, 1.0, 3, hp));
            assert!(p_win(1.0, 1.0 + f64::from(hp), 3, 3) <= p_win(1.0, f64::from(hp), 3, 3));
        }
    }

    /// A small fixed-seed generator, local to the test.
    struct XorShift(u64);

    impl XorShift {
        fn unit(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    #[test]
    fn battles_played_out_agree_with_the_formula() {
        let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
        let trials = 40_000;
        for (a, d, ah, dh) in [(2.0, 1.0, 3, 3), (1.0, 1.5, 4, 2), (3.0, 4.0, 5, 4)] {
            let p = a / (a + d);
            let mut wins = 0;
            for _ in 0..trials {
                let (mut att, mut def) = (ah, dh);
                while att > 0 && def > 0 {
                    if rng.unit() < p {
                        def -= 1;
                    } else {
                        att -= 1;
                    }
                }
                wins += usize::from(def == 0);
            }
            let measured = wins as f64 / f64::from(trials);
            let expected = p_win(a, d, ah, dh);
            // Four standard errors at most.
            let error = (expected * (1.0 - expected) / f64::from(trials)).sqrt();
            assert!(
                (measured - expected).abs() < 4.0 * error + 1e-9,
                "{a} {d} {ah} {dh}: {measured} vs {expected}"
            );
        }
    }

    #[test]
    fn softened_defenders_are_easier_to_beat() {
        // No bombardment: the plain chance.
        assert_eq!(p_win_softened(2.0, 3.5, 3, 3, 0.0), p_win(2.0, 3.5, 3, 3));
        // A whole hit point off: the chance against a 2-hp defender.
        assert!((p_win_softened(2.0, 3.5, 3, 3, 1.0) - p_win(2.0, 3.5, 3, 2)).abs() < CLOSE);
        // Half a hit point: halfway between.
        let half = 0.5 * (p_win(2.0, 3.5, 3, 3) + p_win(2.0, 3.5, 3, 2));
        assert!((p_win_softened(2.0, 3.5, 3, 3, 0.5) - half).abs() < CLOSE);
        // Bombarded to nothing: won.
        assert_eq!(p_win_softened(2.0, 3.5, 3, 3, 3.0), 1.0);
        // More bombardment never lowers the chance.
        let mut last = 0.0;
        for tenth in 0..=30 {
            let chance = p_win_softened(2.0, 3.5, 3, 3, f64::from(tenth) / 10.0);
            assert!(chance + 1e-12 >= last);
            last = chance;
        }
    }

    #[test]
    fn capped_hits_follow_the_binomial() {
        assert!((expected_capped_hits(3, 0.5, 10) - 1.5).abs() < CLOSE);
        assert_eq!(expected_capped_hits(1, 0.5, 0), 0.0);
        // Two shots at 1/2, at most one hit counts: 1 - 1/4.
        assert!((expected_capped_hits(2, 0.5, 1) - 0.75).abs() < CLOSE);
        assert!((expected_capped_hits(2, 1.0, 5) - 2.0).abs() < CLOSE);
        assert_eq!(expected_capped_hits(0, 0.7, 3), 0.0);
    }

    #[test]
    fn certain_attackers_kill_one_defender_each() {
        assert_eq!(expected_kills(3, 5, |_, _| 1.0), 3.0);
        assert_eq!(expected_kills(0, 2, |_, _| 1.0), 0.0);
        assert_eq!(expected_kills(4, 0, |_, _| 1.0), 0.0);
    }

    #[test]
    fn the_carry_pops_a_defender_at_each_whole_kill() {
        // 0.5 + 0.5 kills the first, then 0.5 is carried.
        assert!((expected_kills(3, 2, |_, _| 0.5) - 1.5).abs() < CLOSE);
        // 0.6 + 0.4 is one kill despite rounding.
        let chances = [0.6, 0.4];
        assert!((expected_kills(2, 3, |a, _| chances[a]) - 1.0).abs() < CLOSE);
    }

    #[test]
    fn the_best_attacker_against_the_current_defender_goes_first() {
        // Attacker 1 is sure against defender 0, attacker 0 only against
        // defender 1. Sending attacker 1 first kills both.
        let chances = [[0.1, 1.0], [1.0, 0.1]];
        let kills = expected_kills(2, 2, |a, d| chances[a][d]);
        assert!((kills - 2.0).abs() < CLOSE);
    }

    #[test]
    fn surplus_attackers_read_above_the_defenders() {
        // Two defenders, four sure attackers: the last two keep counting.
        assert!((expected_kills(4, 2, |_, _| 1.0) - 4.0).abs() < CLOSE);
        // More attackers never lower K.
        let mut last = 0.0;
        for attackers in 0..8 {
            let kills = expected_kills(attackers, 3, |a, d| 0.3 + 0.05 * (a + d) as f64);
            assert!(kills >= last);
            last = kills;
        }
    }
}
