# CivCraft Architecture Evaluation (Round 2)

**Date:** 2026-12-09 (evaluated against `main` at `2054e559`, following Round 1 Priorities 1–10 and the 7-crate Cargo workspace split; Batch 5 added `civcraft-profile-schema`, making it 8)  
**Scope:** Read-only architectural evaluation of the `civcraft` 8-crate Cargo workspace (`Cargo.toml`, `crates/*`, `src/`, `tests/`), covering **188,106 LOC across 542 Rust files**.

---

## 1. Architecture Overview

`civcraft` is now an 8-crate Rust (`edition = "2024"`, resolver `"3"`) Cargo workspace with compiler-enforced inter-crate layering plus an intra-workspace source scanner ([`src/layering_tests.rs`](../src/layering_tests.rs)):

```text
crates/civcraft-profile-schema (0.1k LOC) — shared TurnProfile schema [deps: serde only]
   ├──► crates/civcraft-tools (0.4k LOC) — ramp_report, profile_diff [deps: serde_json + profile-schema]
   └──► crates/civcraft-sim (also uses it: io/trace.rs serializes TurnProfile)

crates/civcraft-rules (11.0k LOC) — random, world, rules, map_palette, test_support
   ├──► crates/civcraft-mapgen (7.8k LOC) — mapgen, world_setup, seeded_map
   └──► crates/civcraft-sim (114.2k LOC) — core deterministic simulation [+ profile-schema; mapgen as a dev-dependency only]
           ├──► crates/civcraft-scenarios (10.8k LOC) — registered gameplay scenarios [+ rules; mapgen via feature "scenarios"]
           ├──► crates/civcraft-headless (6.0k LOC) — analytics, headless runner, report reader [+ scenarios, mapgen; optional image]
           └──► civcraft root crate (36.9k LOC) — client, desktop, bins (civcraft, headless_sim, report_read)
                [sim, rules and mapgen only via feature "desktop"; the headless bins reach the sim through civcraft-headless]
```

Edges checked against the `Cargo.toml` files on 2026-12-10. The `test-support`
features are gone (`ac39c134`): `civcraft-rules::test_support` and
`civcraft_mapgen::seeded_map` are always compiled and `#[doc(hidden)]`.

### Workspace Footprint

| Crate / Dir | Files | Lines | Primary Responsibility |
| :--- | ---: | ---: | :--- |
| `crates/civcraft-sim` | 293 | 114,195 | Core simulation (`Simulation`), AI, advisors, pathfinding, economy, diplomacy, combat, save/load, plus desktop `client_views`/`ui_review` |
| `civcraft` (`src/`) | 112 | 36,912 | Desktop Macroquad client, rendering, audio, screens, `desktop.rs`, `layering_tests.rs`, thin binary entrypoints |
| `crates/civcraft-rules` | 43 | 10,986 | `random`, `world` (topology/terrain), `rules` (Freeciv `engine_rules`, Civ III Conquests terrain records + native TOML catalogs), `map_palette` |
| `crates/civcraft-scenarios` | 50 | 10,799 | Deterministic scripted gameplay scenarios (`--scenario`) |
| `crates/civcraft-mapgen` | 13 | 7,820 | Fractal & OpenSimplex world generators, `world_setup`, `seeded_map` |
| `crates/civcraft-headless` | 28 | 6,022 | Analytics pipeline/analyzers, headless CLI runner, report reader, optional PNG minimap |
| `crates/civcraft-profile-schema` | 1 | 52 | The one `TurnProfile`/`ProfileReport` schema, serialized by the sim and read by `civcraft-tools` |
| `crates/civcraft-tools` | 2 | 440 | Standalone `ramp_report` & `profile_diff` profiling utilities |
| `tests/` | 1 | 932 | CLI integration test suite (`headless_cli.rs`) |
| **Total** | **542** | **188,106** | |

### What's Working Well After Round 1
- **Strict workspace DAG & build isolation:** Cargo enforces compile-time separation between `civcraft-rules`, `civcraft-mapgen`, `civcraft-sim`, `civcraft-scenarios`, `civcraft-headless`, `civcraft-tools`, and the desktop `civcraft` crate; zero test-only cycles remain (`top_level_modules_including_tests_have_no_layer_cycles`).
- **Clean headless & tool dependency trees:** `civcraft-tools` depends solely on `serde_json`; headless `--no-default-features --features scenarios` builds pull zero Macroquad/audio/image crates, while `minimap-png` works independently of Macroquad.
- **Measured simulation & client wins:** Round 1 reduced 120-turn `fast-release` seed-42 profiled time from **12.73s → 12.11s** (with -86% on `turn.ai.gotos_and_indexes`, -82% on `offense.candidate_route.map_build`, -59% on `visibility.render_memory.tile_snapshots`, -20% on `turn.cities.player_processing`), unified audio facades and UI chrome helpers, and batched base terrain rendering per atlas page.

---

## 2. Round 2 Findings by Category

### A. Code Organization & Module Structure

