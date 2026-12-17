//! Campaign lifecycle review: judging running campaigns and launching new ones.

use super::forecast::{
    Attacker, Defender, Frozen, assumed_kind, bombardment, chance, defenders_of, fight, kills,
    observe, walls_take_shots,
};
use super::reinforcement::{demand, escort_from_reserve, is_strike_kind, prepare, reinforce};
use super::targeting::{Target, appraise, free_force};
use super::{
    Land, MARCH, MUSTER, SAIL, SIEGE, at_war_with, can_take, full_strength, is_siege, phase_name,
};
use crate::sonata::Actor;
use crate::sonata::audit;
use crate::sonata::constants::{
    AMPHIBIOUS_HOLD_SHARE, ASSAULT_FLOOR_ODDS, BAR_TURNS, COMMITTED_FLOOR_ODDS, EXPIRY_SLACK,
    FLEET_ABORT_RISK, LONE_MEMBER_ABORTS, MARCH_GATHER_RADIUS, MAX_CAMPAIGNS, TRUST_EMPTY_ETA,
    UNSEEN_MARGIN,
};
use crate::sonata::geometry::Grid;
use crate::sonata::memory::{
    CampaignNote, Goal, MAX_SEEN_CITIES, Memory, PlanId, PlanKind, Posture, Role, Status,
};
use crate::sonata::naval;
use crate::sonata::odds::p_win_softened;
use civcraft_sim::agent_api::{CityId, OwnUnit, Pact, SeatView, Turn, TurnDuration, UnitId};
use std::collections::{BTreeMap, BTreeSet};

// --- The campaign layer's turn ---

