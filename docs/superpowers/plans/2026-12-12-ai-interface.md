# AI Interface Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Any AI implementation can run a computer seat through a fog-safe public interface, with the current AI playing exactly as before.

**Architecture:** Rule code asks a crate-private `Brain` for every computer decision. `ClassicBrain` forwards to today's functions; `AgentBrain` adapts the public `SeatAgent` trait (view in, `Command`s out, plus an imagined game for planning ahead).

**Tech Stack:** Rust 2024 workspace; serde/bincode saves; headless simulator; `scripts/check-rust.sh`.

**Spec:** [`../specs/2026-12-12-ai-interface-design.md`](../specs/2026-12-12-ai-interface-design.md). Read it, then [`../../AI_BRAINS_PLAN.md`](../../AI_BRAINS_PLAN.md) for call-site lists. Order of precedence: spec, this plan, the older plan.

All paths below are relative to `crates/civcraft-sim/src/` unless they start with `scripts/`, `crates/`, `docs/` or `tests/`.

## Global Constraints

- Classic-only games produce identical results at every task: `scripts/split-baseline.sh compare` prints `all reports match`.
- The save golden (`sim/io/save/tests.rs`, `GOLDEN_SAVE_LEN` / `GOLDEN_SAVE_FNV1A64`) changes only in Task 9's memory-slot commit.
- Classic-only games are no slower than the Task 0 baseline beyond measurement noise (about 10%, AGENTS.md).
- An agent can learn nothing a human in its seat could not. One accepted exception: sequential unit and city ids.
- An agent's code, views and dice-free commands never advance the game's random stream.
- Layering test stays clean: no new `BACK_EDGES` or `ALLOWED` entries.
- No new dependency on the classic AI: rule code reaches it only through `Brain` or a `is_classic` guard.
- Every task ends with `scripts/check-rust.sh` passing.
- Gameplay rules do not change (AGENTS.md authority order).

## Review Focus

1. An agent command naming another seat's unit, city or spaceship: refused, game unchanged (Task 9).
2. An agent nation that is eliminated or splits in civil war: no further turns or prompts for the dead seat; the rebel seat is classic (Task 9).
3. A save taken while an agent seat has a capture or free advance waiting: loads and resolves (Task 9).
4. An agent that loops on refused commands: the turn ends at the limit, refused commands counted (Task 9).
5. Imagining on turn 1, with no city and almost no map known: builds and advances without panic (Task 10).

## Running it in parallel

```text
Task 0  baseline
   ├── Task 1  seams ── Task 2  split the seat checks ──┐
   └── Task 3  imagined-game trial (owner gate)         │
                                                        │
        ┌──────────────┬──────────────┬─────────────────┤
     Task 4         Task 5         Task 6            Task 7
     politics       cities         units             sight and view
        └──────────────┴──────┬───────┴─────────────────┘
                           Task 8  integrate
                           Task 9  public interface
                      ┌───────┴────────┐
                   Task 10          Task 11
                   imagined game    pick agents (headless, scenarios)
                      └───────┬────────┘
                           Task 12  test agent
                           Task 13  docs and final checks
```

At most four agents run at once (Tasks 4–7). Rules for them:

- One worktree and branch per task: `ai-interface/task-N`, cut from `ai-interface/main`. Task 8 merges into `ai-interface/main`; the owner decides when that reaches `main`.
- **Edit only the paths your task owns.** `sim.rs`, `sim/commands.rs`, `sim/state/**` belong to Tasks 1, 2 and 9. If a lane needs a change there, write it in the task's hand-off note for Task 8 instead.
- If a choice a person makes exists only on a client screen, with no `Command`, record it in the hand-off note. Task 8 adds the command.
- The Task 0 baseline directory is shared and outside the repo. Do not regenerate it.
- Each worktree builds its own `target/`, so expect several GB of disk per lane.
- Do not time anything while other lanes are building.

---

### Task 0: Baseline

**Files:** Modify `scripts/split-baseline.sh`

**Produces:** an absolute baseline directory `$BASE`, named in every later task's brief.

