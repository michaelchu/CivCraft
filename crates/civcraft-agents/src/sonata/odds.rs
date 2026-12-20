//! Combat odds (design E1) and the expected-kills walk of a campaign launch
//! (E5). Pure functions: the powers come from the caller.

/// Below this a running total is taken to have reached a whole kill, so that
/// sums such as 0.6 + 0.4 count as one.
const WHOLE: f64 = 1.0 - 1e-9;

/// The chance the attacker wins one round, in whole 1024ths as the game's
/// `round_odds` (`crates/civcraft-sim/src/sim/military/fight.rs`) counts it.
fn round_chance(attack: f64, defence: f64) -> f64 {
    let lost = (defence * 1024.0 / (attack + defence)).floor();
    1.0 - lost.clamp(1.0, 1023.0) / 1024.0
}

/// The chance an attacker wins a battle (E1), as the game fights it: each
/// round the attacker wins with probability `p` ([`round_chance`]), the loser
/// of a round loses one hit point, and the battle ends when either side has
/// none left.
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
    let p = round_chance(attack, defence);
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

/// The chance at least one of independent events with chances `chances`
/// happens: `1 − Π (1 − p)` (wave 10: a fleet losing a ship to any of the
/// enemy warships in reach).
pub fn any_of(chances: &[f64]) -> f64 {
    let none: f64 = chances.iter().map(|&p| 1.0 - p.clamp(0.0, 1.0)).product();
    (1.0 - none).clamp(0.0, 1.0)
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

/// How one battle ends (E1), as the game fights it: entry 0 is
/// the chance the attacker wins, and entry `h` (1 to `defender_hp`) the
/// chance it loses with the defender left at `h` hit points. The attacker
/// loses its last hit point after the defender has lost `j` with chance
/// `C(attacker_hp - 1 + j, j) · p^j · q^attacker_hp`.
pub fn battle(attack: f64, defence: f64, attacker_hp: i32, defender_hp: i32) -> Vec<f64> {
    let d = defender_hp.max(0) as usize;
    let mut outcome = vec![0.0; d + 1];
    let win = p_win(attack, defence, attacker_hp, defender_hp);
    outcome[0] = win;
    if d == 0 || win >= 1.0 {
        return outcome;
    }
    if attack.is_nan() || attack <= 0.0 || attacker_hp <= 0 {
        outcome[d] = 1.0;
        return outcome;
    }
    let p = round_chance(attack, defence);
    let q = 1.0 - p;
    // The j-th term: the defender has lost j hit points when the attacker
    // falls.
    let mut term = q.powi(attacker_hp);
    for j in 0..d {
        if j > 0 {
            term *= f64::from(attacker_hp - 1 + j as i32) / j as f64 * p;
        }
        outcome[d - j] = term;
    }
    outcome
}

/// A defender's hit points after bombardment expected to remove `removed`
/// of its `hp` (E18), as a distribution (entry `h` the chance of `h` hit
/// points): the two whole counts either side of `hp - removed`, as
/// [`p_win_softened`] splits them.
pub fn softened_hp(hp: i32, removed: f64) -> Vec<f64> {
    let hp = hp.max(0);
    let mut hps = vec![0.0; hp as usize + 1];
    let left = (f64::from(hp) - removed.max(0.0)).clamp(0.0, f64::from(hp));
    let lower = left.floor();
    let share = left - lower;
    hps[lower as usize] += 1.0 - share;
    if share > 0.0 {
        hps[(lower as usize + 1).min(hp as usize)] += share;
    }
    hps
}

/// One fight of the assault walk: the attacker's power and hit points
/// against one defender, and that defender's power.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fight {
    pub attack: f64,
    pub defence: f64,
    pub attacker_hp: i32,
}

/// What an assault is expected to bring ([`assault`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assault {
    /// Expected defenders killed, counting, past the last real defender,
    /// further copies of it (so a force with more than enough reads above
    /// the number of defenders, as the launch margin needs).
    pub kills: f64,
    /// The chance every real defender falls, so the city is taken.
    pub capture: f64,
    /// For each defender, the chance it is killed.
    pub killed: Vec<f64>,
    /// For each attacker in `order`, the chance it dies against a real
    /// defender.
    pub lost: Vec<f64>,
}

