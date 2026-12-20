# Pluggable computer players ("brains")

Status: **implemented** (2026-12-12), as amended by the
[AI interface design](superpowers/specs/2026-12-12-ai-interface-design.md), which wins where
the two differ (for example, there is no `BrainKind` enum, and `take_turn` acts through a
step session). Written 2026-12-11 against `main` at `33ce77d6`, and revised the same day to
the two-layer design. The text below is the plan as written, not a description of the code.

## Goal

Let a different decision-making implementation run a seat, beside the current AI, in the
same game. Today every computer seat runs the one AI in `crates/civcraft-sim/src/sim/agents/`.
After this work:

- **The current AI keeps working.** It is one brain among several (`Classic`) and plays
  exactly as it does now.
- **New brains plug in like a player does.** They see only what their seat sees and act
  only through the same validated `Command`s the desktop client sends. They cannot cheat or
  change the world behind the rules' back.
- **A first new brain, `Scripted`, proves the outer interface.** It is a simple,
  predictable bot.
- **Headless runs and scenarios can pick a brain per seat.**
- **Later brains plug into the same interface:** an experimental strategy, a networked
  player, a language-model player.

## The design in one picture

```
            turn.rs / rule code
                   |
                   v
   +---------------------------------+
   |  Brain  (inner, crate-private)  |   one table of hooks per seat
   +---------------------------------+
        |                    |
        v                    v
  ClassicBrain          AgentBrain  (adapter)
  (today's AI,            |   builds a SeatView, asks the agent,
   &mut Simulation)       |   applies its Commands for that seat
                          v
            +-------------------------------+
            |  SeatAgent  (outer, public)   |   what new brains implement
            |  SeatView in, Commands out    |
            +-------------------------------+
                          |
                          v
                   ScriptedAgent, ...
```

There are two layers because the two kinds of brain need different things:

- **`Brain` (inner)** wraps the current AI. That AI cannot fit a narrow interface:
  - it moves one unit, then plans the next against the changed world;
  - it tries moves on copies of the game;
  - it keeps about 30k lines of bookkeeping in `AiState`.

  See [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md), "imperative drivers". It keeps full
  `&mut Simulation` access, and it stays `pub(in crate::sim)`.
- **`SeatAgent` (outer)** is what every new brain implements. It is small, public and
  shaped like a player:
  - it sees a seat-scoped, fog-respecting view;
  - it answers prompts;
  - it emits `Command`s that go through the same checks as a human's.

  One adapter, `AgentBrain`, connects it to the inner layer.

## Non-goals

- **No `civcraft-ai` crate for the current AI.** `SIM_SPLIT_PLAN.md` measured the split and
  skipped it. A recount on 2026-12-11 agrees. Of the last 252 commits that touched sim code,
  4 touched only `agents/`, 189 only core and 59 both. A crate only speeds up the first
  group. The outer layer is public, though, so an agent *can* live in another crate. Phase
  10 tries that with the scripted agent.
- **No change to how the classic AI plays.** Phases 0–8 leave headless reports and save
  bytes identical (see "Acceptance").
- **Barbarians stay on the classic AI.** They are not a campaign seat.
- **No desktop UI for choosing brains.** The other session owns `src/client/`.
- **Automation for human units stays classic.** Auto-explore, auto-work and the city
  governor keep using the classic AI code, whatever brain runs the seat. They are services
  for people, not a seat's brain.
- **No asynchronous agents yet.** `SeatAgent` is synchronous and deterministic. A networked
  or language-model agent would sit behind it and block, or work from answers prepared in
  advance. Async play is a later design.

## Precedent: Freeciv's AI types

