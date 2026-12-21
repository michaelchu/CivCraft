# Writing a computer player

A guide for whoever writes the next AI after Sonata. The rules behind it are in
[`AGENTS.md`](../AGENTS.md) ("Computer players"), the interface design in
[`2026-12-12-ai-interface-design.md`](superpowers/specs/2026-12-12-ai-interface-design.md)
and Sonata's design, with its evidence wave by wave, in
[`2026-12-12-sonata-ai-design.md`](superpowers/specs/2026-12-12-sonata-ai-design.md)
("the Sonata spec"). This page tells you where things are and what Sonata learned; it
does not repeat the specs.

## Where an agent lives

An agent is a type in `crates/civcraft-agents/src/` that implements
`civcraft_sim::agent_api::SeatAgent`. Sonata is `sonata.rs` plus the folder
`sonata/`; the small `scripted.rs` is the simplest complete example.

Register it in `AGENTS` in `crates/civcraft-agents/src/lib.rs`:

```rust
AgentEntry { id: AgentId(4), name: "yourname", agent: &yourname::YourName },
```

The id is saved with every seat the agent plays, so **an id is never reused**,
even after an agent is removed (1 is `scripted`, 2 is `sonata` and 3 is
[`sonata-director`](SONATA_DIRECTOR.md)). The name is what
`--seat-agent` and the harness use. `AGENTS` is a constant: the crate holds no
`static`. `headless_sim` hands the whole registry to the runner
(`src/headless_sim.rs`), so a registered agent can be seated at once.

## The interface in brief

Everything is in `crates/civcraft-sim/src/sim/agent_api.rs` and its folder.

- `SeatAgent::take_turn(&self, turn: &mut SeatTurn)` plays the seat's turn.
  `turn.view()` is a `SeatView`; `turn.apply(Command)` sends one validated command
  and returns whether the game accepted it; `turn.memory()` is the seat's saved
  bytes; `turn.trace(kind, detail)` reports on your own play (below).
- `SeatAgent::answer(&self, view, memory, prompt) -> Command` answers a `Prompt`
  the rules raise off your turn: `ChooseProduction`, `ChooseResearch`,
  `ChooseGovernment`, `DealOffered`, `CaptureCity`, `FreeAdvance`, `HoldElection`,
  `Vote`. The answer must be a command of the prompt's kind; anything else takes
  the neutral default and is traced as invalid. `Prompt` is `#[non_exhaustive]`:
  keep a fallback arm.
- Decisions your own commands raise during your turn (a captured city, a free
  advance) wait in `view.pending()`; whatever is still waiting when `take_turn`
  returns takes the default.
- `SeatView` is what a person in the seat could know: own cities and units in
  full, the remembered map (`tile`, `known_tiles`), seen rival units and cities
  (`known_cities`), relations, diplomatic news, combat forecasts, tile yields,
  travel turns, government estimates and the rest. Read its doc comments; Sonata's
  spec lists the queries added for it under "View additions".

When planning a crossing, `SeatView::boarding_target` previews which of the
seat's own carriers the boarding command would use. In a crowded port this
can be an Army or another ship. `boarding_target_after` takes additional
bookings in slots to preview later passengers. Recheck after each actual
boarding. Use
`is_sentry` to distinguish a standing watch from other orders and
`sea_corner_blocked` to check a diagonal step on the known chart. Unknown
terrain can still block the actual move. Use `sea_safety` for safe end turns
and let the command perform the final legality check.

For a reinforcement order, compare the travel duration with the warning window.
Import these types from the agent API.

```rust
use civcraft_sim::agent_api::{Departure, SeatView, TilePos, TurnDuration, UnitId};

fn can_arrive(view: &SeatView<'_>, unit: UnitId, city: TilePos, deadline: TurnDuration) -> bool {
    view.travel_time(unit, city, Departure::CurrentTurn)
        .is_some_and(|eta| eta <= deadline)
}
```

Build a destination with `TilePos::new(city.x, city.y)`. The current turn counts
even when a unit has spent its moves. Use `Departure::NextTurn` to start with
a fresh allowance and count from that turn. A unit already there takes zero
turns. An unseen unit, an invalid row or an unreachable destination returns
`None`. The view wraps columns and uses the seat's remembered terrain.

