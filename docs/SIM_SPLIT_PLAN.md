# Splitting the `sim` module and `Simulation` struct (plan)

**Status: completed (2026-12-09).** This plan is finished and kept as a decision record; see the outcome below. It is not a list of open work.

Reviewed 2026-12-09 against `main` bc418643. The first version of this plan (measured at
1d67b416) ended in "`civcraft-sim-core` + `civcraft-ai`". The review below found four
blockers in that last step, a cheaper first crate cut, and a missing payoff check, so the
order of steps changed. Step numbers in `ARCHITECTURE_EVALUATION.md` (A1 "steps 2–5", A2,
D9) refer to the **old** numbering; the table at the end maps them.

## Outcome (2026-12-09)

The goal of this work is a clearer architecture and organization, not build speed. Against
that goal:

| step | result |
| --- | --- |
| 0. Baselines, save byte test, timings | **Done.** `scripts/split-baseline.sh` and the golden save-bytes test stay as the safety net for later refactors. |
| 1. Root cleanup | **Done.** |
| 2. Directory grouping | **Done.** Eleven group folders; the `sim/` root went from 110 files to 26 (see "Step 2 layout"). |
| 3. `civcraft-sim-client` crate | **Not done, not planned.** The client views are 97 inherent `impl Simulation` methods and need about 145 items from core, with back edges from core; moving them is a refactor, not a move, for a measured saving of about 0.5 s per client edit (see "Step 3 surface"). They stay in core, grouped with the rest. |
| 4. Owned sub-states | **Skipped.** Cosmetic: the eight fields that couple everything stay where they are. |
| 5. Explicit AI boundary inside the crate | **Done (2026-12-09), with a documented remainder.** 82 direct world writes measured (not about 35); 70 now go through named rule methods, `agents::turn` is the one turn-to-AI entry point, the six "clones" turned out to be test fixtures (documented), and `agents/boundary_tests.rs` enforces it. Left in place: the AI's own advice slots on `City`, the back edges from core into `self.ai.*`, the governor's own state. See "Step 5 results". |
| 6. `civcraft-ai` crate | **Skipped** on the step 0 timings (see "Step 0 results"). |

No crate is split off `civcraft-sim`. What remains of the original idea is step 5.

## Measurements

`Simulation` has 44 fields (`sim.rs`, 809 lines at 1d67b416; 764 lines on 2026-12-10). Non-test files touching each field (via
`self.`/`game.`/`sim.`), measured at 1d67b416:

| reach | fields |
| --- | --- |
| everywhere (60–131 files) | players 131, cities 118, units 105, map_wrap 82, turn 66, trace 62, tiles 60, ai 60 |
| broad (10–42) | diplomacy 42, civilization_count 25, goto_orders 24, list_order 16, year 14, space_race 13, nation_scores 13, game_over 13, game_rules 12, city_records 11, religion 10, completed_wonders 10 |
| narrow (≤9) | random, notifications, ids, governors, observed_map, visual_events, trade_routes, global_advances, visibility_refresh, conquests, caches, year_0_hack, world_seed, volcanoes, recon_revealed_tiles, outbreaks, climate, human_build_preferences, government_adoptions, game_result, founder_phase, built_units_for_human, map_seed |

Code sizes (lines, main bc418643; the sim crate is about 114k with about 28k of that test code):

| area | lines |
| --- | --- |
| `ai/` 4.8k + `advisors/` 7.6k (the old plan had these two swapped) | 12.4k |
| `ai_*.rs` (economy, strategy, memory, traits) | 0.6k |
| `government/advisor*` + diplomacy AI (needs, war planning, trade policy, attitude) | 3.1k |
| AI-driven unit work: offense, guards, exploration, settlement(+ferries), workers, leaders | 8.2k |
| **everything an "AI crate" could plausibly own** | **about 24k (21%)** |
| client layer: `client_api`, `client`, `client_views/`, `ui_review/`, `review`, `presentation/views` | 5.7k |

The AI reads the world everywhere but writes it rarely: in `ai/` + `advisors/` only 52 of
201 `self` methods take `&mut self`, and there are about 35 direct writes to
`players`/`cities`/`units`/`diplomacy` (none to `tiles` or `goto_orders`).

## Why the old step 5 (`civcraft-sim-core` + `civcraft-ai`) does not work as written

1. **Dependency cycle.** `turn.rs` calls the AI directly (`run_ai_worker_phase`,
   `run_ai_player_planning`, `share_ai_threat_routes`, `self.ai.*`). A crate cannot depend
   on a crate that depends on it. Either the turn pipeline moves to the top crate, or core
   exposes a hook trait that the AI crate implements and a composing crate injects.
2. **AI state lives inside `Simulation`** (`self.ai: AiState`, also in the save schema,
   `save/schema.rs`). Core must keep owning (or be generic over) AI state, or saves break.
3. **The AI clones the whole `Simulation` to try moves** (`ai/hunter.rs` ×3,
   `advisors/advisor_research.rs`, `advisors/advisor_production.rs` ×2). A read-only
   `WorldView` plus action sink cannot express "apply this to a copy and look". The AI
   needs `Clone` and full mutation access on the core type for those previews, or each
   preview needs a purpose-built what-if API in core.
4. **Visibility.** The crate has 643 `pub(in crate::sim)` and 218 `pub(crate)` items.
   Anything the AI calls across a crate boundary must become `pub`, undoing the C2
   narrowing (220 names in Batch 4) unless the boundary is a deliberate, listed API.
   Tests: about 28k lines of sim tests reach internals, and the `test-support` features were
   removed in `ac39c134`, so AI tests need public (hidden) fixtures from core.

Payoff is also modest: even a perfect cut leaves core at about 90k lines. The win is that an
AI edit would not rebuild core and the two crates would compile in parallel. That has to be
measured (step 0) before paying for blockers 1–4.

## Step 0 results