Freeciv, our gameplay authority, swaps AIs the same way. `common/ai.h` (pinned under
[`reference/freeciv`](https://github.com/freeciv/freeciv/tree/3efab1385e792dd367e955aee538bafd5ccadd05)) defines `struct ai_type`, a table of
callbacks. Freeciv ships `ai/classic`, `ai/tex` (threaded) and `ai/stub` (does nothing).
Each player names its AI type, and the server calls through the table
(`CALL_PLR_AI_FUNC`). The inner `Brain` trait is that table. The callbacks we already mirror:

| Freeciv callback | CivCraft today |
| --- | --- |
| `phase_begin` / `first_activities` | `agents::turn::plan_player` |
| `last_activities` | `agents::turn::run_last_activities` |
| `settler_run` / auto workers | `agents::turn::run_worker_phase` |
| `choose_building` | `choose_ai_production_mut` (called from `urban/cities*.rs`) |
| `gov_value` | `review_ai_government` / `choose_ai_government` |
| `treaty_evaluate` / `treaty_accepted` / `diplomacy_actions` | AI branches inside `politics/diplomacy/*` |
| `unit_created` / `unit_lost` / `unit_got` | `register_new_ai_ferry`, `forget_ai_guard_unit`, `refresh_ai_ferries` / `refresh_ai_guards` |
| `city_got` / `city_lost` | `refresh_city_advice`, AI guard and ferry refreshes |
| `player_save` / `player_load` | `SavedAi` in `io/save/schema.rs` |

Use the Freeciv names in comments where a hook matches one; AGENTS.md asks for Freeciv
provenance on ported behavior. Freeciv has no outer layer: its AIs all read server state.
`SeatAgent` is our addition.

## Where the AI is wired in today

All measured at `33ce77d6`.

**Size.** `sim/agents/` is about 30.6k lines of the sim's 127.8k.

**State.**
- `Simulation.ai: agents::ai::AiState` (`sim.rs:344`) holds:
  - `memory` (`AiMemory`): plans, targets, diplomatic memory, ferries, guards;
  - `planning` caches;
  - `advisor_cache`;
  - `hunter_targets` and `previous_naval_positions`.
- Saves store it through `SavedAi`, and partly through `SavedWorld`, in `io/save/schema.rs`.
- Each city's AI memo is saved with the city as `SavedCityAdvice` (`io/save/city_record.rs`).

**Who controls a seat.** `Player.control: ControlMode { Human, Ai, Inert }`
(`state/model/entities.rs:518`). It is read only through `state/seats.rs`:
`is_ai_controlled`, `is_human_controlled` and `is_viewer`.

**Turn entry points.** Eight functions in `agents/turn.rs`, called from `turn.rs` and
`commands.rs`. This seam is already narrow:
- `share_threat_routes`
- `run_automated_unit`
- `run_worker_phase`
- `run_last_activities`
- `forget_free_bulbs`
- `prune_player_units`
- `plan_player`
- `record_unit_positions`

**`is_ai_controlled(owner)`** has 104 non-test call sites in 45 files. Some ask "does a
computer decide here?". That is a rule question, such as difficulty handicaps or AI-only
anarchy. Others ask "should the classic AI code run?". Today the two answers always agree.
With more than one brain they won't.

**Core reaching into the AI.** 36 non-agent, non-test files read or write `self.ai.*`. The
largest:

| File | Uses |
| --- | --- |
| `urban/settlement.rs` | 21 |
| `io/save/schema.rs` | 15 |
| `unit/unit_lifecycle.rs` | 12 |
| `urban/buildings.rs` | 6 |
| `science/military_research.rs` | 6 |

Core also calls about 90 AI-defined `Simulation` methods by name, in four groups:

1. **Turn hooks.** The eight above. They are already a seam.
2. **Decisions core asks for mid-rule:**
   - production: `choose_ai_production_mut`, `refresh_city_advice` (city production and
     capture), `switch_commitment`;
   - government: `review_ai_government`, `choose_ai_government`, `government_available`;
   - religion: `run_religion_ai`;
   - war and diplomacy: `advance_ai_war_plans_for`, `ai_war_countdown`,
     `diplomatic_funding_target`, `diplomatic_funding_shortfall`, `strategic_priorities`,
     `diplomatic_technology_value`, `advisor_tech_want`;
   - other: `ai_space_threat`, `ai_space_race_leader`, `ai_military_rampage`.
3. **Bookkeeping on world events.** Ferries and guards are registered and released when a
   unit is created, lost, captured or moved: `register_new_ai_ferry`, `release_ai_ferry`,
   `assign_ai_ferry`, `forget_ai_guard_unit`, `refresh_ai_ferries`, `refresh_ai_guards`,
   `ai_guard_follow_step`, `ai_guard_allows_step`, `ai_guard_prepare_ferry`,
   `validate_ai_guards`, `is_ai_ferry`, `ferry_boss`.
4. **Shared memo caches.** Core code fills and reads these through the AI's
   `advisor_cache`: `remember_pf_action`, `remember_zone_control`, `remember_tile_yield`,
   `remember_sight_layers`, `remember_settlement_*`, `remember_virtual_city_*`,
   `remember_research_path_cost`, `remember_counter_*`, `remember_connected_resources`.
   These are caches of core computations that happen to live in `AiState`. They are not
   decisions.

To list these calls again:
1. Collect every `fn` name defined under `sim/agents/`.
2. Drop the names also defined outside it.
3. Grep non-agent, non-test files for `.name(` or `::name(`.
4. Ignore generic names such as `collect`, `entry`, `get_or_init` and `active`.

The layering test (`layering_tests.rs`) checks `use` paths, not method calls on
`Simulation`, so it does not see groups 2–4. That is the "coupling through `Simulation`"
remainder recorded in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md)
(follow-up 6) and in `SIM_SPLIT_PLAN.md`, "Step 5 results".

**What the outer layer can reuse.**
- **`Command`** (`commands.rs`): 60 player actions, already validated, covering:
  - units;
  - cities (`Produce`, `RushProduction`, `EditWorklist`, `SellBuilding`, ...);
  - research and rates (`Research`, `SetRates`);
  - government (`Government`, `Revolution`);
  - diplomacy (`ProposeTreaty`, `AcceptOffer`, `DeclineOffer`, `CancelPact`, ...);
  - answers to prompts (`AnswerCapture`, `HoldElection`, `Vote`);
  - `EndTurn`.
- **The per-seat observed map** (`environment/observed_map/seat_view.rs`): `known_by[seat]`
  for what each seat has seen, and the last owner each seat saw.
- **`ClientSimulation`** (`client_api.rs`): the public façade the desktop client uses. It is
  the model for how `SeatView` is exposed: read-only projections and commands in, with the
  model kept private.

**Gaps the outer layer must close.**
- **Commands only act for the viewer.** `Simulation::apply` (`commands.rs:153`) starts with
  `let viewer = self.viewer();`, and every seat-taking command acts for that seat.
- **Live sight belongs to the viewer only.** `seat_sees` says so, and `set_viewer` drops and
  recomputes sight when the viewer changes. Other seats have `known_by` memory but no
  current sight.
- **Prompts only go to the viewer.** `capture_decision`, `election_question`, AI deal offers
  and the production choice are raised for the viewer. For computer seats, the AI decides
  inline instead.

## Inner layer: `Brain`

### Brain identity is part of the seat

Extend `ControlMode` by **appending** a variant. Bincode writes an enum as its variant index,
so appending keeps every existing save byte-identical: `Human` = 0, `Ai` = 1 and
`Inert` = 2 are unchanged.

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
    /// The first `SeatAgent` (phase 9).
    Scripted,
}
```

Give `ControlMode` a constructor, `ControlMode::computer(kind)`, that maps `Classic` to `Ai`.
Debug-assert where a seat's control is set. If you would rather have `Computer(BrainKind)`
with no separate `Ai`, make that change at the next save-version bump, together with the
dead save slots that are already waiting for one.

### Two seat predicates instead of one

In `state/seats.rs`:

- **`is_computer_controlled(owner)`**: any computer brain decides (`Ai` or `Brain(_)`). Use
  it for:
  - **rules** that apply to computer players: difficulty handicaps, AI-only anarchy and
    other "the AI cheats or differs" rules;
  - "no person is here, so don't prompt".
- **`brain_kind(owner) -> Option<BrainKind>`**: returns `Classic` for `Ai`. Use it to decide
  **which code runs**.
- **`is_ai_controlled` goes away.** Each of its 104 callers becomes one of the two above.
  - Inside `agents/`, "run classic code" is almost always right.
  - In core (`politics/`, `military/`, `mobility/`, `urban/`, `finance/`, `environment/`,
    `science/`), read each site.

### The trait and its table

The trait goes in a new state-layer module, `sim/state/brains.rs`, so every layer may name it:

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

    // Decisions core asks for mid-rule (Freeciv `choose_building`, `gov_value`,
    // `treaty_evaluate`, ...).
    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production;
    fn choose_government(&self, sim: &mut Simulation, owner: usize);
    fn evaluate_offer(&self, sim: &mut Simulation, owner: usize, from: usize, offer: &TreatyOffer)
        -> DealVerdict;
    // ... one method per group-2 decision, added in phase 3.

    // Event notifications (Freeciv `unit_created`, `unit_lost`, `city_got`, ...).
    // Default: do nothing.
    fn unit_created(&self, _sim: &mut Simulation, _unit: UnitId) {}
    fn unit_lost(&self, _sim: &mut Simulation, _unit: UnitId) {}
    // ...
}
```