/// The expected-kills walk with damage carried over (wave 6A, E5): the
/// attackers in `order` attack in turn; each fights the current defender
/// with the hit points earlier fights left it, and a defender that falls
/// gives way to the next one at its starting hit points (`start`, a
/// distribution per defender, best defender first). Past the last real
/// defender the walk continues against fresh copies of it. An attacker
/// that loses still wears the defender down, which the old walk, adding
/// whole chances, did not count.
pub fn assault(
    order: &[usize],
    start: &[Vec<f64>],
    fight: impl Fn(usize, usize) -> Fight,
) -> Assault {
    let n = start.len();
    let mut result = Assault {
        killed: vec![0.0; n],
        lost: vec![0.0; order.len()],
        ..Assault::default()
    };
    if n == 0 {
        return result;
    }
    let fresh_hp = start[n - 1]
        .iter()
        .rposition(|&mass| mass > 0.0)
        .unwrap_or(0);
    let mut fresh = vec![0.0; fresh_hp + 1];
    fresh[fresh_hp] = 1.0;
    let starting = |k: usize| {
        if k < n {
            start[k].clone()
        } else {
            fresh.clone()
        }
    };
    // `state[k][h]`: chance that k defenders have fallen and the current one
    // has h hit points.
    let mut state: Vec<Vec<f64>> = vec![starting(0)];
    for (place, &attacker) in order.iter().enumerate() {
        let mut next: Vec<Vec<f64>> = vec![Vec::new(); state.len() + 1];
        for (k, hps) in state.iter().enumerate() {
            for (h, &mass) in hps.iter().enumerate() {
                if mass <= 0.0 {
                    continue;
                }
                let add = |next: &mut Vec<Vec<f64>>, k: usize, h: usize, mass: f64| {
                    if next[k].len() <= h {
                        next[k].resize(h + 1, 0.0);
                    }
                    next[k][h] += mass;
                };
                if h == 0 {
                    // Bombarded to nothing: fallen before the fight.
                    for (hp, &share) in starting(k + 1).iter().enumerate() {
                        add(&mut next, k + 1, hp, mass * share);
                    }
                    if k < n {
                        result.killed[k] += mass;
                    }
                    continue;
                }
                let terms = fight(attacker, k.min(n - 1));
                let outcome = battle(terms.attack, terms.defence, terms.attacker_hp, h as i32);
                let win = outcome[0];
                for (hp, &share) in starting(k + 1).iter().enumerate() {
                    add(&mut next, k + 1, hp, mass * win * share);
                }
                if k < n {
                    result.killed[k] += mass * win;
                    result.lost[place] += mass * (1.0 - win);
                }
                for (left, &chance) in outcome.iter().enumerate().skip(1) {
                    add(&mut next, k, left, mass * chance);
                }
            }
        }
        while next
            .last()
            .is_some_and(|hps| hps.iter().all(|&mass| mass <= 0.0))
        {
            next.pop();
        }
        state = next;
    }
    // Defenders bombarded to nothing and never fought are counted too.
    for (k, hps) in state.iter().enumerate() {
        let mass: f64 = hps.iter().sum();
        let dead_now = hps.first().copied().unwrap_or(0.0);
        result.kills += k as f64 * mass + dead_now;
        if k < n {
            result.killed[k] += dead_now;
        }
    }
    result.capture = state
        .iter()
        .enumerate()
        .map(|(k, hps)| {
            let mass: f64 = hps.iter().sum();
            if k >= n {
                mass
            } else if k + 1 == n {
                hps.first().copied().unwrap_or(0.0)
            } else {
                0.0
            }
        })
        .sum();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSE: f64 = 1e-12;

    #[test]
    fn any_of_independent_chances() {
        assert!(any_of(&[]).abs() < CLOSE);
        assert!((any_of(&[0.5]) - 0.5).abs() < CLOSE);
        assert!((any_of(&[0.5, 0.5]) - 0.75).abs() < CLOSE);
        assert!((any_of(&[1.0, 0.2]) - 1.0).abs() < CLOSE);
    }

    #[test]
    fn small_battles_match_hand_counts() {
        // One round decides a 1-hp battle.
        assert!((p_win(1.0, 1.0, 1, 1) - 0.5).abs() < CLOSE);
        assert!((p_win(3.0, 1.0, 1, 1) - 0.75).abs() < CLOSE);
        // 2 hp each at p = 1/2: win two rounds before losing two, 1/2.
        assert!((p_win(2.0, 2.0, 2, 2) - 0.5).abs() < CLOSE);
        // Attacker 2 hp, defender 1 hp: lose at most once, 1 - q^2.
        // 1024 / 3 is 341 whole lost draws.
        let p: f64 = 683.0 / 1024.0;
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
                    // The truncated draws favour the attacker by under 1/1024.
                    assert!((sum - 1.0).abs() < 0.01, "{a} {d} {ah} {dh}: {sum}");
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
            let p = round_chance(a, d);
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

    #[test]
    fn a_battles_outcomes_add_to_one_and_match_the_chance() {
        for (a, d, ah, dh) in [(2.0, 3.5, 3, 3), (1.0, 1.0, 4, 2), (6.0, 1.0, 1, 5)] {
            let outcome = battle(a, d, ah, dh);
            assert_eq!(outcome.len(), dh as usize + 1);
            assert!((outcome[0] - p_win(a, d, ah, dh)).abs() < CLOSE);
            assert!((outcome.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        }
        // 1 hp v 2 hp at p = 1/2: lose at once (1/2, defender at 2), win a
        // round then lose (1/4, defender at 1), win twice (1/4).
        let outcome = battle(1.0, 1.0, 1, 2);
        assert!((outcome[0] - 0.25).abs() < CLOSE);
        assert!((outcome[1] - 0.25).abs() < CLOSE);
        assert!((outcome[2] - 0.5).abs() < CLOSE);
        assert_eq!(battle(0.0, 1.0, 3, 3), vec![0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn softened_hit_points_split_between_whole_counts() {
        assert_eq!(softened_hp(3, 0.0), vec![0.0, 0.0, 0.0, 1.0]);
        let hps = softened_hp(3, 0.25);
        assert!((hps[2] - 0.25).abs() < CLOSE && (hps[3] - 0.75).abs() < CLOSE);
        assert_eq!(softened_hp(3, 5.0), vec![1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn an_assault_of_one_is_the_battle() {
        let fight = |_, _| Fight {
            attack: 2.0,
            defence: 3.0,
            attacker_hp: 3,
        };
        let one = assault(&[0], &[softened_hp(3, 0.0)], fight);
        let p = p_win(2.0, 3.0, 3, 3);
        assert!((one.capture - p).abs() < CLOSE);
        assert!((one.killed[0] - p).abs() < CLOSE);
        assert!((one.lost[0] - (1.0 - p)).abs() < CLOSE);
        assert!((one.kills - p).abs() < CLOSE);
    }

    #[test]
    fn losers_wear_the_defender_down() {
        // Three attackers at p = 0.35 a round, each below 0.4 alone: the
        // old walk counted nothing, the carried damage takes the city more
        // often than not.
        let fight = |_, _| Fight {
            attack: 3.5,
            defence: 6.5,
            attacker_hp: 3,
        };
        let alone = p_win(3.5, 6.5, 3, 3);
        assert!(alone < 0.4);
        let three = assault(&[0, 1, 2], &[softened_hp(3, 0.0)], fight);
        assert!(three.capture > 0.5, "{}", three.capture);
        // It is the chance that one of them wins, with the wear counted:
        // more than three independent tries.
        assert!(three.capture > 1.0 - (1.0 - alone).powi(3));
        // More attackers never lower it.
        let mut last = 0.0;
        for count in 0..6 {
            let order: Vec<usize> = (0..count).collect();
            let result = assault(&order, &[softened_hp(3, 0.0), softened_hp(3, 0.0)], fight);
            assert!(result.capture + 1e-12 >= last);
            assert!(result.kills >= result.capture);
            last = result.capture;
        }
    }

    #[test]
    fn surplus_attackers_count_past_the_last_defender() {
        let sure = |_, _| Fight {
            attack: 1.0,
            defence: 0.0,
            attacker_hp: 3,
        };
        let result = assault(&[0, 1, 2, 3], &vec![softened_hp(3, 0.0); 2], sure);
        assert!((result.kills - 4.0).abs() < CLOSE);
        assert!((result.capture - 1.0).abs() < CLOSE);
        assert_eq!(result.lost, vec![0.0; 4]);
        // No defenders: nothing to kill.
        assert_eq!(assault(&[0], &[], sure).kills, 0.0);
    }

    #[test]
    fn assaults_played_out_agree_with_the_walk() {
        let mut rng = XorShift(0x2545_F491_4F6C_DD1D);
        let powers = [(2.0, 3.0), (3.0, 3.0), (1.0, 3.0)];
        let start = [3, 2];
        let trials = 40_000;
        let mut captured = 0;
        for _ in 0..trials {
            let mut defenders = start.to_vec();
            let mut current = 0;
            for &(a, d) in &powers {
                if current == defenders.len() {
                    break;
                }
                let p = round_chance(a, d);
                let mut hp = 3;
                while hp > 0 && defenders[current] > 0 {
                    if rng.unit() < p {
                        defenders[current] -= 1;
                    } else {
                        hp -= 1;
                    }
                }
                if defenders[current] == 0 {
                    current += 1;
                }
            }
            captured += usize::from(current == defenders.len());
        }
        let walk = assault(
            &[0, 1, 2],
            &[softened_hp(3, 0.0), softened_hp(3, 1.0)],
            |a, _| Fight {
                attack: powers[a].0,
                defence: powers[a].1,
                attacker_hp: 3,
            },
        );
        let measured = captured as f64 / f64::from(trials);
        let error = (walk.capture * (1.0 - walk.capture) / f64::from(trials)).sqrt();
        assert!(
            (measured - walk.capture).abs() < 4.0 * error + 1e-9,
            "{measured} vs {}",
            walk.capture
        );
    }
}
