//! Sonata, the computer player of
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, registered as
//! `AgentId(2)`. `AgentId(3)` runs the same tactical player with the
//! strategic director. The seat id selects the policy even before its
//! first turn or when a save has no notes.
//!
//! Steps 2 and 3 of the design's order of work: three layers wired through
//! [`SeatAgent::take_turn`], saved memory, every military unit assigned, the
//! combat-odds functions, and the economy (E3 sites, E8 posture, E9
//! buildings, E10 government, E15 rates, E16 research, E17 exploration).
//!
//! - [`strategy`]: posture, research and government, at a review every
//!   `REVIEW_TURNS` or early on a trigger.
//! - [`plans`]: settling, garrisons, exploration (campaigns later), each
//!   with an expiry; every military unit's job; what cities build.
//! - [`tactics`]: concrete commands unit by unit.
//! - [`economy`]: rates, entertainers and the treasury every turn (E15);
//!   [`builds`]: what buildings are worth (E9); [`research`]: E16;
//!   [`explore`]: E17; [`sites`]: E3.
//! - [`diplomacy`]: deals answered and proposed (E11); [`war`]: war and
//!   peace (E13); [`rivals`]: strength (E8), attitude (E12) and trait
//!   expectations (E14).
//! - [`memory`]: the saved state; [`odds`]: E1 and E5.
//!
//! Off-turn prompts go to the same layers: production to the plans,
//! research and government to the strategy, deals to diplomacy.

mod air;
mod audit;
mod builds;
mod campaigns;
mod civilization;
mod constants;
mod defense;
mod diplomacy;
mod director;
mod economy;
mod explore;
mod geometry;
mod heal;
mod memory;
mod naval;
pub mod odds;
mod plans;
mod profile;
mod relief;
mod research;
mod resources;
mod rivals;
mod sites;
mod strategy;
mod tactics;
mod victory;
mod war;
mod wartime;

pub use memory::TurnStats;
pub use plans::Fault;

use civcraft_sim::agent_api::{
    AgentMemory, Building, CaptureResponse, Command, Pending, Production, Prompt, SeatAgent,
    SeatTurn, SeatView, UnitId,
};
use memory::Memory;
use plans::Survey;
use std::collections::BTreeSet;

pub(crate) struct Sonata<const DIRECTED: bool>;

/// The seat's turn, with every command counted.
pub(crate) struct Actor<'t, 'a> {
    turn: &'t mut SeatTurn<'a>,
    commands: u32,
    refused: u32,
}

impl<'a> Actor<'_, 'a> {
    pub(crate) fn view(&self) -> SeatView<'_> {
        self.turn.view()
    }

    /// Applies the command; true when it was accepted.
    pub(crate) fn apply(&mut self, command: Command) -> bool {
        self.commands += 1;
        let applied = self.turn.apply(command);
        self.refused += u32::from(!applied);
        applied
    }
}

