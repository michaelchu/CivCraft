# CivCraft Architecture Evaluation

**Date:** 2026-12-09 (updated against `main` at `654bd409`, after completing all 10 priorities including the Cargo workspace split)  
**Scope:** Read-only architectural evaluation of the `civcraft` Rust crate (`Cargo.toml`, `src/`, `tests/`), covering ~187.2k LOC across 534 source files.

---

## 1. Architecture Overview

`civcraft` is organized as a single-crate Rust (`edition = "2024"`) application with an enforced one-way production dependency graph ([`src/layering_tests.rs`](../src/layering_tests.rs#L19-L64)):

```text
random / paths / background / visual_test (leaf utilities)
   │
world (~1.1k LOC)
   ├──► rules (~9.2k LOC) ──────────────────┐
   ├──► mapgen (~7.6k LOC) ──► world_setup  │
   └──► map_palette ◄───────────────────────┘
                │
                ▼
         sim (~113.4k LOC)
         ├──► analytics (~2.9k LOC)
         ├──► scenarios (~11.1k LOC)
         ├──► headless (~3.0k LOC)
         └──► client (~35.1k LOC) ──► desktop (~0.8k LOC)
```

### Module Footprint

| Module / File | Files | Lines | Primary Responsibility |
| :--- | ---: | ---: | :--- |
| `src/sim/` | 291 | 113,404 | Turn resolution, gameplay rules, AI, economy, diplomacy, pathfinding, views, fixtures |
| `src/client/` | 102 | 35,075 | Macroquad desktop UI, screens, map renderer, themed `tileset/` modules, audio |
| `src/scenarios/` | 49 | 11,108 | Registered deterministic runtime and scripted gameplay scenarios |
| `src/rules/` | 36 | 9,248 | Freeciv `engine_rules`, native Civ III catalogs, policies, terrain/building/tech definitions |
| `src/mapgen.rs` + `src/mapgen/` | 11 | 7,607 | Fractal terrain, climate, rivers, resources, and start-position generation |
| `src/headless/` | 11 | 2,959 | Headless CLI runner, lean/verbose report generation, codecs, report reader |
| `src/analytics/` | 16 | 2,864 | Read-only snapshot providers and post-run analyzers (diplomacy, military, government, etc.) |
| `src/world.rs` + `src/world/` | 3 | 1,164 | Core map topology, horizontal wrapping, and base terrain enum |
| Root files (`desktop.rs`, `layering_tests.rs`, `visual_test.rs`, `map_palette.rs`, CLI shims, utilities) | 15 | 2,746 | Binary entrypoints, desktop coordinator, layering guard, palettes, RNG, visual QA harness |
| `tests/headless_cli.rs` | 1 | 932 | `assert_cmd` CLI contract tests (plus 14 fixtures in `tests/fixtures/`) |

### What Is Working Well
- **Enforced top-level production layering (`#59`):** [`src/layering_tests.rs`](../src/layering_tests.rs) automatically checks production `crate::<module>` edges against an allowlist and fails on new or stale edges.
- **Clean client-to-sim mutation boundary & owner-type decomposition (`#51`–`#58`, `#61`–`#63`):** `client::Game` wraps `sim::ClientSimulation` ([`src/sim/client_api.rs`](../src/sim/client_api.rs)) rather than holding `Simulation` directly; gameplay mutations flow through `Command`, `analytics/` is strictly read-only, and recent refactors decomposed `tileset.rs` (4,520 lines → 14 themed modules), `analyzers/military.rs` (1,310 lines → 6 modules + 9 `NationMilitary` groups), and `client::Game` state (`Toast`, `SpaceshipScreen`, espionage `Choices`, `PointerState`).
- **Desktop view gating out of headless binaries (`#60`):** `client_views`, `ui_review`, `presentation/views.rs`, and espionage views are now gated behind `#[cfg(any(test, feature = "desktop"))]`, excluding them from non-desktop `headless_sim` builds.
- **Strong observability, determinism, and testing infrastructure:** Typed scenario fixtures (`sim::fixtures::WorldBuilder`), `sim::drive::Drive` narrowing for scenario mutations, lean/verbose trace streams, built-in turn profiler (`--profile-turns`), and deterministic `GameRng` streams.
- **Targeted hot-path caching where already engineered:** `AdvisorCache`, `SpatialSnapshot`, `MovementCache`, `TEXT_METRICS`, and `minimap` `view_revision` caching establish clear patterns to extend.

### Primary Architectural Tensions
1. **Single-crate monolith and feature coupling:** All ~186k library lines sit in one crate with `default = ["scenarios", "desktop"]`, conflating GUI windowing (`macroquad`), headless PNG export (`image`), and standalone JSON tools (`ramp_report`, `profile_diff`), while leaving `desktop-audio` off in default builds/tests.
2. **Split rule authority and multi-wrapped catalogs:** `world/terrain.rs`, `rules/native/`, `rules/`, `rules/engine_rules/`, and `sim/` maintain overlapping tables that have begun to diverge on active gameplay numbers (notably `Marsh`/`Volcano` defense bonuses and `HasNoZOC`).
3. **Unbatched rendering and per-frame / per-search allocations:** Map rendering performs 14+ passes without `view_revision` tile caching and 4 unbatched `draw_mesh` calls per tile; pathfinding, border rebuilds, requirement evaluation, and `Simulation::clone()` in AI advisors carry avoidable `O(C × T)` work and heap churn.

---

## 2. Findings by Category

### A. Code Organization & Module Structure

#### A1. Monolithic single crate with mismatched default features and standalone binaries
- **Locations:** [`Cargo.toml`](../Cargo.toml#L6-L48), [`src/lib.rs`](../src/lib.rs#L1-L47), [`src/ramp_report.rs`](../src/ramp_report.rs#L1-L239), [`src/profile_diff.rs`](../src/profile_diff.rs#L1-L201)
- **Issue:** All ~186k LOC live in a single library crate. `default = ["scenarios", "desktop"]` omits `desktop-audio`, so plain `cargo build` cannot build `civcraft` (`required-features = ["desktop-audio"]`), and plain `cargo test` compiles and tests the audio stubs (`audio_stub.rs`, `unit_sound_stub.rs`), leaving real audio code (`audio.rs`, `audio_assets.rs`, `audio_codecs.rs`, `amb.rs`, `unit_sound.rs`, and audio tests under `tileset/`) uncompiled by default. Meanwhile, `headless_sim` inherits `desktop` (`macroquad` + 35.1k LOC of `client/`) unless `--no-default-features` is passed, and standalone JSON utilities `ramp_report` and `profile_diff` (which never import `civcraft`) live directly in `src/` without `test = false`.
- **Impact:** High | **Effort:** Medium–Large

#### A2. Remaining oversized multi-responsibility files
- **Resolved recently:** `src/client/tileset.rs` (4,520 lines → 14 themed modules in `#61`) and `src/analytics/analyzers/military.rs` (1,310 lines → 6 modules in `#62`) have been split cleanly.
- **Remaining hotspots:**
  - [`src/sim/aviation.rs`](../src/sim/aviation.rs) (1,994 lines)
  - [`src/sim/action_rules/requirements.rs`](../src/sim/action_rules/requirements.rs) (1,929 lines)
  - [`src/client/presentation.rs`](../src/client/presentation.rs) (1,923 lines)
  - [`src/sim/movement.rs`](../src/sim/movement.rs) (1,810 lines)
  - [`src/sim/movement_rules.rs`](../src/sim/movement_rules.rs) (1,741 lines)
  - [`src/client/mod.rs`](../src/client/mod.rs) (1,392 lines)
  - [`src/desktop.rs`](../src/desktop.rs) (840 lines)
- **Issue:** `desktop.rs` mixes CLI parsing, interactive event loop, smoke-test runner, UI-review scheduler (with hardcoded numeric scene indices like `13..=15` at [L319](../src/desktop.rs#L319), [L505](../src/desktop.rs#L505), [L585](../src/desktop.rs#L585), [L649](../src/desktop.rs#L649) and an unreachable `if !automated` branch inside `if ui_review.is_some() && was_processing_turn` at [L388-L400](../src/desktop.rs#L388-L400)), and screenshot capture. The remaining ~1.7k–2.0k-line `sim/` and `client/presentation.rs` modules would benefit from the same themed split applied to `tileset/` and `military/`.
- **Impact:** Medium | **Effort:** Medium

#### A3. Inconsistent module layout and five competing test conventions
- **Locations:**
  - `foo.rs` + `foo/` (63 pairs, e.g. [`src/world.rs`](../src/world.rs), [`src/mapgen.rs`](../src/mapgen.rs), [`src/sim/presentation.rs`](../src/sim/presentation.rs)) vs. `foo/mod.rs` (14 files, e.g. [`src/sim/mod.rs`](../src/sim/mod.rs), [`src/client/mod.rs`](../src/client/mod.rs), [`src/client/tileset/mod.rs`](../src/client/tileset/mod.rs), [`src/analytics/analyzers/military/mod.rs`](../src/analytics/analyzers/military/mod.rs)).
  - Test organization: inline `#[cfg(test)]` blocks (many with ad-hoc names), external `tests.rs` files, external `*_tests.rs` files (6 scattered beside production files in `sim/ai/`, `sim/diplomacy/`, `sim/economy/`, plus [`src/layering_tests.rs`](../src/layering_tests.rs) at root), an unmarked test-only file [`src/sim/research_phase.rs`](../src/sim/research_phase.rs) gated at [`src/sim/mod.rs`](../src/sim/mod.rs#L171-L172), redundant `#[path = "..."]` test attributes, and 3 files mixing both inline and external test modules ([`src/mapgen.rs`](../src/mapgen.rs#L1274), [`src/client/world.rs`](../src/client/world.rs), [`src/sim/tests/gameplay/mod.rs`](../src/sim/tests/gameplay/mod.rs#L9-L26)).
- **Issue:** Adds navigation friction and obscures which files are production vs. test-only.
- **Impact:** Low | **Effort:** Small–Medium

#### A4. Misplaced root-level utilities and hand-rolled JSON
- **Locations:** [`src/visual_test.rs`](../src/visual_test.rs#L126-L189), [`src/background.rs`](../src/background.rs#L1-L71), [`src/paths.rs`](../src/paths.rs#L1-L15)
- **Issue:** `visual_test.rs` sits at crate root despite serving only desktop QA, and hand-rolls JSON string escaping (`json_string`) even though `serde_json` is an unconditional dependency. `background.rs` is pure `std` yet gated `desktop` and used solely by `client/`. `paths.rs` is desktop-only yet inconsistently gated (`LAST_WORLD_PATH` ungated while `PREFERENCES_PATH` and `ensure_parent` are `desktop`-gated).
- **Impact:** Low | **Effort:** Small

---

### B. DRYness & Duplicated Logic

#### B1. Split and actively diverging rule authority across `world/`, `rules/`, and `sim/`
- **Locations:**
  - Terrain bonuses: [`src/world/terrain.rs`](../src/world/terrain.rs#L126-L197) (`Terrain::defense_bonus`, `irrigation_time`, `mine_time`) vs. [`src/rules/terrain_catalog.rs`](../src/rules/terrain_catalog.rs#L82-L572) (`TERRAIN_SPECS`) vs. [`src/sim/movement_rules.rs`](../src/sim/movement_rules.rs#L282-L294) (`terrain_defense_bonus`).
  - Unit ZOC & flags: [`src/sim/unit_rules.rs`](../src/sim/unit_rules.rs#L157-L232) (`UnitRule::metadata`) vs. [`src/sim/native_unit_rules.rs`](../src/sim/native_unit_rules.rs#L25-L110) (`derive`).
  - Multi-wrapped catalogs: `NativeBuildingRule` → `BuildingData` ([`src/rules/buildings.rs`](../src/rules/buildings.rs#L155-L219)), `NativeCivilization` → `Civilization` ([`src/rules/civilizations.rs`](../src/rules/civilizations.rs#L8-L86)), `NativeUnit` → `UnitRule` → `RuntimeUnit` → `UnitCapabilities` ([`src/sim/unit_rules.rs`](../src/sim/unit_rules.rs#L317-L375), [`src/sim/unit_catalog_data.rs`](../src/sim/unit_catalog_data.rs#L130-L161), [`src/sim/native_unit_rules.rs`](../src/sim/native_unit_rules.rs#L8-L23)).
  - Copy-paste bug in [`src/sim/government.rs`](../src/sim/government.rs#L164-L178) (`government_center_distance` checks `Building::FORBIDDEN_PALACE` twice in both branches).
- **Issue:** Active gameplay divergences exist between consumers:
  - Combat ([`src/sim/movement/combat.rs`](../src/sim/movement/combat.rs#L233)) reads `TERRAIN_SPECS` where `Marsh` = **25%** and `Volcano` = **100%**, while AI threat/exploration/settlement/paradrop callers ([`src/sim/advisors/advisor_threats.rs`](../src/sim/advisors/advisor_threats.rs#L712), [`src/sim/exploration.rs`](../src/sim/exploration.rs#L329), [`src/sim/settlement.rs`](../src/sim/settlement.rs#L782), [`src/sim/aviation/paradrop.rs`](../src/sim/aviation/paradrop.rs#L267)) call `Terrain::defense_bonus` where `Marsh` = **20%** and `Volcano` = **80%**.
  - `UnitFlag::HasNoZOC` uses unit class (`Air | Helicopter | Missile`) in [`src/sim/unit_rules.rs`](../src/sim/unit_rules.rs#L182-L185), while `"HasNoZOC"` uses `rule.zone_of_control == 0` in [`src/sim/native_unit_rules.rs`](../src/sim/native_unit_rules.rs#L61).
  - [`src/sim/unit_rules.rs`](../src/sim/unit_rules.rs#L326-L327) joins `restricted_to`/`excluded_from` with `";"` via `Box::leak` only to `.split(';')` them back in `civilization_mask_allows` ([L234-L244](../src/sim/unit_rules.rs#L234-L244)).
  - Resource and tile-extra string mappings are repeated across 4 locations (`rules/native/buildings.rs:L7-17`, `sim/buildings.rs:L11-25`, `sim/unit_rules.rs:L274-290`, `sim/action_rules/requirements.rs:L93-135`, `sim/action_rules/tile_work.rs:L6-93`).
- **Impact:** High | **Effort:** Medium

#### B2. Pervasive UI primitive, layout, and advisor-chrome duplication across `client/`
- **Locations:**
  - Verbatim duplicates of [`src/client/ui.rs`](../src/client/ui.rs#L314-L371) (`sprite`, `centred`, `wrap`) in [`src/client/research_view.rs`](../src/client/research_view.rs#L226-L242) and [L356-L368](../src/client/research_view.rs#L356-L368).
  - `1024×768` screen size redefined in 6 files and `((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor()` copy-pasted 16 times across 12 files (`city_list.rs`, `unit_list.rs`, `trade_list.rs`, `culture_list.rs`, `foreign_list.rs`, `advisor_tabs.rs`, `standings.rs`, `demographics.rs`, `ranking.rs`, `verdict.rs`, `diplomacy_screen.rs`, `new_game.rs`, `research_view.rs`).
  - Advisor head sprite rect math copy-pasted 7 times (including twice inside [`src/client/city_list.rs`](../src/client/city_list.rs#L64-L75) & [L132-L141](../src/client/city_list.rs#L132-L141)), `label(index, fallback)` repeated in 8 structs, list mouse-wheel scroll clamping re-implemented in 5 views (`city_list`, `unit_list`, `culture_list`, `trade_list`, `city_screen`), and the 31-civ list hardcoded 4 times ([`src/client/new_game.rs`](../src/client/new_game.rs#L55-L87), [`src/client/diplomacy_screen/speech.rs`](../src/client/diplomacy_screen/speech.rs#L10-L43), [`src/client/leader_clips.rs`](../src/client/leader_clips.rs#L30-L63), [`src/client/new_game_art.rs`](../src/client/new_game_art.rs)).
  - [`src/client/spaceship_view.rs`](../src/client/spaceship_view.rs#L173) bypasses `ui::pcx_texture` caching and uploads a duplicate exit-box GPU texture.
- **Issue:** Shared chrome, scaling, and scrolling updates require touching 6–12 files in lockstep.
- **Impact:** Medium | **Effort:** Small–Medium

#### B3. Parallel `sim/ui_review/` vs. `sim/fixtures/` staging builders and copy-pasted map resets
- **Locations:** [`src/sim/fixtures.rs`](../src/sim/fixtures.rs#L27-L48) (`WorldBuilder`) vs. [`src/sim/ui_review.rs`](../src/sim/ui_review.rs#L22-L28) (`ReviewFixture`), plus 9 verbatim grassland-wipe loops across `src/sim/ui_review/{cities,units,map}.rs` (e.g. [`cities.rs`](../src/sim/ui_review/cities.rs#L21-L29), [`units.rs`](../src/sim/ui_review/units.rs#L17-L25), [`map.rs`](../src/sim/ui_review/map.rs#L13-L31)).
- **Issue:** Two independent `&mut Simulation` staging builders duplicate entity clearing, grassland resets, embassy setup, and culture building setup.
- **Impact:** Medium | **Effort:** Small

#### B4. Duplicated domain helpers inside `sim/` subsystems
- **Locations:**
  - `offensive_production_output` ([`src/sim/offense.rs`](../src/sim/offense.rs#L79-L101)) vs. `aircraft_production_denominator` ([`src/sim/aviation/aircraft_ai.rs`](../src/sim/aviation/aircraft_ai.rs#L13-L44)) (near-verbatim `average_production` memoization); `(23.0 / 24.0).powi(...)` amortization duplicated across 5 modules (`offense.rs`, `aircraft_ai.rs`, `workers/planning.rs`, `government/advisor.rs`, `diplomacy/attitude.rs`).
  - 0-1 BFS road-gap search duplicated between [`src/sim/workers/connections.rs`](../src/sim/workers/connections.rs#L160-L207) (`road_search`) and [`src/sim/workers/space_resources.rs`](../src/sim/workers/space_resources.rs#L67-L138) (`space_resource_road_requests`).
  - `Deal` party-side indexing repeated 6× in [`src/sim/diplomacy/deals.rs`](../src/sim/diplomacy/deals.rs#L128-L240) (`spare_income` re-implements `net_deal_gold` inline) and again in [`src/sim/client_views/trade.rs`](../src/sim/client_views/trade.rs#L64-L72).
  - `AirMissionVisual::total_duration` ([`src/sim/presentation.rs`](../src/sim/presentation.rs#L150-L172)) duplicated verbatim in [`src/client/presentation.rs`](../src/client/presentation.rs#L31-L52); `VisualEvent` types mirrored 1:1 into `PresentationEventView` in [`src/sim/client_views/mod.rs`](../src/sim/client_views/mod.rs#L385-L467).
  - `advisor_era` ([`src/sim/client_views/domestic.rs`](../src/sim/client_views/domestic.rs#L49-L56)) duplicates `TechEra::index`; anarchy rate override duplicated in [`src/sim/client_views/panels.rs`](../src/sim/client_views/panels.rs#L146-L150) & [L171-L175](../src/sim/client_views/panels.rs#L171-L175).
- **Impact:** Medium | **Effort:** Small–Medium

#### B5. Duplicated report parsing, analyzer boilerplate, and minimap projection across `headless/`, `analytics/`, `client/`, and CLI tools
- **Resolved recently:** The verbatim attacker/defender elite-kill block in the military analyzer was deduplicated into `record_elite_kill` in `#62` ([`src/analytics/analyzers/military/collect.rs`](../src/analytics/analyzers/military/collect.rs#L75-L102)).
- **Remaining locations:**
  - `turn_profiles` aggregation implemented 3 times: typed in [`src/headless/profile_summary.rs`](../src/headless/profile_summary.rs#L8-L50), untyped `serde_json::Value` in [`src/ramp_report.rs`](../src/ramp_report.rs#L46-L167) and [`src/profile_diff.rs`](../src/profile_diff.rs#L11-L54).
  - Minimap 3:5 owner-tint blend and 2× staggered-row horizontal-wrap projection duplicated between [`src/headless/minimap.rs`](../src/headless/minimap.rs#L51-L93) and [`src/client/hud/minimap.rs`](../src/client/hud/minimap.rs#L10-L51).
  - Bounded `VecDeque` recent-event queues, `on_gap` completeness tracking, and ad-hoc `event.payload["..."]` JSON indexing repeated across `src/analytics/analyzers/{diplomacy.rs,government.rs,settlement.rs,military/collect.rs}`.
  - 10 snapshot provider ID strings repeated 3× in [`src/analytics/providers.rs`](../src/analytics/providers.rs#L9-L133); snapshot field schemas re-encoded as raw string arrays in [`src/headless/observation_changes.rs`](../src/headless/observation_changes.rs#L12-L73).
- **Impact:** Medium | **Effort:** Small–Medium

---

### C. Clean Boundaries & Coupling

#### C1. `desktop` feature still conflates GUI windowing with headless PNG export; tests still pull desktop views in headless builds
- **Resolved partially (`#60`):** `client_views`, `ui_review`, `presentation/views.rs`, and espionage views are now gated behind `#[cfg(any(test, feature = "desktop"))]` ([`src/sim/mod.rs`](../src/sim/mod.rs#L44-L190)), so the non-desktop `headless_sim` binary no longer compiles them. [`src/lib.rs`](../src/lib.rs#L3-L9) now documents why `#![cfg_attr(not(feature = "desktop"), allow(dead_code))]` remains for small presentation-event fields and shared accessors.
- **Remaining locations:** [`Cargo.toml`](../Cargo.toml#L46), [`src/headless/config.rs`](../src/headless/config.rs#L101-L105), [`src/analytics/providers.rs`](../src/analytics/providers.rs#L73-L127)
- **Issue:** Building `headless_sim` without `desktop` still silently drops `"minimap"` from default `--snapshot-providers` because `dep:image` is bundled into `desktop` alongside `macroquad`. In addition, because core `sim` unit tests rely on `ui_review` fixtures and `client_views` types, `#[cfg(any(test, feature = "desktop"))]` still compiles desktop view code during headless `--no-default-features` test runs.
- **Impact:** High | **Effort:** Small–Medium

#### C2. Presentation and Civ III asset concepts leaking into `sim/` (and `sim -> map_palette`)
- **Locations:**
  - `sim -> map_palette`: [`src/sim/observation.rs`](../src/sim/observation.rs#L194-L221) (`observe_minimap`) and [`src/sim/client_views/panels.rs`](../src/sim/client_views/panels.rs#L44-L53) (`player_team_palette_view`) call into [`src/map_palette.rs`](../src/map_palette.rs#L198-L220), which also adds an inherent `impl Terrain` block from a presentation module.
  - Asset timings & clip counts in `sim`: [`src/sim/presentation.rs`](../src/sim/presentation.rs#L35-L46) (`Trajectory::HIT_CLIPS = 4`), [L128-L210](../src/sim/presentation.rs#L128-L210) (hardcoded FLC clip durations immediately overwritten by [`src/client/presentation.rs`](../src/client/presentation.rs#L118-L234)), and FLC 8-direction sprite-row indices in [`src/sim/presentation/views.rs`](../src/sim/presentation/views.rs#L67-L95).
  - Hardcoded desktop hotkey in sim: [`src/sim/mod.rs`](../src/sim/mod.rs#L635) (`"Choose the Settlers and press B to found a city."`).
  - Unconditional review escape hatches in production desktop builds: `ClientSimulation::{review_fixture, review_state, fork_for_review}` ([`src/sim/client_api.rs`](../src/sim/client_api.rs#L568-L585)).
  - *(Note: [`docs/SIMULATION_STATE.md`](SIMULATION_STATE.md#L228-L232) intentionally keeps `client_views` inside `sim` as the engine's projection layer to avoid widening 15 core fields and ~45 rule queries crate-wide; asset-specific constants and `map_palette` team-slot resolution are the parts worth decoupling.)*
- **Impact:** Medium | **Effort:** Medium

#### C3. Gameplay rules and command-result inference leaking into `client/`
- **Locations:**
  - Espionage mission legality matrix encoded in UI: [`src/client/espionage_view.rs`](../src/client/espionage_view.rs#L123-L141) (`fn open`). *(Note: `#63` cleanly extracted espionage `Choices` onto its own owner type, while keeping the legality predicate in the view.)*
  - Diplomacy acceptance/rejection inference and notification-log scraping because `Command::ProposeTreaty` returns only `bool`: [`src/client/actions.rs`](../src/client/actions.rs#L587-L590), [L655-L685](../src/client/actions.rs#L655-L685).
  - Client-side before/after city & leader diffing to detect domain transitions: [`src/client/turn_processing.rs`](../src/client/turn_processing.rs#L100-L118), [`src/client/city_notices.rs`](../src/client/city_notices.rs#L22-L64).
  - Non-atomic specialist cycling hardcoding `% 3`: [`src/client/actions.rs`](../src/client/actions.rs#L531-L535); direct `set_human_build_preferences` bypass on every UI action ([`src/client/actions.rs`](../src/client/actions.rs#L59)).
  - `client -> visual_test` lateral dependency: [`src/client/title_screen.rs`](../src/client/title_screen.rs#L145) calls `crate::visual_test::capture_screen()`.
- **Impact:** Medium | **Effort:** Small–Medium

#### C4. Over-broad `Simulation` visibility, `pub(crate)` surface, and direct `trace` mutation
- **Locations:** [`src/sim/mod.rs`](../src/sim/mod.rs#L305-L365) (`Simulation`: 44 fields accessible to 200+ child modules; ~330 `pub(crate) fn` items in `sim/` never called outside `sim/`), [`src/headless/mod.rs`](../src/headless/mod.rs#L53-L137), [`src/scenarios/definitions/peaceful_first_contact.rs`](../src/scenarios/definitions/peaceful_first_contact.rs#L31) (bypasses `Drive` to call `refresh_diplomatic_contact_at`).
- **Issue:** Tight coupling to the 44-field `Simulation` mega-struct impedes disjoint borrows across `tiles`/`units`/`cities`/`caches` (driving whole-`Simulation` clones in advisors), while direct `game.trace` replacement leaks tracing lifecycle across `headless/` and 15+ scenario files.
- **Impact:** Medium | **Effort:** Medium

#### C5. Fragile dual-file audio stubs and test-only upward/cyclic layer dependencies
- **Locations:**
  - Audio stubs: [`src/client/mod.rs`](../src/client/mod.rs#L23-L27), [L102-L106](../src/client/mod.rs#L102-L106); `UnitSoundRequest` duplicated verbatim in [`src/client/unit_sound.rs`](../src/client/unit_sound.rs#L15-L23) and [`src/client/unit_sound_stub.rs`](../src/client/unit_sound_stub.rs#L7-L15).
  - Test-only cycles/upward imports (not checked by [`src/layering_tests.rs`](../src/layering_tests.rs#L9-L11), and blockers to workspace splitting): `world -> mapgen` ([`src/world/topology.rs`](../src/world/topology.rs#L789-L802)), `sim -> analytics` ([`src/sim/diplomacy/observation.rs`](../src/sim/diplomacy/observation.rs#L167)), `sim -> scenarios` (10 call sites forcing re-exports in [`src/scenarios/mod.rs`](../src/scenarios/mod.rs#L15-L18)), `sim -> world_setup` ([`src/sim/tests.rs`](../src/sim/tests.rs#L599-L788)), and `scenarios -> headless` ([`src/scenarios/definitions/government_situation.rs`](../src/scenarios/definitions/government_situation.rs#L342)).
- **Impact:** Medium | **Effort:** Small–Medium

---

### D. Optimization Opportunities

#### Simulation, Rules, Pathfinding & Mapgen Hot Paths

##### D1. Border rebuild is `O(Cities × MapTiles)` instead of `O(Cities × Radius²)`
- **Location:** [`src/sim/borders.rs`](../src/sim/borders.rs#L133-L194) (`rebuild_city_ownership_inner`)
- **Issue:** Scans every tile on the entire map for every city, calls `city_culture_score(city)` twice per city ([L142-L143](../src/sim/borders.rs#L142-L143)), builds a `HashMap` for `city_center_by_tile` instead of a flat `Vec`, and eagerly allocates `players × tiles` `discovered` booleans on every city creation, capture, population loss, and end of turn. Iterating only tiles within `source.radius` cuts work by ~10–50×.
- **Impact:** High | **Effort:** Small

##### D2. Per-call `Vec<String>` allocations in `tile_native_to_class` and premature evaluation in `unit_state`
- **Locations:** [`src/sim/pf_actions.rs`](../src/sim/pf_actions.rs#L119-L136) (`pf_native_tile_data`), [`src/sim/movement_rules.rs`](../src/sim/movement_rules.rs#L224-L334) & [L558-L576](../src/sim/movement_rules.rs#L558-L576), [`src/sim/action_rules/requirements.rs`](../src/sim/action_rules/requirements.rs#L661-L693) (`unit_state`)
- **Issue:** `pf_native_tile_data` bypasses `MovementCache` and calls `tile_native_to_class`, which allocates a `Vec<String>` on every terrain and extra check. Worse, `SimulationRequirementContext::unit_state` unconditionally evaluates `tile_native_to_class` + `unit_class_for_kind` (allocating `String`s) *before* matching `name`, even when checking `"HasHomeCity"`, `"Transported"`, or `"MovedThisTurn"` (fired constantly during upkeep).
- **Impact:** High | **Effort:** Small

##### D3. Full `Simulation::clone()` in runtime AI advisors and `ObservedMap` `BTreeMap` layout
- **Locations:** [`src/sim/advisors/advisor_production.rs`](../src/sim/advisors/advisor_production.rs#L1228) (`ai_build_choice`), [`src/sim/advisors.rs`](../src/sim/advisors.rs#L73) (`wonder_build_choice_with_wonder_city`), [`src/sim/government/advisor.rs`](../src/sim/government/advisor.rs#L479), [`src/sim/observed_map.rs`](../src/sim/observed_map.rs#L47-L57)
- **Issue:** Whenever an AI city finishes production (`ai_build_choice`) or a wonder city recalculates building advice, the engine deep-clones the entire `Simulation`—including `ObservedMap.tiles: BTreeMap<(usize, usize), (u64, Tile)>` (up to `players × tiles` heap-allocated tree nodes)—and rebuilds advisor caches. Replacing `ObservedMap.tiles` with dense per-player `Vec`s (or CoW `Arc`) and using mutate+restore / lightweight overrides removes major late-game cloning overhead.
- **Impact:** High | **Effort:** Medium

##### D4. Redundant continent flood-fill and full-world route scans in `trade_route_income`
- **Locations:** [`src/sim/trade_routes.rs`](../src/sim/trade_routes.rs#L302-L345) (`trade_route_income`), [L90-L137](../src/sim/trade_routes.rs#L90-L137) (`establish_connected_trade_routes`)
- **Issue:** `trade_route_income` calls `self.continent_labels()` (full-map connected-components allocation) on every invocation instead of reusing cached continent labels, and linearly scans `self.cities` twice (`from` and `to`) for **every trade route in the world** before filtering `city.id == from.id || city.id == to.id`.
- **Impact:** High | **Effort:** Small

##### D5. Pathfinding per-search allocations, unindexed queues, and uncached `RefCell`/string lookups
- **Locations:**
  - Scratch buffer churn: [`src/sim/normal_paths.rs`](../src/sim/normal_paths.rs#L248-L249) (map-sized `nodes` + `positions` per search), [`src/sim/fuel_paths.rs`](../src/sim/fuel_paths.rs#L120-L168) (full `sim.tiles` scan + unindexed `ExplorerQueue` doing linear heap scans at [`src/sim/exploration.rs`](../src/sim/exploration.rs#L31-L50)), [`src/sim/movement/routes.rs`](../src/sim/movement/routes.rs#L141-L151) (up to 6 map-sized `Vec`s per route), [`src/sim/workers.rs`](../src/sim/workers.rs#L114-L141) + [`src/sim/movement.rs`](../src/sim/movement.rs#L92-L137) (11 map-sized `Vec`s rebuilt per city in `worker_production_choice_in_place`).
  - Inner-loop work: [`src/sim/pf_actions/cache.rs`](../src/sim/pf_actions/cache.rs#L13-L77) (`RefCell::borrow_mut` on hits + `FastHashMap` for static immutable `MovementRules`), [`src/sim/normal_paths.rs`](../src/sim/normal_paths.rs#L599-L628) (re-scanning `OneAttack` flag and `unknown_tile_move_cost` per neighbor edge), [`src/sim/movement/routes.rs`](../src/sim/movement/routes.rs#L215-L254) (linear `self.units`/`self.cities` scans per neighbor when `advisor_cache` is inactive, e.g. `route_preview`).
- **Impact:** High | **Effort:** Medium

##### D6. Ruleset evaluator and requirement-checking allocations and missing pre-indices
- **Locations:**
  - [`src/rules/engine_rules/evaluator.rs`](../src/rules/engine_rules/evaluator.rs#L31-L113): `evaluate_action_enablers` linearly scans `ACTION_NAMES` on every call despite prior `RuleNameIndex` lookup; `requirements_met` runs a 3-pass tier loop even on 1-element slices instead of pre-sorting at load time.
  - [`src/sim/action_rules/requirements.rs`](../src/sim/action_rules/requirements.rs#L32-L34) (`SimulationRequirementContext` owns 3 `Option<String>`s instead of `Option<&'a str>`/enums), [L339-L380](../src/sim/action_rules/requirements.rs#L339-L380) (`tile_positions` allocates `Vec`, `terrain_alter` allocates 4 `String`s), [L505](../src/sim/action_rules/requirements.rs#L505) (`vec![Building::BARRACKS]`), [L473-L547](../src/sim/action_rules/requirements.rs#L473-L547) (no per-player/world building bitset).
  - [`src/sim/advisors/advisor_gold.rs`](../src/sim/advisors/advisor_gold.rs#L267-L404): `ai_building_source_effects` and `ai_building_has_side_effect` linearly scan all ruleset effects/enablers (3× per building per city) instead of pre-indexing by `Building`.
- **Impact:** Medium–High | **Effort:** Small–Medium

##### D7. Mapgen per-tile heap allocations
- **Locations:** [`src/mapgen.rs`](../src/mapgen.rs#L459-L482) (`Generator::neighbors` collects into a `Vec` on every tile; `within` runs a fresh BFS allocating a `Vec` instead of reusing `tiles_within_steps_shared`), [`src/mapgen/terrain.rs`](../src/mapgen/terrain.rs#L50-L64) (`terrain_for_rule_name` allocates a lowercased `String` per call inside nested tile/terrain loops).
- **Impact:** Medium | **Effort:** Small

#### Client & Rendering Hot Paths

##### D8. Unbatched terrain rendering, 16× tile lookups, dead `Blend` pass, and zero `view_revision` layer caching
- **Locations:** [`src/client/tileset/ground.rs`](../src/client/tileset/ground.rs#L379-L471) (`draw_base`/`draw_corner`/`junctions`), [`src/client/world/painter.rs`](../src/client/world/painter.rs#L223) & [L496-L681](../src/client/world/painter.rs#L496-L681), [`src/client/mod.rs`](../src/client/mod.rs#L950-L1012), [`src/client/world/entities.rs`](../src/client/world/entities.rs#L139-L162)
- **Issue:**
  - `draw_base` calls `render_tile_view` 16× per tile and issues 4 individual 2-triangle `draw_mesh` calls per tile (~1,200–2,400 draw calls/frame) instead of batching quads per atlas page.
  - `WorldPainter::draw_view` runs 14+ passes recomputing neighbor masks every frame (including a dead `MapLayer::Blend` pass at `painter.rs:223, 648-680` that fetches every visible tile to do nothing), allocates fresh `HashMap`/`HashSet`/`Vec`s per frame, and iterates `&order` for city labels and the single selected unit.
  - Full world map + HUD render and are discarded behind opaque screens (`Overlay::Espionage`, `Overlay::Diplomacy`, open city screen).
  - **Alpha bug:** [`src/client/world/entities.rs`](../src/client/world/entities.rs#L139-L143) & [L157-L161](../src/client/world/entities.rs#L157-L161) set `Color { a: 205.0, ..owner_color }` on Macroquad's `0.0..=1.0` `Color` struct (clamping to opaque instead of `205.0 / 255.0`).
- **Impact:** High | **Effort:** Medium

##### D9. Per-frame `String`/`Vec` churn in unit drawing, histograph, minimap, and text wrapping
- **Locations:**
  - [`src/client/tileset/units.rs`](../src/client/tileset/units.rs#L395-L421) & [L642-L690](../src/client/tileset/units.rs#L642-L690): 4 `String` allocations + up to 3 `HashMap<String, _>` lookups per visible unit per frame.
  - [`src/client/standings.rs`](../src/client/standings.rs#L159-L172): 571 scanlines/frame allocating 1,142 `Vec`s/frame and emitting `571 × N` 1px `draw_rectangle` calls.
  - [`src/client/hud/minimap.rs`](../src/client/hud/minimap.rs#L15) & [L114](../src/client/hud/minimap.rs#L114): calls `player_team_palette_view` (re-resolving the entire roster) on every owned tile and city.
  - [`src/client/ui.rs`](../src/client/ui.rs#L35-L80) & [L359-L371](../src/client/ui.rs#L359-L371): `wrap()` and `fit_text()` allocate intermediate strings and pollute/flush the 4,096-entry `TEXT_METRICS` cache.
- **Impact:** Medium–High | **Effort:** Small

##### D10. Startup I/O storm, eager loading of all 18 screens, and render-thread FLC hitches
- **Locations:** [`src/client/media.rs`](../src/client/media.rs#L188-L272), [`src/client/script_text.rs`](../src/client/script_text.rs#L20-L27), [`src/client/assets.rs`](../src/client/assets.rs#L169-L259), [`src/client/leader_clips.rs`](../src/client/leader_clips.rs#L113-L168), [`src/client/tileset/units.rs`](../src/client/tileset/units.rs#L476-L540)
- **Issue:** `MediaResolver::lookup_io` calls `fs::canonicalize` on every boundary and origin on every single lookup; `script_text::read` is uncached (reading/decoding `labels.txt` 12×, `script.txt` 5×, `PediaIcons.txt` 4× at startup); `Assets::new` synchronously loads all 18 screen bundles before showing the title screen (including 26 spaceship textures, 14 full-screen ranking bulbs, and 124 leader FLC lookups); `LeaderClips::draw` and `ArtTileset::load_unit_animation` decode FLCs synchronously on the render thread and retain decoded animations in RAM indefinitely.
- **Impact:** Medium–High | **Effort:** Small–Medium

#### Build & Test Ergonomics

##### D11. Compile-time and test-cycle friction from single-crate `opt-level = 1` and unshared mapgen fixtures
- **Locations:** [`Cargo.toml`](../Cargo.toml#L41-L82), [`src/scenarios/mod.rs`](../src/scenarios/mod.rs#L12), [`src/sim/route_preview.rs`](../src/sim/route_preview.rs#L83), [`src/sim/output_effects.rs`](../src/sim/output_effects.rs#L37-L90), [`src/sim/pf_actions.rs`](../src/sim/pf_actions.rs#L359-L379)
- **Issue:** Any `sim/` edit triggers LLVM `opt-level = 1` test recompilation (or single-CGU release LTO) across ~186k LOC including 11.1k LOC of scenario definitions and 35.1k LOC of `client/`. Multiple unit tests also run `mapgen::generate(42)` per test instead of sharing a `OnceLock` fixture.
- **Impact:** High (developer velocity) | **Effort:** Medium–Large

---

## 3. Prioritized Action Plan

Ordered by payoff-to-effort ratio:

| Priority | Action | Primary Targets | Impact | Effort | Concrete Next Steps |
| :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | **Fix low-effort simulation hot-path bugs & `O(C × T)` scans** | [`src/sim/borders.rs`](../src/sim/borders.rs#L158-L187), [`src/sim/trade_routes.rs`](../src/sim/trade_routes.rs#L315-L334), [`src/sim/action_rules/requirements.rs`](../src/sim/action_rules/requirements.rs#L661-L693), [`src/sim/pf_actions.rs`](../src/sim/pf_actions.rs#L119-L136), [`src/mapgen.rs`](../src/mapgen.rs#L459-L482) | High | Small | Iterate only `source.radius` tiles in `rebuild_city_ownership_inner`; filter `trade_route_income` by `city.id` before scanning `cities` and reuse cached continent labels; move `tile_native_to_class` inside the `"onnativetile"\|"onlivabletile"` arms of `unit_state`; precompute static `[bool; TERRAIN_COUNT × CLASS_COUNT]` nativity tables; return lazy iterators in `Generator::neighbors`. Verify with `headless_sim --profile-turns true` + `profile_diff`. |
| **2** | **Unify diverging rule authority (Terrain & Unit flags) + fix spotted bugs** | [`src/world/terrain.rs`](../src/world/terrain.rs#L126-L197), [`src/rules/terrain_catalog.rs`](../src/rules/terrain_catalog.rs), [`src/sim/unit_rules.rs`](../src/sim/unit_rules.rs#L157-L232), [`src/sim/native_unit_rules.rs`](../src/sim/native_unit_rules.rs#L25-L110), [`src/sim/government.rs`](../src/sim/government.rs#L165-L177), [`src/client/world/entities.rs`](../src/client/world/entities.rs#L139-L161) | High | Small–Medium | Make `TERRAIN_SPECS` the single authority for `defense_bonus`/`irrigation_time`/`mine_time` (resolving Marsh 20% vs 25% and Volcano 80% vs 100%); derive `UnitFlag` once without contradicting `HasNoZOC`; remove duplicate `FORBIDDEN_PALACE` check in `government_center_distance`; fix `a: 205.0 / 255.0` in `world/entities.rs`. |
| **3** | **Decouple `image` from `desktop` & consolidate audio stubs** | [`Cargo.toml`](../Cargo.toml#L41-L48), [`src/headless/config.rs`](../src/headless/config.rs#L101-L105), [`src/analytics/providers.rs`](../src/analytics/providers.rs#L73-L127), [`src/client/mod.rs`](../src/client/mod.rs#L23-L106) | High | Small–Medium | Split out an `image-export` (or `minimap-png`) feature so headless minimap snapshots don't require `macroquad`; decouple core `sim` unit tests from `ui_review` fixtures so headless test builds don't need desktop views; share `UnitSoundRequest` in one module with an inner `#[cfg]` backend and ensure CI tests `--features desktop-audio`. |
| **4** | **Eliminate startup I/O storm & cheap per-frame client wins** | [`src/client/media.rs`](../src/client/media.rs#L188-L272), [`src/client/script_text.rs`](../src/client/script_text.rs#L20-L27), [`src/client/mod.rs`](../src/client/mod.rs#L950-L1012), [`src/client/world/painter.rs`](../src/client/world/painter.rs#L223), [`src/client/tileset/units.rs`](../src/client/tileset/units.rs#L395-L690), [`src/client/standings.rs`](../src/client/standings.rs#L159-L172) | High | Small | Pre-canonicalize `boundaries`/`origins` once in `MediaResolver::new`; cache `script_text::read` by path; skip `draw_world_map`/`draw_hud` behind opaque screens (`Espionage`, `Diplomacy`, city screen); remove dead `MapLayer::Blend` pass; key `unit_art` by `(UnitKind, UnitDress, UnitArtAction)`; coalesce contiguous histograph scanlines. |
| **5** | **Pre-index ruleset lookups & zero-alloc `SimulationRequirementContext`** | [`src/rules/engine_rules/evaluator.rs`](../src/rules/engine_rules/evaluator.rs#L31-L113), [`src/sim/action_rules/requirements.rs`](../src/sim/action_rules/requirements.rs#L32-L34), [`src/sim/advisors/advisor_gold.rs`](../src/sim/advisors/advisor_gold.rs#L267-L404) | Medium–High | Small–Medium | Change `SimulationRequirementContext`'s 3 `Option<String>` fields to `Option<&'a str>` (or typed enums); pre-sort requirements by cost tier and drop the redundant `ACTION_NAMES` scan in `evaluate_action_enablers`; pre-index `Building -> &[EffectRecord]` and `has_enabler_side_effect` at ruleset load time for `advisor_gold`. |
| **6** | **Remove `Simulation::clone()` from AI advisors & flatten `ObservedMap`** | [`src/sim/advisors/advisor_production.rs`](../src/sim/advisors/advisor_production.rs#L1228), [`src/sim/advisors.rs`](../src/sim/advisors.rs#L73), [`src/sim/observed_map.rs`](../src/sim/observed_map.rs#L47-L57) | High | Medium | Replace `ObservedMap.tiles: BTreeMap<(usize, usize), _>` with dense per-player `Vec<Option<(u64, Tile)>>` (optionally `Arc`-wrapped for cheap `Simulation::clone` during background turn handoff); replace `self.clone()` in `wonder_build_choice_with_wonder_city` and `ai_build_choice` with lightweight building overrides or mutate+restore. |
| **7** | **Batch terrain mesh rendering & cache static map-layer masks by `view_revision`** | [`src/client/tileset/ground.rs`](../src/client/tileset/ground.rs#L379-L471), [`src/client/world/painter.rs`](../src/client/world/painter.rs#L496-L681), [`src/client/assets.rs`](../src/client/assets.rs#L169-L259) | High | Medium | Accumulate terrain corner quads into one vertex/index buffer per atlas page (1–4 draw calls instead of ~2,000); cache per-tile neighbor bitmasks keyed by `view_revision`; lazily load heavy secondary screen bundles (`SpaceshipArt`, `RankingArt`, `LeaderClips`) on first open. |
| **8** | **Pool pathfinding scratch buffers & flatten `MovementCache`** | [`src/sim/normal_paths.rs`](../src/sim/normal_paths.rs#L248-L249), [`src/sim/fuel_paths.rs`](../src/sim/fuel_paths.rs#L120-L168), [`src/sim/workers.rs`](../src/sim/workers.rs#L114-L141), [`src/sim/pf_actions/cache.rs`](../src/sim/pf_actions/cache.rs#L13-L77) | High | Medium | Introduce generation-stamped reusable buffers for `NormalPaths`, `FuelPaths` (switching to `IndexedExplorerQueue`), `search_route_graph_map`, and `worker_routes_to`; replace per-`Simulation` `RefCell<FastHashMap>` in `MovementCache` with a `OnceLock` flat table indexed by compact keys. |
| **9** | **Consolidate `client/` UI chrome & return structured `Command` outcomes from `sim/`** | [`src/client/ui.rs`](../src/client/ui.rs), [`src/client/research_view.rs`](../src/client/research_view.rs), `src/client/*_list.rs`, [`src/client/espionage_view.rs`](../src/client/espionage_view.rs#L123-L141), [`src/client/actions.rs`](../src/client/actions.rs#L587-L685) | Medium | Medium | Extract `ui::screen_origin()`, `CommonUiArt`, `AdvisorShell`, and a shared scrollable list helper (removing duplicates in `research_view.rs` and 6 advisor views); replace numeric UI-review scene indices with an enum; return structured `CommandOutcome` and espionage eligibility from `sim/` instead of scraping notifications and re-encoding legality in `client/`. |
| **10** | **Break test-only layer cycles & split into a Cargo workspace** | [`Cargo.toml`](../Cargo.toml), [`src/world/topology.rs`](../src/world/topology.rs#L789), [`src/sim/diplomacy/observation.rs`](../src/sim/diplomacy/observation.rs#L167), [`src/scenarios/mod.rs`](../src/scenarios/mod.rs#L15-L18), [`src/ramp_report.rs`](../src/ramp_report.rs), [`src/profile_diff.rs`](../src/profile_diff.rs) | High (build speed & strict layering) | Large | Relocate the 5 test-only upward/cyclic tests and move `sim -> map_palette` team-slot resolution into `rules/`. Then split into workspace crates (`civcraft-world`, `civcraft-rules`, `civcraft-mapgen`, `civcraft-sim`, `civcraft-headless`, `civcraft-scenarios`, `civcraft-client`, `civcraft-tools`) so `sim/` edits never recompile `client/` or `scenarios/`, and `ramp_report`/`profile_diff` share typed `TurnProfile` models without pulling Macroquad. |

---

## 4. Implementation Status (Priorities 1–10)

All items from the Prioritized Action Plan through Priority 10's cycle-removal phase have been implemented, verified, and committed on `main`:

| Priority | Status | Commit | Summary of Completed Work & Notes |
| :---: | :---: | :---: | :--- |
| **1** | Done | `2a9ad612` | Replaced `O(C × T)` border scans with bounded `BorderSource::for_each_tile`, filtered `trade_route_income` by `city.id` with cached continent labels, guarded `tile_native_to_class` in `unit_state`, precomputed static nativity tables, made `native_unit_rules::get` O(1) and `unit_class_rule_name` zero-alloc, and converted `Generator::neighbors`/`within`/`terrain_for_rule_name` to zero-alloc paths. |
| **2** | Done | `da6b11f4` | Made `TERRAIN_SPECS` the single authority for `Terrain::defense_bonus` (resolving Marsh 20% vs 25% and Volcano 80% vs 100%; `mine_time`/`irrigation_time` intentionally kept Civ III-specific), unified `UnitFlag` derivation without `Box::leak` or `HasNoZOC` divergence, removed duplicate `FORBIDDEN_PALACE` check in `government_center_distance`, and fixed `Color { a: 205.0 / 255.0 }` in `world/entities.rs`. |
| **3** | Done | `21614384` | Split `minimap-png = ["dep:image"]` out of `desktop` so headless builds export minimaps without Macroquad; replaced `#[path = "..._stub.rs"]` swaps with unified `MusicPlayer`/`UnitSoundPlayer` facades and a single `UnitSoundRequest` definition. |
| **4** | Done | `f260dd02` | Pre-canonicalized `MediaResolver` boundaries/origins, cached `script_text::read`, skipped `draw_world_map`/`draw_hud` behind opaque `Overlay::Espionage` and open city screen (kept rendering behind translucent `Overlay::Diplomacy`), removed dead `MapLayer::Blend` pass, cached resolved unit sprite roles per `(UnitKind, UnitDress, UnitArtAction)`, coalesced histograph scanlines, and cached minimap owner colors. |
| **5** | Done | `30656b08` | Fast-pathed `requirements_met` and added `evaluate_indexed_action_enablers`, made `SimulationRequirementContext<'a>` `Copy` and zero-alloc (with stack `TilePositions` and zero-alloc `terrain_alter`), and pre-indexed `ai_building_source_effects` / `ai_building_has_side_effect` via `OnceLock`. |
| **6** | Done | `2df12d17` | Replaced `ObservedMap.tiles` `BTreeMap` with `Arc`-backed flat per-player `ObservedTileStore` (preserving wire-compatible `Serialize`/`Deserialize` format) and replaced `Simulation::clone()` in `ai_build_choice` / `choose_ai_production` with in-place evaluation + save/restore of city stable-advice cache slots. |
| **7** | Done | `9584ff24` | Batched base terrain corner quads into per-atlas-page `Mesh` buffers, sampled 9 distinct junction tiles instead of 16, added horizontal viewport culling to edge-water fog, and checked `cities.get(&(x, y))` before `render_tile_view` for city labels. (Optional follow-up: `view_revision` bitmask caching & lazy loading of secondary screen bundles.) |
| **8** | Done | `6bcb5412` | Added thread-local `NORMAL_PATHS_POOL` with sparse `touched` reset, flattened `MovementCache` to a static `OnceLock` nativity table + thread-local step costs, and converted `tile_units_ordered` to a zero-alloc `TileUnitsIter`. (Kept `FuelPaths` base discovery dynamic because tests mutate `known_by` after construction.) |
| **9** | Done | `39cab0ee` | Added `ui::{SCREEN_SIZE, screen_origin, advisor_head}` and `list_state::step_scroll` across all 1024×768 screens, deleted verbatim helper duplicates in `research_view.rs`, routed `spaceship_view` exit art through `ui::exit_art`, moved espionage mission legality onto `EspionageRivalView::mission_open` in `sim/`, and moved the misplaced `if !automated` preferences-save + auto-end-turn block in `desktop.rs` out of the `ui_review` branch into the main frame loop. |
| **10** | Done | `991b16af`, `e555f65e`, `08fc55a7`, `654bd409` | Broke all 5 test-only layer cycles (`world -> mapgen`, `sim -> analytics`, `sim -> scenarios`, `sim -> world_setup`, `scenarios -> headless`), added acyclic full-crate DAG enforcement in `layering_tests.rs`, and split into a 7-crate Cargo workspace (`civcraft-rules`, `civcraft-mapgen`, `civcraft-sim`, `civcraft-scenarios`, `civcraft-headless`, `civcraft-tools`, and root desktop/entrypoint crate `civcraft`). Updated `.githooks/pre-commit`, `scripts/check-rust.sh`, and `.github/workflows/test.yml` to run `--workspace` checks. |

### Verification Summary
- **Tests:** `cargo test --workspace --all-targets` (**1,815 passed, 0 failed**, 6 ignored across all 7 workspace crates) and `cargo test --workspace --doc` passed.
- **Lints & feature matrix:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy --no-default-features --features desktop-audio --bin civcraft -- -D warnings`, `cargo clippy --no-default-features --features scenarios --bin headless_sim -- -D warnings`, and `cargo clippy --no-default-features --features scenarios,minimap-png --bin headless_sim -- -D warnings` all passed; `civcraft-tools` depends solely on `serde_json` and headless builds exclude `macroquad`/`miniquad`/`symphonia`/`image`/`image-compare`.
- **120-turn `fast-release` seed-42 benchmark (`profile_diff` vs pre-Priority-1 baseline):**
  - Total profiled time: **12.73s → 12.11s** (**-4.9% overall**), with identical final turn-120 state (41 cities, 6 findings).
  - Key span self-time reductions: `turn.ai.gotos_and_indexes` **-86.2%**, `offense.candidate_route.map_build` **-82.0%**, `visibility.render_memory.tile_snapshots` **-58.7%**, `ai.last.city_sales` **-50.1%**, `offense.target_search` **-42.1%**, `offense.candidate_evaluation` **-22.9%**, `ai.last.government` **-21.8%**, `turn.cities.player_processing` **-20.0%** (-184 ms), `worker.plan.projection` **-19.4%**, `advisor.build.military` **-18.1%**, `movement.route_search_graph` **-17.5%**, `advisor.build.stable` **-15.0%**.
