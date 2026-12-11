# Pluggable computer players ("brains")

Status: **plan, not started** (written 2026-12-11 against `main` at `33ce77d6`).

## Goal

Let a different decision-making implementation (a *brain*) run a seat, beside the
current AI, in the same game. Today every computer seat runs the one AI in
`crates/civcraft-sim/src/sim/agents/`. After this work:

- the current AI is one brain among several (`Classic`) and plays exactly as it does now;
- a second brain, `Scripted` (a simple, predictable bot), can run any campaign seat;
- headless runs and scenarios can pick a brain per seat;
- adding a third brain (an experimental strategy, an external or networked player)
  means writing one new implementation, not editing core rules.

## Non-goals

- **No `civcraft-ai` crate.** [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md) measured the
  split and skipped it (step 6: no compile-time payoff for most edits). This plan stays
  inside `civcraft-sim`. It does make a later split cheaper, because the seam it builds is
  the "hook trait" that step 6 says a split would need.
- **No change to how the classic AI plays.** Every phase before phase 6 must leave
  headless reports and save bytes identical (see "Acceptance").
- **Barbarians stay on the classic AI.** They are not a campaign seat.
- **No desktop UI** for choosing brains. The other session owns `src/client/`; that comes
  later, after this lands.
- **Automation for human units** (auto-explore, auto-work, the city governor) keeps using
  the classic AI code whatever brain is in charge. It is a service for people, not a
  seat's brain.

## Precedent: Freeciv's AI types

Freeciv, our gameplay authority, has the same design. `common/ai.h` (pinned under
[`reference/freeciv`](../reference/freeciv)) defines `struct ai_type`, a table of
callbacks, and ships several implementations: `ai/classic`, `ai/tex` (threaded),
`ai/stub` (does nothing). Each player names its AI type, and the server calls through the
table (`CALL_PLR_AI_FUNC`). The callbacks we already mirror by name:

| Freeciv callback | CivCraft today |
| --- | --- |
| `phase_begin` / `first_activities` | `agents::turn::plan_player` |
| `last_activities` | `agents::turn::run_last_activities` |
| `settler_run` / auto workers | `agents::turn::run_worker_phase` |
| `choose_building` | `choose_ai_production_mut` (called from `urban/cities*.rs`) |
| `gov_value` | `choose_ai_government` / `government_goals` |
| `treaty_evaluate` / `treaty_accepted` / `diplomacy_actions` | AI branches inside `politics/diplomacy/*` |
| `unit_created` / `unit_lost` / `unit_got` | `register_new_ai_ferry`, `forget_ai_guard_unit`, `refresh_ai_ferries` / `refresh_ai_guards` |
| `city_got` / `city_lost` | `refresh_city_advice`, AI guard and ferry refreshes |
| `player_save` / `player_load` | `SavedAi` in `io/save/schema.rs` |

Use the Freeciv names in comments where a hook matches one; AGENTS.md asks for Freeciv
provenance on ported behavior.

## Where the AI is wired in today

Measured at `33ce77d6`:

- **Size.** `sim/agents/` is about 30.6k lines of the sim's 127.8k.
- **State.** `Simulation.ai: agents::ai::AiState` (`sim.rs:344`), holding `memory`
  (`AiMemory`: plans, targets, diplomatic memory, ferries, guards), `planning` caches,
  `advisor_cache`, `hunter_targets` and `previous_naval_positions`. Saved through `SavedAi`
  and part of `SavedWorld` in `io/save/schema.rs`. The per-city AI memo is saved with
  each city as `SavedCityAdvice` (`io/save/city_record.rs`).
- **Who controls a seat.** `Player.control: ControlMode { Human, Ai, Inert }`
  (`state/model/entities.rs:518`), read only through `state/seats.rs`
  (`is_ai_controlled`, `is_human_controlled`, `is_viewer`).