- [ ] Add three runs to `RUNS`: `long42:--seed 42 --turns 540 --map-size small`, and the same for seeds 7 and 99. The default map is standard, so the flag is needed.
- [ ] On a clean `main` run `scripts/split-baseline.sh generate $BASE` with `$BASE` outside the repo. Expected: `reports written to ...`.
- [ ] Record each long run's `run.elapsed_seconds` in `$BASE/logs/timings.txt`.
- [ ] Commit the script: `test: cover full campaigns in the refactor baseline`.

### Task 1: Seams every lane builds on

**Files:**
- Create: `sim/state/brains.rs`, `sim/state/model/agents.rs`, `sim/agents/classic_brain.rs`, `sim/brains.rs`
- Modify: `sim/state/model/entities.rs` (`ControlMode`), `sim/state/seats.rs`, `sim.rs`, `sim/commands.rs`, `sim/turn.rs`
- Move: `TreatyOffer`, `Concessions`, `VassalTerms` and the types they hold from `sim/politics/diplomacy*.rs` to `sim/state/model/treaty.rs`, re-exported from the old paths

**Produces** (every later task depends on these exact names):

```rust
pub struct AgentId(pub u16);                       // stable, never reused
pub enum ControlMode { Human, Ai, Inert, Agent(AgentId) }   // Agent appended last

impl Simulation {                                  // state/seats.rs
    pub(in crate::sim) fn is_computer_controlled(&self, owner: usize) -> bool; // Ai or Agent
    pub(in crate::sim) fn is_classic(&self, owner: usize) -> bool;             // Ai
    pub(in crate::sim) fn actor(&self) -> usize;                               // acting seat, else viewer
    pub(in crate::sim) fn is_actor(&self, owner: usize) -> bool;
    pub(in crate::sim) fn brain(&self, owner: usize) -> Option<&'static dyn Brain>;
    pub(in crate::sim) fn apply_for(&mut self, seat: usize, command: Command) -> bool;
}

pub(in crate::sim) trait Brain: Sync {             // state/brains.rs
    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool;
    fn last_activities(&self, sim: &mut Simulation, owner: usize);
    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production;
    fn choose_government(&self, sim: &mut Simulation, owner: usize);
    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech;
    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize);
    fn consents(&self, sim: &mut Simulation, owner: usize, from: usize, offer: &TreatyOffer) -> bool;
    fn raze_captured(&self, sim: &mut Simulation, owner: usize, city: CityId) -> bool;
    fn hold_election(&self, sim: &mut Simulation, owner: usize) -> bool;
    fn vote(&self, sim: &mut Simulation, owner: usize, candidates: &[usize]) -> Option<usize>;
}
pub(in crate::sim) struct BrainTable { pub classic: &'static dyn Brain, pub agent: &'static dyn Brain }
```

`Simulation` gets `brains: &'static BrainTable` and `acting_seat: Option<usize>`, neither saved. `brain()` is `None` for human and inert seats. `ClassicBrain` forwards to today's functions and adds no logic; its `consents` returns `true` (classic valuation already runs inside the offer checks). Until Task 9, `BrainTable::agent` is `StubBrain` in `state/brains.rs` (does nothing: neutral defaults, `consents` false), also kept for tests.

`apply` keeps its signature and becomes `apply_for(self.viewer(), command)`. `apply_for` sets `acting_seat` for the call, restores the previous value after, and uses `seat` wherever `apply` used `viewer`.

- [ ] Write tests in `sim/state/seats.rs`: `computer_predicates_split_classic_from_agents` (an `Agent` seat: `is_computer_controlled` true, `is_classic` false; an `Ai` seat: both true); `brain_is_none_for_human_and_inert_seats`; `actor_is_the_viewer_outside_apply_for`.
- [ ] Write test in `sim/commands.rs`: `apply_for_restores_the_actor` (after `apply_for(1, ..)`, `actor() == viewer()`).
- [ ] Implement; route the civilization `plan_player` and `run_last_activities` calls in `sim/turn.rs` through `brain()`. Barbarians keep the direct call. `run_worker_phase` stays for every civilization.
- [ ] Verify: `scripts/check-rust.sh`; baseline compare says `all reports match`; golden unchanged.
- [ ] Commit: `refactor: add the brain seam for computer seats`.