Dispatch through a static table, not generics and not a stored `Box<dyn>`:

- **No boxed trait objects.** `Simulation` is `Clone` and is cloned for what-if previews, so
  `Box<dyn Brain>` would need a clone shim for no gain. Brains are stateless, so
  `&'static dyn Brain` is enough.
- **The table lives at the root and is stored on `Simulation`.**
  - Core may not name `agents/` (`layering_tests.rs` `ORDER`).
  - So the table that maps a `BrainKind` to an implementation is defined at the root, in
    `sim/brains.rs`, which may depend on everything.
  - It is stored on `Simulation` as `brains: &'static BrainTable`. The constructor sets it;
    it is not saved, and it is rebuilt on load.
  - Core calls `self.brain(owner)`, a `state/brains.rs` method that reads the table, without
    naming `agents/`. This is the injection that `SIM_SPLIT_PLAN.md` step 6(b) describes.
- **`self.brain(owner)` returns `Option<&'static dyn Brain>`**: `None` for human and inert
  seats.
- **Where the brains live.** `ClassicBrain` is in `agents/classic_brain.rs` and forwards each
  method to today's function, adding no logic. `AgentBrain` is in `sim/brains.rs` (root),
  because it builds views and applies commands.

### Turn order is gameplay, so it stays in `turn.rs`