- **Turn entry points.** Eight functions in `agents/turn.rs` (`share_threat_routes`,
  `run_automated_unit`, `run_worker_phase`, `run_last_activities`, `forget_free_bulbs`,
  `prune_player_units`, `plan_player`, `record_unit_positions`), called from `turn.rs`
  and `commands.rs`. This seam is already narrow.
- **`is_ai_controlled(owner)`** has 104 non-test call sites in 45 files. Some ask "does a
  computer decide here?" (a rule, such as difficulty handicaps or AI-only anarchy); others
  ask "should the classic AI code run?". Today both mean the same thing. With two brains
  they don't.
- **Core reaching into the AI.** 36 non-agent, non-test files read or write `self.ai.*`
  (the largest: `urban/settlement.rs` 21, `io/save/schema.rs` 15,
  `unit/unit_lifecycle.rs` 12, `urban/buildings.rs` 6, `science/military_research.rs` 6).
  Core also calls about 90 AI-defined `Simulation` methods by name. These fall into four
  groups:
  1. **Turn hooks** (the eight above). Already a seam.
  2. **Decisions core asks for mid-rule**: `choose_ai_production_mut` and
     `refresh_city_advice` (city production and capture), `switch_commitment`,
     `choose_ai_government`, `government_goals`, `government_available`,
     `refresh_government_advisor`, `run_religion_ai`, `advance_ai_war_plans_for`,
     `ai_war_countdown`, `diplomatic_funding_target` and `diplomatic_funding_shortfall`,
     `strategic_priorities`, `diplomatic_technology_value`, `advisor_tech_want`,
     `ai_space_threat`, `ai_space_race_leader`, `ai_military_rampage`.
  3. **Bookkeeping on world events**: ferry and guard registration and release on unit
     creation, loss, capture and movement (`register_new_ai_ferry`, `release_ai_ferry`,
     `assign_ai_ferry`, `forget_ai_guard_unit`, `refresh_ai_ferries`, `refresh_ai_guards`,
     `ai_guard_follow_step`, `ai_guard_allows_step`, `ai_guard_prepare_ferry`,
     `validate_ai_guards`, `is_ai_ferry`, `ferry_boss`).
  4. **Shared memo caches** that core code fills and reads through the AI's
     `advisor_cache` (`remember_pf_action`, `remember_zone_control`,
     `remember_tile_yield`, `remember_sight_layers`, `remember_settlement_*`,
     `remember_virtual_city_*`, `remember_research_path_cost`, `remember_counter_*`,
     `remember_connected_resources`). These are caches of core computations that happen to
     live in `AiState`; they are not decisions.

  To list them again: collect every `fn` name defined under `sim/agents/`, drop names
  also defined outside it, and grep non-agent, non-test files for `.name(` or `::name(`.
  Ignore generic names such as `collect`, `entry`, `get_or_init` and `active`.

The layering test (`layering_tests.rs`) checks `use` paths, not method calls on
`Simulation`, so it does not see groups 2–4. That is the "coupling through `Simulation`"
remainder recorded in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md)
(follow-up 6) and in `SIM_SPLIT_PLAN.md` "Step 5 results".

## Design

### 1. Brain identity is part of the seat

Extend `ControlMode` by **appending** a variant. Bincode writes an enum as its variant
index, so appending keeps every existing save byte-identical (`Human` = 0, `Ai` = 1,
`Inert` = 2 are unchanged):

```rust
pub enum ControlMode {
    Human,
    /// The classic computer player (`BrainKind::Classic`). Kept as its own
    /// variant so saves written before brains existed load unchanged.
    Ai,
    Inert,
    /// A computer player other than the classic one.
    Brain(BrainKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum BrainKind {
    /// The current AI in `sim/agents/`. Stored as `ControlMode::Ai`, never as
    /// `ControlMode::Brain(Classic)`.
    Classic,
    Scripted,
}
```