/// How a running campaign stands this turn.
enum Outcome {
    Running(u8),
    End(&'static str, String),
}

/// Ends running campaigns that are over, moves the others between phases,
/// and launches new ones against rivals we are at war with (or asks the
/// cities for the attackers the best target lacks).
pub(crate) fn review(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    observe(&actor.view(), memory);
    let turn = actor.view().turn();
    // A campaign whose units are all gone was dropped with its plan.
    let orphans: Vec<CampaignNote> = memory
        .campaigns
        .notes
        .iter()
        .filter(|note| memory.plan(note.plan).is_none())
        .copied()
        .collect();
    for note in orphans {
        memory.campaigns.notes.retain(|kept| kept.plan != note.plan);
        bar(memory, &note, turn);
        actor.turn.trace(
            "campaign_dissolved",
            &format!("plan {} no units left, survivors 0, turn {turn}", note.plan),
        );
        memory.review_due = true;
    }
    for note in memory.campaigns.notes.clone() {
        let outcome = judge(&actor.view(), memory, &note);
        match outcome {
            Outcome::Running(phase) => {
                let Some(plan) = memory.plan_mut(note.plan) else {
                    continue;
                };
                if plan.phase != phase {
                    let from = plan.phase;
                    plan.phase = phase;
                    actor.turn.trace(
                        "campaign_phase",
                        &format!(
                            "plan {} {} to {}, turn {turn}",
                            note.plan,
                            phase_name(from),
                            phase_name(phase)
                        ),
                    );
                }
            }
            Outcome::End(kind, detail) => {
                if kind != "campaign_captured" {
                    bar(memory, &note, turn);
                }
                // Wave 11: the members alive as it closes (the harness's
                // orderly-end check).
                let survivors = audit::survivors(&actor.view(), memory, note.plan);
                end_campaign(memory, note.plan, turn);
                actor.turn.trace(
                    kind,
                    &format!(
                        "plan {} {detail}, survivors {survivors}, turn {turn}",
                        note.plan
                    ),
                );
            }
        }
    }
    if memory.posture == Posture::Recover {
        memory.campaigns.demand = None;
        memory.siege.demand = 0;
        naval::demand(memory, None);
        memory.strike = None;
        memory.siege.strike = 0;
        return;
    }
    launch(actor, memory);
}

/// Keeps a campaign's target from being chosen again for `BAR_TURNS` after
/// the campaign ended without taking it, so a force that just withdrew does
/// not relaunch at once against the same city.
pub(super) fn bar(memory: &mut Memory, note: &CampaignNote, turn: u32) {
    let Some(Goal::City(city)) = memory.plan(note.plan).map(|plan| plan.goal) else {
        return;
    };
    let barred = &mut memory.campaigns.barred;
    barred.retain(|&(id, until)| id != city && until > turn);
    barred.push((city, turn + BAR_TURNS));
    let excess = barred.len().saturating_sub(MAX_SEEN_CITIES);
    barred.drain(..excess);
}

/// Closes a campaign; its units go back to the reserve, which walks them to
/// the nearest city (E6's fall-back). Wave 10: an amphibious campaign's
/// fleet first brings home the units that need it (`naval::review`).
pub(super) fn end_campaign(memory: &mut Memory, plan: PlanId, turn: u32) {
    let units = memory.plan(plan).map(|plan| plan.units.clone());
    memory.close_plan(plan);
    for &unit in units.iter().flatten() {
        memory.assign(unit, Role::Reserve, None);
    }
    naval::campaign_ended(memory, plan, &units.unwrap_or_default(), turn);
    memory.campaigns.notes.retain(|note| note.plan != plan);
    // A finished campaign is a strategy review trigger (E6).
    memory.review_due = true;
}

/// E6 for one running campaign, and its phase.
fn judge(view: &SeatView<'_>, memory: &Memory, note: &CampaignNote) -> Outcome {
    let Some(plan) = memory.plan(note.plan) else {
        return Outcome::End("campaign_dissolved", "no plan".into());
    };
    let Goal::City(target) = plan.goal else {
        return Outcome::End("campaign_ended", "no target".into());
    };
    let rival = usize::from(note.rival);
    let Some(city) = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
    else {
        return Outcome::End("campaign_ended", "target gone".into());
    };
    if city.owner == view.seat() {
        return Outcome::End(
            "campaign_captured",
            format!("took city {} of {rival}", target.get()),
        );
    }
    if city.owner != rival {
        return Outcome::End("campaign_ended", "target changed hands".into());
    }
    if !at_war_with(view, rival) {
        return Outcome::End("campaign_ended", format!("peace with {rival}"));
    }
    if view.campaign_turn() >= plan.expiry {
        return Outcome::End("campaign_expired", format!("expiry {}", plan.expiry.get()));
    }
    let units = view.units();
    let members: Vec<&OwnUnit> = units
        .iter()
        .filter(|unit| plan.units.contains(&unit.id))
        .collect();
    let present: Vec<&OwnUnit> = members
        .iter()
        .copied()
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|job| job.status != Status::Healing)
        })
        .collect();
    let committed = f64::from(note.committed) / 100.0;
    // Wave 7A: units lost count, hit points do not: a wounded member heals
    // (E19) and rejoins, and bombarded stacks used to abort on their way
    // with every unit alive.
    let strength: f64 = members.iter().map(|unit| full_strength(unit)).sum();
    if committed > 0.0
        && committed - strength > memory.profile.campaign.abort_loss_share * committed
    {
        return Outcome::End(
            "campaign_aborted",
            format!("losses: strength {strength:.2} of {committed:.2}"),
        );
    }
    // Wave 11: a force worn down to one member goes home unless it is at
    // its siege (`LONE_MEMBER_ABORTS`).
    if LONE_MEMBER_ABORTS
        && members.len() == 1
        && plan.units.len() == 1
        && committed - strength > 1e-9
        && plan.phase != SIEGE
    {
        return Outcome::End("campaign_aborted", "losses: one member left".into());
    }
    let defenders = defenders_of(view, memory, &city, rival, Some(Frozen::of(note)), true);
    let attackers: Vec<Attacker<'_>> = present.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(view, &attackers, &defenders, &city, COMMITTED_FLOOR_ODDS);
    // Out of sight the K check waits for the city to be seen (wave 6A):
    // the stats estimate of a defender last seen through the game's
    // forecast is not the estimate that launched the campaign, and the
    // force's own shrinking is the losses check's to judge.
    // Wave 7A: a force short of the defenders it sees holds and is
    // reinforced (`reinforce`); it aborts only below `CAMPAIGN_HOLD_SHARE`
    // of them.
    if city.in_sight && k + 1e-9 < memory.profile.campaign.hold_share * defenders.len() as f64 {
        return Outcome::End(
            "campaign_aborted",
            format!(
                "odds: K {k:.2} of {} units ({} present) against {} {} {} defenders, size {}",
                members.len(),
                present.len(),
                defenders.len(),
                if city.in_sight { "seen" } else { "assumed" },
                defenders
                    .first()
                    .map_or("no", |defender| defender.kind().name()),
                city.size
            ),
        );
    }
    if !present.iter().any(|unit| can_take(unit.kind)) {
        return Outcome::End("campaign_aborted", "no unit left to take the city".into());
    }
    let grid = Grid::new(view);
    let target_tile = (city.x, city.y);
    // Wave 10 (E20): an amphibious campaign at sea turns back when the
    // target in sight holds more than its force can take (no reinforcement
    // can join it there), or when the seen enemy warships in reach of the
    // fleet would likely sink a ship; it sails once all are in the port and
    // marches from the landing.
    if let Some(voyage) = memory.naval.voyage(note.plan) {
        if plan.phase == SAIL && voyage.stage == naval::OUTBOUND {
            if city.in_sight && k + 1e-9 < AMPHIBIOUS_HOLD_SHARE * defenders.len() as f64 {
                return Outcome::End(
                    "campaign_aborted",
                    format!(
                        "odds at sea: K {k:.2} of {} units against {} seen defenders, size {}",
                        present.len(),
                        defenders.len(),
                        city.size
                    ),
                );
            }
            if let Some(risk) = naval::fleet_risk(view, voyage)
                && risk > FLEET_ABORT_RISK
            {
                return Outcome::End("campaign_aborted", format!("fleet: risk {risk:.2}"));
            }
        }
        let phase = match plan.phase {
            MUSTER if naval::ready_to_sail(view, voyage, &present) => SAIL,
            SAIL if voyage.stage == naval::LANDED => {
                if present
                    .iter()
                    .any(|unit| grid.distance((unit.x, unit.y), target_tile) <= 1)
                {
                    SIEGE
                } else {
                    MARCH
                }
            }
            MUSTER | SAIL => plan.phase,
            MARCH
                if present
                    .iter()
                    .any(|unit| grid.distance((unit.x, unit.y), target_tile) <= 1) =>
            {
                SIEGE
            }
            phase => phase,
        };
        return Outcome::Running(phase);
    }
    let phase = match plan.phase {
        MUSTER => {
            // Wave 7A: gathered means at the staging city (or within
            // `MARCH_GATHER_RADIUS` of it), not merely nearer the target:
            // units that waited alone in the field were picked off.
            let gathered = present
                .iter()
                .all(|unit| grid.distance((unit.x, unit.y), note.staging) <= MARCH_GATHER_RADIUS);
            if gathered || view.turn() >= note.launched + memory.profile.campaign.muster_wait {
                MARCH
            } else {
                MUSTER
            }
        }
        MARCH => {
            if present
                .iter()
                .any(|unit| grid.distance((unit.x, unit.y), target_tile) <= 1)
            {
                SIEGE
            } else {
                MARCH
            }
        }
        phase => phase,
    };
    Outcome::Running(phase)
}