#### A1. Mega-structs, non-exhaustive `UiAction` fallthrough chain, and brittle numeric `ui_review` indices
- **Locations:**
  - [`crates/civcraft-sim/src/sim.rs`](../crates/civcraft-sim/src/sim.rs#L305-L365) (`Simulation`: 44 fields mutated directly by 100+ modules)
  - [`src/client.rs`](../src/client.rs#L169-L366) (`UiAction`: 172 flat variants) & [L408-L445](../src/client.rs#L408-L445) (`Game`: 32 fields)
  - [`src/client/actions.rs`](../src/client/actions.rs#L58-L935) (5-handler fallthrough chain `perform_menu_action` → `perform_unit_action` → `perform_diplomacy_action` → `perform_religion_action` → `perform_dialog_action` ending in `_ => unreachable!()` at L933)
  - [`src/client/ui_review.rs`](../src/client/ui_review.rs#L13-L113) & [L192-L599](../src/client/ui_review.rs#L192-L599) vs [`src/client/ui_review/steps.rs`](../src/client/ui_review/steps.rs#L25-L89)
- **Issue:** Splitting `UiAction` dispatch via a fallthrough chain ending in `_ => unreachable!()` defeats Rust's compiler exhaustiveness check whenever a new variant is added. Meanwhile, `ui_review.rs` dispatches ~70 raw out-of-order integer indices (`49 | 50`, `scene - 76`, `86..=89`) against the 98-entry `UI_REVIEW_SCENES` array while `steps.rs` uses compile-time `const fn scene("name")` lookups — reordering `UI_REVIEW_SCENES` silently breaks scene setup.
- **Impact:** High | **Effort:** Medium (Small for `ui_review` & nested `UiAction` sub-enums; Large for `Simulation`/`Game` decomposition)
- **Status (2026-12-09, Batch 3):** Partial for `Simulation`. `d8ce2adb` makes every `Simulation` field private: scenarios and the headless runner use `world_seed()`, `map_seed()`, `civilization_count()`, `game_rules()`, `map_wrap()` and `trace()`/`trace_mut()`/`set_trace()`. `5bdae49d` is the first split step (the root keeps only wiring, the struct, its constructor and accessors). The remaining steps (owned sub-states, subsystem folders, a read-only `WorldView` for the AI, then crates) are in [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md). `UiAction` and `Game` were not touched in this batch.
- **Status (2026-12-09, Batch 4):** Client part done (`2ba91326`). `2fd1cc08` had already folded the `perform_*_action` chain into one `dispatch_action` match with no wildcard arm, so a new `UiAction` variant already fails to compile until handled; nested sub-enums were not added (they would rewrite ~670 `UiAction::` sites for no extra checking). `ui_review.rs` already used named `scenes::` constants; this batch replaces the last raw scene indices (`13`, `14 | 15`, `31 | 32`, `13..=15`) in `src/desktop/review.rs` with those constants. `Simulation`/`Game` decomposition remains open.
- **Status (2026-12-09, step 5):** Done for the AI boundary inside `civcraft-sim` (`c1bfd3dd`..`7e6dc54f`): AI world writes go through named rule methods, `agents::turn` is the turn-to-AI entry point, `agents/boundary_tests.rs` enforces it, reports and saves unchanged. Left: the AI's advice slots on `City`, core's back edges into `self.ai.*`, the governor's own state; see [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md) "Step 5 results". `Game` decomposition remains open.
- **Status (2026-12-09, Game decomposition):** Client `Game` done for its 33 fields (`31cbb70e` plan and measurements in [`CLIENT_GAME_PLAN.md`](CLIENT_GAME_PLAN.md); `ebec9696`, `9ab97ad6`, `1e59e3e9`, `667bb21e`, `89f21bb8`). `Game` is now `sim` plus four owned groups in `game_state.rs`: `shell` (`Shell`: menus, preferences, save dialog, toast, notices), `screens` (`Screens`: open overlay and each overlay's state), `play` (`Interaction`: selection, targeting, stack menu, pointer, camera, city panel, action page) and `presentation` (`Presentation`: playback, ceremonies, unit audio, turn flow, minimap cache). About 910 access sites became `game.<group>.<field>`, mechanically; no borrow restructuring was needed. The `UiAction` enum moved next to its dispatch in `actions.rs` (re-exported from `client.rs`, so its 44 importers are unchanged); `client.rs` fell from 1,458 to 1,199 lines. fmt, clippy (desktop and headless), workspace and doc tests pass. `--ui-review` at seed 42 against a baseline built from `951e0363` stays at or above 0.998 similarity on every capture (threshold 0.99); 36 captures have diff images (animated unit sprites), and a second run of the same build against the first differs in the same scenes (38 captures, minimum 0.998), so these are run-to-run animation noise. The `nuke-fallout` UI review scene's `nuclear_fallout_spread_visible` check failed on `main` after `c0f2a6a0` (Conquests vision: cities and units see one step), not because of the split or `Game` work. Cause: the simulation was still correct (fallout on all eight non-city tiles of the 3x3 blast), but the scene's observers no longer saw the two western diagonal tiles (21,23) and (21,25), so `render_tile_view` returned their remembered fallout-free snapshot. Fixed in `b4159be5` by staging two more observers at (20,23) and (20,25) and checking the enemy city tile against real sim state; vision and nuclear rules unchanged, no baseline updated. The full `--ui-review` gallery at seed 42 (1376x774) passes all checks on `main` with this fix (`b4159be5`), so the Batch 5 "not re-run on the merged result" gap is closed.
  - **Stays, and why:** fields of the group structs are `pub(super)` (`pub(crate)` for `preferences`, `app_request` and `hud_elements_drawn`, which `desktop.rs` reads), not private, because the 46 `impl Game` feature modules read them directly; typed methods were added only where a constructor had an obvious invariant. Orchestrating methods (`update`, turn end, selection sync) stay on `Game` because they read several groups plus `sim`. The draw helpers and the test module stay in `client.rs`; moving them would need re-exports for no clearer ownership.

#### A2. Oversized modules (>1,000 LOC) and flat directory sprawl
- **Locations:**
  - **29 files ≥ 1,000 LOC** (25 production, 4 test), led by: [`sim/mobility/aviation/tests.rs`](../crates/civcraft-sim/src/sim/mobility/aviation/tests.rs) (3,044), [`sim/mobility/movement/tests.rs`](../crates/civcraft-sim/src/sim/mobility/movement/tests.rs) (2,001), [`sim/mobility/aviation.rs`](../crates/civcraft-sim/src/sim/mobility/aviation.rs) (1,994), [`sim/unit/action_rules/requirements.rs`](../crates/civcraft-sim/src/sim/unit/action_rules/requirements.rs) (1,979), [`src/client/presentation.rs`](../src/client/presentation.rs) (1,923), [`mapgen/tests.rs`](../crates/civcraft-mapgen/src/mapgen/tests.rs) (1,827), [`sim/mobility/movement_rules.rs`](../crates/civcraft-sim/src/sim/mobility/movement_rules.rs) (1,808), [`sim/mobility/movement.rs`](../crates/civcraft-sim/src/sim/mobility/movement.rs) (1,805), [`sim/mobility/movement/combat.rs`](../crates/civcraft-sim/src/sim/mobility/movement/combat.rs) (1,625), [`sim/finance/economy/city_manager.rs`](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs) (1,400), [`src/client.rs`](../src/client.rs) (1,390), [`sim/agents/advisors/advisor_production.rs`](../crates/civcraft-sim/src/sim/agents/advisors/advisor_production.rs) (1,331).
  - [`crates/civcraft-sim/src/sim/`](../crates/civcraft-sim/src/sim/) has **104 top-level `.rs` files + 36 subdirectories** (140 flat peers) mixing core engine, AI, pathfinding, and client projections; [`src/client/`](../src/client/) has **73 top-level `.rs` files + 8 subdirectories** mixing media decoders, map rendering, advisor screens, and popups.
- **Impact:** Medium | **Effort:** Medium–Large
- **Status (2026-12-09):** Sim half done. The flat `sim/*.rs` files now live in eleven subsystem folders (`state`, `environment`, `mobility`, `unit`, `military`, `urban`, `finance`, `politics`, `science`, `agents`, `io`), step 2 of [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md); the client layer stays at the root until step 3. The 29-large-file part and `src/client/` sprawl are unchanged.
- **Status (2026-12-10, re-measured):** The line counts above are from 2026-12-09. Current counts (`wc -l`): `aviation/tests.rs` 3,032, `movement/tests.rs` 2,294, `aviation.rs` 2,000, `action_rules/requirements.rs` 1,981, `src/client/presentation.rs` 1,932, `mapgen/tests.rs` 1,827, `movement_rules.rs` 1,802, `movement.rs` 1,866, `movement/combat.rs` 1,533, `city_manager.rs` 1,409, `src/client.rs` 1,310, `advisor_production.rs` 1,325. The split plans are tracked as ORG-1, ORG-3, ORG-6, ORG-7, ORG-8 and ORG-10 in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md).
- **Status (2026-12-10, wave 3 organization):** Textual splits, each checked with `scripts/split-baseline.sh` (all reports match): ORG-1 split [`mobility/aviation.rs`](../crates/civcraft-sim/src/sim/mobility/aviation.rs) (now 755 lines) into [`aviation/bombard.rs`](../crates/civcraft-sim/src/sim/mobility/aviation/bombard.rs) (785, bombard rules) and [`aviation/aircraft_ai.rs`](../crates/civcraft-sim/src/sim/mobility/aviation/aircraft_ai.rs) (1,825, AI bombard and ferry planning added); ORG-3 moved `mobility/movement/combat.rs` to [`military/combat.rs`](../crates/civcraft-sim/src/sim/military/combat.rs) (1,605); ORG-7 split [`movement.rs`](../crates/civcraft-sim/src/sim/mobility/movement.rs) (now 1,044) into `movement/orders.rs` (436), `movement/capture.rs` (214) and `movement/zoc.rs` (240); ORG-6 moved manual citizen placement from [`city_manager.rs`](../crates/civcraft-sim/src/sim/finance/economy/city_manager.rs) (now 1,120) to [`worker_assignment.rs`](../crates/civcraft-sim/src/sim/finance/economy/worker_assignment.rs) (309); ORG-8 moved each view type into the [`client_views/`](../crates/civcraft-sim/src/sim/client_views/) child that builds it ([`client_views.rs`](../crates/civcraft-sim/src/sim/client_views.rs) now 592, mostly tests) and the presentation event views into [`presentation/views.rs`](../crates/civcraft-sim/src/sim/presentation/views.rs); ORG-10 split [`src/client/presentation.rs`](../src/client/presentation.rs) (now 489, the playback timeline) into `presentation/sounds.rs` (240), `presentation/draw.rs` (551) and `presentation/tests.rs` (661). Left as is: `try_bombard_mode` is still one function in `bombard.rs`, and `combat_rules.rs` stays separate from `military/combat.rs`.

#### A3. Mixed module layouts (`mod.rs` vs `foo.rs + foo/`), 5 test conventions, and stray test-only files
- **Locations:**
  - 14 `mod.rs` directories alongside 63 `foo.rs + foo/` pairs within the same parent directories (e.g., `src/client/tileset/mod.rs`, now [`src/client/tileset.rs`](../src/client/tileset.rs), vs `world.rs + world/`, `hud.rs + hud/`).
  - [`crates/civcraft-sim/src/sim.rs`](../crates/civcraft-sim/src/sim.rs): `#[cfg(test)] mod research_phase;` (non-test filename tricks `layering_tests.rs`), and `mod roster_actions;` unconditionally declared even though `roster_actions.rs` (since renamed [`roster_actions_tests.rs`](../crates/civcraft-sim/src/sim/roster_actions_tests.rs)) contains zero production code and a duplicate `#[cfg(test)] #[cfg(test)] mod tests`.
  - [`crates/civcraft-sim/src/sim/ui_review.rs`](../crates/civcraft-sim/src/sim/ui_review.rs#L17): redundant `#[path = "ui_review/tests.rs"] mod tests;`.
  - 75+ `#[cfg(test)] pub fn *_test(&mut self) -> (bool, bool, ...)` methods on `Simulation` (e.g. `sim/tests/gameplay/*.rs`, `sim/politics/government/advisor.rs:489`, `sim/agents/ai/hunter.rs:91`) returning opaque boolean tuples that obscure test failure diagnostics.
- **Impact:** Low–Medium | **Effort:** Small–Medium
- **Status (2026-12-09, Batch 1):** Partial. `b838372a` renamed `roster_actions.rs` to `roster_actions_tests.rs` under `#[cfg(test)]` (`research_phase` was fixed earlier). Still open: 14 `mod.rs` files beside the `foo.rs + foo/` layout, and 64 `*_test` helpers that return `bool` instead of asserting.
- **Status (2026-12-09, Batch 2):** Done. `e6d0f810` makes the 49 bool-returning scenario helpers assert each check where it is made (with `assert_eq!` for comparisons), so a failure names the check; it also runs `native_random_stream_test`, which no test called. The 32 helpers returning bool tuples already show which position failed and were left. `c17497e3` moves the 14 `foo/mod.rs` modules to the `foo.rs` + `foo/` layout used by the other 64.
- **Status (2026-12-10):** Partial, not Done. No `mod.rs` files remain, but `civcraft-sim` still has 20 `#[path = ...]` module attributes (ORG-5 in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md)), so the crate does not yet have one module layout.
- **Status (2026-12-10, wave 3 organization):** ORG-5 removed every `#[path]` attribute from `crates/`: 19 only repeated the default path, and the city-defense and luxury tests moved to `agents/ai/city_defense/tests.rs` and `finance/economy/city_mood/luxury_tests.rs`. `AGENTS.md` now states where Rust unit tests live.

---

### B. DRYness & Duplicated Logic

#### B1. Remaining divergent terrain improvement & city-founding tables (`world/terrain.rs` vs `TERRAIN_SPECS`)
- **Locations:**
  - [`crates/civcraft-rules/src/world/terrain.rs`](../crates/civcraft-rules/src/world/terrain.rs#L126-L190) (`irrigation_bonus`, `mine_bonus`, `road_trade_bonus`, `irrigation_time`, `mine_time`, `allows_city`) vs [`crates/civcraft-rules/src/rules/terrain_catalog.rs`](../crates/civcraft-rules/src/rules/terrain_catalog.rs#L82-L572) (`TERRAIN_SPECS`)
- **Issue:** While `defense_bonus` and `base_yields` now read `TERRAIN_SPECS`, six methods remain hardcoded in `world/terrain.rs` with real behavioral conflicts:
  - **Glacier mining:** `TERRAIN_SPECS` (`terrain_catalog.rs:224,229`) allows mining Glacier (`mining: 1, mining_time: 10`), whereas `world/terrain.rs:139-149` returns `mine_bonus() == 0` so a built mine yields 0 shields.
  - **Grassland / Plains mining:** `world/terrain.rs` allows mining (`mine_bonus: 1, mine_time: 5`) so mapgen scores them as mineable and `alter_terrain` preserves mines, while worker action legality (`terrain_alter("canmine")` via `TERRAIN_SPECS` at `terrain_catalog.rs:332,474`) forbids mining them.
  - **City founding on Volcano:** `world/terrain.rs:188-190` (`allows_city`) returns `true` for `Terrain::Volcano` instead of checking `terrain_spec(...).has_flag("NoCities")`.
- **Impact:** High | **Effort:** Small
- **Resolution (2026-12-09):** Done, and superseded. `ea7a045b` moved all six methods into [`terrain_catalog.rs`](../crates/civcraft-rules/src/rules/terrain_catalog.rs) so they read one table; `7b99cce3` banned mining on Flood Plains. `6edc22d5` then made the Civ III Conquests `conquests.biq` terrain records ([`civ3_terrain.rs`](../crates/civcraft-rules/src/rules/civ3_terrain.rs)) the single terrain authority, under the definite-source rule added to `AGENTS.md` in `2af4a175`. Under those records Grassland and Plains *can* be mined and Volcano takes no cities, so the conflicts above are settled in Civ III's favour, not C2C3's. Glacier, which is not a Civ III terrain, keeps its C2C3 record.

#### B2. Proliferated hand-rolled Dijkstra & 0-1 BFS pathfinders + duplicated turn-boundary / boarding math
- **Locations:**
  - 8 separate Dijkstra / `IndexedExplorerQueue` loops duplicating the same turn-boundary remaining-move clamping formula (`if spent < initial { initial - spent } else { allowance - (spent - initial) % allowance }`): [`movement/routes.rs`](../crates/civcraft-sim/src/sim/mobility/movement/routes.rs#L176-L180), [`workers.rs`](../crates/civcraft-sim/src/sim/agents/workers.rs#L202-L206), [`settlement.rs`](../crates/civcraft-sim/src/sim/urban/settlement.rs#L484-L488), [`settlement_ferries.rs`](../crates/civcraft-sim/src/sim/agents/settlement_ferries.rs#L237-L241), [`exploration.rs`](../crates/civcraft-sim/src/sim/agents/exploration.rs#L480-L484), [`guards.rs`](../crates/civcraft-sim/src/sim/agents/guards.rs#L395-L399), [`leaders.rs`](../crates/civcraft-sim/src/sim/agents/leaders.rs#L251-L255), [`advisor_threats.rs`](../crates/civcraft-sim/src/sim/agents/advisors/advisor_threats.rs#L305-L380).
  - Duplicated 0-1 BFS road-gap search: [`workers/connections.rs`](../crates/civcraft-sim/src/sim/agents/workers/connections.rs#L48-L90) & [L160-L207](../crates/civcraft-sim/src/sim/agents/workers/connections.rs#L160-L207) vs [`workers/space_resources.rs`](../crates/civcraft-sim/src/sim/agents/workers/space_resources.rs#L67-L138).
  - Duplicated terminal transport-boarding fallback rule: [`movement/routes.rs`](../crates/civcraft-sim/src/sim/mobility/movement/routes.rs#L197-L205) vs [`route_preview.rs`](../crates/civcraft-sim/src/sim/mobility/route_preview.rs#L54-L62).
- **Impact:** High | **Effort:** Medium–Large (Small for shared `remaining_moves` / boarding helpers and unified 0-1 road BFS)
- **Status (2026-12-09, Batch 1):** Done for the shared helpers. `4af77795` routes the space-resource road requests through `road_search` (now taking start tiles and an own-land-only flag) and the guard and threat-map searches through `remaining_moves_after`; chosen roads and move totals are unchanged. Kept apart on purpose: worker planning's remaining-moves formula leaves 0 moves on an exact turn boundary, so merging it would change worker choices. The wider pathfinder consolidation remains open.
- **Status (2026-12-09, Batch 6):** Partial (`b99dc9b0`). The road-gap BFS was already shared in Batch 1. This batch routes the last three inline turn-boundary clamps (`exploration.rs`, `leaders.rs`, and the ferry founder's `step_remaining` in `settlement_ferries.rs`) through `remaining_moves_after`, and moves the terminal transport-boarding fallback of `movement/routes.rs` and `route_preview.rs` into `terminal_boarding_cost` (the callers keep their own goal and visibility tests). 60-turn seed 42, 7 and 99 lean reports plus `army-combat`, `air-warfare`, `settlement-ferry`, `great-leader` and `leader-army` at seed 42 are identical to the pre-change run apart from elapsed time and `working_tree_dirty`. Left on purpose: worker planning's formula (`workers/planning.rs`; it leaves 0 moves on an exact turn boundary), the ferry search's `arrival_remaining` (it also leaves 0 at a boundary and feeds `land_ready`), and the Dijkstra loops themselves, whose cost functions, heuristics, tie-breaks and early exits differ; a generic pathfinder would have to change one of those.

#### B3. Hardcoded parallel nativity tables & stringly-typed unit flag scans in hot simulation paths
- **Locations:**
  - Parallel nativity bitmasks duplicating `MovementRules`: [`guards.rs`](../crates/civcraft-sim/src/sim/agents/guards.rs#L190-L209) (`guard_native_sets`) and [`exploration.rs`](../crates/civcraft-sim/src/sim/agents/exploration.rs#L186-L195) (`explorer_native`, omits `BigLand` non-nativity on Mountains/Jungle/Marsh).
  - 20+ non-evaluator gameplay call sites performing case-insensitive linear `Vec<String>` scans via `unit_type_flag` / `unit_class_flag` ([`action_rules/unit_lookups.rs`](../crates/civcraft-sim/src/sim/unit/action_rules/unit_lookups.rs#L71-L99)) instead of typed `UnitKind::has_flag(...)` (`movement.rs:62,64,451,471,669,702,920,1016`, `normal_paths.rs:276,278`, `offense.rs:500,503`, `pf_actions.rs:13,44,322`, `movement/combat.rs:593,635,674`). Three queried string literals (`"CoastStrict"`, `"IgZOC"`, `"NeverProtects"`) are never emitted by `native_unit_rules::derive` ([`native_unit_rules.rs`](../crates/civcraft-sim/src/sim/unit/native_unit_rules.rs#L21-L63)) and silently evaluate to `false`.
- **Impact:** High | **Effort:** Small–Medium
- **Status (2026-12-09, Batch 1):** Done. `guard_native_sets` already read `MovementRules`. `7c524e3a` makes `explorer_native` use the movement rules, fixing AI explorers that planned trireme-class ships into Ocean (and ignored rivers) and wheeled/siege units into Jungle, Marsh, Mountains and Volcano without roads; it precomputes the `Missile`, `NonNatBombardTgt` and `AttackNonNative` class flags used by `movement/combat.rs`. The remaining name lookups are a test and the data-driven combat-bonus flag.
- **Status (2026-12-09, Batch 3):** `3a52e97b` types unit class flags as a `UnitClassFlag` set, declared once by a `flag_vocabulary!` macro that `Capability` now shares. Rulesets still name class flags as data: the loader rejects unknown names and resolves known ones to typed flags, so the evaluator no longer compares strings. `army-combat`, `air-warfare` and `nuclear-warfare` at seed 42 are identical.
- **Status (2026-12-10, correction):** The Batch 1 line "the remaining name lookups are a test and the data-driven combat-bonus flag" is wrong. String flag lookups remain in gameplay code: `movement/combat.rs` (~558; now `military/combat.rs`) calls `record.has_flag("Refuel")` and scans `native_to` case-insensitively; `environment/climate.rs` checks `"NoCities"` and `"Frozen"`; `action_rules/requirements.rs` checks `"Bridge"`; and action names are `&str`. Batch 1 also fixed only the guards/explorer nativity tables: hand-coded nativity and class approximations remain in `movement/transports.rs` (`naval_city_access`) and `pf_actions.rs` (`pf_extra_class_defense`), and `pf_actions.rs` and `offense.rs` hard-code `Galley | Submarine` for shore attacks. See DRY-1, DRY-3 and DRY-4 in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md).

#### B4. Untyped JSON scraping & divergent `turn_profiles` aggregation across `civcraft-tools` and `civcraft-headless`
- **Locations:** [`crates/civcraft-sim/src/sim/io/trace.rs`](../crates/civcraft-sim/src/sim/io/trace.rs#L137-L161) (`TurnProfile`, Serialize-only), [`crates/civcraft-headless/src/headless/profile_summary.rs`](../crates/civcraft-headless/src/headless/profile_summary.rs#L8-L50), [`crates/civcraft-tools/src/profile_diff.rs`](../crates/civcraft-tools/src/profile_diff.rs#L11-L54), [`crates/civcraft-tools/src/ramp_report.rs`](../crates/civcraft-tools/src/ramp_report.rs#L6-L167).
- **Issue:** `profile_diff` and `ramp_report` scrape untyped `serde_json::Value` keys and duplicate span/operation aggregation from `profile_summary.rs` — and already diverge (`profile_summary` and `profile_diff` filter `details_recorded == true`, whereas `ramp_report` averages across all profiles regardless of `details_recorded`). Sharing a tiny zero-dep `TurnProfile` schema (or putting `Deserialize` on a shared lightweight schema crate/module) eliminates drift.
- **Impact:** Medium–High | **Effort:** Small
- **Status (2026-12-09, Batch 5):** Done (`f2e840a1`). The new `civcraft-profile-schema` crate (depends only on `serde`) holds the one `TurnProfile`/`SpanProfile`/`PhaseProfile` definition: the sim serializes it (`Phase` as the phase type, static names in `Cow`) and `civcraft-tools` deserializes it (`ProfileReport` stays in the tools crate). A 60-turn seed-42 `--profile-turns true` report matches the pre-change one apart from timings, the summary's time-sorted order, file names and `working_tree_dirty`; `ramp_report` and `profile_diff` read it. The layering test now covers it (see the layering follow-up in Batch 5 below).

#### B5. Copy-pasted terrain cleanup, AI combat/role/cache boilerplate, and client `PediaIcons`/`labels.txt`/chrome duplication
- **Locations:**
- **Status (2026-12-09, Batch 4):** Headless part done. `582c4ced` declares the snapshot providers once with a `providers!` macro (struct, `IDS` and id lookup) and tallies the three diplomacy decision-event kinds through one block; a 60-turn seed-42 report and its sidecar files are identical apart from the report's file names and elapsed time. The shared `UiChrome` followed below.
  - **Terrain cleanup drift:** [`terrain_work.rs`](../crates/civcraft-sim/src/sim/environment/terrain_work.rs#L65-L90) vs [`workers/planning.rs`](../crates/civcraft-sim/src/sim/agents/workers/planning.rs#L405-L429) (verbatim copy, except `planning.rs` omits `tile.river_edges = 0`).
  - **AI formulas & lifecycle cleanup:** power rating `(power * hp * firepower) / (POWER_FACTOR * 3)` across 5 sites (`offense.rs:41,156`, `ground_invasion.rs:464`, `guards.rs:168`, `exploration.rs:568,597`); wall ceiling-sqrt loop (`advisor_threats.rs:610` vs `city_defense.rs:56`); `discard_unit_ai` (`unit_lifecycle.rs:6-38`) omitting `hunter_targets.remove(&id)` while `city_defense.rs:177` removes it; 6 manual `owns_advisor_cache` begin/end guard patterns (`war_planning.rs:316`, `ai.rs:241`, `city_defense.rs:39,333`, `ground_invasion.rs:417`, `funding.rs:76`).
  - **Client text/asset duplication:** 4 files bypass `script_text::read` to re-read `PediaIcons.txt` directly from disk and run O(N×M) linear `#KEY` scans (`research_art.rs:131`, `city_screen.rs:135`, `new_game_art.rs:104`, `foreign_list.rs:82`, `verdict.rs:134`); 7 identical `fn label/word` fallback helpers and 4 duplicate `#LABELS` `Vec<String>` copies; `exit_art` / `speech_art` / `scroll_art` loaded independently into 11 / 6 / 4 screen structs instead of a shared `UiChrome` on `Assets`; `city_screen.rs:177` still keeps a leftover `const SCREEN` duplicating `ui::SCREEN_SIZE`.
  - **Headless boilerplate:** 3×-repeated snapshot provider list in [`analytics/providers.rs`](../crates/civcraft-headless/src/analytics/providers.rs#L9-L133) and 3 copy-pasted event-counter blocks in [`analytics/analyzers/diplomacy.rs`](../crates/civcraft-headless/src/analytics/analyzers/diplomacy.rs#L41-L86).
- **Impact:** Medium | **Effort:** Small
- **Status (2026-12-09, Batch 1):** Mostly done. Terrain cleanup, `hunter_targets`, `PediaIcons` reads and the label helpers were fixed earlier. `fc7f1396` adds `Unit::veteran_attack_power`/`veteran_defense_power` and `unit_rating` (replacing 15 formula copies), `advisor_wall_value`, and `open_ai_advisor_pass`/`close_ai_advisor_pass`, and drops `city_screen.rs`'s `SCREEN` const; a 60-turn seed-42 campaign is byte-identical. Still open: a shared `UiChrome` on `Assets`, the headless provider/analyzer repetition, and `war_planning.rs`'s cache-pass guard (left for the in-progress diplomacy rework).
- **Status (2026-12-09, Batch 2):** `fa5bcd20` moves `war_planning.rs` onto `open_ai_advisor_pass`/`close_ai_advisor_pass`. `ai_build_choice_mut` keeps its own pass because it saves and restores state inside it. Still open: `UiChrome` and the headless repetition.
- **Status (2026-12-09, Batch 4):** `9b6bf45a` adds a shared `UiChrome` on `Assets` that loads `exit_art`, `speech_art` and `scroll_art` once; the 13 screen art structs clone its texture handles instead of loading their own copies, and lazy loading from priority 8 is unchanged. The headless repetition is covered by the status above. B5 is done.
- **Status (2026-12-10, correction):** Not every power-rating copy was replaced. `advisor_threats.rs` (~821-824) still computes `percent_of(POWER_FACTOR * attack, veteran_power) * hp * firepower / ADVISOR_POWER_DIVIDER` inline, with its own divider constant in `advisors.rs`, instead of calling `unit_rating`.

---

### C. Clean Boundaries & Coupling

#### C1. Desktop UI projections, FLC animation timings, and screenshot harness remain inside `civcraft-sim` (~6.9k LOC)
- **Locations:**
  - [`crates/civcraft-sim/src/lib.rs`](../crates/civcraft-sim/src/lib.rs#L2) (`#![cfg_attr(not(feature = "desktop"), allow(dead_code))]` — silences dead-code checks across the entire 114k-LOC sim crate in headless builds)
  - [`crates/civcraft-sim/src/sim/client_api.rs`](../crates/civcraft-sim/src/sim/client_api.rs#L1-L758) (758 LOC), [`client_views/`](../crates/civcraft-sim/src/sim/client_views/) (14 files, 4,071 LOC), [`ui_review/`](../crates/civcraft-sim/src/sim/ui_review/) (10 files, 1,852 LOC), and [`presentation/views.rs`](../crates/civcraft-sim/src/sim/presentation/views.rs#L66-L120) (191 LOC — embeds OpenCiv3 FLC row math `(facing + 4) % 8` and animation durations `0.5` / `0.100`s duplicating `src/client/presentation.rs:9`).
- **Issue:** 6,872 LOC of desktop-specific projection and screenshot-gallery setup live inside the core simulation crate behind `feature = "desktop"`. `ClientSimulation::review_fixture(&mut self)` (`client_api.rs:543`) is also exposed unconditionally in `desktop` production builds.
- **Impact:** High | **Effort:** Large
- **Status (2026-12-09, Batch 3):** Partial. `7c714e62` stops the unit views formatting UI text (labels and hotkeys are built in the client's `unit_text` module) and moves the governor popup's row layout into `city_manager.rs`; the sim keys governor orders by meaning and still saves the same 22 bytes. `977a19b4` puts everything the desktop uses behind one `civcraft_sim::client` façade and review staging behind a hidden `civcraft_sim::review`. Since `ac39c134`, review fixtures are compiled into desktop builds again (to share one sim build with tests); a workspace `clippy.toml` rejects any call to them outside tests and the root crate's `ui-review` feature. Still open: `client_views` and `ui_review` live in the sim crate, and the diplomacy, map and standings views still format some display text.
- **Status (2026-12-09, Batch 5):** `4d55057a` moves the remaining display text for deals, city map banners, the Terrain Info panel and the culture race out of the sim: the views return `DealItem`, `CityGrowth`/`CityProduction`, `TileFeature` plus terrain, resource and base, and `BestCity`, and `player_name_view`/`worker_view` return data. The wording lives in the client's `view_text` module. The combat clip and impact fallbacks (0.5 s, 0.100 s) are now two constants in `presentation/views.rs` that `src/client/presentation.rs` imports. `src/client/view_text.rs` now has unit tests for every formatter (branches and fallback strings). Still open: the diplomacy meeting's `attitude` word and `workers` labels (`diplomacy_screen/items.rs` builds both and another change owns that file), and moving `client_views`/`ui_review` out of the crate.
- **Status (2026-12-09, Batch 6):** `b44ee62a` takes the last display text out of the sim views. The diplomacy meeting returns an `Attitude` enum (`Attitude::from_love` keeps the old buckets) and `TreatyWorker { id, kind, x, y }` instead of strings; the army view returns `LeaderRole`, `UnitActionView` a `unit_kind` and `scientific` flag, and `CityLuxury` just the resource. The client's `view_text` module words all of them (`attitude`, `treaty_worker`, `leader_role`, `unit_label`, `luxury_name`) with tests for every branch, and `mood_position` matches on the enum. Left in the sim on purpose: `Resource`/`Tech`/`UnitKind::name()` and city, player and unit names (data, not wording), the `&'static str` best-unit and wonder names in foreign/demographics views, `Err(String)` reasons (vassal offer, turn advance), and the `"Fortify"` action id in `units.rs`, which is a lookup key. Still open: moving `client_views`/`ui_review` out of the crate.
- **Status (2026-12-10, correction):** Batch 6 covered the `client_views` projections only. Desktop views and English text still sit in rule modules: `religion.rs` (`FaithPolicy::description()`, `city_religion_summary`, `ReligionManagementView`, `CityFaithShare`), `diplomacy/vassalage.rs` (`vassal_offer_label`) and `diplomacy/espionage.rs` (`EspionageRivalView`, `EspionageAssets`); see B3 in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md). The sizes above are also stale: `client_api.rs` is now 977 lines and `review_fixture` is at line 635. The owner decided against moving the views out of the crate ([`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md), "Mapping from the old numbering"), so the crate-wide `allow(dead_code)` is a known, accepted trade-off.

#### C2. Overly wide `pub` surface & `test-support` leakage after the workspace split
- **Locations:**
  - [`crates/civcraft-sim/src/sim/`](../crates/civcraft-sim/src/sim/): **233 of 676 distinct `pub fn` names (34.5%)** in non-test files are never referenced outside `civcraft-sim` — including raw state mutators (`notifications.rs:39-93`, `movement.rs:1043-1063` `try_move_unit_by_offset`, 25+ internal helpers in `action_rules.rs`) and 6 `pub` fields on `Simulation` ([`sim.rs`](../crates/civcraft-sim/src/sim.rs#L305-L314)).
  - [`crates/civcraft-sim/Cargo.toml`](../crates/civcraft-sim/Cargo.toml#L8-L21) & [`diplomacy/espionage.rs`](../crates/civcraft-sim/src/sim/politics/diplomacy/espionage.rs#L1027-L1068): `test-support = ["dep:civcraft-mapgen"]` pulls `civcraft-mapgen` into `civcraft-sim`'s `[dependencies]` solely for `espionage_ready_game` (passing `GeneratedMap` in removes the dep entirely).
  - [`crates/civcraft-rules/src/lib.rs`](../crates/civcraft-rules/src/lib.rs#L9) (`pub mod test_support;` unconditionally public, plus mechanical duplicate `.strip_prefix("pub const ")` at [`test_support.rs`](../crates/civcraft-rules/src/test_support.rs#L21-L23)) and [`crates/civcraft-mapgen/src/lib.rs`](../crates/civcraft-mapgen/src/lib.rs#L14) (`pub fn seeded_map()` unconditionally public).
- **Impact:** High | **Effort:** Medium (Small for `test_support` & `espionage_ready_game` cleanup)
- **Status (2026-12-09, Batch 1):** Partial. The `civcraft-mapgen` dependency and the `strip_prefix` duplicate were fixed earlier. `d1fed117` puts `civcraft-rules::test_support` and `civcraft-mapgen::seeded_map` behind a `test-support` feature enabled only by dev-dependencies. Still open: narrowing the unused `pub fn` surface and the `pub` fields on `Simulation`.
- **Status (2026-12-09, Batch 3):** `ac39c134` removes the `test-support` features: their few helpers are always compiled and `#[doc(hidden)]`, so `cargo build` and `cargo test` share one build of rules, mapgen and sim. `d8ce2adb` makes every `Simulation` field private, and `977a19b4` routes consumers through the `client`, `scenario` and `review` façades. Still open: the unused `pub fn` count has not been re-measured.
- **Status (2026-12-09, Batch 4):** Re-measured: 220 of 599 distinct non-test `pub fn` names (36.7%) were referenced nowhere in `src/`, `tests/`, `civcraft-scenarios`, `civcraft-headless` or `civcraft-tools` (the 233 of 676 above counted differently and predates the façades). `dcbb4516` narrows them to `pub(crate)` (the notification and `try_move_unit_by_offset` mutators to `pub(in crate::sim)`), re-exports in `action_rules.rs` included, so none remain unused; 379 names stay public. It also deletes three methods the narrowing exposed as dead (`map_seed`, two `campaign_messages_view`). Visibility only, no behavior change; workspace and doc tests pass. Still open: the crate-wide `allow(dead_code)` stays until the desktop-only views leave the crate.
- **Note (2026-12-10):** The Locations above describe the state on 2026-12-09 before Batch 3. Today no `Simulation` field is `pub`, and there is no `test-support` feature: `civcraft-mapgen` is only a dev-dependency of `civcraft-sim`. The façades still pass every `pub fn` on `Simulation` through (`pub use sim::*`); see B1 in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md).

#### C3. Unused / overly broad Cargo manifest dependencies
- **Locations:**
  - [`Cargo.toml`](../Cargo.toml#L40-L63): `bincode` (L46) is completely unused in root `civcraft`; `civcraft-rules`, `civcraft-mapgen`, `civcraft-sim`, `serde`, and `serde_json` are unconditional `[dependencies]` even though root production code only uses them under `#[cfg(feature = "desktop")]` (`tests/headless_cli.rs` only needs `serde_json` in `[dev-dependencies]`).
  - [`crates/civcraft-headless/Cargo.toml`](../crates/civcraft-headless/Cargo.toml#L7): `civcraft-rules` is completely unused in `civcraft-headless`.
  - [`crates/civcraft-scenarios/Cargo.toml`](../crates/civcraft-scenarios/Cargo.toml#L8): `civcraft-mapgen` is unconditional despite only being imported under `#[cfg(any(test, feature = "scenarios"))]`.
- **Impact:** Medium | **Effort:** Small
- **Status (2026-12-09, Batch 1):** Done. `civcraft-scenarios` takes `civcraft-mapgen` only through its `scenarios` feature, which needs it at runtime.

#### C4. Notification scraping (with 500-entry truncation bug), view-diffing, and client-side rule duplication
- **Locations:**
  - **Real bug:** [`src/client/actions.rs`](../src/client/actions.rs#L583-L595) (`UiAction::ExecuteEspionage`) records `before = campaign_notifications_view().len()` and slices `[before..]` after `Command::Espionage`. Because [`notifications.rs`](../crates/civcraft-sim/src/sim/state/notifications.rs#L90-L92) caps notifications at 500 via `remove(0)`, once a campaign exceeds 500 notifications `len()` stays 500 and the espionage report silently displays empty!
  - [`src/client/actions.rs`](../src/client/actions.rs#L656-L682): scrapes `campaign_messages_view().last()` for vassalage replies and pre-computes `distrusted`/`gift`/`deal_verdict_view` to guess `Command::ProposeTreaty` outcomes because `apply(Command)` returns only `bool`.
  - [`src/client/turn_processing.rs`](../src/client/turn_processing.rs#L100-L153) & [`src/client/city_notices.rs`](../src/client/city_notices.rs#L22-L64): diffs `domestic_view`/`diplomacy_overview_view` across turns to infer disorder/wonder/proposal events, and injects UI/IO errors (`"Autosave failed..."`) into sim campaign notifications via `notify_important`.
  - Rule duplication in [`diplomacy_screen/items.rs`](../src/client/diplomacy_screen/items.rs#L86-L105) (treaty symmetry mirroring), [`research_tree.rs`](../src/client/research_tree.rs#L85-L106) (era-gate graph traversal), and [`city_screen.rs`](../src/client/city_screen.rs#L241-L254) (reading raw static `building.data().cost` instead of `Simulation::production_cost`).
- **Impact:** High | **Effort:** Medium
- **Status (2026-12-09, Batch 1):** Partial, re-assessed. The espionage truncation bug and treaty/vassalage scraping were fixed in P6. The `city_screen.rs` cost is not a visible bug: only AI players pay a handicapped cost, so a human's base cost is the real cost; routing it through `production_cost` needs the city view struct and is deferred. UI/IO errors reach campaign notifications by design (`client_notices_are_campaign_notifications`, from the inbox commit); moving them is an owner decision. Still open: view-diffing in `turn_processing.rs`/`city_notices.rs`, and the treaty-symmetry and era-gate rule copies in the client.
- **Status (2026-12-09, Batch 2):** Not started; needs an owner decision. Disorder could come from the sim (the city `anarchy` counter going 0 to 1 marks the turn), but wonder starts have no single production setter (33 assignment sites) and treaty proposals belong to the diplomacy rework, so the view diff is the one place that sees every path today.
- **Status (2026-12-09, Batch 5):** Client rule copies removed (`f486d6e6`). Treaty symmetry now lives in `TreatyOffer::with_mutual_protection`/`with_mutual_alliance` and the era-gate traversal in `Simulation::research_goal_branch`; the client calls them, with sim tests for both. Workspace and doc tests pass; `--ui-review` diplomacy, research, negotiation and leader-diplomacy scenes matched a baseline built from the parent commit (similarity ≥ 0.9999). Still open: view-diffing, client notices in campaign notifications (owner decisions) and the `city_screen.rs` cost.
- **Status (2026-12-09, Batch 5, follow-up):** The removal side is in the sim too: `TreatyOffer::without_mutual_protection`/`without_mutual_alliance(target)` replace the hand-mirrored Cancel rows in `diplomacy_screen.rs`, with round-trip and per-target sim tests; no other mirrored term removal remains in the diplomacy screen.
- **Status (2026-12-09, Batch 5, layering follow-up):** `src/layering_tests.rs` now registers `civcraft-profile-schema` (`profile_schema`, no dependencies) and `civcraft-tools` (`tools` → `profile_schema`) as layers, with `sim` allowed to use `profile_schema`; a temporary `profile_schema` → `sim` probe failed the scan and was reverted. The research tree now reads its goal branch through `ClientSimulation::research_goal_branch`, `Simulation::research_goal_branch` is `pub(crate)`, and a retired or out-of-range goal returns an empty branch (tested).
- **Decision (2026-12-09, owner):** Keep as is; revisit after the diplomacy rework. The view diff in `turn_processing.rs`/`city_notices.rs` stays, because it is the one place that sees every production, wonder and proposal path, and a sim-side event hook would be built against diplomacy code that is about to change. If it is revisited, start with disorder (the city `anarchy` counter going 0 to 1 is a clean sim signal). Client notices stay in the campaign log by design (`client_notices_are_campaign_notifications`). The `city_screen.rs` raw building cost stays: it is correct for human players.

#### C5. `src/layering_tests.rs` blind spots in the multi-crate workspace
- **Locations:** [`src/layering_tests.rs`](../src/layering_tests.rs#L19-L64), [L94-L100](../src/layering_tests.rs#L94-L100), [L300-L338](../src/layering_tests.rs#L300-L338).
- **Issue:** `crate_modules_named` only matches `crate::<module>` and is blind to direct `civcraft_*::` crate imports; `ALLOWED` line 59 still lists a phantom `sim -> mapgen` production edge because `crates/civcraft-sim/src/sim/research_phase.rs` (now `research_phase_tests.rs`; declared under `#[cfg(test)] mod research_phase;`) lacks `_tests` in its filename and is misclassified as production code.
- **Impact:** Medium | **Effort:** Small
- **Status (2026-12-09, Batch 4):** Done (verified in code). `crate_modules_named` also scans direct `civcraft_*::` imports (`WORKSPACE_CRATE_PREFIXES`), the research phase tests live in `research_phase_tests.rs` (so they count as test code), and `ALLOWED` no longer lists a `sim -> mapgen` edge.
- **Status (2026-12-10, correction):** Partial, not Done. The crate-to-crate edges are checked, but `WORKSPACE_CRATE_PREFIXES` maps all of `civcraft_sim::` to one `sim` layer, so the scan cannot tell the `client`/`scenario`/`review` façades from the rest of the crate or check any order inside it. It also skips each crate's `lib.rs`, misses `civcraft_x as y` aliases and paths written `::civcraft_x::`, and the `clippy.toml` review-fixture guard uses `allow-invalid = true`, so a rename turns it off silently. See B4 in [`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md).

---

### D. Optimization Opportunities

#### Simulation & AI Hot Paths (grounded in 120-turn `fast-release` seed-42 profile: **12.11s total**)

#### D1. Premature `ferry_init` + unbounded `direct` fallback in `offense/targeting.rs` (**~4.78s / 39.5% of total runtime!**)
- **Locations:**
  - [`crates/civcraft-sim/src/sim/agents/offense/targeting.rs`](../crates/civcraft-sim/src/sim/agents/offense/targeting.rs#L104-L181) (`offensive_find_ferry`), [L338-L453](../crates/civcraft-sim/src/sim/agents/offense/targeting.rs#L338-L453) (`city_travel_turns`)
  - [`crates/civcraft-sim/src/sim/mobility/normal_paths.rs`](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L630-L658) (`Style::FerrySearch` neighbor loop)
- **Profiler evidence:** `#1 offense.target_search.ferry_init` = **2.767s (22.8%, 3,504 calls)**, `#2 offense.target_search.direct` = **1.593s (13.2%, 71,216 calls)**, `#5 offense.target_search.ferry_beachhead` = **0.424s (3.5%, 17,308 calls)**; `normal_paths.ferry_search.neighbor_checks` = **33.3M**.
- **Root cause:**
  1. When a *same-continent* enemy city (`direct_possible == true`) is >10 turns away, `position_turn_within(..., 10)` returns `None`, immediately triggering `ferry_init` at L367 (`offensive_find_ferry` + `overlap_map`) *and then* at L394 running **unbounded** `state.map.position_turn` flooding the entire continent — only to discard any result >10 turns at L323!
  2. `offensive_find_ferry` never filters candidate boats by sea-region connectivity (`advisor_sea_regions`), so a single boat on a disconnected sea/lake keeps `remaining_watch > 0` forever and floods the entire world; it also lacks horizon bounds and `advisor_cache` memoization.
  3. In `NormalPaths::iterate` (L630-L658), `Style::FerrySearch` expands water→land edges through `initialize`, `pf_default_action`, `scope`, and ZOC checks before discarding them at L647-L648 (`continue`).
- **Impact:** High (~40% of total runtime) | **Effort:** Medium

#### D2. `NormalPaths` inner-loop waste: 11.2M redundant `pf_default_action` calls, 30.7M ZOC checks, & 12.9M TLS HashMap `step_cost` probes
- **Locations:**
  - [`crates/civcraft-sim/src/sim/mobility/normal_paths.rs`](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L468-L520) (`initialize`), [L620-L643](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L620-L643) (`iterate`)
  - [`crates/civcraft-sim/src/sim/mobility/pf_actions/cache.rs`](../crates/civcraft-sim/src/sim/mobility/pf_actions/cache.rs#L57-L96) (`MovementCache::step_cost`)
  - [`crates/civcraft-sim/src/sim/mobility/movement.rs`](../crates/civcraft-sim/src/sim/mobility/movement.rs#L706-L717) (`live_path_zone`)
- **Root cause:**
  1. `NormalPaths::initialize` computes `let foreign = self.foreign_at(sim, x, y);` at L468, then unconditionally calls `sim.pf_default_action(...)` at L497 even though `!foreign` **guarantees `PfAction::None`** (~98% of tiles, and 100% of `FerrySearch` tiles!).
  2. `NormalPaths::iterate` evaluates `self.path_zone(sim, current)` **inside** the 8-neighbor loop instead of hoisting once before it (when `from_zone == PathZone::Unrestricted`, all 8 neighbor ZOC checks can be skipped!). `live_path_zone` also calls linear `city_at` instead of `city_at_cached`.
  3. `MovementCache::step_cost` does TLS + `RefCell::borrow()` + `FastHashMap::get` 12.9M times when static `OnceLock` terrain/road tables can compute it inline in ~10 branchless integer/bit ops.
- **Impact:** High (accelerates all 66.2M neighbor checks) | **Effort:** Small

#### D3. Unbounded A* in `offense.candidate_route.target_reach` (**0.817s / 6.7%**)
- **Locations:** [`crates/civcraft-sim/src/sim/agents/offense/targeting.rs`](../crates/civcraft-sim/src/sim/agents/offense/targeting.rs#L788-L866), [`crates/civcraft-sim/src/sim/agents/offense.rs`](../crates/civcraft-sim/src/sim/agents/offense.rs#L497-L526).
- **Root cause:** `offensive_candidate_turns_with_connectivity` runs unbounded `position_turn_astar` (and unguided Dijkstra in `ferry_land_scan`) even when a candidate's `want` drops below `selected.want` past a computable `max_useful_turns` horizon, and `route_memo` is discarded after each `(city, seed)` call instead of cached per advisor pass.
- **Impact:** High | **Effort:** Medium

#### D4. Redundant `city_forecast`/`city_mood` work in `process_player_cities` (**0.86s / 7.1%**, 256,880 mood calls)
- **Locations:**
  - [`crates/civcraft-sim/src/sim/urban/cities/production.rs`](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L274-L315) (`process_player_cities`), [L412](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L412)
  - [`crates/civcraft-sim/src/sim/finance/economy/city_mood.rs`](../crates/civcraft-sim/src/sim/finance/economy/city_mood.rs#L141-L455) (`military_police`, `city_feelings_with_content`, `government_base_content`)
  - [`crates/civcraft-sim/src/sim/agents/advisors/advisor_buildings.rs`](../crates/civcraft-sim/src/sim/agents/advisors/advisor_buildings.rs#L99-L101) (duplicate `city_feelings` call!) & [L130-L217](../crates/civcraft-sim/src/sim/agents/advisors/advisor_buildings.rs#L130-L217) (`defense_effect_context` full-map flood fill up to 3× per city!)
  - [`crates/civcraft-sim/src/sim/agents/advisors.rs`](../crates/civcraft-sim/src/sim/agents/advisors.rs#L73) (remaining `Simulation::clone()` in `wonder_build_choice_with_wonder_city`)
- **Root cause:**
  1. `process_player_cities` unconditionally runs `city_forecast` twice and `city_unit_upkeep` three times per city even in the ~99% of turns where `resolve_city_shield_upkeep` does nothing; `connected_resources` runs an uncached full-map BFS each time; `reconcile_city_workers` runs twice per player (16×/turn for 8 civs).
  2. `city_feelings_with_content` recomputes invariant city effects, scans all `self.units.iter()` in `military_police` (instead of `tile_units_ordered`), and evaluates `EffectKind::NoUnhappy` twice (L300 & L317) on every leaf of `city_manager` — a `Copy` `CityMoodProfile` computed once per city makes CM mood evaluation pure scalar math.
  3. `advisor_buildings.rs` calls `city_feelings(city, luxury)` twice back-to-back at L99-L100 and runs a full-map land+ocean flood fill inside `defense_effect_context` despite cached `advisor_continent_labels` / `advisor_sea_regions`; `wonder_build_choice_with_wonder_city` still deep-clones `Simulation`.
- **Impact:** High | **Effort:** Small–Medium

#### D5. Workers, settlement, exploration, and route-graph inefficiencies (**~2.02s / 16.7% combined**)
- **Locations:**
  - **Workers (0.62s):** [`workers/planning.rs`](../crates/civcraft-sim/src/sim/agents/workers/planning.rs#L437-L464) & [L854-L866](../crates/civcraft-sim/src/sim/agents/workers/planning.rs#L854-L866) (2.45M calls: `BTreeMap::entry` 12×/tile, clones a full `Tile` on cache hits only to drop it, linear `ACTIVITIES.iter().position`); [`workers.rs`](../crates/civcraft-sim/src/sim/agents/workers.rs#L175-L197) (cross-continent targets prevent early Dijkstra exit; allocates 11 full-map `Vec`s per call).
  - **Settlement (0.58s):** [`settlement.rs`](../crates/civcraft-sim/src/sim/urban/settlement.rs#L442-L458) (scores all 21 tiles before `unshared < 12` rejection), [L694-L747](../crates/civcraft-sim/src/sim/urban/settlement.rs#L694-L747) (sorts constant 21 offsets 64K times + 1.28M `RefCell`/`BTreeMap` lookups), [L547](../crates/civcraft-sim/src/sim/urban/settlement.rs#L547) (unprofiled `movement_cost_for`); [`settlement_ferries.rs`](../crates/civcraft-sim/src/sim/agents/settlement_ferries.rs#L431-L599) (rebuilds 16+ full-map `Vec`s per ship and falls back to uncached `city_tile_yields_under_government`).
  - **Exploration & route graph (0.81s):** [`exploration.rs`](../crates/civcraft-sim/src/sim/agents/exploration.rs#L235-L255) (full-map `explorer_unknown_distances` BFS + 7+ full-map `Vec`s per search + linear `self.units`/`self.cities` scans in `explorer_danger_at`), [`movement/routes.rs`](../crates/civcraft-sim/src/sim/mobility/movement/routes.rs#L105-L265) (unguided Dijkstra for single goals + 6 full-map `Vec`s + uncached ZOC per edge), [`ai/ground_invasion.rs`](../crates/civcraft-sim/src/sim/agents/ai/ground_invasion.rs#L56-L104) (unguided `NormalPaths::path` + linear unit/city scans).
  - **Ruleset evaluator:** [`crates/civcraft-rules/src/rules/engine_rules/evaluator.rs`](../crates/civcraft-rules/src/rules/engine_rules/evaluator.rs#L31-L74) (`requirements_met` 3-pass tier loop can be pre-sorted once at load time).
- **Impact:** High | **Effort:** Small–Medium

#### Client & Rendering Hot Paths

#### D6. Uncached per-frame `sim.*_view` recomputations at 60 FPS (4× full-empire `city_forecast` per main-map frame!)
- **Locations:**
  - [`src/client/hud/console.rs`](../src/client/hud/console.rs#L177) & [L227-L235](../src/client/hud/console.rs#L227-L235), [`crates/civcraft-sim/src/sim/client_views/panels.rs`](../crates/civcraft-sim/src/sim/client_views/panels.rs#L161-L188), [`crates/civcraft-sim/src/sim/client_api.rs`](../crates/civcraft-sim/src/sim/client_api.rs#L226-L520)
  - [`src/client/city_screen.rs`](../src/client/city_screen.rs#L368) & [L421](../src/client/city_screen.rs#L421), [`src/client/city_list.rs`](../src/client/city_list.rs#L110) & [L307](../src/client/city_list.rs#L307), [`src/client/espionage_view.rs`](../src/client/espionage_view.rs#L219) & [L396](../src/client/espionage_view.rs#L396), plus all advisor/overlay screens.
- **Issue:** On every single 60 FPS main-map frame, `hud/console.rs` calls `top_bar_view(HUMAN)` **twice** (each invoking full `domestic_view` + `research_rate_view` = **4× full-empire `city_forecast` passes + `Vec<CityListRow>` allocations/frame**) AND builds full `diplomacy_overview_view()` + `espionage_rivals_view()` (cloning rival cities and military units!) solely to check `!is_empty()` for two 15×15 buttons. Similarly, `city_screen`, `city_list`, `espionage_view`, and every advisor screen rebuild uncached view structs every frame instead of memoizing `Rc<View>` by `view_revision()` in `ClientSimulation`.
- **Impact:** High | **Effort:** Small–Medium

#### D7. Redundant `render_tile_view` calls (25–45×/tile), uncached static map-layer bitmasks, unbatched overlays, and opaque-overlay overdraw
- **Locations:**
  - [`src/client/world/painter.rs`](../src/client/world/painter.rs#L224-L252) (4 diagonal neighbor lookups for `Hills|Mountains|Volcano` run on Ocean/Grassland/Plains too), [L517-L596](../src/client/world/painter.rs#L517-L596) (`fog_fringe` neighbor scan runs even on already-seen tiles; fresh `HashMap`/`HashSet`/`Vec` allocations every frame), [L736-L798](../src/client/world/painter.rs#L736-L798) (full `&order` scan for single `selected_unit`).
  - [`src/client/fog.rs`](../src/client/fog.rs#L56-L71), [`src/client/tileset/improvements.rs`](../src/client/tileset/improvements.rs#L250-L321), [`src/client/tileset/overlays.rs`](../src/client/tileset/overlays.rs#L224-L309), [`src/client/tileset/territory.rs`](../src/client/tileset/territory.rs#L148-L178): unbatched single-quad draw calls on dense layers (300–600+ fog quads/frame).
  - [`src/client.rs`](../src/client.rs#L942-L1005): renders full world map + HUD behind opaque fullscreen `MenuPage::Preferences` (and behind `Overlay::Diplomacy` whose HUD actions are immediately discarded).
- **Impact:** High | **Effort:** Medium (quick wins: Small)
- **Status (2026-12-09, Batch 2):** Verified. P9 covered the painter, masks and batching; the Preferences overdraw was fixed in `8513e89a`. The Diplomacy overdraw is not waste: the talk, counter and consider backgrounds are transparent around the leader and panel, and the map and HUD are meant to show through (checked with the `diplomacy` UI review scene at 1376x774).
- **Status (2026-12-09, Batch 3):** Correction: P9 had not cached the tile views. `2cccf9dc` builds every tile's `RenderTileView` once per view revision in `ClientSimulation`, so the painter's repeated tile and neighbor lookups read a cache (a 60x40 view: about 9 µs instead of 21 µs; a rebuild costs about 24 µs). The terrain batching from priority 7 (`9584ff24`) overflowed Macroquad's per-draw-call limit and blacked out terrain; `6ed41d32` fixed it and the same limit in the fog batch. Still open: roads, rivers, improvements and borders draw quad by quad, and the painter still allocates two `HashMap`s per frame.
- **Status (2026-12-09, Batch 4):** Closed, not needed. Macroquad already merges consecutive draws that share a texture into one draw call (`quad_gl.rs` `geometry`), so per-quad overlay drawing was never one GPU call per quad. Measured over every UI review scene at 1376x774 with macroquad's frame telemetry: the busiest map frame (`terrain-seams-small`, about 6,600 quads) issues 197 draw calls, and most scenes 100–150. Mean draw CPU is 0.5 ms for the median scene and 1.8 ms for that map scene; the larger 95th-percentile times are first-frame asset loads. Fewer calls would need grouping each texture across tiles, which reorders sprites and can change how neighboring tiles overlap. The two per-frame maps cost tens of microseconds.

#### D8. Startup loading of all 18 screen bundles before title screen, synchronous FLC decoding, unbounded caches, & 60 FPS title-screen `read_dir`
- **Locations:**
  - [`src/desktop.rs`](../src/desktop.rs#L210-L237) + [`src/client/assets.rs`](../src/client/assets.rs#L169-L259): eagerly loads all 18 screen bundles before showing `title_screen`, including 248 leader mood portraits + 7 backdrops in [`verdict.rs`](../src/client/verdict.rs#L116-L165), 30 textures in [`spaceship_view.rs`](../src/client/spaceship_view.rs#L127-L175), 14 bulbs + 4 FLCs in [`ranking.rs`](../src/client/ranking.rs#L66-L102), 14 FLCs in [`tileset/effects.rs`](../src/client/tileset/effects.rs#L153-L225), and ~100+ sliced 32×32 GPU textures in [`research_art.rs`](../src/client/research_art.rs#L172-L173) (plus duplicate `MenuArt::load`, double `airfields` decode in `improvements.rs:226-247`, and 5× `Theme::read_with_media` fallback INI re-scans).
  - [`src/client/tileset/units.rs`](../src/client/tileset/units.rs#L480-L585) & [`src/client/leader_clips.rs`](../src/client/leader_clips.rs#L113-L170): render-thread synchronous FLC decoding, unbounded `UnitArt` RAM/VRAM growth (retains uncompressed `Flic` + all team atlases forever), 192 KB/frame allocation on leader mood steps, and linear `HashMap::iter().find` over 124 clip paths.
  - [`src/client/title_screen.rs`](../src/client/title_screen.rs#L170): calls `has_saves()` (`std::fs::read_dir` + `metadata().modified()` + sort) **60 times per second** while idle on the title screen!
  - [`src/client/ui.rs`](../src/client/ui.rs#L26-L87) & [L380-L392](../src/client/ui.rs#L380-L392): `wrap` & `fit_text` allocate intermediate `format!` strings every frame and thrash the 4,096-entry `TEXT_METRICS` cache; [`src/client/unit_list.rs`](../src/client/unit_list.rs#L241-L288) calls `icon_key` (2 `String` allocs) up to 648×/frame.
  - [`src/client/audio_codecs.rs`](../src/client/audio_codecs.rs#L16-L106): MP3 decode allocates a `SampleBuffer` per packet and creates a 3–4× transient RAM spike (~100–150 MB/track).
- **Impact:** High | **Effort:** Small–Medium

#### Build & Test Ergonomics

#### D9. 214 remaining `mapgen::generate(42)` test calls & `civcraft-sim` 114k-LOC monolith compile time
- **Locations:**
  - 214 non-mapgen test sites across `crates/civcraft-sim` and `crates/civcraft-headless` still regenerate the full fractal world via `mapgen::generate(42)` instead of cloning `OnceLock`-cached `seeded_map()`.
  - [`Cargo.toml`](../Cargo.toml#L96-L99): `civcraft-sim` is 76% of the non-client workspace (114.2k LOC) compiled as one unit with `[profile.test] opt-level = 1` applied to every inline test module as well.
- **Impact:** Medium–High | **Effort:** Small (`seeded_map` replacement & per-crate test profile tuning) to Large (splitting `civcraft-sim` into `civcraft-sim-core` + `civcraft-ai`)
- **Status (2026-12-09, Batch 3):** `ac39c134` makes `cargo build` and `cargo test` resolve the same features and profiles for the library crates, so switching between them no longer recompiles sim. The crate split is planned in [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md).
- **Status (2026-12-09, Batch 5):** Recount at `41e894ab`: `2fd1cc08` already replaced the 214 sites. Outside `civcraft-mapgen`, 641 lines use `seeded_map()` and no `mapgen::generate(42)` remains in sim, headless, scenarios or `tests/`. One `world().generate(42)` in `crates/civcraft-headless/src/headless/scenario.rs` is left on purpose: it uses a `MapSize::Tiny` `WorldSetup`, not the default map. The 15 other `mapgen::generate(..)` test calls take other or variable seeds. No test code changed in Batch 5. The crate split is still open.

---

## 3. Round 2 Prioritized Action Plan

Ordered by payoff-to-effort ratio:

| Priority | Status | Commit(s) | Action | Primary Targets | Impact | Effort | Concrete Next Steps |
| :---: | :---: | :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | Done | `82a14854` | **`NormalPaths` inner-loop quick wins + `MovementCache::step_cost` inline tables** | [`normal_paths.rs`](../crates/civcraft-sim/src/sim/mobility/normal_paths.rs#L494-L658), [`pf_actions/cache.rs`](../crates/civcraft-sim/src/sim/mobility/pf_actions/cache.rs#L57-L96), [`movement.rs`](../crates/civcraft-sim/src/sim/mobility/movement.rs#L707) | High | Small | Skip `pf_default_action` when `!foreign` (eliminates >95% of 11.2M calls); hoist `path_zone(current)` before the 8-neighbor loop and skip neighbor ZOC when `Unrestricted`; skip water→land neighbors before `initialize` in `Style::FerrySearch`; use `city_at_cached` in `live_path_zone`; replace TLS `FastHashMap` in `MovementCache::step_cost` with inline static `OnceLock` arrays. |
| **2** | Done | `ef9a43a5` | **Fix premature `ferry_init` & unbounded land/sea floods in `offense/targeting.rs`** | [`offense/targeting.rs`](../crates/civcraft-sim/src/sim/agents/offense/targeting.rs#L104-L453), [L788-L866](../crates/civcraft-sim/src/sim/agents/offense/targeting.rs#L788-L866) | High (~45% of runtime) | Medium | Don't trigger `ferry_init` or unbounded `position_turn` on same-continent >10-turn cities during bounded pass 0; filter `offensive_find_ferry` boats by sea-region connectivity (`advisor_sea_regions`) + horizon cap + memoization; add `position_turn_astar_within` turn bound in `offensive_candidate_turns_with_connectivity`. Verify deterministic parity + `profile_diff`. |
| **3** | Done | `8513e89a` | **Cache `sim.*_view` in `ClientSimulation` & eliminate 60 FPS HUD / title-screen waste** | [`client_api.rs`](../crates/civcraft-sim/src/sim/client_api.rs#L226-L520), [`hud/console.rs`](../src/client/hud/console.rs#L177-L235), [`title_screen.rs`](../src/client/title_screen.rs#L170), [`ui.rs`](../src/client/ui.rs#L26-L87), [`client.rs`](../src/client.rs#L942-L1005) | High | Small–Medium | Memoize `Rc<TopBarView>`, `Rc<DomesticView>`, and advisor/overlay views by `view_revision()` in `ClientSimulation`; deduplicate `top_bar_view` and add cheap `has_diplomacy_rivals`/`has_espionage_rivals` checks in `hud/console.rs`; move `has_saves()` out of the 60 FPS title loop; skip map/HUD draw behind opaque `MenuPage::Preferences`; stop `ui::wrap`/`fit_text` from thrashing `TEXT_METRICS`. |
| **4** | Done | `5825d9bb` | **Cut `process_player_cities`, `city_mood`, & `advisor_buildings` hot-path waste** | [`cities/production.rs`](../crates/civcraft-sim/src/sim/urban/cities/production.rs#L274-L315), [`economy/city_mood.rs`](../crates/civcraft-sim/src/sim/finance/economy/city_mood.rs#L141-L455), [`advisor_buildings.rs`](../crates/civcraft-sim/src/sim/agents/advisors/advisor_buildings.rs#L99-L217), [`advisors.rs`](../crates/civcraft-sim/src/sim/agents/advisors.rs#L73) | High | Small–Medium | Have `resolve_city_shield_upkeep` report whether it mutated so `process_player_cities` skips the duplicate `city_forecast` & `city_unit_upkeep`; introduce `Copy` `CityMoodProfile` for `city_manager` and use `tile_units_ordered` in `military_police`; fix duplicate `city_feelings` at `advisor_buildings.rs:99-100`, reuse `advisor_continent_labels`/`sea_regions` in `defense_effect_context`, and remove `Simulation::clone()` in `wonder_build_choice_with_wonder_city`. |
| **5** | Done | `89345d76` | **Optimize workers, settlement, exploration, & `requirements_met` tier order** | [`workers/planning.rs`](../crates/civcraft-sim/src/sim/agents/workers/planning.rs#L437-L464), [`workers.rs`](../crates/civcraft-sim/src/sim/agents/workers.rs#L175-L197), [`settlement.rs`](../crates/civcraft-sim/src/sim/urban/settlement.rs#L442-L747), [`settlement_ferries.rs`](../crates/civcraft-sim/src/sim/agents/settlement_ferries.rs#L431-L599), [`exploration.rs`](../crates/civcraft-sim/src/sim/agents/exploration.rs#L235-L255), [`evaluator.rs`](../crates/civcraft-rules/src/rules/engine_rules/evaluator.rs#L31-L74) | High (~2.0s) | Small–Medium | Flatten `WorkerProjectionCache` (avoid `Tile::clone()` on hits & 12× `BTreeMap` probes); continent-filter `worker.route_map` targets; pre-check `unshared < 12`, const-sort 21 radius offsets, and hoist `settlement_ferry_route` per-ship buffers; add A* to single-goal `search_route_graph` & `NormalPaths::path`; pre-sort requirement slices by cost tier at ruleset load time. |
| **6** | Done | `4fd52529` | **Fix 500-notification espionage bug, structured `CommandOutcome`, & workspace hygiene** | [`client/actions.rs`](../src/client/actions.rs#L583-L682), [`Cargo.toml`](../Cargo.toml), [`civcraft-headless/Cargo.toml`](../crates/civcraft-headless/Cargo.toml), [`civcraft-sim/Cargo.toml`](../crates/civcraft-sim/Cargo.toml), [`layering_tests.rs`](../src/layering_tests.rs), [`test_support.rs`](../crates/civcraft-rules/src/test_support.rs) | High | Small–Medium | Return structured command outcomes (fixing `[before..]` empty espionage reports past 500 notifications & removing treaty/vassalage log scraping); remove unused `bincode` / `civcraft-rules` manifest deps and gate desktop-only root deps; pass `GeneratedMap` into `espionage_ready_game` so `civcraft-sim` drops `dep:civcraft-mapgen`; narrow unused `pub fn`s in `civcraft-sim`; fix `layering_tests.rs` `civcraft_*::` scanning & `research_phase.rs`/`roster_actions.rs`. |
| **7** | Done | `0035ebd0`, `ea7a045b`, `7b99cce3`, `6edc22d5` | **Unify remaining rule/helper duplications & typed `TurnProfile` schema** | [`world/terrain.rs`](../crates/civcraft-rules/src/world/terrain.rs#L126-L190), [`guards.rs`](../crates/civcraft-sim/src/sim/agents/guards.rs#L190-L209), [`exploration.rs`](../crates/civcraft-sim/src/sim/agents/exploration.rs#L186-L195), [`action_rules/unit_lookups.rs`](../crates/civcraft-sim/src/sim/unit/action_rules/unit_lookups.rs#L71-L99), [`civcraft-tools/`](../crates/civcraft-tools/), [`terrain_work.rs`](../crates/civcraft-sim/src/sim/environment/terrain_work.rs#L65-L90) | High | Small–Medium | Reconcile Glacier/Volcano/Grassland/Plains discrepancies between `world/terrain.rs` and `TERRAIN_SPECS`; replace `guard_native_sets`/`explorer_native` and hot `unit_type_flag` string scans with `MovementRules` / `UnitKind::has_flag`; share `Tile::apply_terrain_change`, `remaining_moves`, 0-1 road BFS, and typed `TurnProfile` between `civcraft-headless` and `civcraft-tools`. |
| **8** | Done | `3dc91227` | **Lazy-load client screen bundles, cap FLC caches, & fix startup decodes** | [`desktop.rs`](../src/desktop.rs#L210-L237), [`assets.rs`](../src/client/assets.rs#L169-L259), [`verdict.rs`](../src/client/verdict.rs#L116-L165), [`tileset/units.rs`](../src/client/tileset/units.rs#L480-L585), [`leader_clips.rs`](../src/client/leader_clips.rs#L113-L170), [`script_text.rs`](../src/client/script_text.rs) | High | Medium | Defer `Assets::new` past `title_screen` and lazy-load `VerdictArt`/`RankingArt`/`SpaceshipArt`/advisors via `OnceCell`; load only active game portraits in `VerdictArt`; add `PediaIcons` index + shared `UiChrome` on `Assets`; add bounded LRU eviction & background decoding for unit/leader FLCs; fix `airfields` double decode & `Theme::read_images_only`. |
| **9** | Done | `584db767`, `6ed41d32`, `2cccf9dc` | **Cache static world-map tile bitmasks by `view_revision` & batch dense overlays** | [`world/painter.rs`](../src/client/world/painter.rs#L224-L798), [`fog.rs`](../src/client/fog.rs#L56-L71), [`tileset/improvements.rs`](../src/client/tileset/improvements.rs#L250-L321), [`tileset/territory.rs`](../src/client/tileset/territory.rs#L148-L178) | Medium–High | Medium | Quick wins first: short-circuit `fog_fringe` behind `!tile.seen`, gate `Terrain` neighbor lookups to `Hills|Mountains|Volcano`, track `selected_unit` position in O(1), reuse `FrameScratch` buffers. Then cache static tile render masks by `view_revision()` and batch fog/road/rail/river/border quads per atlas. |
| **10** | Partial (Batch 5: `seeded_map` part verified done, 0 `generate(42)` left; one Tiny-map call kept by design) | `2fd1cc08`, `977a19b4`, `d8ce2adb`, `5bdae49d`, `2ba91326` | **Accelerate test runs (`seeded_map`), type `UiAction`/`ui_review`, & split `civcraft-sim`** | 214 `mapgen::generate(42)` test sites, [`src/client/ui_review.rs`](../src/client/ui_review.rs), [`src/client/actions.rs`](../src/client/actions.rs), [`crates/civcraft-sim/`](../crates/civcraft-sim/) | Medium–High | Small (tests & `ui_review`) / Large (`sim` split) | Replace 214 `mapgen::generate(42)` calls with `seeded_map()`; unify `UI_REVIEW_SCENES` into a typed enum/table and split `UiAction` into exhaustive sub-enums; optionally extract desktop `client_views`/`ui_review` out of `civcraft-sim` (removing `#![allow(dead_code)]`) and split `civcraft-sim` into core vs AI crates. |


### Batch 1 Follow-up on Open Findings (2026-12-09)

Small fixes for findings the 10 priorities left open. Per-finding detail is under each finding's **Status** line in section 2.

| Finding | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :--- |
| **B1** | Done | `ea7a045b`, `7b99cce3`, `6edc22d5` | Terrain methods read one table, now the Conquests BIQ terrain records. |
| **C2** | Mostly done | `d1fed117`, `ac39c134`, `d8ce2adb`, `dcbb4516` | `test-support` features removed; `Simulation` fields private; unused `pub fn` re-measured (220 of 599) and narrowed (Batch 4). |
| **C3** | Done | (earlier) | `civcraft-mapgen` reaches `civcraft-scenarios` only through its `scenarios` feature. |
| **A3** | Partial | `b838372a` | `roster_actions` compiled only for tests; module layouts and bool-returning test helpers open. |
| **B2** | Partial | `4af77795`, `b99dc9b0` | Shared `road_search`, `remaining_moves_after` and `terminal_boarding_cost`; worker planning's formula kept apart deliberately. |
| **B3** | Done | `7c524e3a` | Explorer nativity from the movement rules (fixes ship and wheeled-unit exploration); combat class flags precomputed. |
| **B5** | Mostly done | `fc7f1396` | Shared power ratings, walls weight and cache-pass guards; `UiChrome` and headless repetition open. |
| **C4** | Re-assessed | — | Cost display is correct for humans; client notices in the campaign log are by design. View-diffing open. |

### Batch 2 Follow-up on Open Findings (2026-12-09)

| Finding | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :--- |
| **A3** | Done | `e6d0f810`, `c17497e3` | Scenario helpers assert each check; one module layout (`foo.rs` + `foo/`). |
| **B5** | Mostly done | `fa5bcd20` | War planning uses the shared cache-pass guard; `UiChrome` and headless repetition open. |
| **C4** | Needs decision | — | Event-based notices need a production-change hook and the diplomacy rework; view diffing kept. |
| **D7** | Done | (verified) | Remaining items checked; drawing the map behind Diplomacy is intended, since its art is transparent. (Batch 3 corrects this: the tile cache was still missing.) |

### Batch 3 Follow-up: Recheck Plan (2026-12-09)

A recheck at `fc7f1396` listed nine items. Its IDs were its own: its "D7" is the build/test feature split (finding D9 here), and its "D1" is the tile cache (finding D7 here). Every commit kept gameplay identical: the 60-turn seed-42 report, or the named scenarios, matched before and after.

| Recheck item | Finding here | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :---: | :--- |
| **D1** | D7 | Done | `2cccf9dc` | Tile render views cached per view revision. |
| **D4** | — | Done | `cb2105ce` | `FuelPaths` buffers pooled like `NormalPaths`; `Node` is `Copy`. The base set is still rebuilt per search: no revision covers city, airbase, knowledge and carrier changes. |
| **A5** | — | Done | `1ecfe0e0` | AGENTS.md and the headless/scenario docs name the `crates/civcraft-*` paths; `profile_diff` and `ramp_report` take `-p civcraft-tools`. |
| **D7** | D9, C2 | Done | `ac39c134` | One feature set and profile for build and test; `test-support` features removed. |
| **N2** | B1 | Done | `f63e4b9b` | Terrain rules read const tables indexed by `Terrain`, 2–12× faster lookups; values unchanged. |
| **N1** | — | Dropped | — | The government advisor's full `Simulation` clone is a fallback that ran 8 times in 100 turns; removing it saves nothing measurable. |
| **C1/C2** | C1 | Done | `7c714e62` | Unit action labels and the governor row layout moved to the client. |
| **B2** | B3 | Done | `3a52e97b` | Typed unit class flags, still named as data in rulesets. |
| **A2/C5, A1** | A1, C1, C2 | Partial | `977a19b4`, `d8ce2adb`, `5bdae49d`, `b9febb5b` | Façade modules, private `Simulation` fields, first split step; the rest is in [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md). |

### Batch 4 Follow-up: Parallel Cleanup (2026-12-09)

Four small items run in parallel, one branch each, merged into `main`. Workspace and doc tests pass on the merge; the `--ui-review` comparison was run only for `UiChrome` (against a baseline built from its parent commit) and skipped for A1 (no baseline).

| Finding | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :--- |
| **B5** | Done | `582c4ced`, `9b6bf45a` | Headless providers and diplomacy counters shared; `UiChrome` on `Assets`. |
| **A1** | Partial | `2ba91326` | Client scene indices named; `UiAction` already had one exhaustive match, so sub-enums were skipped. Client `Game` done later (see A1 Status); only the `Simulation` split steps remain. |
| **C2** | Mostly done | `dcbb4516` | 220 of 599 unused `pub fn` names narrowed. |
| **B4** | Done | f2e840a1 (Batch 5) | One `civcraft-profile-schema` `TurnProfile` is serialized by the sim and read by `civcraft-tools`. |
| **C5** | Done | (verified) | Layering test scans `civcraft_*::` imports; phantom `sim -> mapgen` edge gone. |

### Batch 5 Follow-up: Pre-split Cleanup (2026-12-09)

Four items run in parallel and merged into `main`; workspace and doc tests pass on the merge. `--ui-review` was compared by the C1 session (above the 0.99 threshold, extra diffs only in animated unit sprites) and not re-run on the merged result.

| Finding | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :--- |
| **B4** | Done | `f2e840a1` | One `TurnProfile` in the new `civcraft-profile-schema` crate. |
| **C1** | Partial | `4d55057a` | Deal, city banner, Terrain Info and culture text moved to the client; the diplomacy meeting's `attitude` and `workers` text remains. |
| **C4** | Partial | `f486d6e6` | Treaty symmetry and era-gate rules read from the sim; view-diffing and client notices wait for an owner decision. |
| **D9** | Partial | `6772e48b` | `seeded_map` migration verified done by `2fd1cc08`; the `civcraft-sim` crate split remains. |

Review follow-up (Batch 5): the headless build (`--no-default-features --features scenarios`) failed on `main` after Batch 5 because `presentation.rs` re-exported desktop-only `views` constants ungated; it is gated on `desktop` again, the six desktop-only `clippy.toml` paths take `allow-invalid`, and `.githooks/pre-commit` and `scripts/check-rust.sh` now run headless clippy (CI already built that configuration).

### Batch 6 Follow-up: B2 and the C1 tail (2026-12-09)

Two items run in parallel and merged into `main`. fmt, clippy (desktop and headless), workspace and doc tests pass on the merge. A release `headless_sim` built before and after gives byte-identical sidecars and reports that differ only in `elapsed_seconds` and `git_commit`, at seeds 42, 7 and 99 (60 turns, lean) plus `army-combat`, `air-warfare` and `nuclear-warfare`. `--ui-review` was run by the C1 session only.

| Finding | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :--- |
| **B2** | Partial | `b99dc9b0` | The last inline turn-boundary clamps use `remaining_moves_after`; the transport-boarding fallback is shared. A generic pathfinder is not planned: the Dijkstra loops differ in cost, heuristic and tie-breaks. |
| **C1** | Partial | `b44ee62a` | Attitude, treaty worker, leader and luxury text moved to the client's `view_text`. `client_views` still lives in the sim crate. |

The split plan was reviewed and rewritten (see [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md)): a baseline and compile-time measurement first, directory grouping, a `civcraft-sim-client` crate for `client_api`/`client_views` (a leaf; `ui_review` stays in core by default), optional sub-states, an explicit AI boundary inside the crate, and a `civcraft-ai` crate only if the measurement shows a payoff. It also records that a separate AI crate needs the turn pipeline and AI state placed so there is no crate cycle.

Split plan step 0 is done (`34900e30`): a save byte-identity test with a golden, `scripts/split-baseline.sh` for before/after report comparison, and build timings. `civcraft-sim` is the critical path (62% of a clean debug build). An AI crate would speed up only edits inside the AI side and slow every core edit slightly (the two crates are a chain), so plan step 6 is skipped; the numbers and method are in the plan's "Step 0 results".

Split plan outcome: steps 0 (baselines) and 2 (eleven group folders; the `sim/` root is down from 110 files to 26) are done. The crate cuts are decided against: an AI crate saves nothing measurable (step 0), and the client views cannot move to a new crate without a refactor (97 `impl Simulation` methods, about 145 items needed from core, back edges from core) for about 0.5 s per client edit. See the plan's "Outcome" section.

Still open after the split plan:

- **A1:** done. The client `Game` is decomposed and the AI boundary (step 5) is in place; the remaining `Simulation` split steps (3, 4, 6) were decided against in [`SIM_SPLIT_PLAN.md`](SIM_SPLIT_PLAN.md). Optional later: the AI's advice slots on `City` and core's back edges into `self.ai.*`.
- **C1:** `client_views` and `ui_review` stay in the sim crate by decision; no display text remains to move except what the plan's Step 3 notes list.
- **C2:** the crate-wide `allow(dead_code)` stays (the desktop views did not leave the crate).
- **D9:** no crate split; compile time is unchanged by decision.
- **B2:** a generic pathfinder is deliberately not planned.
- **C4:** decided to keep as is and revisit after the diplomacy rework (see its Decision line); no code change.

### Corrections from the 2026-12-10 architecture review

[`ARCHITECTURE_REVIEW_2026-12-10.md`](ARCHITECTURE_REVIEW_2026-12-10.md) re-checked the statuses above against the code. The "Done" rows in the batch tables stay as historical records; read them with these corrections (each finding has a dated status line above):

| Finding | Status in this document | Actual status (2026-12-10) |
| :---: | :--- | :--- |
| **A3** | Done (Batch 2) | Done (wave 3b): the `#[path]` attributes are gone; two `*_tests.rs` siblings remain (review ORG-5). |
| **B3** | Done (Batch 1) | Partial: string flag lookups and hand-coded nativity/shore-attack checks remain (review DRY-1, DRY-3, DRY-4). |
| **B5** | Done (Batch 4) | Mostly done: `advisor_threats.rs` still inlines the power-rating formula. |
| **C1** | "last display text" out (Batch 6) | Religion, vassal and espionage views and text remain in rule modules (review B3). |
| **C5** | Done (Batch 4) | Partial: the scan treats all of `civcraft-sim` as one layer (review B4). |

This evaluation has no data-modeling section. Primitive obsession (raw `u32`/`usize` IDs, the "slot 0 is the human" assumption, positional rate arrays) is tracked as AD-1 to AD-12 in the review, not here.

---

## 4. Round 1 Historical Implementation Record (Priorities 1–10 — All Completed)

All 10 priorities from the Round 1 evaluation were implemented, verified, and pushed to `main`:

| Priority | Status | Commit(s) | Summary |
| :---: | :---: | :---: | :--- |
| **1** | Done | `2a9ad612` | Bounded `BorderSource::for_each_tile` border scans, `trade_route_income` city filtering + cached continent labels, static nativity tables, O(1) `native_unit_rules::get`, zero-alloc `mapgen` neighbor/terrain helpers. |
| **2** | Done | `da6b11f4` | Unified `Terrain::defense_bonus` under `TERRAIN_SPECS` (Marsh 20% vs 25%, Volcano 80% vs 100%), unified `UnitFlag` derivation without `Box::leak`, removed duplicate `FORBIDDEN_PALACE` check, fixed banner alpha `205.0 / 255.0`. |
| **3** | Done | `21614384` | Split `minimap-png = ["dep:image"]` out of `desktop` and unified `MusicPlayer`/`UnitSoundPlayer` facades (deleted `*_stub.rs`). |
| **4** | Done | `f260dd02` | Pre-canonicalized `MediaResolver`, cached `script_text::read`, skipped map/HUD behind opaque `Overlay::Espionage` and city screen, removed dead `MapLayer::Blend` pass, cached unit sprite role lookups, coalesced histograph scanlines, cached minimap colors. |
| **5** | Done | `30656b08` | Fast-pathed `requirements_met` & indexed action enablers, made `SimulationRequirementContext<'a>` `Copy` and zero-alloc, pre-indexed `advisor_gold` building effects via `OnceLock`. |
| **6** | Done | `2df12d17` | Flattened `ObservedMap.tiles` into `Arc`-backed per-player `ObservedTileStore` (wire-compatible saves) and removed `Simulation::clone()` in AI city production (`ai_build_choice_mut`). |
| **7** | Done | `9584ff24` | Batched base terrain quads per atlas page, sampled 9 unique junction tiles instead of 16, added edge-water horizontal culling, guarded city-label `render_tile_view`. |
| **8** | Done | `6bcb5412` | Thread-local `NormalPaths` buffer pool with sparse reset, flattened `MovementCache`, zero-alloc `tile_units_ordered`. |
| **9** | Done | `39cab0ee` | Unified `ui::{SCREEN_SIZE, screen_origin, advisor_head}` & `list_state::step_scroll`, removed `research_view.rs` duplicates, routed `spaceship_view` through `ui::exit_art`, moved espionage legality to `EspionageRivalView::mission_open`, fixed misplaced preferences-save/auto-end-turn loop in `desktop.rs`. |
| **10** | Done | `991b16af`, `e555f65e`, `08fc55a7`, `654bd409` | Broke all 5 test-only layer cycles, added acyclic full-crate DAG test to `layering_tests.rs`, split into 7-crate Cargo workspace, and updated hooks/scripts/CI to `--workspace`. |