`ControlMode::Brain(BrainKind::Classic)` must not exist; classic is always `Ai`. Give
`ControlMode` a constructor, `ControlMode::computer(kind)`, that maps `Classic` to `Ai`, and
debug-assert where a seat's control is set. If you would rather have
`Computer(BrainKind)` with no separate `Ai`, do that at the next save-version bump,
together with the dead save slots already waiting for one.

### 2. Two seat predicates instead of one

In `state/seats.rs`:

- `is_computer_controlled(owner)`: any computer brain decides (`Ai` or `Brain(_)`). Use it
  for **rules** that apply to computer players: difficulty handicaps, AI-only anarchy and
  other "the AI cheats or differs" rules, and "a person is not here, so do not prompt".
- `brain_kind(owner) -> Option<BrainKind>`, with `BrainKind::Classic` returned for `Ai`. Use
  it to decide **which code runs**.
- `is_ai_controlled` goes away. Each of its 104 callers becomes one of the two. Inside
  `agents/`, "run classic code" is almost always right. In core (`politics/`, `military/`,
  `mobility/`, `urban/`, `finance/`, `environment/`, `science/`), read each site.

### 3. The `Brain` trait and its table

Put the trait in a new state-layer module, `sim/state/brains.rs`, so that every layer may
name it:

```rust
/// One computer player's decision code (Freeciv `struct ai_type`, common/ai.h).
/// Brains hold no state of their own: what they remember lives in `Simulation`
/// (the classic brain's in `AiState`) so it clones and saves with the game.
pub(in crate::sim) trait Brain: Sync {
    fn kind(&self) -> BrainKind;

    // Turn hooks: the classic brain forwards to `agents::turn`.
    /// Freeciv `phase_begin` / `first_activities`. True when planning ran.
    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool;
    /// Freeciv `last_activities`: government, rates, city management, research.
    fn last_activities(&self, sim: &mut Simulation, owner: usize);

    // Decisions core asks for mid-rule (Freeciv `choose_building`, `gov_value`, ...).
    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production;
    fn choose_government(&self, sim: &mut Simulation, owner: usize);
    // ... one method per group-2 decision, added in phase 3.

    // Event notifications (Freeciv `unit_created`, `unit_lost`, `city_got`, ...).
    // Default: do nothing.
    fn unit_created(&self, _sim: &mut Simulation, _unit: UnitId) {}
    fn unit_lost(&self, _sim: &mut Simulation, _unit: UnitId) {}
    // ...
}
```

Dispatch through a static table, not generics and not a stored `Box<dyn>`:

- `Simulation` is `Clone` and is cloned for what-if previews, so `Box<dyn Brain>` would need
  a clone shim for no gain. Brains are stateless, so `&'static dyn Brain` is enough.
- Core may not name `agents/` (`layering_tests.rs` `ORDER`). So the table that maps
  `BrainKind` to an implementation is defined at the root (`sim.rs` or a root module
  `sim/brains.rs`, which may depend on everything) and **stored** on `Simulation` as
  `brains: &'static BrainTable`. It is set by the constructor, is not saved, and is rebuilt
  on load. Core then calls `self.brain(owner)` (a `state/brains.rs` method that reads the
  table) without naming `agents/`. This is the injection that `SIM_SPLIT_PLAN.md` step 6(b)
  describes, so a later crate split would only move files.
- `self.brain(owner)` returns `Option<&'static dyn Brain>`: `None` for human and inert
  seats.

The classic brain lives in `agents/classic_brain.rs`. Each method forwards to today's
function, with no logic of its own. The scripted brain lives in `agents/scripted/` (it is AI
code, and may reuse rule queries, but must not read or write `sim.ai`; see phase 6).

### 4. Turn order is gameplay, so it stays in `turn.rs`

`turn.rs` keeps the order of every call; only the callee changes. Two hooks stay
**outside** the brain because they serve every seat:

- `run_worker_phase` runs for every live civilization, including humans, because it moves
  human auto-workers. Keep calling it for every seat. Inside it, run AI worker planning
  only for classic seats; the scripted brain moves its own workers in `plan_turn`.