impl<const DIRECTED: bool> SeatAgent for Sonata<DIRECTED> {
    fn configure_profile(
        &self,
        memory: &mut AgentMemory,
        source: Option<&str>,
    ) -> Result<Option<serde_json::Value>, String> {
        let mut notes = if memory.is_empty() {
            Memory::default()
        } else {
            Memory::decode(memory).ok_or("could not restore Sonata memory and policy")?
        };
        if let Some(source) = source {
            notes.profile = profile::Profile::parse(source)?;
        }
        if source.is_some() || notes.director.enabled != DIRECTED {
            notes.director.enabled = DIRECTED;
            *memory = notes.encode();
        }
        Ok(Some(notes.profile.report()))
    }

    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        let (living, now) = {
            let view = turn.view();
            let living: BTreeSet<UnitId> = view.units().iter().map(|unit| unit.id).collect();
            (living, view.turn())
        };
        let (mut memory, dropped) = Memory::load(turn.memory(), now, &living);
        memory.director.enabled = DIRECTED;
        // Wave 13: our cities' age, size and citizens paid (E9).
        plans::note_cities(&turn.view(), &mut memory);
        let mut actor = Actor {
            turn,
            commands: 0,
            refused: 0,
        };
        // What each rival did and how we feel about it (E8, E12), before the
        // review: a war declared on us calls one at once (E13).
        let observed = rivals::observe(&actor.view(), &mut memory);
        for &(rival, forced) in &observed.war_on_us {
            memory.review_due = true;
            actor.turn.trace(
                "war_declared_on_us",
                &format!("by {rival}{}", if forced { " (forced)" } else { "" }),
            );
        }
        for &rival in &observed.peace_with {
            actor.turn.trace("peace_made", &format!("with {rival}"));
        }
        // Observe the economy before strategy review. Record reservations
        // before assignments and campaign membership can change.
        economy::observe(&actor.view(), &mut memory);
        let last_goal = memory.director.foreign.plan().goal;
        let last_rival = memory.director.rival;
        memory.victory = victory::observe(&mut actor, &mut memory);
        if DIRECTED && (last_goal != memory.victory.goal || last_rival != memory.director.rival) {
            memory.review_due = true;
        }
        if memory.profile.planning.wartime {
            wartime::observe(&actor.view(), &mut memory);
        }
        if DIRECTED {
            campaigns::observe_fronts(&actor.view(), &mut memory);
            director::review(&mut actor, &mut memory);
            naval::operations::observe(&actor.view(), &mut memory);
            if victory::launch(&mut actor, &memory) {
                finish(actor, memory);
                return;
            }
        }
        let reservations = audit::strategy::reservations(&memory);
        strategy::review(&mut actor, &mut memory, dropped);
        settle_pending(&mut actor, &memory);
        // Price the advance actually selected, including a free advance
        // or trade that just changed the remaining path.
        strategy::choose_research(&mut actor, &memory);
        economy::manage(&mut actor, &mut memory);
        let survey = Survey::new(&actor.view(), &memory);
        let adjusted = survey
            .threats
            .iter()
            .filter(|t| t.adjusted_garrison)
            .count();
        if adjusted > 0 {
            let policy = memory.profile.defense;
            actor.turn.trace(
                "profile_garrison",
                &format!(
                    "cities {adjusted} calm {} menaced_extra {} warned_extra {}",
                    policy.calm_exposed_garrison,
                    policy.front_menaced_extra,
                    policy.front_warned_extra
                ),
            );
        }
        plans::organise(&actor.view(), &mut memory, &survey);
        let survey = if memory.profile.planning.timely_relief
            && survey.threats.iter().any(|t| t.war_arrival.is_some())
        {
            relief::dispatch(&mut actor, &mut memory, &survey);
            // Moves can reveal attackers and change which defenders are local.
            Survey::new(&actor.view(), &memory)
        } else {
            survey
        };
        if memory.profile.planning.wartime {
            wartime::assess(&mut actor, &mut memory, &survey);
        }
        // E18: aircraft fly before the campaigns are judged, so recon
        // reaches the launch and strikes land before the assault.
        air::fly(&mut actor, &mut memory, &survey);
        campaigns::review(&mut actor, &mut memory);
        naval::review(&mut actor, &mut memory, &survey);
        audit::strategy::report(&mut actor, &memory, reservations);
        choose_production(&mut actor, &memory);
        defense::prepare_front(&mut actor, &memory, &survey);
        defense::respond(&mut actor, &memory, &survey);
        defense::hurry_walls(&mut actor, &memory, &survey);
        defense::upgrade_defenders(&mut actor, &memory, &survey);
        defense::counterattack(&mut actor, &survey, &memory);
        tactics::run(&mut actor, &mut memory);
        defense::retire_outdated(&mut actor, &memory, &survey);
        // Jobs can end during the turn (an explorer with nowhere left to
        // go): give the units new ones before the turn ends.
        let survey = Survey::new(&actor.view(), &memory);
        plans::assign_military(&mut memory, &survey, None);
        settle_pending(&mut actor, &memory);
        for (kind, goal) in &memory.refused_plans {
            actor
                .turn
                .trace("plan_capacity", &format!("kind {kind:?} goal {goal:?}"));
        }
        // E17's log for the harness.
        let news = explore::milestones(&actor.view(), memory.economy.explore_log);
        for (bit, kind) in [
            (1, "explore_first_rival_met"),
            (2, "explore_first_coast_seen"),
            (4, "explore_first_hut_seen"),
        ] {
            if news & bit != 0 {
                actor
                    .turn
                    .trace(kind, &format!("turn {}", actor.view().turn()));
            }
        }
        memory.economy.explore_log |= news;
        // Wave 11: E7's seen threats and the answer to each, for the harness.
        audit::threats(&mut actor, &memory, &survey);
        audit::released(&mut actor, &mut memory);
        // Report our own faults to the harness (spec, "Faults designed out").
        for fault in plans::faults(&actor.view(), &memory) {
            match fault {
                Fault::Unassigned(unit) => actor
                    .turn
                    .trace("fault_unassigned_unit", &format!("unit {unit:?}")),
                Fault::PlanExpired { plan, expiry } => actor.turn.trace(
                    "fault_plan_expired",
                    &format!("plan {plan} expired on turn {expiry}"),
                ),
            }
        }
        finish(actor, memory);
    }

    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command {
        let mut notes = Memory::read(memory);
        notes.director.enabled = DIRECTED;
        if DIRECTED {
            notes.victory = notes.director.foreign.plan();
        }
        match prompt {
            Prompt::ChooseProduction { city } => {
                let survey = Survey::new(view, &notes);
                let production = survey.cities.iter().find(|own| own.id == *city).map_or(
                    Production::Building(Building::COINAGE),
                    |own| {
                        let (pick, role, reserve) =
                            plans::production_request(view, &notes, &survey, own);
                        view.report_production(&plans::decision(
                            &notes, &survey, own, pick, role, reserve,
                        ));
                        pick
                    },
                );
                Command::Produce(*city, production)
            }
            Prompt::ChooseResearch => Command::Research(
                strategy::research_pick(view, &notes).unwrap_or_else(|| view.researching()),
            ),
            Prompt::ChooseGovernment => {
                let government = strategy::after_overthrow(view, &mut notes);
                *memory = notes.encode();
                Command::Government(government)
            }
            Prompt::DealOffered { from, offer } => {
                diplomacy::answer_deal(view, &notes, *from, offer)
            }
            Prompt::CaptureCity { .. } => Command::answer_capture(CaptureResponse::Keep),
            Prompt::FreeAdvance => Command::ChooseFreeAdvance(
                strategy::pending_free_advance(view, &notes).unwrap_or_else(|| view.researching()),
            ),
            Prompt::HoldElection => {
                Command::HoldElection(DIRECTED && victory::hold_election(view, &notes))
            }
            Prompt::Vote { candidates } => {
                Command::Vote(candidates.contains(&view.seat()).then_some(view.seat()))
            }
            // A prompt added later takes its neutral default.
            _ => Command::Vote(None),
        }
    }
}