### Task 2: Split `is_ai_controlled`

Serial: it touches about 45 files, so nothing else may be in flight except Task 3.

**Consumes:** `is_computer_controlled`, `is_classic`.

- [ ] Replace all non-test `is_ai_controlled` callers. `is_classic` = "run classic AI code". `is_computer_controlled` = a rule for every computer player (difficulty cost factor, AI anarchy, "no person, so no prompt"). Under `sim/agents/` default to `is_classic`; elsewhere read each site, and default to `is_computer_controlled` when unsure.
- [ ] A third meaning, "the other side is not a person" (`politics/diplomacy/offers.rs`, `needs.rs`), is `is_computer_controlled`. Note that `computer_answers_for` also counts inert seats; leave it.
- [ ] Delete `is_ai_controlled`. Write the rule in the `state/seats.rs` module docs.
- [ ] Add `agent_seats_pay_the_computer_cost_factor`: at a difficulty whose `ai_cost_percent` is not 100, an `Agent` seat and an `Ai` seat report equal production and research costs.
- [ ] Verify as in Task 1. List every unsure site in the commit message: `refactor: separate computer seats from the classic AI`.

### Task 3: Imagined-game trial (owner gate)

Runs beside Tasks 1–2. Throwaway code: it answers a question and is not merged into the product.

**Files:** Create `sim/imagined_trial.rs` (`#[cfg(test)]`, `#[ignore]`), `docs/superpowers/plans/2026-12-12-imagined-trial.md`

- [ ] From a seed-42 small-map game at turn 200, build a new `Simulation` using only what one seat knows: own units, cities and research; remembered tiles; unseen tiles as grassland; rivals inert. Do not clone the real game.
- [ ] Advance it 20 turns in release mode. Record build time, time per turn, every panic or rule that needed data the seat lacks, and every global field you had to fill and how.
- [ ] Repeat at turn 400, and at seeds 7 and 99.
- [ ] Write the note. **Stop and report to the owner.** Suggested go line (a call, not an owner number): 20 turns in under 1 second. Task 10 does not start without a yes.

### Task 4: Politics lane

**Owns:** `sim/politics/**`, `sim/agents/religion_ai.rs`

**Consumes:** Task 1's trait; Task 2's predicates.

- [ ] Tests (in the owning modules), each with seat 1 as `Agent` under `StubBrain`:
  - `an_offer_to_an_agent_is_declined_by_default` — classic proposes; nothing moves (gold, techs unchanged), no pending offer remains.
  - `classic_valuation_never_decides_for_an_agent` — an offer classic would accept is still refused when the brain says no.
  - `an_agent_can_propose_to_a_classic_seat` — `apply_for(1, ProposeTreaty(..))` executes a fair offer.
  - `commands_work_for_a_seat_off_screen` — `Government`, `Revolution`, `Mobilize`, `DeclareFaith`, `AcceptOffer`, `DeclineOffer`, `CancelPact`, `ReleaseVassal`, `Espionage` via `apply_for(1, ..)`.
  - `another_seats_actions_post_no_events_to_the_viewer` — `apply_for(1, ProposeTreaty(..))` to seat 2 adds no notification.
  - `the_classic_religion_pass_skips_agent_seats`.
- [ ] Route government choice through `brain().choose_government`; keep war planning, needs, attitude and `strategic_priorities` calls behind `is_classic`.
- [ ] Consent: the offer checks skip the valuation for `Agent` sides; `execute_offer_inner` asks `brain().consents` for each before executing (not when `forced`). Vassalage offers go the same way. Pure `&self` queries never ask.
- [ ] Elections: `hold_election` and `vote` for `Agent` seats; `computer_vote` stays for classic.
- [ ] Audit every `viewer()` / `is_viewer` here: a rule follows `actor()`; presentation stays on `viewer()`. `add_event` calls fire only when the viewer is a party.
- [ ] Where a non-classic seat can reach it, read `PairMemory` with `get`, never `[]`.
- [ ] Verify (tests, check-rust, baseline) and commit.

### Task 5: Cities, economy and research lane

**Owns:** `sim/urban/**`, `sim/finance/**`, `sim/science/**`