Measured 2026-12-09 at fc3e0ab6, macOS, 10 cores, stable cargo 1.100.0, `--offline`, separate
`CARGO_TARGET_DIR`. Method: `cargo build --workspace [--release] --timings` from an empty
target dir; then for each case append one statement to an existing function body (a
`black_box` call, so the file's function bodies really change), time the build, revert with
`git checkout`, rebuild, repeat (two runs each).

**Safety nets.** Two byte tests (`save_round_trip_re_encodes_to_identical_bytes`,
`save_bytes_match_golden`; golden = 178,202 bytes, FNV-1a 0x4d1eef8fbdf45572; regeneration
steps are in the test comment) and `scripts/split-baseline.sh` (two runs of one commit
compare identical: sidecars byte-identical, main JSON identical except `run.elapsed_seconds`,
`run.git_commit` and `run.working_tree_dirty`). Finding while writing the byte test:
`load_campaign` clears all goto orders, so a live campaign's first decode and re-encode drops
those bytes (the test clears them first); later round trips are stable.

**Clean builds (workspace).**

| profile | wall | `civcraft-sim` | after it |
| --- | --- | --- | --- |
| debug | 34 s | 21.1 s (62%; starts at 12.7 s, nothing else runs beside it except mapgen) | scenarios 1.8, headless 4.2, root 3.9 |
| release | 62 s | 34.1 s (55%; starts at 6.7 s) | scenarios 4.3, headless 6.7, root 10.2, `headless_sim` bin 21 s |

Other crates: `civcraft-rules` 3.1 s debug / 5.7 s release, `civcraft-mapgen` 1.4 / 1.6 s. So
`civcraft-sim` is the critical path in both profiles; everything downstream waits on it.

**Incremental rebuilds, debug** (seconds, runs 1 / 2; the first run after a revert is the
slower one):

| edit | `cargo build` (root) | `cargo test --no-run -p civcraft-sim` | `cargo build -p civcraft-sim` |
| --- | --- | --- | --- |
| `sim/movement.rs` (deep) | 13.7 / 7.9 | 20.3 / 10.8 | 12.9 / 7.6 |
| `sim/ai/hunter.rs` (AI) | 13.9 / 13.1 | 19.8 / 18.9 | 12.9 / 12.1 |
| `civcraft-rules/src/lib.rs`, added `pub fn` | 1.9 | 2.0 | n/a |

The rules edit is cheap because rustc's incremental cache reuses everything in sim and
downstream (a new unused item changes no body); it is not a fair comparison for a rules edit
that changes types. A deep sim edit and an AI sim edit cost about the same, 8-14 s for the
app and 11-20 s for the test binary, i.e. roughly 40-65% of a clean sim build. **Release has
no incremental compilation:** any sim edit rebuilds `civcraft-sim` and then the 21 s
`headless_sim` codegen, about 54 s whichever file is touched (movement.rs 53.9 s, hunter.rs
53.8 s).

**Estimate for an AI crate.** AI-side code is about 12-24k of 114k lines (11-21%).
- *AI edit:* only the AI crate recompiles. Even at the generous 21% share and assuming cost
  scales with lines, a 13 s debug rebuild drops to about 3-5 s (saves 8-10 s, about 65%);
  the test binary of the AI crate similar. Release: sim's 34 s becomes roughly 7 s for the
  AI crate, but the 21 s bin codegen remains, so about 54 s to about 27-30 s (about 45%).
  The scaling assumption is not measured and incremental work scales worse than linearly, so
  treat these as upper bounds.
- *Core edit (the majority of edits, since 79-89% of the code stays there):* the AI crate
  depends on core, so it rebuilds after core every time. Edits get slightly slower (a few
  seconds in debug, 7 s in release) because core can no longer overlap with AI code, and
  only the metadata-pipelined start of the AI crate recovers part of that.
- No parallel win: the two crates are a chain, not siblings. The earlier hope that they
  "compile in parallel" does not hold (AI needs core).
- *Client crate* (`client_api`, `client_views`, about 5k lines, 4%): an edit there would
  recompile only that crate (about 0.5 s by line share) instead of all of sim (8-14 s in
  debug), saving most of a rebuild for edits that touch that layer. Edits elsewhere in sim
  get no slower in any way that matters, because the client crate is a leaf compiled after
  sim. It is far cheaper to do (step 3, no back edges) than the AI cut.

**Recommendation.** Skip step 6 (the `civcraft-ai` crate): the saving is real only for edits
that stay inside the AI side, while every core edit pays slightly more and blockers 1-4
(turn cycle, `AiState` in saves, clone-based previews, public API surface) stay expensive.
Keep steps 2, 3 and 5 as maintainability work; step 3 (client leaf crate) is the cheapest
compile-time win and is worth doing first. Reconsider step 6 only if AI-tuning work becomes a
large share of edits: re-measure then with a real AI-crate prototype (all numbers above for
the AI crate are estimates, not measurements).

## Steps (each one behavior-neutral)

**Acceptance for every step:** `cargo fmt --all -- --check`; `cargo clippy --workspace
--all-targets -- -D warnings`; headless clippy (`--no-default-features --features scenarios
--bin headless_sim --bin report_read`, the configuration that broke once); `cargo test
--workspace --all-targets` and `--doc`; and a release `headless_sim` lean report at seeds 42,
7 and 99 (60 turns) plus `army-combat`, `air-warfare` and `nuclear-warfare`, identical to the
pre-step reports except file names and elapsed times. One seed is not enough: random-stream
order differs by seed.

0. **Done (2026-12-09): baseline and payoff check.** Results in "Step 0 results" below.
   - Reference reports: `scripts/split-baseline.sh generate DIR` on a clean `main`, then
     `scripts/split-baseline.sh compare BASELINE DIR` after each step.
   - Save layout: `save_round_trip_re_encodes_to_identical_bytes` and
     `save_bytes_match_golden` in `save/tests.rs`.
   - Payoff check: recommendation is to **skip step 6** (numbers below).
1. **Done: root cleanup.** `sim.rs` holds only module wiring, the struct, its constructor
   and accessors; the combat-odds and start-shuffle RNG helpers moved to `combat_rules` and
   `random_state`.
2. **Done (2026-12-09): directory grouping.** 97 of the flat `sim/*.rs` files (with their
   `foo/` folders) moved by `git mv` into eleven group folders, one commit each, every commit
   compiling in all three configurations (workspace all-targets, headless, `-p civcraft-sim`
   all-targets). Final layout in "Step 2 layout" below; commits: `affa8d7a` state/, `0aacb85d` environment/, `5b77ed52` mobility/, `e8b3be2b` unit/, `d6ac22d0` military/, `b274a418` urban/, `c3c575d9` finance/, `2f14d8b8` politics/, `00b8292d` science/, `209c424f` agents/, `c954cce1` io/, plus a doc
   commit for `sim.rs` (`3eb58f58`). No module was renamed, no visibility widened, no
   `#[path]`. Verified: fmt, clippy (workspace and headless), `cargo test --workspace
   --all-targets` and `--doc` (golden save bytes unchanged), and `split-baseline.sh compare`
   against a release build of `3db32a2d` (the tip of `main` with the Civ III Tier 1 & 2 work; the earlier `6b437557` reports went stale) (seeds 42, 7, 99, army-combat, air-warfare,
   nuclear-warfare all identical). `client`, `client_api`, `client_views`, `ui_review`,
   `review` and `presentation` stayed at the root for step 3.
3. **Extract the read/command client layer as `civcraft-sim-client`** (**Decided against:** see
   "Outcome" above; kept for the record) (new first crate cut,
   was "optionally later"). **Phase A measured 2026-12-09 at afa88870: stopped, the surface is
   too large; see "Step 3 surface" below.** `client_api` + `client` (1.0k lines) and `client_views/` (4.1k)
   are a leaf: core references them only from `sim.rs`, `raze.rs`, `presentation.rs` and a
   few test modules, and nothing in core needs them back. They need only the read and
   command surface the `civcraft_sim::client` façade already defines, plus
   `presentation/views` (the combat-clip constants and, since ORG-8, the presentation event
   view types it builds).
   - **`ui_review/` (1.9k lines) stays in core by default.** It stages screenshots by
     mutating private `Simulation` internals, so moving it would force `#[doc(hidden)]`
     mutators onto core's public surface (the same trade as step 6). It already sits behind
     the hidden `review` façade; keep it there unless step 5's visibility list shows the
     mutator set is small.
   - **No re-export from `civcraft-sim`.** `civcraft-sim-client` depends on `civcraft-sim`,
     so `civcraft-sim` cannot re-export it (a Cargo cycle). Only the root crate and
     `clippy.toml` use `civcraft_sim::client`/`::review` today (`src/lib.rs`,
     `src/client/*`, six `clippy.toml` paths), so point them at `civcraft_sim_client`
     directly. If a re-exporting name is wanted later, it needs the step 6 façade crate
     above both.
   - The crate-wide `#![cfg_attr(not(feature = "desktop"), allow(dead_code))]` in `lib.rs`
     can go only for what leaves core. `ui_review` and the desktop-only presentation code
     that stay behind keep a narrower `cfg_attr`; do not delete it blindly (C2 tail).
4. **Group the narrow fields into owned sub-states, only where it pays.** The candidates
   are `Campaign` (world_seed, map_seed, civilization_count, game_rules), `Calendar`
   (year, year_0_hack, game_over, game_result), `HumanSide`, `Presentation` (visual_events,
   notifications only) and `WorldEvents`, following `caches::QueryCaches` / `ai::AiState`. This is
   cosmetic for coupling: the eight "everywhere" fields stay. Two corrections from review:
   `recon_revealed_tiles` is gameplay visibility state (written by `aviation.rs`, read by
   `observed_map.rs`, cleared in `advance_turn_clock`), so it goes with `observed_map` and
   `visibility_refresh`, not `Presentation`; and `turn` is not a narrow field (66 files),
   so it is its own commit, after routing reads through a `turn()` accessor. Do a group only if it removes
   a real cross-module dependency or step 5 needs it; skip the rest. Needs the step 0 byte
   test; one commit per group.
5. **Make the AI boundary explicit inside the crate.** No new crate yet.
   - Move the ~35 direct AI writes to world state behind rule methods (count
     `self.<field> =` / `.push` / `.insert` in `ai*`/`advisors` first, as step 0 data).
   - Decide the preview pattern: keep `Simulation: Clone` for previews, or replace each
     of the six clone sites with a what-if method. Record the choice.
   - Give turn processing one narrow AI entry point (a trait or a single module with a
     small `pub(in crate::sim)` API), so the turn → AI call is one seam, not many.
   - Where the AI calls rule code, list the exact methods it needs; that list is the
     future public API (blocker 4). No blanket `pub`.
   **Done 2026-12-09:** see "Step 5 results" (measurements in "Step 5 boundary: measurements").
   Use two patterns, because the AI is two different kinds of code:
   - **Pure advisors** (production, research, government, governor layout, spending): take
     a read-only `&WorldView` and return a typed decision. These fit a view cleanly.
   - **Imperative drivers** (unit, worker, offense, settlement, exploration loops): one
     unit's move immediately changes tiles, visibility, units, `AiState`, caches and RNG,
     and the next unit plans against that. A batched action sink would change behavior or
     RNG order. They take a `&mut` rule-execution façade (read-only queries plus immediate
     rule methods, like `Drive` for scenarios) and `&mut AiState`.
   A `WorldView` for the first group is optional and only worth it if the clone sites go
   away.
6. **`civcraft-ai` crate, only if step 0 shows a payoff and step 5 is done.** (**Skipped:** the
   step 0 timings show no payoff; see "Outcome" above; kept for the record.)
   - The AI crate depends on core, so the turn → AI calls cannot be direct. Choose one:
     (a) a thin top-level `civcraft-sim` crate above both core and `civcraft-ai` owns the
     turn pipeline and `save`; or (b) core defines an `AiDriver` trait, calls it from
     `turn.rs`, and a composing crate injects the real implementation. Either way the
     persistent AI data core and its saves depend on stays in core: `AiState`, the
     `SavedAi` fields in `save/schema.rs` (war plans, settlement targets, ferries,
     government cache, guard targets), and the policy data core rules read
     (`ai_strategy`/`ai_traits` are used by `diplomacy/trade_policy.rs`, and core calls
     `reconcile_city_workers` and `refresh_city_governors` from `cities/production.rs`).
     The `civcraft-sim` name stays as a re-exporting façade so consumers do not change.
   - AI tests move with the AI crate; shared fixtures come from a public, `#[doc(hidden)]`
     module in core (no Cargo feature).
   - Scope decides whether it is worth it. `ai/` + `advisors/` alone are about 12–14k
     lines (about 11%); with the AI-driven unit work (offense, workers, settlement,
     exploration, guards, ferries, leaders, governors) the AI side is about 22–25% of the
     sim. The extra modules are entangled with movement and pathfinding rules, so move each
     one only after step 5 shows its calls into core are a small, listed API; the step 0
     timings say whether the smaller crate is still worth it.

## Step 5 boundary: measurements (Phase A)

Measured 2026-12-09 at `50fdffcc` on non-test source only (every `#[cfg(test)]` item and
`tests`/`*_tests` file excluded). "AI code" is `sim/agents/` plus `urban/governor*`,
`politics/government/advisor.rs` and `politics/diplomacy/{needs,war_planning,trade_policy,attitude}.rs`
(about 21.8k lines in 51 files). Paths below are relative to `crates/civcraft-sim/src/sim/`.
Method: a scripted scan for assignments, `push`/`insert`/`remove`/`retain`/`get_mut`/`iter_mut`/
`entry`/`clear`/`mem::take`/`&mut self.<field>` on every `Simulation` field, then every hit read
in context; writes through `&mut self` helper methods are item 3 below.

**Correction to the plan's numbers.** The "about 35 direct writes (none to `goto_orders`)" counted
assignments and collection edits. It missed method-style writes: `self.goto_orders.set/cancel`
appears **42** times in AI code. Total direct writes to non-AI world state: **82 sites**
(42 goto, 40 others). 62 of them are rule operations or hypothetical edits that can move behind
rule methods (groups 1-7); 19 are planning-scope flags, AI-owned slots and the governor feature's
own state (groups 8-10).

### 1. Direct writes by rule operation

| # | rule operation | sites | where (file:line) |
| --- | --- | --- | --- |
| 1 | **Set unit goto** (`goto_orders.set`) | 23 | agents/ai/assault_transports.rs:234,249,250,571,591,599,650; agents/ai/city_defense.rs:217,525; agents/ai/ground_invasion.rs:72,90,108,521,537; agents/ai/hunter.rs:266; agents/ai/unit_automation.rs:13; agents/ai/unit_dispatch.rs:273; agents/exploration.rs:723; agents/guards.rs:687,703; agents/settlement_ferries.rs:764; agents/workers.rs:281,357 |
| 2 | **Cancel unit goto** (`goto_orders.cancel`) | 19 | agents/ai/assault_transports.rs:330,342,346,553 (through the `sim: &mut Self` closure); agents/ai/city_defense.rs:172; agents/ai/ground_invasion.rs:127; agents/ai/hunter.rs:259,297; agents/ai/unit_dispatch.rs:94,259,280; agents/guards.rs:672,718; agents/workers.rs:301,333,338,347,355,369 |
| 3 | **Set a unit's activity** (`unit.state = Idle/restore`) | 5 | agents/exploration.rs:606 (Idle before a goto walk), 655 (restore the caller's state afterwards); agents/guards.rs:317; agents/workers.rs:319 (Sentry to Idle), 325 (Fortifying to Idle) |
| 4 | **Other unit fields**: `automated = false` (2), `clear_work()` (1), `home_city`/`home_order` (2) | 5 | agents/ai/unit_automation.rs:61; agents/workers.rs:344 (automation ends), 312 (clear work); agents/ai/assault_transports.rs:244 (give a boarded troop a home city); agents/leaders.rs:68 (new Army's home) |
| 5 | **Rush production with a Leader** (`city.shields = needed; bought_production = true`) | 1 | agents/leaders.rs:147 |
| 6 | **Change tax/lux/sci rates**; **propose a treaty / schedule next offer / adjust trust** | 1 + 5 | players: agents/ai_economy.rs:201. diplomacy relations: politics/diplomacy/needs.rs:511 (`offer = Some`), trade_policy.rs:390 (`offer_after`), attitude.rs:298 (`trust[side]` decay), war_planning.rs:707 (trust penalty), 954 (trust read-modify-write) |
| 7 | **Hypothetical what-if edits in place, restored afterwards** (not rule operations: they evaluate a candidate on the live state) | 4 | agents/advisors/advisor_buildings.rs:401 and 417 (push then pop a building, plus `completed_wonders` for a great wonder); agents/advisors/advisor_gold.rs:459 and 461 (hold `gold`); politics/government/advisor.rs:184,185 and 221,222 (switch `government` and `rates`, then `arrange_government_workers`); agents/workers/planning.rs:443 and 452 (swap a virtual `Tile` in with `tile_mut`) |
| 8 | **Planning-scope flags on core state**: `founder_phase` (2), `list_order` begin/sync/end planning (3 calls), `visibility_refresh` begin/end batch (2) | 7 | agents/workers.rs:414,454; agents/ai/planning.rs:365,367,373; agents/exploration.rs:610,650 |
| 9 | **AI-owned data stored on world records**: the `ai_*` slots on `City` (`ai_settlement_choice/next`, `ai_building_choice/next`, `ai_domestic_tech_wants/rates/next`) | 4 | agents/advisors/advisor_production.rs:35 (invalidate), 95, 223, 1266 (restore after a preview); agents/advisors/advisor_research.rs:102 |
| 10 | **Governor feature state** (`governors.*`, `City.worked_tiles/specialists`): the governor is player-facing automation whose rules live in `urban/governor*` itself, so these are the rule module writing its own state | 8 | urban/governor.rs:140,188,189,191; urban/governor_production.rs:409,411,456,478,535 |

Writes to `ai.*` (war plans, memory, guard targets, ferries, hunter targets, caches) are AI state
and are not counted. No AI code writes `tiles` (other than the virtual-tile swap in group 7),
`random`, `ids` or `trace` state except two `std::mem::take(&mut self.trace)` / restore pairs
(advisors/advisor_production.rs:1240,1272, the silent in-place preview) and trace counters/events,
which are observation. Total: 23+19+5+5+1+6+4+7+4+8 = 82 sites (a write-and-restore pair in
group 7 counts once).

**RNG and ordering.** None of these writes draws a random number, and every one is a plain field
operation, so a rule method with the identical body keeps the random stream and the save bytes.
The ordering hazard is elsewhere: group 3/4 writes sit between `try_move_unit` steps and
visibility batches (agents/exploration.rs:606-655), so each must stay at its exact position.

### 2. Calls from core into the AI (non-test, outside `agents/`)

Entry points that drive AI behavior (the candidates for one `agents::turn` API):

| call | where | notes |
| --- | --- | --- |
| `share_ai_threat_routes` | turn.rs:53 | once, start of `end_turn` |
| `run_automated_unit` | turn.rs:65; commands.rs:256 | human auto-explore/auto-work through the AI unit code |
| `run_ai_worker_phase(owner)` | turn.rs:75 (each campaign civilization), 84 (barbarians) | |
| `run_ai_last_activities(owner)` | turn.rs:79; defined in **sim.rs:754** | the advisor pass itself lives in `sim.rs` (it calls 11 advisor functions: begin/end advisor cache, clear/add tech wants, choose rates, city sales, domestic and effect tech wants, city defenses, upkeep coinage, defense spending) |
| `self.ai.memory.free_bulbs.clear()` | turn.rs:87 | direct AI state edit |
| `prune_ai_player_units` | turn.rs:88, 213, 222 | |
| `run_civilization_begin_phase_ai` / `run_barbarian_begin_phase` | turn.rs:208-224 (private, call `run_ai_player_planning` at 212 and 221) | |
| `refresh_city_governors` | turn.rs:192; commands.rs:335; urban/cities/production.rs:254 | governor feature, not in `agents/` |
| `self.ai.previous_naval_positions = ...` and `self.ai.hunter_targets.retain(..)` | turn.rs:195-203 | direct AI state edit at the end of `begin_turn` |
| `ai_build_choice_mut` | urban/cities/production.rs:195 | production advice during city turns |
| `take_governor_choice` | urban/cities/production.rs:388 | governor feature |
| `advance_ai_love`, `refresh_diplomatic_intelligence`, `advance_ai_war_plans_for` | politics/diplomacy.rs:776-784 | AI parts of `advance_diplomacy` |
| `advance_proactive_trades_for`, `send_ai_negotiated_offer` | politics/diplomacy/offers.rs:695; clauses.rs:349 | |
| `refresh_ai_ferries`, `refresh_ai_guards` | environment/borders.rs:134-135; unit/unit_lifecycle.rs:25-26 | after ownership or unit-list changes |
| `validate_ai_guards`, `refresh_diplomatic_intelligence` | io/save.rs:287, 312 | load-time checks |
| `invalidate_stable_city_advice_for_owner` | military/draft.rs:77; politics/government.rs:302,335,350; science/research.rs:701,769 | cache invalidation |

Back edges: core rule code that reads or edits AI state or calls an AI-owned helper (not a turn
call). **28 files, about 100 sites**, listed because a boundary has to name them:
`self.ai.*` in environment/borders.rs:149, environment/observed_map.rs:343,368,405,
finance/economy.rs:443, finance/economy/ruleset.rs:310,321, io/save.rs:186,264,
io/save/schema.rs (14, the `SavedAi` mapping), mobility/aviation.rs (3) (the 9 sites in
`aircraft_ai.rs` left this list when B5 moved it to `agents/aircraft_ai.rs`),
mobility/movement/zoc.rs:27,43, movement/orders.rs:28,
mobility/pf_actions.rs:234,235,265, politics/civil_war.rs:138, diplomacy/{clauses.rs:346, deals.rs:244,302, offers.rs:582,649,
pacts.rs:235,236, vassalage.rs:293}, politics/government.rs:278, government/observation.rs:57,
religion/ai.rs:332, science/{military_research.rs (4), research.rs:386,407,408,826},
state/list_order.rs:457,458,513,515, unit/unit_lifecycle.rs (13), urban/{achievements.rs:122, buildings.rs (6),
cities.rs:122, settlement.rs (18)}. Calls into AI helpers from core:
`ai_guard_allows_step`/`ai_guard_follow_step`/`ai_guard_prepare_ferry`/`ferry_boss`/`release_ai_ferry`/`assign_ai_ferry`
(mobility/movement.rs:868-1038, movement/transports.rs:122-261, urban/settlement.rs, aviation.rs),
`advisor_tech_want`/`strategic_priorities`/`strategic_research_want`/`ferry_tech_want` (science/research.rs,
politics/tech_trade.rs, vassalage/negotiation.rs, religion/ai.rs, io/observation.rs), `continent_labels`,
`any_unit_at`, `city_at_cached` (read queries that live in AI files), `connected_resources`.
The turn-level API (table above) is 12 functions; these back edges are a second, larger seam that
`turn.rs` work does not touch. They stay unless a later step moves the shared caches and the
ferry/guard bookkeeping out of `agents/`.

### 3. Mutating rule API the AI uses today (calls from `agents/` and the AI diplomacy/government files)

51 methods, 160 call sites (counting trace helpers). By rule operation:

| operation | methods (sites) | defined in |
| --- | --- | --- |
| Move / follow a path | `try_move_unit` (10), `follow_grid_path` (5), `follow_source_ai_path` (2), `ai_goto_unit` (10), `ai_goto_unit_checked` (1) | mobility/movement.rs, movement/orders.rs, normal_paths.rs, drive.rs |
| Transport | `board_specific_ship` (7), `board_or_deboard` (1), `embark_adjacent_ship` (2) | mobility/movement/transports.rs |
| Unit activity | `begin_work` (2), `fortify_unit` (2), `upgrade_unit` (1) | mobility/movement/activities.rs, unit/upgrades.rs |
| Air and special strikes | `run_ai_bombard` (1), `run_ai_bombard_approach` (1), `run_ai_strike_aircraft` (2), `run_source_air_ferry` (1), `source_hunter_launch` (1), `run_ai_paratrooper` (1), `run_ai_nuclear_strike` (1), `run_ai_espionage` (1), `run_ai_great_leader` (1) | mobility/aviation*, military/nuclear.rs, politics/diplomacy/espionage.rs, drive.rs |
| Found / spawn / remove | `found_city` (1), `run_ai_founder_with_improvement` (2), `spawn_unit_with_origin` (1), `remove_units_with_cargo_because` (2) | urban/cities.rs, urban/settlement.rs, unit/unit_lifecycle.rs, mobility/movement/transports.rs |
| Settlement reservations | `reserve_settlement_site` (1), `prune_settlement_reservations` (1), `clear_founder_phase_maps` (2) | urban/settlement.rs |
| Production and purchases | `change_production` (2), `rush_production` (3), `sell_building` (2), `manage_ai_taxes` (1) | urban/cities/production.rs, urban/buildings.rs, drive.rs |
| Government | `change_government` (2), `begin_revolution` (1), `random_available_government` (1), `arrange_government_workers` (2) | politics/government.rs, finance/economy/worker_assignment.rs |
| Diplomacy | `cancel_pact` (1), `declare_ai_war_now` (1), `execute_offer` (1), `advance_clause_negotiation` (1) | politics/diplomacy/{pacts,offers,clauses}.rs, drive.rs |
| Visibility / indexes | `refresh_visibility` (1), `flush_deferred_visibility` (1), `sync_list_order` (1) | environment/observed_map.rs, state/list_order.rs |
| RNG | `rand_below` (3: advisors/advisor_gold.rs:100, ai/unit_automation.rs:31, diplomacy/war_planning.rs:710) | sim.rs |
| Observation | `add_event` (6), `add_contextual_notification` (1), `trace_diplomacy` (6), `trace_leader_event` (4), `trace_military_production_decision` (1), `trace_military_turn_summary` (1) | state/notifications.rs, io/*, diplomacy/observation.rs |

So the AI's rule-calling surface is already narrow (about 35 rule methods after removing
observation and the `run_ai_*` strike drivers); most of them already have `Command`/`Drive`
equivalents. The imperative drivers rely on that API being immediate, as the plan says.
The AI draws from the random stream in **three** places (`rand_below`), all inside AI passes, so
any move of those calls changes reports.

### 4. The six whole-`Simulation` clones

All six are `#[cfg(test)]` helpers, not runtime code:

| site | question it answers | smaller what-if? |
| --- | --- | --- |
| agents/ai/hunter.rs:89 (`normal_hunter_production_test`) | Does a Normal-profile AI suppress hunter hulls and keep missile ammo? | Test fixture; a clone is the right tool. |
| agents/ai/hunter.rs:112, 174, 194 (`native_hunter_tactics_test`) | Tactical hunter picks the nearer target; Leader juiciness; fast-unit speed gate | Test fixtures that rewrite the whole world (`units.clear()`, terrain reset). |
| agents/advisors/advisor_research.rs:159 (`advisor_tech_wants`) | What would the advisors want for `owner`, without touching the retained phase vector? | Test-only "explicit preview"; runtime reads the retained vector. |
| agents/advisors/advisor_production.rs:303 (`worker_production_choice`) | Worker production choice for a city, isolated | Test-only; the runtime path is `worker_production_choice_in_place`. |
| agents/advisors/advisor_production.rs:1218 (`ai_build_choice`) | Full production advice for a city without side effects | Test-only; the runtime path is `ai_build_choice_mut` (already an in-place preview that restores the city's `ai_*` slots and the trace). |

So the plan's "AI clones the whole `Simulation` to try moves" is already false for production
code: the previews were replaced by in-place what-ifs (group 7 above). The only non-test AI
clone is `politics/government/advisor.rs:479` (`ai_goal_government`, when no assessment is
cached yet: "a new campaign or standalone preview"), which clones so
`refresh_government_advisor` can write its cache and temporarily switch government without
touching the live world. A smaller what-if would have to reproduce `refresh_government_advisor`
exactly (it also calls `arrange_government_workers`, which can rearrange citizens), so it is
kept and commented. Everything else that clones in non-test code is outside AI scope
(`client_api.rs:190,627` freeze the UI copy; `ui_review/combat.rs` probes).

### Phase A verdict

82 sites is at the "about 80" threshold; the stop rule is about moving them without changing
behavior, and none of them touches the random stream:
the 42 goto sites are one-line wrappers, the unit-field and diplomacy writes are single field
assignments, and the four hypothetical edits can be wrapped without changing their order.
Phase B proceeds, scoped as follows (what is **not** in scope is also listed, because it would
be a behavior-risking move, not an extraction):
- (a) groups 1-6 move behind named rule methods. Group 7 gets scoped helper methods owned by
  the rule modules (`with_*` style, same operations, same order). Group 8 and 9 stay (planning
  scopes and AI-owned slots) and go on the boundary test's allowed list; group 10 is the
  governor's own state and stays in `urban/governor*`.
- (b) one `agents::turn` API for the 12-function table above; the 28 back-edge files stay.
- (c) no production clone site to replace; `ai_goal_government` keeps its clone with a comment.

## Step 5 results

Commits on top of `50fdffcc`: `c1bfd3dd` measurements; `055a83fd` goto orders (42 sites);
`472ec1c0` unit-record edits (10); `2c6ef3c4` Great Leader Army/production commands moved out of
`agents/` into `military/great_leader.rs` (bodies unchanged; they are `Command` rules the human
UI also calls); `94cb10b3` rates and relations (6); `813651e4` in-place what-ifs (4);
`bb121372` planning-scope flags (7); `76f603e0` `agents::turn`; `0afa647f` clone comments;
`7e6dc54f` boundary test. Verified: `split-baseline.sh compare` against a release build of
`50fdffcc` (seeds 42, 7, 99, army-combat, air-warfare, nuclear-warfare: all reports and sidecars
identical) and a 200-turn seed-42 lean report (identical); fmt, clippy (workspace and headless),
`cargo test --workspace --all-targets` and `--doc`, golden save bytes unchanged.

**Left in place, and why.**
- The `ai_*` slots on `City` (advisor_production.rs, advisor_research.rs): AI memo stored on the
  record because it is saved with the city. These are the only `ALLOWED` entries in the test.
- `urban/governor*` writes to `governors.*` and `City.worked_tiles` (8 sites): the governor is
  player-facing automation; the rule module writes its own state.
- The 28 back-edge files in which core reads or edits `self.ai.*` or calls AI helpers
  (advisor cache, ferry/guard bookkeeping, `AiState` in saves). Moving them is a different,
  larger change; the seam is only narrow in the turn-to-AI direction.
- `urban/governor` refresh calls (`refresh_city_governors`, `take_governor_choice`) stay in
  `turn.rs`, `commands.rs` and production: they are the governor feature, not `agents/`.
- AI aircraft/paratrooper logic in `mobility/aviation*` and the AI parts of `religion/ai.rs`
  are outside `agents/` and not scanned.
- Whole-world clones: six are `#[cfg(test)]` fixtures, one (`ai_goal_government`, cold start) is
  kept because `refresh_government_advisor` writes the cache and rearranges workers per
  candidate. Each site has a comment.

**The boundary: what the AI may call.** Turn side: the nine functions in `agents::turn`. World
writes (all `pub(in crate::sim)` methods on `Simulation`): `set_goto_order`, `cancel_goto_order`
(state/goto_orders); `set_unit_state`, `end_unit_automation`, `clear_unit_work`,
`adopt_unit_home_city` (unit/unit_lifecycle); `apply_funded_rates` (finance/economy);
`set_relation_trust`, `lower_trust`, `reset_trust_for_declared_war`, `post_treaty_offer`,
`schedule_trade_review` (politics/diplomacy); scoped what-ifs `with_hypothetical_building`
(urban/buildings), `with_gold_held` (finance/economy), `with_virtual_tile`
(environment/terrain_work), `place_under_government_for_evaluation` (politics/government);
planning scopes `begin/end_founder_phase` (urban/settlement), `begin/end_list_order_planning`
(state/list_order), `begin/end_visibility_batch` (environment/observed_map). Rule calls that
already existed are the 51 methods in "Mutating rule API the AI uses today" above
(movement, transport, work, strikes, founding, production and purchases, government, diplomacy,
visibility, `rand_below`, observation). That list plus this one is the future public API if the
crate is ever cut. Step 5 widened none of these world-write methods beyond `pub(in crate::sim)`.
That statement covers only the methods the AI calls, not AI code exposed outward: several
`agents/` methods are plain `pub` so scenarios can call them, among them read-only queries
(`strategic_priorities`, `ai_gold_reserve`, `ai_funding_decision`). The one cache-writing
method that was plain `pub`, `cached_settlement_choice(&mut self)` in
`agents/advisors/advisor_production.rs`, is now `pub(in crate::sim)` and reached by scenarios
through `drive::Drive` (B2 in
[`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md), wave 1).

## Step 3 surface

Measured 2026-12-09 at `afa88870` (production code only; test modules excluded) by listing
every `self.<x>` in `client_views.rs` + `client_views/*.rs` and every
`self.simulation.<x>` in `client_api.rs`, then checking where each is declared. The step 3
text above assumed the views read a small existing façade. They do not.

**Structural blocker.** The 63 `pub` (plus 34 non-`pub`) view methods are inherent
`impl Simulation { fn x_view(&self) }` blocks in 12 files (97 `fn`s in all). Rust allows an
inherent `impl` only in the type's own crate, so moving them means rewriting each as a free
function or an extension trait in the new crate, with `self.<field>` turned into accessor
calls. That is not a textual move.

**What the moved code reads from core.**

| kind | distinct items | already `pub` | must become `pub` |
| --- | --- | --- | --- |
| `Simulation` fields (all 44 are private) | 17 | 0 | 17 |
| `Simulation` methods defined outside the client files | 107 | 30 | 77 (46 `pub(crate)`, 26 `pub(in crate::sim)`, 1 private, 4 not found by the scan: `turn`, `game_over`, `map_distance`, `production_cost`) |
| free items and types in `sim` (culture constants and fns, `economy::luxury_faces`, `deals::DEAL_TURNS`, `score::{DOMINATION_PERCENT, TURN_LIMIT}`, `religion` views, `route_preview`, `movement::TransportAction`, `Notification`, `ObservedCity`, `Trajectory`, `Concessions`, `WORKLIST_LIMIT`) | about 20 | some | most |
| **total** | **about 145** | | **about 100 to widen, plus 97 methods to re-express** |

Fields: `built_units_for_human`, `cities`, `city_records`, `diplomacy`, `goto_orders`,
`human_build_preferences`, `map_wrap`, `nation_scores`, `notifications`, `players`,
`religion`, `tiles`, `turn`, `units`, `volcanoes`, `world_seed`, `year`.

Methods (107): `action_available_fail_closed`, `allied`, `army_move_rate`, `at_war`,
`base_city_celebrating`, `base_work_time`, `building_blocker`, `building_excluded`,
`can_*` (about 30 predicates: airlift, begin_bombard/capture_units/nuclear_strike/paradrop/
rebase/recon, change_government/production, complete_production, disband, draft, form_army,
join_city, mobilize, negotiate, pillage, precision_bomb, produce, revolt, set_air_superiority,
start_connect/patrol, unload_all, assign_city_tile), `capital_of`, `capitals_connected`,
`cargo_count`, `cities_owned_by`, `city_by_id`, `city_culture_per_turn`, `city_culture_score`,
`city_disease_risk`, `city_feelings`, `city_forecast`, `city_resource_flood`, `city_size_limit`,
`civilization_culture`, `civilization_score`, `connected_resources`,
`connected_trade_city_components`, `contacted_pact`, `culture_building_history`,
`culture_empire_target`, `deals_between`, `founding_blocker`, `free_unit_support`,
`government_choice_due`, `governor_sheet`, `great_wonder_available`, `has_active_wonder`,
`has_embassy`, `has_tech`, `home_city_target`, `human_known_tile`, `informed_about`,
`is_army_member`, `literacy_score`, `map_distance`, `next_pact`, `observed_city`,
`player_alive`, `pollution_risk`, `pop_rush_cost`, `preview_goto`, `production_cost`,
`project_turns_left`, `promise_distrusted`, `relational_terms_valid`, `render_cities*` (3),
`research_era`, `resource_connected_to_city`, `resource_visible_to`, `ruins_at`,
`ruleset_city_tile_yields`, `rush_cost`, `score_parts`, `score_standings`,
`shows_espionage_shield`, `spaceship_parts`, `spaceship_status`, `spare_copies`, `target_cost`,
`tech_available`, `terrain_work`, `tile`, `transport_action`, `treaty_offer`,
`unit_attack_strength`, `unit_by_id`, `unit_move_rate`, `unit_transport_capacity`,
`unit_visible_to_human`, `united_nations_owner`, `units_owned_by`, `vassal_master`,
`vassal_offer_view`, `vassal_status`, `victory_enabled`, `work_action_available_fail_closed`,
`worklist_replacement`, `world_shares`; from `ClientSimulation` also `add_event`,
`asking_price`, `deal_verdict`, `enable_visual_events`, `encode_campaign`,
`notification_texts_since`, `remember_visible_human_tiles`, `clone`.

**Mutation.** `ClientSimulation` itself is mostly read-only plus `apply(Command)` (8 `&mut self`
methods). The views take `&self`. So the mutable surface is small (`apply`, the build
preferences setter, `enable_visual_events`, the save and load entry points). The size comes
from reads, and from the 97 inherent methods that must be re-expressed.

**Back edges (the plan's "core does not call these" is wrong).** Core production code calls
view methods in at least five places: `urban/governor.rs` (`city_manager_view`),
`finance/economy/city_mood.rs` and `presentation/views.rs` (`rendered_city_override_view`,
`rendered_unit_override_view`), `urban/spaceship.rs` (`spaceship_assembly_view`),
`state/notifications.rs` (`unread_notifications_view`), `politics/diplomacy/espionage.rs`
(`advisor_era`), plus `politics/religion/ai.rs` and `mobility/normal_paths.rs` (`total`, a
different method). Those would have to stay in core or move behind a new trait, and many test
modules in core (`tests.rs`, `observed_map/tests.rs`, `deals/tests.rs`, ...) call the views.
Tests inside `client_views.rs` and `client_api.rs` (about 850 lines) construct state through
private fixtures (`create_city`, `spawn_unit`, direct `players[..]` writes) and
`ui_review::ReviewFixture`.

**Decision (recommendation, not done).** Do not move the crate now. The surface is about
145 items, three times the 20 or so `civcraft_sim::client` names the old plan counted, and
the views are `impl Simulation` code with back edges. Options, cheapest first:
1. Leave the client layer in place. The payoff measured in step 0 was about 0.5 s of a 8-14 s
   debug rebuild per client edit.
2. First add a narrow read-only `SimView` API in core (one small trait or struct of accessors
   over the 17 fields and about 60 queries, each deliberate), then convert the 97 views to
   functions over it. That is a refactor of its own (no longer behavior-neutral by moves
   alone) and has to come before any crate cut.
3. Do step 5 first: its "list the exact methods the boundary needs" work produces the same
   list this crate needs.

## Step 2 layout

Implemented 2026-12-09 (commits in step 2 above), proposed from the real `use`/call picture of `crates/civcraft-sim/src/sim/`, not
from the sketch in step 2 (which had `client/` and `rules/*` folders; the client layer waits
for step 3, and `rules/*` would have been seven thin folders). Eleven groups, none with a
single file. A `foo.rs` + `foo/` pair moves together, keeping its module name; **no module is
renamed**, so every `super::foo` and `crate::sim::foo` path keeps working.

| group | files (each with its `foo/` folder, if any) |
| --- | --- |
| `state/` | model, topology, ids, caches, fast_hash, random_state, list_order, goto_orders, notifications, seats, unit_catalog, unit_catalog_data, unit_rules, native_unit_rules |
| `environment/` | climate, disasters, disease, volcanoes, pollution, sea_hazard, borders, villages, terrain_work, harbor_network, observed_map |
| `mobility/` | movement, pathfinding, search_queue, pf_actions, normal_paths, fuel_paths, route_preview, aviation |
| `unit/` | unit_lifecycle, upkeep, upgrades, veterancy, unit_recovery, action_rules, civilization_start_rules, movement_rules, combat_rules |
| `military/` | combat, armies, nuclear, partisans, pillage, raze, bases, great_leader, war_weariness, resistance, draft |
| `urban/` | cities, citizens, city_records, buildings, worklist, governor, governor_production, settlement, culture, migration, uprisings, spaceship, achievements |
| `finance/` | economy, trade_routes, output_effects |
| `politics/` | diplomacy, tech_trade, civil_war, united_nations, government, religion, verdict, score |
| `science/` | research, military_research |
| `agents/` (computer players) | ai, advisors, ai_economy, ai_memory, ai_strategy, ai_traits, offense, guards, exploration, workers, settlement_ferries, ferries, leaders |
| `io/` | save, trace, observation, military_observation, research_observation, lifecycle |

Because a module moves with its child folder, combat execution (`movement/combat.rs`, a child
of `movement`) first landed under `mobility/`, not `military/`. ORG-3 (wave 3) later moved it
to `military/combat.rs`. B5 (wave 4) then moved the rule tables `combat_rules` and
`movement_rules` down into `unit/`, so unit, mobility and military read them from below, and
the static unit catalog (`unit_catalog`, `unit_catalog_data`, `unit_rules`,
`native_unit_rules`) into `state/`, next to `UnitKind`.

Wave 3 also split large files inside their groups, without moving them between groups (each
checked with `scripts/split-baseline.sh`): `mobility/aviation.rs` gave its bombard rules to
`aviation/bombard.rs` and its AI bombard and ferry planning to `aviation/aircraft_ai.rs` (ORG-1;
B5 later moved that file to `agents/aircraft_ai.rs`);
`mobility/movement.rs` gave goto and patrol orders, unit capture and zones of control to
`movement/orders.rs`, `movement/capture.rs` and `movement/zoc.rs` (ORG-7);
`finance/economy/city_manager.rs` gave manual citizen placement to the sibling
`finance/economy/worker_assignment.rs` (ORG-6); and each `client_views` type now sits in the
`client_views/` child that builds it, with the presentation event views in `presentation/views.rs`
(ORG-8).

Re-applied on `3db32a2d` after the Civ III Tier 1 & 2 merge: that work added no new file or
folder at the `sim/` root (the root listing is the same 110 names as before), so the table is
unchanged; its edits landed inside the moved files.

Stay at the `sim/` root: `commands`, `turn`, `presentation` (+ `presentation/views`), the
façades and fixtures (`scenario`, `headless`, `drive`, `fixtures`, `review`), the step 3
client layer (`client`, `client_api`, `client_views`, `ui_review`) and the sim-level test
modules (`tests`, `research_phase_tests`, `roster_actions_tests`).

Mechanics (no behavior change, no module renames):
- Each group is a `sim/<group>.rs` file declaring its modules as `pub(in crate::sim) mod`
  (`pub mod` where the module was `pub`) and starting with `use super::*;`. (Visibility paths
  that named a moved module, `pub(in crate::sim::diplomacy)`, gained the group segment.) Moved files keep
  their `use super::...` / `super::super::...` lines: the group re-imports the whole `sim`
  namespace, so those paths still resolve to the same items. No visibility is widened;
  `pub(super)` items of a moved file become `pub(in crate::sim)`, which is what they meant.
- `sim.rs` re-exports every moved module (`pub(in crate::sim) use <group>::<module>;`, `pub use`
  for the public ones), so `civcraft_sim::...`, scenarios, headless and the root crate see the
  same paths.
- `include_str!("../../...")` fixture paths gain one `../`.

## Risks

- Random-stream order: any reordering of rule calls changes reports. Keep moves textual.
- Save byte layout (steps 4 and 6): add the byte test first.
- Parallel branches: steps 2 and 3 conflict with any open sim work; do them back to back
  with no other sim branch open, after pending cleanups (B2 and C1 tail) have merged.
- Visibility creep (steps 3 and 6): every `pub(in crate::sim)` that becomes `pub` is a
  deliberate API decision, not a find-and-replace.

## Mapping from the old numbering

| `ARCHITECTURE_EVALUATION.md` reference | old step | now |
| --- | --- | --- |
| A1 "steps 2–5" | 2 sub-states, 3 directories, 4 `WorldView`, 5 crates | 4 (optional), 2, 5, 6 |
| A2 (flat directory sprawl) | 3 | 2 |
| C1/C2 tail (`client_views`/`ui_review` in sim, `allow(dead_code)`) | "optional, later" | 3, decided against (the views stay in core) |
| D9 (`civcraft-sim` compile time) | 5 | 0 (measured), 6 skipped |