- `run_automated_unit`, `share_threat_routes`, `forget_free_bulbs`, `prune_player_units`
  and `record_unit_positions` are classic bookkeeping or human automation. Keep them as
  they are.

### 5. State and saves

- `AiState` stays where it is and keeps meaning "the classic brain's memory". A scripted
  seat simply has no entries in it. Phase 4 checks that core reads of `ai.memory` for a
  non-classic seat are harmless.
- `Scripted` starts out stateless. If a later brain needs memory, give it a field on
  `Simulation` such as `brain_state: BTreeMap<usize, BrainState>`. That changes the save
  layout, so it needs a save-version bump.
- Group 4 (the shared memo caches) is core data parked in `AiState`. Moving it to the core
  query caches ([`SIMULATION_STATE.md`](SIMULATION_STATE.md)) is right but **not needed**
  for brains. Leave it for the crate-split work, and note the choice in the review doc.

## Phases

Do the phases in order. Each phase is one or more commits on its own branch, merged to
`main` after its acceptance passes. Phases 0–5 change no behavior.

**0. Baseline.** On a clean `main`, build the release `headless_sim`
(`--no-default-features --features scenarios`), run
`scripts/split-baseline.sh generate DIR`, and keep `DIR` outside the repo. Note the golden
save test's bytes and hash (`io/save/tests.rs`).

**1. `BrainKind`, `ControlMode::Brain`, the trait and the table, plus the classic brain
wrapping the turn hooks.** `turn.rs` calls `self.brain(owner).plan_turn(...)` and
`.last_activities(...)` where it now calls `ai_turn::plan_player` and
`ai_turn::run_last_activities` for civilizations (barbarians keep the direct call). No
`Brain(_)` seat exists yet, so nothing else changes. Add a unit test that an `Ai` seat
gets the classic brain and that human and inert seats get none.

**2. Split `is_ai_controlled`.** Classify all 104 call sites into
`is_computer_controlled` or `brain_kind(..) == Some(Classic)`. Write the rule in the
`state/seats.rs` module docs. For any core site where the right choice isn't clear, pick
`is_computer_controlled` (rules apply to every computer player) and list the site in the
commit message for review. Behavior is unchanged, because both predicates agree while
every computer seat is classic.

**3. Route group-2 decisions through the brain.** For each decision call in core, add a
trait method, implement it in the classic brain by forwarding, and change the core call to
`self.brain(owner)`. Do the busiest first: production (`urban/cities.rs:439, 661, 668`,
`urban/cities/production.rs:257, 306, 401`), then government, religion, war plans, then
diplomacy (`politics/diplomacy/{offers,needs,attitude,pacts,clauses}.rs`,
`politics/tech_trade.rs`). Diplomacy is the hardest: the AI's side of a deal (accepting,
countering, attitude) is spread through `politics/diplomacy/`. Give the trait one
`evaluate_offer` (Freeciv `treaty_evaluate`) and one `diplomacy_actions` method rather than
mirroring each helper. Methods core calls only when the seat is classic, and that don't
make sense for other brains, stay as classic-only calls behind
`brain_kind == Some(Classic)`.

**4. Bookkeeping (group 3) and safety for non-classic seats.**
- Route the ferry and guard bookkeeping through notification methods (`unit_created`,
  `unit_lost`, `unit_got`, `city_got`, `city_lost`) whose default does nothing. The classic
  brain implements them by forwarding.
- Check every core read of `self.ai.memory.*` keyed by a seat (diplomacy attitude and
  relationship memory, war plans, settlement targets) and make sure an empty entry for a
  scripted seat means "no opinion", not a panic or a skew.
- A classic AI looking at a scripted rival must still work. It reads the world, not the
  rival's memory, but check `politics/diplomacy/relationships.rs` and `attitude.rs`.
- Add a test that sets seat 1 to `Brain(Scripted)` with a do-nothing scripted brain,
  plays 50 turns at a fixed seed without panicking, and checks that `sim.ai.memory` holds
  no entries keyed by seat 1.