- [ ] Tests with seat 1 as `Agent` under `StubBrain`:
  - `an_agent_city_whose_build_becomes_impossible_gets_no_classic_choice` — production falls to Coinage, not a classic pick.
  - `an_agent_free_advance_takes_the_cheapest_choice`.
  - `an_agent_research_finishing_takes_the_cheapest_tech`.
  - `city_commands_work_for_a_seat_off_screen` — `Produce`, `RushProduction`, `SellBuilding`, `Research`, `SetRates`, `Specialist`, `WorkCityTile`, `ChooseFreeAdvance`, `FoundReligion`.
- [ ] Route the six `choose_ai_production_mut` sites (`urban/cities.rs`, `urban/cities/production.rs`, `urban/wonder_news.rs`) through `brain().choose_production`; a human seat keeps today's behavior.
- [ ] Route research target and free advance through `choose_research` / `choose_free_advance` in `science/research.rs`.
- [ ] Guard classic-only calls (`refresh_city_advice`, pop rush, city arranging for AI) with `is_classic`. The game's own placement of a new citizen still applies to every seat.
- [ ] Viewer audit as in Task 4. `launch_spaceship` refuses unless `is_actor(owner)` when called from a command.
- [ ] Verify and commit.

### Task 6: Units, war and movement lane

**Owns:** `sim/military/**`, `sim/mobility/**`, `sim/unit/**`, `sim/agents/guards.rs`, `sim/agents/ferries.rs`, `sim/agents/settlement_ferries.rs`

- [ ] Tests with seat 1 as `Agent` under `StubBrain`:
  - `unit_commands_work_for_a_seat_off_screen` — move, `GoTo`, `FoundCity`, `Work`, `Fortify`, `Bombard`, `Disband`, `UpgradeUnit`.
  - `a_command_cannot_touch_another_seats_unit` — `apply_for(1, Disband{..})` on seat 0's unit returns false.
  - `an_agent_capture_waits_for_the_agent` — the city is held, `capture_decision()` for actor 1 returns it, and it is absent for the viewer.
  - `agent_units_get_no_classic_ferry_or_guard_records`.
- [ ] `capture_decision`, `answer_capture` and `dispose_of_captured_city` work per seat: held for the person at the screen or an `Agent`; classic keeps `rival_razes`.
- [ ] Ferry and guard bookkeeping returns early for non-classic owners (no notification methods needed: agents keep no engine records).
- [ ] Viewer audit as in Task 4.
- [ ] 50 turns with seat 1 on `StubBrain` at seed 42: no panic, no `sim.ai.memory` entry keyed by seat 1.
- [ ] Verify and commit.

### Task 7: Live sight and the view

**Owns:** `sim/environment/**`, new `sim/agent_api.rs` (only `pub mod view;` and re-exports) and `sim/agent_api/view.rs` (permitted shared edits: `pub mod agent_api` in `sim.rs`, and `"agent_api"` in `ROOT_MODULE_FOLDERS` in `sim/layering_tests.rs`)

**Produces:**

```rust
pub struct SeatView<'a> { /* sim: &'a Simulation, seat: usize */ }
impl SeatView<'_> {
    pub fn seat(&self) -> usize;           pub fn turn(&self) -> u32;
    pub fn treasury(&self) -> i32;         pub fn government(&self) -> Government;
    pub fn available_governments(&self) -> Vec<Government>;
    pub fn researching(&self) -> Tech;     pub fn research_choices(&self) -> Vec<Tech>;
    pub fn tech_cost(&self, tech: Tech) -> i32;
    pub fn cities(&self) -> Vec<OwnCity>;  // id, x, y, size, production, build_choices
    pub fn units(&self) -> Vec<OwnUnit>;   // id, kind, x, y, hp, moves_left, busy
    pub fn seen_units(&self) -> Vec<SeenUnit>;   // id, owner, kind, x, y, hp
    pub fn known_cities(&self) -> Vec<SeenCity>; // id, owner, x, y, last seen size
    pub fn tile(&self, x: i32, y: i32) -> Option<SeenTile>; // None if never seen
    pub fn can_found_at(&self, x: i32, y: i32) -> bool;
    pub fn move_path(&self, unit: UnitId, x: i32, y: i32) -> Option<Vec<(i32, i32)>>;
    pub fn worker_jobs(&self, unit: UnitId) -> Vec<WorkOption>; // kind, turns, resulting yields
    pub fn pending(&self) -> Vec<Pending>; // Capture(CityId), FreeAdvance
}
```