`turn.rs` keeps the order of every call; only the callee changes. Some hooks stay
**outside** the brain because they serve every seat:

- **`run_worker_phase`** runs for every living civilization, humans included, because it
  moves human auto-workers. Keep calling it for every seat. Inside it, run AI worker planning
  only for classic seats; an agent moves its own workers through commands.
- **The rest are classic bookkeeping or human automation.** Keep `run_automated_unit`,
  `share_threat_routes`, `forget_free_bulbs`, `prune_player_units` and
  `record_unit_positions` as they are.

## Outer layer: `SeatAgent`

### The trait

The trait goes in a new root module, `sim/seat_agent.rs`. It is `pub` and re-exported from
the crate, like `ClientSimulation`:

```rust
/// A computer player that plays like a person: it sees only its own seat's
/// view and acts only through validated commands.
pub trait SeatAgent: Sync {
    /// Called once per turn, where the classic AI plans (Freeciv `phase_begin`).
    /// Push commands in the order they should be applied.
    fn take_turn(&self, view: &SeatView<'_>, commands: &mut Vec<Command>);

    /// A decision the rules need right now. The answer is applied as a
    /// command for this seat; an invalid answer falls back to
    /// `Prompt::fallback` and is traced.
    fn answer(&self, view: &SeatView<'_>, prompt: &Prompt) -> Command;
}

/// The questions a seat can be asked mid-turn. A person gets the same
/// questions from the desktop client.
#[non_exhaustive]
pub enum Prompt {
    /// A city finished its build or was captured (Freeciv `choose_building`).
    ChooseProduction { city: CityId },
    /// Research finished (`Command::Research`).
    ChooseResearch,
    /// Anarchy is over (`Command::Government`).
    ChooseGovernment,
    /// Another seat offers a deal (`Command::AcceptOffer` / `DeclineOffer`).
    DealOffered { from: usize, offer: TreatyOffer },
    /// Keep or raze a captured city (`Command::AnswerCapture`).
    CaptureCity { city: CityId },
    /// United Nations election (`Command::HoldElection` / `Vote`).
    Election,
}
```

Agents are stateless (`&self`), like brains. An agent that needs memory between turns gets a
per-seat slot on `Simulation`, so that the memory clones and saves with the game. That slot
changes the save layout, so add it with the first agent that needs it, at a save-version
bump. The scripted agent doesn't need one.

**Randomness.** An agent must not draw from the game's random streams. If it needs
randomness, it seeds its own generator from the world seed, its seat and the turn. That way,
adding an agent seat never shifts another seat's dice beyond the effects of its own moves.