Use `view.campaign_turn().saturating_add(duration)` to calculate an absolute
deadline. The result is a `Turn`. Sonata keeps a plan through its expiry turn
when restoring memory, provided it still has a living member.

Use `view.player_slot()` for the observer's roster slot. Treat it as local to
the current campaign. Pass a deal's typed ID to `Command::cancel_deal(id)`.
The engine checks ownership and the end of the agreement's minimum term.

Build a rate command with `EconomicRates::new(science, tax, luxury)` and
`Command::set_rates(rates)`. The constructor returns `None` for invalid
splits. A valid split can still exceed the government cap or be refused during
revolution. Use `rates.allocate(trade)` for rounded amounts before bonuses
and `rates.as_array()` for projections that take the three percentages.

For the economics of a decision, use the seat's projections. `budget_at_rates`
includes the current production of Wealth. `recurring_budget_under` evaluates
another government without relying on Wealth. `unit_support_under` gives free
slots and the marginal price for planning several new units. `site_output`
takes the agent's own potential yields for a known location. `courthouse_gain`
compares a city's current workforce with and without the improvement. These
are fixed-workforce estimates, so measure their errors against real turns.

For static rules and pure map geometry that do not read live simulation state,
prefer the shared exports on `agent_api` over duplicating formulas in an agent:

- **Staggered-grid geometry** (`civcraft_rules::world::topology`, re-exported
  through `agent_api`): `TilePos`, `MapOffset`, `EightWayDirection`,
  `EIGHT_WAY_DIRS`, `staggered_offset`, `unwrapped_step_distance`,
  `wrapped_step_distance`, `staggered_ring`, `staggered_fat_cross` and
  `eight_way_direction_between`. Sonata wraps these in a thin `Grid` adapter
  and shared `TileGrid<T>` storage (`sonata/geometry.rs`) used by both land
  connectivity (`sonata/campaigns.rs`) and naval routing (`sonata/naval.rs`).
- **Published building effects** (`published_building_effects(building, government)`):
  reads **nominal** city-level gold, luxury, science and shield percentage
  bonuses and content-face counts directly from the campaign's authoritative
  effect table, keeping static gameplay constants separate from agent-specific
  valuation heuristics. It evaluates only nominal standalone building
  requirements (city building, optional player government, Factory prerequisite
  for power/manufacturing plants, and city mutual-exclusion guards); live
  city-specific state, obsolescence, and empire/continental wonder bonuses stay
  in the full gameplay evaluator.
- **Sonata campaign layout** (`sonata/campaigns.rs` and `sonata/campaigns/`):
  `campaigns.rs` coordinates unit classification and `Land` connectivity while
  `forecast.rs`, `targeting.rs`, `planning.rs`, `reinforcement.rs` and
  `execution.rs` own combat/siege forecasting, target appraisal, campaign
  lifecycle review, buildup/reinforcement and tactical execution.