Forecasts use the seat's knowledge only; they never call a rule that reads unseen state.

- [ ] Rename the private `SeatView` in `environment/observed_map/seat_view.rs` to `SeatVisibility`.
- [ ] Tests:
  - `an_agent_seat_sees_what_its_units_see` and `its_sight_follows_its_own_move` (no new turn in between).
  - `agent_sight_leaves_the_viewers_sight_unchanged`.
  - `an_enemy_out_of_sight_is_absent_from_every_view_method` — one assertion per method above; then move it into sight and it appears.
  - `founding_forecast_ignores_unseen_cities` — two games differing only in an unseen city give equal `can_found_at`, `move_path` and `worker_jobs`.
- [ ] `refresh_visibility` grants live sight to `Agent` seats as well as the viewer; `remember_visible_borders` (`environment/borders.rs`) records last-seen owners for them too.
- [ ] Verify, and check the headless profile: classic-only `visibility.refresh.*` spans unchanged. Commit.

### Task 8: Integrate the lanes

- [ ] Merge Tasks 4–7 into `ai-interface/main`, one at a time, running `scripts/check-rust.sh` after each.
- [ ] Apply the shared-file changes and add the missing commands listed in their hand-off notes, each with a test that `apply_for` runs it for a seat off screen.
- [ ] `grep -rnE "viewer\(\)|is_viewer\(" crates/civcraft-sim/src/sim --include='*.rs'`: every remaining non-test hit is presentation. Fix the rest.
- [ ] Baseline compare, `SEED=42 scripts/run-scenarios.sh`, then seeds 7 and 99. Commit.

### Task 9: Public interface

**Files:** Create `sim/agent_api/session.rs`, `sim/agent_api/brain.rs`, `sim/agent_api/registry.rs`; modify `sim/agent_api.rs` (from Task 7), `sim.rs`, `sim/brains.rs`, `sim/state/**`, `sim/io/save/**`, `sim/client_api.rs`, `sim/commands.rs`

**Produces** (public, from `civcraft_sim::sim::agent_api`):

```rust
pub trait SeatAgent: Sync {
    fn take_turn(&self, turn: &mut SeatTurn<'_>);
    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command;
}
impl SeatTurn<'_> {
    pub fn view(&self) -> SeatView<'_>;
    pub fn apply(&mut self, command: Command) -> bool;
    pub fn memory(&mut self) -> &mut AgentMemory;
}
pub type AgentMemory = Vec<u8>;
#[non_exhaustive] pub enum Prompt {
    ChooseProduction { city: CityId }, ChooseResearch, ChooseGovernment,
    DealOffered { from: usize, offer: TreatyOffer }, CaptureCity { city: CityId },
    FreeAdvance, HoldElection, Vote { candidates: Vec<usize> },
}
pub struct AgentEntry { pub id: AgentId, pub name: &'static str, pub agent: &'static dyn SeatAgent }
#[derive(Clone, Copy)] pub struct AgentRegistry(&'static [AgentEntry]); // ::EMPTY, ::new
impl Simulation {
    pub fn attach_agents(&mut self, registry: AgentRegistry) -> Result<(), MissingAgent>;
    pub fn load_campaign_with_agents(path: &Path, registry: AgentRegistry) -> io::Result<Self>;
    pub fn set_agent_seat(&mut self, seat: usize, id: AgentId) -> bool;
}
pub const MAX_COMMANDS_PER_TURN: usize = 10_000;
pub const MAX_MEMORY_BYTES: usize = 64 * 1024;
```

Also re-export `Command`, ids and every type a `SeatView` or `Prompt` returns.