### `SeatView`: what an agent may see

`SeatView<'a>` is a read-only façade, `{ sim: &'a Simulation, seat: usize }`, with public
methods that filter by what the seat knows:

- **Its own things, in full.** Its cities, units, treasury, research, rates and government.
- **Tiles it has seen.** Terrain and improvements for tiles where `known_by[seat]` is set,
  plus the last owner it saw.
- **Foreign units and cities only where it sees now.** That needs live sight for the seat;
  see phase 6.
- **What everyone may know.** Public diplomacy (pacts and offers involving the seat), the
  turn and year, rules data (`civcraft-rules`), and score information the in-game standings
  screen shows.
- **Rule queries** answered for the seat: whether a unit can move to or found a city on a
  tile, what a city can build, and what a tech costs. These forward to the same rule methods
  the client's views use. Keep each answer about the seat's own things, or about tiles it
  knows.

No method returns `&Simulation`, `&Unit` or another internal record. Return small view
structs (copy types or owned data), as `client_views/` does. Fog is then enforced by
construction: an agent can only learn what a method hands it.

Start with what the scripted agent needs, and grow the view as agents need more. A larger
view is fine; a leaky one is not. A test in phase 6 checks that a unit outside the seat's
sight doesn't appear through any method.

### `AgentBrain`: the adapter

`AgentBrain { agent: &'static dyn SeatAgent }` implements `Brain`:

- **`plan_turn`**:
  1. Refresh the seat's live sight (phase 6).
  2. Build its `SeatView`.
  3. Call `take_turn`.
  4. Apply each command with `apply_for(seat, command)` (phase 5), in order. A rejected
     command is traced, not fatal.
- **Decision hooks** (`choose_production`, `choose_government`, `evaluate_offer`, ...) turn
  into a `Prompt`. They call `answer` and apply the returned command for the seat. A
  rejected answer uses the prompt's fallback: keep the current build or Coinage, the
  cheapest tech, the first
  government available, decline the deal, keep the city, or
  abstain.
- **`last_activities`** does nothing. The agent did its turn in `take_turn`.
- **Notifications** do nothing.

## Phases

Do the phases in order. Each phase is one or more commits on its own branch, merged to `main`
after its acceptance passes. Phases 0–8 change no behavior; phase 9 is the first change, and
only for seats that opt in.

**0. Baseline.**
1. On a clean `main`, build the release `headless_sim`
   (`--no-default-features --features scenarios`).
2. Run `scripts/split-baseline.sh generate DIR`, and keep `DIR` outside the repo.
3. Note the golden save test's bytes and hash (`io/save/tests.rs`).

**1. Add the inner trait, its table and the classic brain.**
- Add `BrainKind`, `ControlMode::Brain`, the `Brain` trait, the table and `ClassicBrain`.
- `ClassicBrain` wraps the turn hooks. Where `turn.rs` now calls `ai_turn::plan_player` and
  `ai_turn::run_last_activities` for civilizations, it calls `self.brain(owner)` instead.
  Barbarians keep the direct call.
- Add a unit test: an `Ai` seat gets the classic brain, and human and inert seats get none.

**2. Split `is_ai_controlled`.**
- Classify all 104 call sites into `is_computer_controlled` or
  `brain_kind(..) == Some(Classic)`. Write the rule in the `state/seats.rs` module docs.
- Where the right choice for a core site isn't clear, pick `is_computer_controlled` (the
  rules apply to every computer player). List the site in the commit message for review.
- Behavior is unchanged, because the two predicates agree while every computer seat is
  classic.

**3. Route group-2 decisions through the brain.**
- For each decision call in core:
  1. add a trait method;
  2. implement it in the classic brain by forwarding;
  3. change the core call to go through `self.brain(owner)`.
- Order of work:
  1. Production first, as the busiest. Sites: `urban/cities.rs:439, 661, 668` and
     `urban/cities/production.rs:257, 306, 401`.
  2. Then government, religion and war plans.
  3. Then diplomacy: `politics/diplomacy/{offers,needs,attitude,pacts,clauses}.rs` and
     `politics/tech_trade.rs`.