- **Cross-revision Sonata equivalence** (`scripts/sonata-baseline.sh` and
  `scripts/validate-sonata-baseline.py`, sharing core stream/check validation
  with `scripts/validate-baseline.py` via `scripts/baseline_validation.py`):

  ```sh
  # Generate reference evidence on the baseline revision and candidate evidence
  # on the refactored revision (use fresh directories outside the checkout):
  scripts/sonata-baseline.sh generate /tmp/civcraft-sonata-before
  scripts/sonata-baseline.sh generate /tmp/civcraft-sonata-after

  # Compare behavioral equivalence (reports pre-existing baseline failures loudly):
  scripts/sonata-baseline.sh compare /tmp/civcraft-sonata-before /tmp/civcraft-sonata-after

  # Require every scenario to pass (exits 2 if any scenario fails):
  scripts/sonata-baseline.sh compare --strict /tmp/civcraft-sonata-before /tmp/civcraft-sonata-after

  # Pin an explicit allowlist of acknowledged pre-existing scenario failures:
  scripts/sonata-baseline.sh compare --expected-failures known-failures.txt \
    /tmp/civcraft-sonata-before /tmp/civcraft-sonata-after

  # Run automated positive & negative validation tests (no game build needed):
  python3 scripts/test_split_baseline.py
  python3 scripts/test_sonata_baseline.py
  ```

  - **Complete evidence rules & mandatory save decoding:** Each directory is
    validated independently before comparison: valid `manifest.json` matching
    the independent workload contract (all registered `sonata-*` scenarios,
    seeds 42/7/99 for 60 turns on tiny Genesis with `--seat-agent 1=sonata`,
    plus a 10-turn save/load continuation from seed 42), 1:1 `status.txt`
    agreement with terminal report outcomes, complete turn windows (or
    legitimate `game_over`), non-empty valid JSONL `snapshots` plus valid
    `events`/`changes`/`shared_values` (matching record and byte counts, no
    traversal or reuse), PNG signature checks when minimaps are present, and
    valid `CIVCRAFT` campaign save headers. By default, authoritative save
    decoding is **mandatory** and requires an executable release `headless_sim`
    (build with `cargo build --offline --release --no-default-features --features scenarios --bin headless_sim`):
    every `.save` file is decoded and advanced 1 turn to verify campaign seed,
    expected `final_turn`, and `agents["1"] == "sonata"`. A missing or
    non-executable simulator fails validation rather than falling back silently.
    Explicit `--skip-save-decode` enables reduced validation (header/version/size
    checks only, primarily for synthetic unit tests), prints a prominent
    warning, and labels integrity as `PASS (reduced: save decode skipped)`.
    Identically incomplete, truncated, or wrong-seed-substituted directories
    always fail validation.
  - **Normalization vs byte-identical comparison:** Only `elapsed_seconds`,
    `git_commit`, `working_tree_dirty`, `report_path`, and machine-specific
    `.save`/`.json` CLI paths (normalized to basenames) are excluded from JSON
    comparison. All deterministic sidecars (`changes.jsonl`, `events.jsonl`,
    `snapshots.jsonl`, `shared.jsonl`, `minimap.png`) and `.save` campaign files
    (including serialized Sonata `AgentMemory`) are compared byte-for-byte.
    Bookkeeping `.report-lock` files are inventoried separately.
  - **Exit codes & reporting semantics:** `0` = evidence valid, behavior
    equivalent, and either all scenarios pass (`Equivalent and all scenarios passed`),
    identical pre-existing failures occur in default mode
    (`Equivalent with pre-existing scenario failures`), or all pre-existing
    failures match an explicit `--expected-failures` allowlist
    (`Equivalent with acknowledged baseline failures`); `1` = evidence integrity
    failure, behavioral divergence, new/changed scenario failure, or
    unacknowledged failure under `--expected-failures`; `2` = evidence valid
    and equivalent, but `--strict` rejected failed scenarios
    (`strict validation rejected failed scenarios`).
  - **What it proves / does not prove:** Proves deterministic equivalence of
    Sonata decisions, campaign reports, sidecars, and saved memory across the
    registered Sonata scenarios and 60-turn + resumed mixed campaigns. Does not
    prove that pre-existing failed scenario expectations are correct, nor does
    it replace long 540-turn `scripts/split-baseline.sh` runs or full per-command
    RNG tracing.
  - **Example comparison summary:**

    ```text
    Evidence integrity: PASS
    Reference revision: 536ce2af
    Candidate revision: b6dc4f55
    Registered scenarios: 36
    Campaign runs: 4
    Substantive files compared: 40 reports, 164 sidecars/saves (bookkeeping locks: 40/40)
    Behavioral equivalence: PASS
    Scenario correctness: 32/36 passed
    Pre-existing scenario failures: 4
    New scenario failures: 0
    Changed scenario outcomes: 0
    Deterministic evidence mismatches: 0

    Overall: Equivalent with pre-existing scenario failures
    ```

A turn may send at most 10,000 commands (`MAX_COMMANDS_PER_TURN`). A refused
command costs nothing but the count; Sonata keeps its refusals in its turn
statistics (`sonata::turn_stats`) to spot loops.

## Fog and the boundary

An agent must never read what the seat could not know. Two things enforce the
boundary, and both run in the regular test suite:

- **The crate facade.** `src/layering_tests.rs` (`SIM_FACADES`) lets
  `civcraft-agents` import `civcraft_sim::agent_api` and nothing else. The
  in-crate counterpart is `crates/civcraft-sim/src/sim/layering_tests.rs`
  (`cargo test --offline -p civcraft-sim --lib layering`).