`AgentBrain` rules:
- `plan_turn` calls `take_turn`; `last_activities` does nothing.
- `SeatView` borrows the `Simulation`, so memory cannot stay inside it meanwhile: `std::mem::take` `players[owner].agent_memory` before opening a `SeatTurn` or calling `answer`, and write it back on every exit. A write-back over `MAX_MEMORY_BYTES` is refused, keeping the previous memory, and traced. (Before the memory commit the buffer is a local.)
- A hook calls `answer` and reads the value from the returned command. Hooks with a return value hand it to the rule and apply nothing. `choose_government` and `choose_free_advance` return nothing, because the classic AI applies inside them, so `AgentBrain` applies only the value it read, through `change_government` / `choose_free_advance`; it never runs the command through `apply_for`. A command of the wrong kind, or an illegal value, gives the default and a trace event: production Coinage; research and free advance cheapest; government first available; deal declined; city kept; election not held; vote abstain.
- While that seat's turn session is open, hooks do not call `answer`: the default stands and the decision shows in `view().pending()` or the city's production.
- Anything still pending when `take_turn` returns takes the default.

- [ ] Tests (`sim/agent_api/tests.rs`, with a recording test agent):
  - `take_turn_is_called_once_per_turn_for_each_agent_seat`
  - `refused_commands_count_toward_the_limit` (apply returns false after 10,000)
  - `session_refuses_end_turn_demands_automation_governor_retire_and_dismiss` — `EndTurn`, `DemandTreaty`, `Automate`, `SetCityGovernor`, `OrderGovernor`, `Retire`, `DismissOutbreak` each return false
  - `session_refuses_another_seats_spaceship`
  - `an_answer_of_the_wrong_kind_takes_the_default_and_is_traced`
  - `no_prompt_arrives_during_the_agents_own_turn`
  - `a_dead_agent_seat_gets_no_turns_or_prompts` and `a_civil_war_rebel_is_classic`
  - `a_scripted_turn_leaves_the_random_stream_unchanged`
  - `memory_survives_save_and_load` and `pending_capture_survives_save_and_load`
  - `oversized_memory_is_refused_and_the_old_memory_kept`
  - `a_save_with_oversized_memory_is_rejected`
  - `loading_an_unregistered_agent_fails` (error names the id), including through plain `load_campaign`, which delegates to `load_campaign_with_agents(path, AgentRegistry::EMPTY)` so no caller can skip the check
  - `a_recording_agent_receives_and_answers_prompts` over 50 turns
- [ ] Implement without the memory slot (memory held for the turn only); commit: `feat: add the seat agent interface`.
- [ ] Add `Player.agent_memory`, check `len() <= MAX_MEMORY_BYTES` in `validate_campaign()` (`sim/io/save.rs`), bump the save version, regenerate the golden. **This commit does nothing else:** `feat: save agent memory`.
- [ ] Verify, baseline compare (reports only; the golden is expected to differ now).

### Task 10: Imagined game

Needs the owner's yes from Task 3. Use its note; do not reuse its code unreviewed.

**Owns:** `sim/agent_api/imagined.rs`, `sim/agent_api/imagined/**`, and, for `imagine` and the shared budget, `sim/agent_api.rs`, `view.rs`, `session.rs` and `brain.rs` in `sim/agent_api/`. None of these overlap Task 11.

**Produces:**

```rust
pub struct Assumptions { pub unseen_terrain: Terrain, pub seed: u64 }   // Default: Grassland, 0
impl SeatView<'_> { pub fn imagine(&self, a: &Assumptions) -> Option<ImaginedGame>; } // None when budget spent
impl ImaginedGame {                       // not Clone: a copy counts against the budget
    pub fn copy(&self) -> Option<Self>;
    pub fn view(&self) -> SeatView<'_>;
    pub fn apply(&mut self, command: Command) -> bool;
    pub fn apply_as(&mut self, seat: usize, command: Command) -> bool;
    pub fn advance_turn(&mut self) -> bool; // false when budget spent
}
```

The imagined seat stays `ControlMode::Agent` (so it pays the computer cost factor) and its `BrainTable` is an `ImaginedBrain` for both entries: defaults and pending items only, never `SeatAgent` or classic. Rivals are `Inert`. One per-turn budget of imagined turns is shared by the session, `answer`, and every copy (`Rc<Cell<u32>>`); set the constant from the Task 3 note. Keep real ids for known units and cities; new ids start at highest known + 1. Seeds come from `Assumptions`, not the game.