- Diplomacy is the hardest part. The AI's side of a deal (accepting, countering, attitude) is
  spread through `politics/diplomacy/`. Collect it behind `evaluate_offer` (Freeciv
  `treaty_evaluate`) rather than mirroring each helper.
- Methods core calls only for classic seats, and which mean nothing to other brains, stay as
  classic-only calls behind `brain_kind == Some(Classic)`.

**4. Bookkeeping (group 3) and safety for non-classic seats.**
- Route the ferry and guard bookkeeping through notification methods (`unit_created`,
  `unit_lost`, `unit_got`, `city_got`, `city_lost`). Their default does nothing, and the
  classic brain forwards them.
- Check every core read of `self.ai.memory.*` keyed by a seat: diplomatic and relationship
  memory, war plans, settlement targets. For a non-classic seat, an empty entry must mean "no
  opinion", not a panic or a skew. Replace `[]` indexing of `PairMemory` with `get` wherever a
  non-classic seat could reach it. For example, `politics/diplomacy/offers.rs:713` indexes,
  behind an earlier guard.
- A classic AI looking at a non-classic rival must still work. It reads the world, not the
  rival's memory, but check `politics/diplomacy/relationships.rs` and `attitude.rs`.
- Add a test-only `StubBrain` (Freeciv `ai/stub`) that does nothing. Set seat 1 to it, play
  50 turns at a fixed seed, and check two things: nothing panics, and `sim.ai.memory` holds
  no entries keyed by seat 1.

**5. Commands for any seat.**
- Rename the body of `Simulation::apply` to `apply_for(seat, command)`, and make `apply` call
  `apply_for(self.viewer(), command)`. `ClientSimulation` and the desktop client don't change.
- Audit what `apply_for` does for a seat that isn't the viewer. Ownership checks use `seat`.
  Presentation side effects (events, notifications, visual effects, sounds) stay
  viewer-only, through the existing `is_viewer` guards. Any check that refuses a command
  because the seat isn't human-controlled has to let agent seats through.
- Tests:
  - every command the scripted agent will use works for a non-viewer seat;
  - a command for a seat cannot touch another seat's unit or city.
- Reports are unchanged, because no code path issues non-viewer commands yet.

**6. `SeatView` and live sight for agent seats.**
- **Sight.** Live sight is computed for the viewer only. Pick one approach, and measure it in
  the headless profile ([`HEADLESS_ANALYTICS.md`](HEADLESS_ANALYTICS.md)):
  - (a) compute the agent seat's current sight when its turn starts, from its units, cities
    and shared vision, without touching the viewer's sight;
  - (b) keep live sight for every agent seat as well as the viewer.

  Option (a) is likely enough: an agent only reads its view inside its own hooks.
- **`SeatView`.** Write it with the first methods the scripted agent needs.
- **Fog test.** Put an enemy unit outside the seat's sight and check that no `SeatView`
  method reveals it. Then move it into sight and check that it appears.
- Behavior is unchanged: nothing builds a view yet.

**7. `SeatAgent`, `Prompt` and `AgentBrain`.**
- Add the public trait, the prompts, the adapter and the fallbacks.
- Raise each `Prompt` from the decision hooks of phase 3. The prompt is synchronous, so the
  rule code gets its answer at the same point the classic AI's inline decision runs today.
- Add a test-only agent that records every prompt it gets, and play it for 50 turns. Every
  prompt kind it can reach must arrive and be answered. A deliberately invalid answer must
  fall back and be traced.

**8. Selection.**
- **Headless.** Add `--seat-brain N=scripted` (repeatable) to `headless_sim`. Record it in the
  run report, so reports from mixed games say which brain played which seat.
- **Scenarios.** Add an optional per-seat `brains` field to scenario definitions
  (`crates/civcraft-scenarios`).
- **Saves.** The seat's `ControlMode` already round-trips. Add a save round-trip test with an
  agent seat.

**9. The scripted agent** (the first change in behavior, and only for seats that opt in).
- **Where it lives.** `sim/seat_agents/scripted.rs`, a root module folder: add it to
  `ROOT_MODULE_FOLDERS` in `layering_tests.rs`.
- **What it may use.** Only the public outer-layer API: `SeatAgent`, `SeatView`, `Prompt`,
  `Command`, ids and rules data.