/// Launches the best launchable target, or asks for the attackers the best
/// target lacks.
fn launch(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    reinforce(actor, memory);
    let view = actor.view();
    let wars: Vec<usize> = view
        .relations()
        .iter()
        .filter(|relation| relation.pact == Pact::War)
        .map(|relation| relation.rival)
        .collect();
    if wars.is_empty() {
        memory.campaigns.demand = None;
        memory.siege.demand = 0;
        naval::demand(memory, None);
        prepare(actor, memory);
        return;
    }
    memory.strike = None;
    memory.siege.strike = 0;
    if memory.campaigns.notes.len() >= MAX_CAMPAIGNS {
        return;
    }
    let units = view.units();
    let force = free_force(Grid::new(&view), memory, &units, false);
    let turn = view.turn();
    memory.campaigns.barred.retain(|&(_, until)| until > turn);
    let barred = memory.campaigns.barred.iter().map(|&(city, _)| city);
    let taken: BTreeSet<CityId> = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Campaign)
        .filter_map(|plan| match plan.goal {
            Goal::City(city) => Some(city),
            _ => None,
        })
        .chain(barred)
        .collect();
    let land = Land::new(&view);
    let mut targets: Vec<(usize, Target)> = wars
        .iter()
        .flat_map(|&rival| {
            appraise(&view, memory, &land, rival, &force, &taken)
                .into_iter()
                .map(move |target| (rival, target))
        })
        .collect();
    // Wave 10 (E20): rival cities our land does not reach, or reaches far
    // slower than the sea, as amphibious targets.
    let etas: BTreeMap<CityId, i32> = targets
        .iter()
        .map(|(_, target)| (target.city.id, target.eta))
        .collect();
    for &rival in &wars {
        let by_sea = naval::appraise(&view, memory, &land, rival, &force, &taken, &etas);
        targets.extend(by_sea.into_iter().map(|target| (rival, target)));
    }
    targets.sort_by(|a, b| {
        b.1.score
            .total_cmp(&a.1.score)
            .then(a.1.city.id.cmp(&b.1.city.id))
    });
    // Wave 10 (E20): an amphibious target's force is what its fleet
    // carries; one whose fleet cannot carry enough after all is passed over.
    let picked = targets
        .iter()
        .filter(|(_, target)| target.launchable)
        .find_map(|(rival, target)| {
            choose(&view, memory, &units, &force, &land, *rival, target)
                .map(|chosen| (*rival, target.clone(), chosen))
        });
    let Some((rival, target, chosen)) = picked else {
        // Wave 7A: the best target whose needs the cities can meet, not
        // only the best target (whose needs, past the build cap, left the
        // cities building nothing for any campaign).
        let wanted = targets.iter().find_map(|(rival, target)| {
            let units = demand(&view, memory, &force, *rival, target);
            match &target.sea {
                None => units.map(|wanted| (wanted, *rival, target)),
                // Wave 10: an amphibious target may want ships rather than
                // soldiers.
                Some(sea) => {
                    let (fresh, guns) = units.map_or((0, 0), |(_, fresh, guns)| (fresh, guns));
                    let ships = naval::ships_short(sea, fresh, guns);
                    (units.is_some() || ships).then_some((
                        (target.city.id, fresh, guns),
                        *rival,
                        target,
                    ))
                }
            }
        });
        memory.campaigns.demand = wanted
            .filter(|((_, attackers, guns), ..)| attackers + guns > 0)
            .map(|((city, attackers, _), ..)| (city, attackers));
        memory.siege.demand = wanted.map_or(0, |((_, _, guns), ..)| guns);
        naval::demand(
            memory,
            wanted.and_then(|((_, fresh, guns), _, target)| {
                target.sea.as_ref().map(|sea| (sea, fresh, guns))
            }),
        );
        if let Some(((_, wanted, guns), rival, target)) = wanted {
            actor.turn.trace(
                "campaign_demand",
                &format!(
                    "target {} of {rival}: K {:.2} of {} attackers against {} defenders, {wanted} more attackers, {guns} siege{}, turn {}",
                    target.city.id.get(),
                    target.kills,
                    force.len(),
                    target.defenders,
                    if target.sea.is_some() {
                        format!(
                            ", by sea: {} transports {} escorts",
                            memory.naval.transports, memory.naval.escorts
                        )
                    } else {
                        String::new()
                    },
                    view.turn()
                ),
            );
        }
        return;
    };
    let tile = (target.city.x, target.city.y);
    let Chosen {
        units: chosen,
        siege,
        defenders,
    } = chosen;
    let expiry = Turn::new(turn).saturating_add(TurnDuration::new(
        (target.eta.max(1) as u32)
            .saturating_mul(2)
            .saturating_add(EXPIRY_SLACK),
    ));
    let committed: f64 = chosen.iter().map(|unit| full_strength(unit)).sum();
    let chosen_ids: Vec<UnitId> = chosen.iter().map(|unit| unit.id).collect();
    let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(
        &view,
        &attackers,
        &defenders,
        &target.city,
        ASSAULT_FLOOR_ODDS,
    );
    let Some(plan) = memory.open_plan(PlanKind::Campaign, Goal::City(target.city.id), expiry)
    else {
        return;
    };
    for &unit in &chosen_ids {
        memory.assign(unit, Role::Campaign, Some(plan));
    }
    // A force already gathered marches at once (by land).
    let grid = Grid::new(&view);
    let gathered = chosen
        .iter()
        .all(|unit| grid.distance((unit.x, unit.y), target.staging) <= MARCH_GATHER_RADIUS);
    if gathered
        && target.sea.is_none()
        && let Some(open) = memory.plan_mut(plan)
    {
        open.phase = MARCH;
    }
    if let Some(sea) = &target.sea {
        naval::embark(memory, plan, sea, turn);
    }
    memory.campaigns.notes.push(CampaignNote {
        plan,
        rival: rival as u8,
        target: tile,
        staging: target.staging,
        assault: target.assault,
        launched: turn,
        committed: (committed * 100.0).round() as u32,
        defenders_est: target.defenders.min(255) as u8,
        defender: assumed_kind(&defenders).map_or(0, |kind| kind.index() as u16 + 1),
    });
    memory.campaigns.demand = None;
    memory.siege.demand = 0;
    naval::demand(memory, None);
    // Record launches whose chosen force falls short of the built-in
    // margin. The baseline might have built or assigned different units.
    if memory.profile.campaign.launch_margin < UNSEEN_MARGIN
        && k + 1e-9 < UNSEEN_MARGIN * target.defenders as f64
    {
        actor.turn.trace(
            "profile_launch",
            &format!("plan {plan} K {k:.2} defenders {}", target.defenders),
        );
    }
    // Join a launch to later unit snapshots and military.bombard events.
    let mut siege_ids = String::new();
    for gun in chosen.iter().filter(|unit| is_siege(unit.kind)) {
        siege_ids.push_str(if siege_ids.is_empty() {
            " siege_ids "
        } else {
            ","
        });
        siege_ids.push_str(&gun.id.get().to_string());
    }
    actor.turn.trace(
        "campaign_launched",
        &format!(
            "plan {plan} target {} of {rival} at ({}, {}) value {:.0} score {:.1} eta {} expiry {} units {} bombard {}{siege_ids} K {k:.2} defenders {} {} {} size {} turn {turn} kinds {}{}",
            target.city.id.get(),
            tile.0,
            tile.1,
            target.value,
            target.score,
            target.eta,
            expiry.get(),
            chosen_ids.len() - siege,
            siege,
            target.defenders,
            if target.city.in_sight { "seen" } else { "assumed" },
            defenders.first().map_or("no", |defender| defender.kind().name()),
            target.city.size,
            kinds_of(&chosen),
            target.sea.as_ref().map_or(String::new(), |sea| format!(
                " by sea from ({}, {}) landing ({}, {}) transports {} escorts {} voyage {} risk {:.2}",
                sea.port.0,
                sea.port.1,
                sea.landing.0,
                sea.landing.1,
                sea.transports.len(),
                sea.escorts.len(),
                sea.voyage,
                sea.risk
            )),
        ),
    );
}