fn finish(actor: Actor<'_, '_>, mut memory: Memory) {
    memory.stats = TurnStats {
        commands: actor.commands,
        refused: actor.refused,
        refused_total: memory.stats.refused_total.saturating_add(actor.refused),
    };
    *actor.turn.memory() = memory.encode();
}

/// Keeps captured cities and takes a waiting free advance.
fn settle_pending(actor: &mut Actor<'_, '_>, memory: &Memory) {
    for pending in actor.view().pending() {
        match pending {
            Pending::Capture(_) => {
                actor.apply(Command::answer_capture(CaptureResponse::Keep));
            }
            Pending::FreeAdvance(choices) => {
                let choice = strategy::free_advance(&actor.view(), memory, &choices);
                if let Some(tech) = choice {
                    actor.apply(Command::ChooseFreeAdvance(tech));
                }
            }
        }
    }
}

/// Reconsider Coinage, an illegal build, or a missing defender. The
/// government budget policy also checks new queues for surplus defenders
/// while saving for a revolution. Otherwise preserve progress until the
/// production prompt chooses the next build.
fn choose_production(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let mut survey = Survey::new(&actor.view(), memory);
    actor
        .turn
        .trace("investment_budget", &survey.financial_report());
    let support = survey.support_report(&actor.view(), memory);
    actor.turn.trace("support_budget", &support);
    if memory.director.enabled {
        actor.turn.trace("city_roles", &survey.allocation_report());
        if let Some(report) = survey.delivery_report(memory) {
            actor.turn.trace("muster", &report);
        }
    }
    // One bounded trace per seat, even for a large empire.
    let mut decisions = std::collections::BTreeMap::new();
    let demand = memory.campaigns.demand;
    for place in survey.production_order(memory) {
        let city = &survey.cities[place];
        let current = city.production;
        let defending = matches!(current, Production::Unit(kind) if plans::is_land_military(kind));
        let reconsider = current == Production::Building(Building::COINAGE)
            || !city.build_choices.contains(&current)
            || plans::surplus_before_revolt(memory, &survey, city)
            || (memory.director.enabled && survey.redeploy(memory, city));
        let urgent = !defending && plans::unguarded(&survey, city);
        if !reconsider && !urgent {
            if demand.is_some() {
                *decisions.entry("committed").or_insert(0usize) += 1;
            }
            // A bombed city turns to counter-air now (wave 8B).
            if let Some(production) = air::bombed_switch(&survey, city) {
                let id = city.id;
                if actor.apply(Command::Produce(id, production)) {
                    survey.cities[place].production = production;
                }
            }
            continue;
        }
        let (production, role, reserve) =
            plans::production_request(&actor.view(), memory, &survey, city);
        actor.turn.trace(
            "production_review",
            &plans::decision(memory, &survey, city, production, role, reserve),
        );
        if demand.is_some() {
            let reason = plans::production_reason(memory, &survey, city, production);
            *decisions.entry(reason).or_default() += 1;
        }
        let defender =
            matches!(production, Production::Unit(kind) if plans::is_land_military(kind));
        if production == current || (!reconsider && !defender) {
            continue;
        }
        let id = city.id;
        if actor.apply(Command::Produce(id, production)) {
            if let Some(detail) = survey.strike_trace(city, production) {
                actor.turn.trace("strike_choice", &detail);
            }
            survey.cities[place].production = production;
        }
    }
    if let Some((target, wanted)) = demand {
        let counts = decisions
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" ");
        actor.turn.trace(
            "campaign_production",
            &format!(
                "target={} wanted={wanted} siege_wanted={} spare={} room={} {counts}",
                target.get(),
                memory.siege.demand,
                survey.spare_gold,
                survey.campaign_room
            ),
        );
    }
    // Wave 11: a Settler under way while expanding.
    if let Some((city, production)) = plans::settler_switch(memory, &survey) {
        actor.apply(Command::Produce(city, production));
    }
}

/// The faults Sonata's own rules forbid at the end of its turn (an
/// unassigned military unit, a plan past its expiry), read from the seat's
/// view and saved memory, for the harness to report.
pub fn faults(view: &SeatView<'_>, memory: &[u8]) -> Vec<Fault> {
    plans::faults(view, &Memory::read(memory))
}

/// The commands sent and refused in the seat's last turn, read from its
/// saved memory; `None` when the memory is not Sonata's.
pub fn turn_stats(memory: &[u8]) -> Option<TurnStats> {
    Memory::decode(memory).map(|memory| memory.stats)
}