**5. Selection.**
- Headless: `--seat-brain N=scripted` (repeatable) on `headless_sim`. Record it in the run
  report so reports from mixed games say which brain played which seat.
- Scenarios: an optional `brains` field on scenario definitions (`crates/civcraft-scenarios`).
- Saves: the seat's `ControlMode` already round-trips. Add a save round-trip test with a
  scripted seat.

**6. The scripted brain** (the first change in behavior, and only for seats that opt in).
Keep it small and predictable; its job is to be a fixed, readable opponent for tests and
comparisons, not a good player:
- Production: a fixed priority list (Settlers while under a city target, a defender when
  the city has none, then Warriors and Spearmen, Temple, Granary, Library, then Coinage).
- Research: the cheapest available tech.
- Government: switch to the best one it knows, in a fixed order.
- Units: settlers found a city at the nearest legal site; military units fortify in the
  nearest own city; workers use the shared auto-work service.
- Diplomacy: refuse every offer and never propose one.
- Randomness: none. It must not draw from the game's random streams, so that adding a
  scripted seat doesn't shift any classic seat's dice beyond the effects of its own moves.
  Add a test that a scripted seat's turn leaves the RNG state unchanged.
- Enforce "no `sim.ai`" with a source scan like `agents/boundary_tests.rs`: files under
  `agents/scripted/` must not mention `.ai.`.

**7. Documentation.** Add a "Computer players" section to AGENTS.md: what a brain is, the
two seat predicates, and that classic stays the default. Add this file to
`docs/README.md` (move it under "Completed plans" when done). Add a status note to the
architecture review (follow-up 6: partly addressed).

## Acceptance (every phase)

- `scripts/check-rust.sh` (fmt, workspace and headless clippy, nextest, doc tests).
- The desktop configurations: `cargo clippy --all-targets --features desktop-audio,ui-review -- -D warnings`
  and `cargo build --no-default-features --features desktop-audio --bin civcraft`.
- Phases 0–5: `scripts/split-baseline.sh compare BASELINE NEW` says "all reports match",
  and the golden save test is unchanged.
- Phases 5–6: `SEED=42 scripts/run-scenarios.sh` and seeds 7 and 99 pass (82 scenarios at
  `33ce77d6`). Add at least one scenario with a scripted seat, such as "classic beats
  scripted on a small map by turn 150", or "a scripted seat founds cities and survives to
  turn 100".
- Layering and boundary tests pass with no new `BACK_EDGES` or `ALLOWED` entries.

## Risks

- **Mis-classifying an `is_ai_controlled` site** in phase 2 changes nothing until a scripted
  seat exists, so the baseline won't catch it. Review the list in the phase 2 commit, and
  run the phase 4 test with a scripted seat.
- **Diplomacy** is the least tidy part (phase 3). If `evaluate_offer` gets too big to
  extract cleanly, keep diplomacy classic-only for the first version. In that version, a
  scripted seat refuses everything through one early return at the top of the offer path.
- **Classic code that assumes every computer seat has classic memory**, for example
  indexing `PairMemory` with `[]` (`politics/diplomacy/offers.rs:713` does, behind an earlier
  guard). In phase 4, check each one and use `get` wherever a scripted seat could reach it.
- **Hot paths.** A `&'static dyn` call per seat per hook is negligible next to a turn, but
  check the headless profile (`HEADLESS_ANALYTICS.md`) after phase 3.

## Open questions for the owner

1. **Handicaps.** Should a scripted seat get the difficulty level's AI bonuses and
   penalties? The plan says yes: every computer player plays by the same rules, so
   comparisons between brains are fair.
2. **Name.** "Brain" is the working name in this plan. Freeciv says "AI type". Pick one
   before phase 1; it ends up in the CLI flag, the save variant and AGENTS.md.
3. **Desktop.** When the client should offer a brain choice in new-game setup. This plan
   stops at headless and scenarios.