/// The force chosen for a launch.
struct Chosen<'u> {
    units: Vec<&'u OwnUnit>,
    /// Siege units among them.
    siege: usize,
    /// The target's defenders, best first.
    defenders: Vec<Defender>,
}

/// The force to launch on `target`: every siege unit in the reserve when
/// the city can be bombarded (E18: they bombard first), then the attackers
/// best against the defenders until K clears the margin with one kill to
/// spare, and an escort for the siege units. An attacker below
/// `ASSAULT_FLOOR_ODDS` against the first defender adds nothing and stays
/// home (wave 6A: it holds a city as well as anything). Wave 10: for an
/// amphibious target, only units on the port's land, and at most what its
/// fleet carries (`naval::fit`); `None` when that is not enough.
fn choose<'u>(
    view: &SeatView<'_>,
    memory: &Memory,
    units: &'u [OwnUnit],
    force: &[&'u OwnUnit],
    land: &Land,
    rival: usize,
    target: &Target,
) -> Option<Chosen<'u>> {
    let force: Vec<&OwnUnit> = match &target.sea {
        Some(sea) => {
            let home = land.component(sea.port);
            force
                .iter()
                .copied()
                .filter(|unit| land.component((unit.x, unit.y)) == home)
                .collect()
        }
        None => force.to_vec(),
    };
    let trust_empty = target.eta <= TRUST_EMPTY_ETA;
    let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
    let mut chosen: Vec<&OwnUnit> = force
        .iter()
        .copied()
        .filter(|unit| is_siege(unit.kind))
        .collect();
    let siege = chosen.len();
    let softening = {
        let guns: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
        bombardment(view, &guns, &defenders, &target.city)
    };
    let removed = &softening.removed;
    // Wave 7A: only real attackers (stronger in attack than in defence)
    // are chosen for the kills; a defender may come along as an escort.
    let mut ranked: Vec<&OwnUnit> = force
        .iter()
        .copied()
        .filter(|unit| is_strike_kind(unit.kind))
        .collect();
    let first = defenders.first().cloned();
    // With siege units to bring the Walls down, an attacker is judged
    // against the defender behind fallen Walls, softened by the shots
    // that land once they fall.
    let walls_fall = siege > 0 && walls_take_shots(&target.city);
    let of = |unit: &OwnUnit| {
        first.as_ref().map_or(1.0, |defender| {
            let removed = removed.first().copied().unwrap_or(0.0);
            if walls_fall {
                let terms = fight(view, Attacker::Own(unit), defender, &target.city, false);
                let down = softening.walls_down.max(f64::EPSILON);
                p_win_softened(
                    terms.attack,
                    terms.defence,
                    terms.attacker_hp,
                    defender.hp(),
                    (removed / down).min(f64::from(defender.hp())),
                )
            } else {
                chance(view, Attacker::Own(unit), defender, &target.city, removed)
            }
        })
    };
    ranked.sort_by(|a, b| of(b).total_cmp(&of(a)).then(a.id.cmp(&b.id)));
    ranked.retain(|unit| of(unit) >= ASSAULT_FLOOR_ODDS);
    let wanted = memory.profile.campaign.launch_margin * defenders.len() as f64 + 1.0;
    for unit in ranked {
        chosen.push(unit);
        let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
        if kills(
            view,
            &attackers,
            &defenders,
            &target.city,
            ASSAULT_FLOOR_ODDS,
        ) >= wanted
            && chosen.iter().any(|unit| can_take(unit.kind))
        {
            break;
        }
    }
    if siege > 0
        && let Some(guard) = escort_from_reserve(memory, units, &chosen)
    {
        chosen.push(guard);
    }
    let Some(sea) = &target.sea else {
        return Some(Chosen {
            units: chosen,
            siege,
            defenders,
        });
    };
    let chosen = naval::fit(view, sea, chosen);
    let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(
        view,
        &attackers,
        &defenders,
        &target.city,
        ASSAULT_FLOOR_ODDS,
    );
    let enough = k + 1e-9 >= memory.profile.campaign.launch_margin * defenders.len() as f64
        && chosen.iter().any(|unit| can_take(unit.kind));
    enough.then(|| Chosen {
        siege: chosen.iter().filter(|unit| is_siege(unit.kind)).count(),
        units: chosen,
        defenders,
    })
}

/// The units' kinds with their counts, for a trace: `Archer:3,Spearman:1`.
pub(super) fn kinds_of(units: &[&OwnUnit]) -> String {
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for unit in units {
        let name = unit.kind.name();
        match counts.iter_mut().find(|(known, _)| *known == name) {
            Some((_, count)) => *count += 1,
            None => counts.push((name, 1)),
        }
    }
    counts
        .iter()
        .map(|(name, count)| format!("{}:{count}", name.replace(' ', "_")))
        .collect::<Vec<_>>()
        .join(",")
}