- **Scan test.** Add a source scan like `agents/boundary_tests.rs` that fails if a file under
  `seat_agents/` names `Simulation`, `.ai.` or anything from `agents/`.
- **Behavior.** Keep it small and predictable. Its job is to be a fixed, readable opponent for
  tests and comparisons, not a good player:
  - **Production:** a fixed priority list. Settlers while under a city target; a defender
    when the city has none; then Warriors and Spearmen, Temple, Granary, Library, then
    Coinage.
  - **Research:** the cheapest tech available.
  - **Government:** the best one it knows, in a fixed order.
  - **Units:**
    - settlers found a city at the nearest legal site;
    - military units fortify in the nearest of their own cities;
    - workers are set to `Automate`, which uses the shared auto-work service.
  - **Diplomacy:** decline every offer and never propose one.
  - **Prompts:** keep a captured city, and abstain from elections.
  - **Randomness:** none. Add a test that a scripted seat's turn leaves the game's random
    state unchanged.

**10. Optional: the scripted agent in its own crate.** Move `seat_agents/scripted.rs` into
`crates/civcraft-agents`. That crate depends on `civcraft-sim`, and the headless and desktop
binaries register its agents in the brain table. This proves the outer layer works across a
crate boundary, and it is the shape a networked or language-model agent would take. Skip it
if the registration hook turns out awkward. The scan test in phase 9 already keeps the agent
on the public API.

**11. Documentation.**
- Add a "Computer players" section to AGENTS.md. It covers:
  - the two layers;
  - the two seat predicates;
  - that new brains implement `SeatAgent`, not `Brain`;
  - that classic stays the default.
- Move this file under "Completed plans" in `docs/README.md`.
- Add a status note to the architecture review: follow-up 6 is partly addressed.

## Acceptance (every phase)

- **Rust checks.** `scripts/check-rust.sh`: fmt, workspace and headless clippy, nextest and
  doc tests.
- **Desktop configurations.**
  `cargo clippy --all-targets --features desktop-audio,ui-review -- -D warnings`, then
  `cargo build --no-default-features --features desktop-audio --bin civcraft`.
- **Phases 0–8.** `scripts/split-baseline.sh compare BASELINE NEW` says "all reports match",
  and the golden save test is unchanged.
- **Phases 8–9.** `SEED=42 scripts/run-scenarios.sh` passes, and so do seeds 7 and 99. There
  were 82 scenarios at `33ce77d6`. Add at least one scenario with a scripted seat. Examples:
  - "the classic AI beats a scripted seat on a small map by turn 150";
  - "a scripted seat founds cities and survives to turn 100".
- **Layering and boundary tests** pass, with no new `BACK_EDGES` or `ALLOWED` entries.

## Risks

- **A mis-classified `is_ai_controlled` site** in phase 2 changes nothing until a non-classic
  seat exists, so the baseline won't catch it. Review the list in the phase 2 commit, and rely
  on the phase 4 stub test and the phase 7 recording test.
- **Diplomacy** is the least tidy part (phases 3 and 7). If `evaluate_offer` gets too big to
  extract cleanly, ship the first version without it. Agent seats then decline every offer
  through one early return at the top of the offer path, and the scripted agent doesn't
  propose.
- **Prompts the client handles itself.** Some decisions a person makes may exist only as
  client screens, with no `Command` behind them. Phase 7 finds them. For each one, either add
  a `Command` or leave that decision to a fixed rule for agent seats, and record which.
- **Sight cost.** Computing sight per agent seat (phase 6) is the one new per-turn cost. Check
  the headless profile before and after.
- **View drift.** `SeatView` and the client's views answer similar questions. When a view
  method needs logic beyond a lookup, share the rule method with `client_views/` rather than
  copying it.

## Open questions for the owner

1. **Handicaps.** Should agent seats get the difficulty level's AI bonuses and penalties? The
   plan says yes: every computer player plays by the same rules, so comparisons between
   brains are fair.
2. **Name.** "Brain" (inner) and "seat agent" (outer) are working names. Freeciv says "AI
   type". Pick names before phase 1, because they end up in the CLI flag, the save variant
   and AGENTS.md.
3. **Desktop.** When the client should offer a brain choice in new-game setup. This plan stops
   at headless runs and scenarios.
4. **Phase 10.** Whether to put the scripted agent in its own crate. It is optional.