- **The source scan.** `scripted_never_names_the_simulation` in
  `crates/civcraft-agents/tests/scripted.rs` reads every source file of the
  crate: no `Simulation`, no `civcraft_sim::` path other than `agent_api`, no
  `static`, `thread_local!`, `OnceLock` or `Mutex`.

When you need something the view lacks, add a query to `SeatView` under
`crates/civcraft-sim/src/sim/agent_api/view/`, computed from the seat's own records
(its remembered tiles, its cities, public rules), with a test next to it that a
hidden fact does not change the answer. The tests in `view/air/tests.rs` (a hidden
unit on a known airfield) and `view/sea/tests.rs` (a rival ship's cargo) are good
models. Run `cargo test --offline -p civcraft-sim --lib agent_api` after any change.

## Memory

`AgentMemory` is a `Vec<u8>` saved and cloned with the game, at most 64 KiB
(`MAX_MEMORY_BYTES`). It is the agent's only state: `self` must not change, and a
copied or loaded game must play exactly as the original (the
`a_sonata_game_saves_loads_and_continues_identically` and
`two_sonata_runs_with_the_same_seed_match` tests in
`crates/civcraft-agents/tests/sonata.rs` check this).

- Encode it yourself, **version byte first**. Bump the version whenever the layout
  changes and keep a round-trip test per block. Sonata writes version 13.
  It reads versions 8 and 9 with the baseline policy and version 10 with the
  saved tuning values and default planning options. Version 11 keeps the
  four original planning options with flexible science disabled.
- To support `--agent-profile SEAT=PATH`, implement `SeatAgent::configure_profile`.
  The runner passes the text of an explicit file or `None` after seat assignment.
  Return the resolved settings for the report in both cases. Store the full
  policy in the seat's memory and preserve the rest of its notes. Sonata rejects
  unreadable memory at configuration time so a failed restore cannot silently
  change the policy under test. See [Sonata profiles](SONATA_PROFILES.md).
- Cap every list (Sonata has `MAX_PLANS`, `MAX_ASSIGNMENTS` and so on) and test the
  encoded size of a full memory against the 64 KiB limit.
- Keep turn-specific notes in the decoded struct and leave them out of the
  save. For example, Sonata tracks units reassigned this turn in `released`.
- Determinism: iterate in a fixed order (`BTreeMap`/`BTreeSet`, sorted vectors) and
  derive any randomness from the view, never from the clock or a global.

## Imagining

`SeatView::imagine(&Assumptions)` builds a private game from what the seat knows
(unseen terrain, advances and wonders elsewhere are your assumptions). It holds no
AI: rivals move only when you move them (`ImaginedGame::apply_as`). Use `copy` to
branch and `advance_turn` to play forward. The budget, per agent seat per
`end_turn`, shared by every imagined game and copy (the table in `AGENTS.md`):
10 imagined turns, 32 games built, 10,000 commands
(`IMAGINED_TURNS_PER_TURN`, `IMAGINED_GAMES_PER_TURN`, `IMAGINED_COMMANDS_PER_TURN`).

`imagine` returns `None` when imagining is off (`headless_sim --no-imagine`, or
`Simulation::set_imagining(false)`) or the budget is spent. Every use must have a
fallback that plays sensibly without it; the harness runs the same games with
`--no-imagine` to prove it (`--imagine-pair`).

## Reporting on your own play

`SeatTurn::trace(kind, detail)` emits an `agent.trace` event. It changes nothing in
the game. At most 256 reports are kept per turn (`MAX_TRACES_PER_TURN`); past that
one `agent.trace_limit` event is emitted and later reports are dropped, and the
harness then fails the game's `traces_complete` check, because a dropped report
could have been a fault. Kinds are clipped to 64 bytes and details to 512.

- A kind starting with `fault_` fails the harness: use it for breaches of your own
  rules (Sonata reports `fault_unassigned_unit` and `fault_plan_expired`).
- The `seats` analyzer (`crates/civcraft-headless/src/analytics/analyzers/seats.rs`)
  counts every kind and reads a small vocabulary for three checks: `expansion` at
  each strategy review, `city_threat` for each city a seen enemy at war can reach,
  and `campaign_launched` with the campaign end, `campaign_losses` and
  `campaign_released` reports. Their fields are documented in the analyzer's header
  and in Sonata's `sonata/audit.rs`. An agent that makes no `expansion` report has
  those three checks listed as "not judged" instead of passed.

## Running and judging it

Build release once (`cargo build --offline --release --bin headless_sim`), then:

```sh
target/release/headless_sim --seed 42 --turns 200 --seat-agent 1=yourname \
  --analytics government,seats --report /tmp/yourname-42.json
```

`--seat-agent SEAT=NAME` may be repeated; seats count from 0. See
[`docs/HEADLESS_ANALYTICS.md`](HEADLESS_ANALYTICS.md#agent-seats) for the report
fields and `--no-imagine`.

`scripts/check-sonata.sh` judges any registered agent by the Sonata spec's
"Evaluation" checks:

```sh
scripts/check-sonata.sh --agent yourname --jobs 4 --out /tmp/yourname-check
scripts/check-sonata.sh --agent yourname --seeds 42,7 --turns 60 --imagine-pair
```

It runs every scenario named `yourname-...` at seeds 42, 7 and 99, then a game per
seed (12 by default) with your agent in `--seat` and the classic AI elsewhere, and
prints one table of checks per game; it exits non-zero on any failure. Its header
lists every check and the report field behind it. To judge a new criterion, add the
field to the `seats` analyzer (with a unit test there), then a row to `game_table`
in the script. Keep "reference only" figures out of the checks. A 12-game run takes
roughly 25 to 40 minutes on 4 cores.

## Writing a focused scenario

A focused scenario stages one behaviour and checks it in a few turns. Sonata's live in
`crates/civcraft-scenarios/src/scenarios/definitions/sonata_*.rs`;
`sonata_home_guard.rs` is a compact example. The pattern:

1. A `Scenario::new("yourname-thing", 1, ScenarioKind::Runtime { control:
   Control::Human, world: RuntimeWorld::Custom, setup })` with `.turns(N)` and
   `.agents(&[(SEAT, "yourname")])`; the runner seats the agent.
2. `setup` builds the map with `WorldBuilder` (cities, units, treasury, known
   tiles, diplomacy), then `capture_known_tiles` for the agent's seat.
3. A `ScenarioRun` that lists the trace kinds it reads (`trace_kinds`), records
   what it needs each turn in `observe_turn`, and returns its `Check`s from
   `finish`. Judge outcomes in the game state (a city taken, defenders present),
   and use the agent's traces only to explain them.
4. Register it in the list in `definitions.rs`.

Add a parallel control where the claim is comparative (Sonata's
`sonata-siege-control` shows the same force failing without siege units). Run it with
`headless_sim --scenario yourname-thing --seed 42`. See
[`docs/SCENARIOS.md`](SCENARIOS.md) for the architecture.

## Lessons from Sonata

The evidence for each is in the Sonata spec's "Owner decisions", wave by wave.

- **Judge by totals over many seeds.** A game is chaotic: one changed decision
  early moves every later turn, so a change "fixes" one seed and breaks another by
  luck. Compare per-seed tables and 12-seed totals (cities lost and taken,
  campaigns launched and captured, final cities, score) before and after, and
  distrust any single game.
- **Keep science funded.** Wave 8C found cities falling because a reserve rule had
  set science to 0-10% for 50-90 turns while gold sat idle; Spearmen then met
  Legionaries. Sonata now keeps a science floor whenever the treasury can carry the
  deficit.
- **Protect Workers and Settlers.** Workers cost a citizen; losing them to one enemy
  Archer stalled growth in whole games. Keep civilians off tiles a seen enemy
  reaches, and recheck a Settler's site when a war starts.
- **Imagining must earn its cost.** Budget it, switch each use on a constant, and
  compare full games with it on and off. Sonata's site tie-break was built,
  measured, switched off and later removed; its siege comparison stayed only
  because a scenario fails without it.
- **One constants block per change.** Sonata's `sonata/constants.rs` has one block
  per wave, each constant with why it has its value and whether it is a design
  choice. It makes a wave easy to review, tune and revert.
- **Every plan ends.** Give every plan an expiry and every unit a job, and report
  breaches as `fault_*` traces; that designs out the classic AI's dangling wars and
  idle armies.
- **Design out flip-flops.** Decide posture and government only at reviews, make a
  change repay its cost, then commit for a while.
- **Measure what you fix.** Before changing play, add the trace or analyzer field
  that shows the fault, so the fix can be measured and the check cannot pass
  vacuously.