- [ ] Tests:
  - `games_differing_only_in_hidden_state_imagine_identically` — hidden rival units, cities, research, id counters and random state all differ; 20 imagined turns give equal views
  - `imagining_leaves_the_real_game_and_its_dice_unchanged`
  - `advancing_never_calls_an_agent_or_the_classic_ai` (recording agent count unchanged)
  - `copies_share_one_budget`
  - `apply_refuses_other_seats_but_apply_as_moves_them`
  - `imagining_on_turn_one_without_a_city_advances`
- [ ] Add profiler scopes `agent.view` and `agent.imagine`.
- [ ] Verify and commit.

### Task 11: Choose agents for a run

Runs beside Task 10.

**Owns:** `crates/civcraft-headless/**`, `crates/civcraft-scenarios/**`, `tests/`

**Consumes:** `AgentRegistry`, `set_agent_seat`.

- [ ] Add `--seat-agent N=name` (repeatable) to `parse_options` in `crates/civcraft-headless/src/headless/config.rs`. `parse_options` rejects any repeated flag, so give it an explicit list of repeatable flags (only this one) and keep the duplicate error for the rest. The binary passes the registry in; an unknown name or seat is an error listing the valid ones. `--load-campaign` (`headless/scenario.rs`) calls `load_campaign_with_agents`.
- [ ] Add `agents: &'static [(usize, &'static str)]` to `Scenario` (`crates/civcraft-scenarios/src/scenarios.rs`), empty by default.
- [ ] Record seat → agent name in the run report only when the list is non-empty, so classic reports stay byte-identical.
- [ ] CLI tests in `tests/`: `unknown_seat_agent_fails_with_the_valid_names`; `seat_agent_may_be_repeated_but_other_flags_may_not`; `a_seat_given_twice_fails`; `seat_agent_is_reported`.
- [ ] Verify, baseline compare, commit.

### Task 12: The test agent

**Files:** Create `crates/civcraft-agents/{Cargo.toml,src/lib.rs,src/scripted.rs}`; modify the root `Cargo.toml`, the headless registration, one new scenario.

**Produces:** `pub const AGENTS: AgentRegistry` with `AgentEntry { id: AgentId(1), name: "scripted", .. }`.

Behavior, small and fixed (no randomness):
- production: Settler while under 4 cities; a defender if the city has none; then Warriors/Spearmen, Temple, Granary, Library, Coinage;
- research: cheapest; government: first of a fixed preference it has;
- settlers found at the nearest legal site; soldiers fortify in the nearest own city;
- workers take the job from `worker_jobs` with the most added food, then shields, then commerce;
- diplomacy: decline all, propose none; keep captured cities; abstain;
- stores its city target in memory;
- once per game, when founding its second city, uses `imagine` to compare its two best sites over 10 turns.

- [ ] Tests: `scripted_founds_cities_and_survives_to_turn_100` (at least 3 cities, seed 42); `two_runs_with_the_same_seed_match`; a mixed game saves, loads and continues identically.
- [ ] Scenario `scripted-seat-survives` with those checks; run it at seeds 42, 7 and 99.
- [ ] Verify: the crate has no access to `Simulation` beyond what `agent_api` exports and never names it. Add `scripted_never_names_the_simulation`, a source scan. Commit.

### Task 13: Documentation and final checks

- [ ] AGENTS.md: a "Computer players" section (two layers; the two seat predicates and `actor()`; new AIs implement `SeatAgent` in `civcraft-agents`; classic stays default and is to be removed, so nothing new depends on it).
- [ ] Move `docs/AI_BRAINS_PLAN.md` under "Completed plans" in `docs/README.md`; status note on the architecture review's follow-up 6.
- [ ] `scripts/check-rust.sh`; `cargo clippy --all-targets --features desktop-audio,ui-review -- -D warnings`; `cargo build --no-default-features --features desktop-audio --bin civcraft`.
- [ ] Baseline compare; all scenarios at seeds 42, 7 and 99; long-run `elapsed_seconds` within 10% of `$BASE/logs/timings.txt`, measured with nothing else building.
- [ ] Report to the owner: what passed, the measured times, and every call made along the way.
